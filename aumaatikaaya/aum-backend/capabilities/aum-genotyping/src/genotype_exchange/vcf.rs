use std::collections::{HashMap, HashSet};

use aum_contracts::{ContractError, ObservationEditor, Result};
use aum_gateway::{AuthenticatedUser, HttpError};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Query, State},
    http::header,
    response::IntoResponse,
    routing::post,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{
    AppState, DatasetInput, DatasetReceipt, DatasetSample, DatasetSource, DatasetVariant, Genotype,
    PgGenotypeExchange, ResolvedSample, access, label, problem, sha256,
};

const VERSION: &str = "VCFv4.2";
const MAX_FILE_BYTES: usize = 1024 * 1024;
// JSON escapes can use six bytes per source byte. Reserve additional space
// for the sample map, assembly identifier and preview digest.
const MAX_JSON_REQUEST_BYTES: usize = 7 * 1024 * 1024;
const HEADER: [&str; 9] = [
    "#CHROM", "POS", "ID", "REF", "ALT", "QUAL", "FILTER", "INFO", "FORMAT",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Submission {
    request_id: Uuid,
    name: String,
    reference_set_id: Uuid,
    sample_ids: HashMap<String, Uuid>,
    vcf: String,
    expected_manifest_sha256: Option<String>,
}

#[derive(Deserialize)]
struct PreviewQuery {
    #[serde(default)]
    include_sample_mapping: bool,
}

#[derive(Serialize)]
struct PreviewResult {
    source: DatasetSource,
    assembly_pui: String,
    manifest_sha256: String,
    sample_count: usize,
    variant_count: usize,
    call_count: usize,
    missing_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    sample_mapping: Option<Vec<ResolvedSample>>,
}

struct Variant<'a> {
    contig: &'a str,
    label: String,
    start: i64,
    reference: &'a str,
    alternate: &'a str,
}

struct Parsed<'a> {
    assembly: &'a str,
    contig_declarations: HashMap<&'a str, ContigDeclaration>,
    samples: Vec<DatasetSample>,
    variants: Vec<Variant<'a>>,
    genotypes: Vec<Vec<Option<Genotype>>>,
}

struct ContigDeclaration {
    line: usize,
    length: Option<i64>,
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/genotyping/genotype-datasets/vcf/preview", post(preview))
        .route("/genotyping/genotype-datasets/vcf", post(commit))
        .layer(DefaultBodyLimit::max(MAX_JSON_REQUEST_BYTES))
}

fn invalid(message: impl Into<String>) -> ContractError {
    ContractError::Invalid(message.into())
}

fn row_error(line: usize, message: &str) -> ContractError {
    invalid(format!("VCF line {line}: {message}"))
}

fn contig_declaration(value: &str, line: usize) -> Result<(&str, ContigDeclaration)> {
    let malformed = || row_error(line, "invalid ##contig declaration");
    let fields = value
        .strip_prefix('<')
        .and_then(|value| value.strip_suffix('>'))
        .ok_or_else(malformed)?;
    let mut id = None;
    let mut length = None;
    let mut quoted = false;
    let mut escaped = false;
    for field in fields.split(|character| {
        if std::mem::take(&mut escaped) {
            return false;
        }
        if quoted && character == '\\' {
            escaped = true;
        } else if character == '"' {
            quoted = !quoted;
        }
        character == ',' && !quoted
    }) {
        let (key, raw_value) = field.split_once('=').ok_or_else(malformed)?;
        let value = raw_value.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|value| value.strip_suffix('"'))
            .unwrap_or(value);
        match key.trim() {
            "ID" => {
                if !label(value)
                    || value.chars().any(char::is_whitespace)
                    || id.replace(value).is_some()
                {
                    return Err(row_error(line, "declare one valid contig ID"));
                }
            }
            "length" => {
                let positive = value
                    .parse::<i64>()
                    .ok()
                    .filter(|size| *size > 0 && value.bytes().all(|byte| byte.is_ascii_digit()))
                    .ok_or_else(|| row_error(line, "contig length must be a positive integer"))?;
                if length.replace(positive).is_some() {
                    return Err(row_error(line, "declare the contig length once"));
                }
            }
            _ => {}
        }
    }
    if quoted {
        return Err(malformed());
    }
    let id = id.ok_or_else(|| row_error(line, "declare a contig ID"))?;
    Ok((id, ContigDeclaration { line, length }))
}

fn parse<'a>(vcf: &'a str, ids: &HashMap<String, Uuid>) -> Result<Parsed<'a>> {
    if vcf.len() > MAX_FILE_BYTES {
        return Err(invalid("Choose an uncompressed UTF-8 VCF of at most 1 MiB"));
    }
    let mut lines = vcf.lines().enumerate();
    if lines.next().map(|(_, line)| line) != Some("##fileformat=VCFv4.2") {
        return Err(invalid("The first line must declare VCFv4.2"));
    }
    let mut assembly = None;
    let mut contig_declarations = HashMap::new();
    let columns = loop {
        let Some((index, line)) = lines.next() else {
            return Err(invalid("VCF column header is required"));
        };
        if let Some(value) = line.strip_prefix("##reference=")
            && (value.is_empty() || assembly.replace(value).is_some())
        {
            return Err(invalid("Declare exactly one assembly in ##reference"));
        }
        if line.starts_with("##fileformat=") {
            return Err(invalid("Declare the VCF version once"));
        }
        if let Some(value) = line.strip_prefix("##contig=") {
            let (id, declaration) = contig_declaration(value, index + 1)?;
            if contig_declarations.insert(id, declaration).is_some() {
                return Err(row_error(index + 1, "declare each contig ID once"));
            }
        }
        if !line.starts_with("##") {
            break line.split('\t').collect::<Vec<_>>();
        }
    };
    let assembly =
        assembly.ok_or_else(|| invalid("Declare the exact assembly PUI in ##reference"))?;
    let Some(sample_labels) = columns.strip_prefix(&HEADER) else {
        return Err(invalid(
            "VCF requires the standard tab-delimited header with FORMAT",
        ));
    };
    if !(1..=128).contains(&sample_labels.len()) || ids.len() != sample_labels.len() {
        return Err(invalid(
            "Resolve 1 to 128 VCF sample columns using exactly one sample ID per label",
        ));
    }
    let samples = sample_labels
        .iter()
        .map(|&name| {
            if !label(name) || name.chars().any(char::is_whitespace) {
                return Err(invalid(
                    "VCF sample labels must be nonempty and contain no whitespace",
                ));
            }
            let sample_id = ids
                .get(name)
                .ok_or_else(|| invalid("A VCF sample label has no matching sample ID"))?;
            Ok(DatasetSample {
                sample_id: *sample_id,
                label: name.to_owned(),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let mut variants = Vec::new();
    let mut genotypes = Vec::new();
    let mut seen = HashSet::new();
    for (number, line) in lines {
        let number = number + 1;
        if variants.len() == 1000 {
            return Err(row_error(number, "the limit is 1,000 variant rows"));
        }
        let columns: Vec<_> = line.split('\t').collect();
        let [
            contig,
            pos,
            id,
            reference,
            alternate,
            quality,
            filter,
            _,
            format,
            calls @ ..,
        ] = columns.as_slice()
        else {
            return Err(row_error(
                number,
                "expected the standard VCF columns and one call per sample",
            ));
        };
        if calls.len() != samples.len() || *format != "GT" {
            return Err(row_error(
                number,
                "FORMAT must be GT and every sample must have a cell",
            ));
        }
        if *filter != "PASS" {
            return Err(row_error(number, "only PASS records are accepted"));
        }
        let is_snp_base = |base: &str| matches!(base, "A" | "C" | "G" | "T");
        if !is_snp_base(reference) || !is_snp_base(alternate) || reference == alternate {
            return Err(row_error(
                number,
                "expected one distinct single-base REF and ALT allele",
            ));
        }
        if *quality != "."
            && !quality
                .parse::<f64>()
                .is_ok_and(|value| value.is_finite() && value >= 0.0)
        {
            return Err(row_error(
                number,
                "QUAL must be a nonnegative number or a dot",
            ));
        }
        let position = pos
            .parse::<i64>()
            .ok()
            .filter(|value| *value > 0 && pos.bytes().all(|byte| byte.is_ascii_digit()))
            .ok_or_else(|| row_error(number, "POS must be a positive one-based integer"))?;
        if !label(contig)
            || contig.chars().any(char::is_whitespace)
            || !seen.insert((*contig, position))
        {
            return Err(row_error(
                number,
                "expected a valid contig and a distinct position",
            ));
        }
        let label = if *id == "." {
            format!("{contig}:{position}:{reference}:{alternate}")
        } else {
            if id.contains(';') || id.chars().any(char::is_whitespace) {
                return Err(row_error(number, "expected a single variant identifier"));
            }
            (*id).to_owned()
        };
        let cells = calls.iter().enumerate().map(|(column, value)| {
            genotype(value).ok_or_else(|| row_error(number, &format!(
                "sample column {} must contain a diploid GT with 0, 1 or missing alleles", column + 1,
            )))
        }).collect::<Result<Vec<_>>>()?;
        variants.push(Variant {
            contig,
            label,
            start: position - 1,
            reference,
            alternate,
        });
        genotypes.push(cells);
    }
    Ok(Parsed {
        assembly,
        contig_declarations,
        samples,
        variants,
        genotypes,
    })
}

fn genotype(value: &str) -> Option<Option<Genotype>> {
    let (left, right, phased) = if let Some((left, right)) = value.split_once('/') {
        (left, right, false)
    } else if let Some((left, right)) = value.split_once('|') {
        (left, right, true)
    } else {
        return (value == ".").then_some(None);
    };
    let allele = |value: &str| match value {
        "0" => Some(Some(0)),
        "1" => Some(Some(1)),
        "." => Some(None),
        _ => None,
    };
    let (left, right) = (allele(left)?, allele(right)?);
    Some((left.is_some() || right.is_some()).then(|| Genotype {
        alleles: vec![left, right],
        phased,
    }))
}

async fn prepare(
    tenant: Uuid,
    store: &PgGenotypeExchange,
    submission: Submission,
    include_sample_mapping: bool,
) -> Result<(DatasetInput, PreviewResult, Option<String>)> {
    let parsed = parse(&submission.vcf, &submission.sample_ids)?;
    let mut contigs: Vec<_> = parsed
        .variants
        .iter()
        .map(|variant| variant.contig)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    contigs.sort_unstable();
    let sequences = store
        .resolve_vcf_references(
            tenant,
            submission.reference_set_id,
            parsed.assembly,
            &contigs,
        )
        .await?;
    for name in contigs {
        if let Some(declaration) = parsed.contig_declarations.get(name)
            && let Some(length) = declaration.length
            && sequences[name].1 != Some(length)
        {
            return Err(row_error(
                declaration.line,
                "declared contig length does not match the selected assembly",
            ));
        }
    }
    let source = DatasetSource {
        format: VERSION.into(),
        sha256: sha256(submission.vcf.as_bytes()),
    };
    let input = DatasetInput {
        request_id: submission.request_id,
        manifest_version: 1,
        name: submission.name,
        reference_set_id: submission.reference_set_id,
        samples: parsed.samples,
        variants: parsed
            .variants
            .into_iter()
            .map(|variant| DatasetVariant {
                label: variant.label,
                reference_id: sequences[variant.contig].0,
                start: variant.start,
                reference_bases: variant.reference.into(),
                alternate_bases: vec![variant.alternate.into()],
            })
            .collect(),
        genotypes: parsed.genotypes,
        source: Some(source.clone()),
    };
    input.validate()?;
    let (assembly_pui, sample_mapping) = store
        .preview(tenant, &input, include_sample_mapping)
        .await?;
    let manifest_sha256 = input.digest()?;
    let sample_count = input.samples.len();
    let variant_count = input.variants.len();
    let call_count = input.genotypes.iter().flatten().flatten().count();
    Ok((
        input,
        PreviewResult {
            source,
            assembly_pui,
            manifest_sha256,
            sample_count,
            variant_count,
            call_count,
            missing_count: sample_count * variant_count - call_count,
            sample_mapping,
        },
        submission.expected_manifest_sha256,
    ))
}

async fn preview(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Query(query): Query<PreviewQuery>,
    Json(submission): Json<Submission>,
) -> std::result::Result<impl IntoResponse, HttpError> {
    let (tenant, store) = access(&state, &user, "genotyping.write")?;
    let include_sample_mapping =
        query.include_sample_mapping && user.permissions.iter().any(|p| p == "genotyping.read");
    let (_, summary, _) = prepare(tenant, store, submission, include_sample_mapping)
        .await
        .map_err(problem)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(summary)))
}

async fn commit(
    State(state): State<AppState>,
    user: AuthenticatedUser,
    Json(submission): Json<Submission>,
) -> std::result::Result<Json<DatasetReceipt>, HttpError> {
    let (tenant, store) = access(&state, &user, "genotyping.write")?;
    let (input, summary, expected) = prepare(tenant, store, submission, false)
        .await
        .map_err(problem)?;
    if expected.as_deref() != Some(&summary.manifest_sha256) {
        return Err(problem(ContractError::Conflict(
            "Preview the current VCF and sample mapping before import".into(),
        )));
    }
    let actor = ObservationEditor {
        subject: user.subject,
        issuer: user.issuer,
        email: user.email,
    };
    store
        .register(tenant, input, summary.manifest_sha256, actor)
        .await
        .map(Json)
        .map_err(problem)
}
