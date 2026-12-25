use aum_contracts::passport::{
    EnrichmentTarget, PassportAccession, PassportDetails, PassportExport, PassportFilter,
    PassportInput, PassportReview,
};
use aum_contracts::{ContractError, RegisterAccession, Result};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use url::Url;
use uuid::Uuid;

use crate::accession_import::{MAX_ACCESSIONS, csv_reader, validate_field};

pub(crate) const HEADERS: [&str; 4] = ["number", "name", "common_crop_name", "germplasm_pui"];
// Text prefixes, quoting, URI normalization and names from enriched accessions
// can make a stored batch's exchange CSV larger than its original template.
pub(crate) const MAX_EXCHANGE_CSV_BYTES: usize = 2 * 1024 * 1024;
const EXCHANGE_HEADERS: [&str; 4] = [
    "number:aum-text-v1",
    "name",
    "common_crop_name",
    "germplasm_pui",
];
const TEXT_PREFIX: &str = "text:";
const DETAIL_HEADERS: [&str; 5] = [
    "genus",
    "species",
    "country_of_origin_code",
    "external_reference_source",
    "external_reference_id",
];

pub(crate) fn has_exchange_header(source: &str) -> bool {
    let first_line = source.lines().next().unwrap_or_default();
    let Ok(mut reader) = csv_reader(first_line) else {
        return false;
    };
    reader.headers().is_ok_and(|headers| {
        headers.iter().take(HEADERS.len()).eq(EXCHANGE_HEADERS)
            && (headers.len() == HEADERS.len()
                || headers.iter().skip(HEADERS.len()).eq(DETAIL_HEADERS))
    })
}

pub(crate) fn parse_csv(source: &str) -> Result<Vec<PassportInput>> {
    parse_csv_records(source, None)
}

pub(crate) fn parse_csv_with_row_errors(
    source: &str,
    row_errors: &mut Vec<String>,
) -> Result<Vec<PassportInput>> {
    parse_csv_records(source, Some(row_errors))
}

fn parse_csv_records(
    source: &str,
    mut row_errors: Option<&mut Vec<String>>,
) -> Result<Vec<PassportInput>> {
    let mut reader = csv_reader(source)?;
    let headers = reader
        .headers()
        .map_err(|_| invalid("Could not read the CSV header"))?;
    let base = headers.iter().take(HEADERS.len());
    let exchange = base.clone().eq(EXCHANGE_HEADERS);
    let expanded = headers.len() == HEADERS.len() + DETAIL_HEADERS.len()
        && headers.iter().skip(HEADERS.len()).eq(DETAIL_HEADERS);
    if (!exchange && base.ne(HEADERS)) || (!expanded && headers.len() != HEADERS.len()) {
        return Err(invalid(format!(
            "CSV header must be {} or the expanded template with {} appended",
            HEADERS.join(","),
            DETAIL_HEADERS.join(","),
        )));
    }
    let mut keys = PassportKeys::default();
    let mut rows = Vec::new();
    for (index, record) in reader.records().enumerate() {
        if index == MAX_ACCESSIONS {
            if let Some(errors) = &mut row_errors {
                errors.clear();
            }
            return Err(invalid(format!(
                "A CSV can contain at most {MAX_ACCESSIONS} passports"
            )));
        }
        let row = index + 2;
        let parsed = record
            .map_err(|_| {
                let field_count = if expanded { 9 } else { 4 };
                invalid(format!("CSV record {row} must have {field_count} fields"))
            })
            .and_then(|record| keys.parse_record(&record, row, expanded, exchange));
        match (parsed, row_errors.as_deref_mut()) {
            (Ok(record), _) => rows.push(record),
            (Err(ContractError::Invalid(message)), Some(errors)) => errors.push(message),
            (Err(error), _) => return Err(error),
        }
    }
    if let Some(message) = row_errors.and_then(|errors| errors.first()) {
        return Err(invalid(message.clone()));
    }
    if rows.is_empty() {
        return Err(invalid("Add at least one passport to the CSV"));
    }
    Ok(rows)
}

#[derive(Default)]
struct PassportKeys {
    accessions: HashSet<String>,
    identifiers: HashSet<String>,
    references: HashSet<(String, String)>,
}

impl PassportKeys {
    fn parse_record(
        &mut self,
        record: &csv::StringRecord,
        row: usize,
        expanded: bool,
        exchange: bool,
    ) -> Result<PassportInput> {
        let field = |index, max, name| {
            let value = &record[index];
            let value = if exchange && !value.is_empty() {
                value.strip_prefix(TEXT_PREFIX).ok_or_else(|| {
                    invalid(format!("CSV record {row} {name} requires the text: prefix"))
                })?
            } else {
                value
            };
            validate_field(value, max, row, name)
        };
        let number = field(0, 128, "number")?;
        let name = field(1, 256, "name")?;
        let crop = field(2, 120, "common_crop_name")?;
        let pui = field(3, 512, "germplasm_pui")?;
        if number.is_empty() || crop.is_empty() {
            return Err(invalid(format!(
                "CSV record {row} requires an accession number and a crop name"
            )));
        }
        if self.accessions.contains(number) {
            return Err(invalid(format!(
                "CSV record {row} repeats an accession number"
            )));
        }
        let pui = normalize_pui(pui)
            .filter(|pui| pui.chars().count() <= 512)
            .ok_or_else(|| {
                invalid(format!(
                    "CSV record {row} requires a germplasm_pui using HTTPS or urn:uuid"
                ))
            })?;
        if self.identifiers.contains(&pui) {
            return Err(invalid(format!("CSV record {row} repeats a germplasm PUI")));
        }
        let mut details = PassportDetails::default();
        if expanded {
            let genus = field(4, 100, "genus")?;
            let species = field(5, 100, "species")?;
            let country = field(6, 3, "country_of_origin_code")?;
            let source = field(7, 128, "external_reference_source")?;
            let reference = field(8, 256, "external_reference_id")?;
            if !genus.is_empty()
                && !(genus.as_bytes()[0].is_ascii_uppercase()
                    && genus.as_bytes()[1..].iter().all(u8::is_ascii_lowercase))
            {
                return Err(invalid(format!(
                    "CSV record {row} genus must start with an uppercase letter followed by lowercase letters"
                )));
            }
            if !species.is_empty()
                && species != "sp."
                && !(species
                    .split('-')
                    .all(|part| !part.is_empty() && part.bytes().all(|ch| ch.is_ascii_lowercase())))
            {
                return Err(invalid(format!(
                    "CSV record {row} species must be a lowercase specific epithet or sp."
                )));
            }
            if !country.is_empty() {
                let country = country.to_ascii_uppercase();
                if !include_str!("iso_3166_1_alpha3.txt")
                    .lines()
                    .any(|code| code == country)
                {
                    return Err(invalid(format!(
                        "CSV record {row} country_of_origin_code must be a current ISO 3166-1 alpha-3 code"
                    )));
                }
                details.country_of_origin_code = Some(country);
            }
            if source.is_empty() != reference.is_empty() {
                return Err(invalid(format!(
                    "CSV record {row} must supply both external reference fields or leave both blank"
                )));
            }
            if !source.is_empty() {
                let namespace_character = |ch: u8| ch.is_ascii_lowercase() || ch.is_ascii_digit();
                if !namespace_character(source.as_bytes()[0])
                    || !source
                        .bytes()
                        .all(|ch| namespace_character(ch) || matches!(ch, b'.' | b'_' | b'-'))
                {
                    return Err(invalid(format!(
                        "CSV record {row} external_reference_source must be a lowercase namespace using letters, digits, dots, underscores or hyphens"
                    )));
                }
                if !self
                    .references
                    .insert((source.to_owned(), reference.to_owned()))
                {
                    return Err(invalid(format!(
                        "CSV record {row} repeats an external reference"
                    )));
                }
                details.external_reference_source = Some(source.to_owned());
                details.external_reference_id = Some(reference.to_owned());
            }
            details.genus = (!genus.is_empty()).then(|| genus.to_owned());
            details.species = (!species.is_empty()).then(|| species.to_owned());
        }
        self.accessions.insert(number.to_owned());
        self.identifiers.insert(pui.clone());
        Ok(PassportInput {
            record: row,
            accession: RegisterAccession {
                number: number.to_owned(),
                name: (!name.is_empty()).then(|| name.to_owned()),
            },
            common_crop_name: crop.to_owned(),
            germplasm_pui: pui,
            details,
        })
    }
}

pub(crate) fn target_fingerprint(context: &str, targets: &[EnrichmentTarget]) -> Result<String> {
    let bytes = serde_json::to_vec(&("passport-enrichment-v1", context, targets))
        .map_err(|error| ContractError::Internal(error.to_string()))?;
    Ok(csv_sha256(&bytes))
}

pub(crate) fn verify_targets(
    review: Option<&PassportReview>,
    targets: &[EnrichmentTarget],
) -> Result<()> {
    match review {
        Some(PassportReview::ReplayOnly) => Err(stale_review()),
        Some(PassportReview::Enrichment { context, submitted })
            if targets.is_empty() || &target_fingerprint(context, targets)? != submitted =>
        {
            Err(stale_review())
        }
        _ => Ok(()),
    }
}

pub(crate) fn stale_review() -> ContractError {
    ContractError::Conflict(
        "The CSV, account, accession details or BrAPI field selection differ from the review. Run Check CSV again before importing.".into(),
    )
}

pub(crate) fn csv_sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(crate) fn prepare_export(total: usize, rows: &[PassportAccession]) -> Result<PassportExport> {
    let csv = export_csv(total, rows)?;
    let sha256 = csv_sha256(csv.as_bytes());
    Ok(PassportExport {
        receipt_id: None,
        csv,
        sha256,
    })
}

fn export_csv(total: usize, rows: &[PassportAccession]) -> Result<String> {
    if total == 0 {
        return Err(invalid("No passports match your search"));
    }
    if total > MAX_ACCESSIONS {
        return Err(invalid(format!(
            "More than {MAX_ACCESSIONS} passports match. Narrow your search and export again."
        )));
    }
    let encoding_error =
        |_: csv::Error| ContractError::Internal("Unable to encode passport CSV".into());
    let mut csv = csv::WriterBuilder::new()
        .quote_style(csv::QuoteStyle::Always)
        .terminator(csv::Terminator::CRLF)
        .from_writer(Vec::new());
    let expanded = rows
        .iter()
        .any(|row| row.details != PassportDetails::default());
    let detail_count = if expanded { DETAIL_HEADERS.len() } else { 0 };
    csv.write_record(
        EXCHANGE_HEADERS
            .into_iter()
            .chain(DETAIL_HEADERS.into_iter().take(detail_count)),
    )
    .map_err(encoding_error)?;
    for row in rows {
        let fields = [
            row.number.as_str(),
            row.name.as_deref().unwrap_or_default(),
            row.common_crop_name.as_str(),
            row.germplasm_pui.as_str(),
        ];
        let details = [
            row.details.genus.as_deref(),
            row.details.species.as_deref(),
            row.details.country_of_origin_code.as_deref(),
            row.details.external_reference_source.as_deref(),
            row.details.external_reference_id.as_deref(),
        ];
        csv.write_record(
            fields
                .into_iter()
                .chain(
                    details
                        .into_iter()
                        .take(detail_count)
                        .map(Option::unwrap_or_default),
                )
                .map(|value| {
                    if value.is_empty() {
                        String::new()
                    } else {
                        format!("{TEXT_PREFIX}{value}")
                    }
                }),
        )
        .map_err(encoding_error)?;
    }
    let bytes = csv
        .into_inner()
        .map_err(|_| ContractError::Internal("Unable to finish passport CSV".into()))?;
    if bytes.len() > MAX_EXCHANGE_CSV_BYTES {
        return Err(invalid(
            "The passport CSV exceeds 2 MiB. Narrow your search and export again.",
        ));
    }
    let csv = String::from_utf8(bytes)
        .map_err(|_| ContractError::Internal("Invalid passport CSV encoding".into()))?;
    // Enrichment can attach to older accessions whose names predate the CSV rules.
    // Reject a lossy download instead of silently changing a name on re-import.
    let imported = parse_csv(&csv).map_err(|error| {
        invalid(format!(
            "These passports cannot be re-imported safely. {error}"
        ))
    })?;
    for (record, original) in imported.iter().zip(rows) {
        if record.accession.number != original.number
            || record.accession.name != original.name
            || record.common_crop_name != original.common_crop_name
            || record.germplasm_pui != original.germplasm_pui
            || record.details != original.details
        {
            return Err(invalid(format!(
                "Passport CSV record {} cannot be exported without changing a stored value",
                record.record
            )));
        }
    }
    Ok(csv)
}

fn normalize_pui(value: &str) -> Option<String> {
    if let Some(identifier) = value.strip_prefix("urn:uuid:") {
        return Uuid::parse_str(identifier)
            .ok()
            .filter(|id| !id.is_nil())
            .map(|id| format!("urn:uuid:{id}"));
    }
    if !value.starts_with("https://") || value.chars().any(char::is_whitespace) {
        return None;
    }
    let identifier = Url::parse(value).ok()?;
    if identifier.host().is_none()
        || !identifier.username().is_empty()
        || identifier.password().is_some()
    {
        return None;
    }
    Some(identifier.to_string())
}

fn invalid(message: impl Into<String>) -> ContractError {
    ContractError::Invalid(message.into())
}

pub(crate) fn name_conflicts(existing: Option<&str>, supplied: Option<&str>) -> bool {
    supplied.is_some_and(|name| existing != Some(name))
}

pub(crate) fn resolve_conflict(record: usize) -> ContractError {
    ContractError::Conflict(format!(
        "CSV record {record} must match an existing accession number and name"
    ))
}

pub(crate) fn duplicate_conflict(record: usize) -> ContractError {
    ContractError::Conflict(format!(
        "CSV record {record} conflicts with an existing accession or passport identifier"
    ))
}

pub(crate) fn matches(row: &PassportAccession, filter: &PassportFilter) -> bool {
    filter.accession_id.is_none_or(|id| row.accession_id == id)
        && filter
            .accession_number
            .as_ref()
            .is_none_or(|number| row.number == *number)
        && filter
            .pui
            .as_ref()
            .is_none_or(|pui| row.germplasm_pui == *pui)
        && filter
            .crop
            .as_ref()
            .is_none_or(|crop| row.common_crop_name.to_lowercase() == crop.to_lowercase())
        && filter.name.as_ref().is_none_or(|name| {
            let name = name.to_lowercase();
            row.number.to_lowercase().contains(&name)
                || row
                    .name
                    .as_ref()
                    .is_some_and(|display| display.to_lowercase().contains(&name))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expanded_passport_profile_validates_country_and_source_namespace() {
        let header = "number,name,common_crop_name,germplasm_pui,genus,species,country_of_origin_code,external_reference_source,external_reference_id\n";
        let row = "0007,\"Quoted, rice\",Rice,https://example.test/1,Oryza,sativa,IND,fixture.catalog,000R";
        assert!(parse_csv(&format!("{header}{row}\n")).is_ok());
        for (invalid_row, diagnostic) in [
            (row.replace(",IND,", ",ZZZ,"), "country_of_origin_code"),
            (
                row.replace("fixture.catalog", "https://company.test?q=x"),
                "external_reference_source",
            ),
            (row.replace(",000R", ","), "both external reference"),
        ] {
            let error = parse_csv(&format!("{header}{invalid_row}\n")).unwrap_err();
            assert!(error.to_string().contains(diagnostic), "{error}");
        }
        let duplicate = "0008,,Rice,https://example.test/2,,,,fixture.catalog,000R";
        let error = parse_csv(&format!("{header}{row}\n{duplicate}\n")).unwrap_err();
        assert!(error.to_string().contains("repeats an external reference"));
    }

    #[test]
    fn accepts_leading_zeroes_escaped_names_and_authoritative_identifiers() {
        let rows = parse_csv(
            "number,name,common_crop_name,germplasm_pui\n0007,\"Rice, \"\"line\"\"\",Rice,urn:uuid:2D8F41FB-A2EF-4E1A-BBD7-3231108D7E41\n",
        ).unwrap();
        assert_eq!(rows[0].accession.number, "0007");
        assert_eq!(rows[0].accession.name.as_deref(), Some("Rice, \"line\""));
        assert_eq!(
            rows[0].germplasm_pui,
            "urn:uuid:2d8f41fb-a2ef-4e1a-bbd7-3231108d7e41"
        );
    }

    #[test]
    fn rejects_wrong_header_duplicate_identifiers_and_invalid_final_rows() {
        for csv in [
            "number,name\n1,Legacy\n",
            "number,name,common_crop_name,germplasm_pui\n1,One,Rice,https://example.test/1\n2,Two,Barley,https://example.test/1",
            "number,name,common_crop_name,germplasm_pui\n1,One,Rice,https://example.test/1\n2,Two,,https://example.test/2",
            "number,name,common_crop_name,germplasm_pui\n1,One,Rice,https://alice@example.test/1",
        ] {
            assert!(parse_csv(csv).is_err(), "accepted invalid input {csv}");
        }
    }

    #[test]
    fn preview_reports_row_errors_only_within_the_file_record_limit() {
        let invalid_row = ",,,\n";
        let mut csv = format!(
            "{}\n{}",
            HEADERS.join(","),
            invalid_row.repeat(MAX_ACCESSIONS)
        );
        let mut errors = Vec::new();
        let error = parse_csv_with_row_errors(&csv, &mut errors).unwrap_err();
        assert!(matches!(error, ContractError::Invalid(message) if message == errors[0]));
        assert_eq!(errors.len(), MAX_ACCESSIONS);
        assert!(errors[MAX_ACCESSIONS - 1].starts_with("CSV record 1001 "));

        csv.push_str(invalid_row);
        errors.clear();
        let error = parse_csv_with_row_errors(&csv, &mut errors).unwrap_err();
        assert!(matches!(error, ContractError::Invalid(message)
            if message == format!("A CSV can contain at most {MAX_ACCESSIONS} passports")));
        assert!(errors.is_empty());
    }

    #[test]
    fn export_round_trips_formula_like_text_and_rejects_lossy_legacy_values() {
        let mut row = PassportAccession {
            accession_id: Uuid::nil(),
            number: "0007".into(),
            name: Some("=2+2, \"line\"".into()),
            common_crop_name: "text:Rice".into(),
            germplasm_pui: "https://example.test/1".into(),
            details: PassportDetails::default(),
        };
        let csv = export_csv(1, std::slice::from_ref(&row)).unwrap();
        assert!(csv.contains(r#""text:0007","text:=2+2, ""line""","text:text:Rice""#));
        let malformed = csv.replace("text:0007", "0007");
        assert!(parse_csv(&malformed).is_err());

        row.name = Some(" legacy whitespace".into());
        assert!(matches!(
            export_csv(1, &[row]),
            Err(ContractError::Invalid(_))
        ));
        assert!(matches!(export_csv(0, &[]), Err(ContractError::Invalid(_))));
        assert!(matches!(
            export_csv(MAX_ACCESSIONS + 1, &[]),
            Err(ContractError::Invalid(_))
        ));
    }

    #[test]
    fn exports_a_valid_template_batch_whose_exchange_encoding_exceeds_the_template_limit() {
        use std::fmt::Write;

        let mut template = format!("{}\n", HEADERS.join(","));
        let name = "x".repeat(220);
        for number in 1..=930 {
            writeln!(
                template,
                "{number:06},{name},Rice,https://example.test/germplasm/{number:06}"
            )
            .unwrap();
        }
        assert!(template.len() <= crate::accession_import::MAX_CSV_BYTES);
        let rows: Vec<_> = parse_csv(&template)
            .unwrap()
            .into_iter()
            .enumerate()
            .map(|(index, input)| PassportAccession {
                accession_id: Uuid::from_u128(index as u128 + 1),
                number: input.accession.number,
                name: input.accession.name,
                common_crop_name: input.common_crop_name,
                germplasm_pui: input.germplasm_pui,
                details: input.details,
            })
            .collect();
        let exchange = prepare_export(rows.len(), &rows).unwrap();
        assert!(exchange.csv.len() > crate::accession_import::MAX_CSV_BYTES);
        let imported = parse_csv(&exchange.csv).unwrap();
        assert_eq!(imported.len(), rows.len());
        assert_eq!(imported[0].accession.number, "000001");
        assert_eq!(imported[929].accession.name.as_deref(), Some(name.as_str()));
    }
}
