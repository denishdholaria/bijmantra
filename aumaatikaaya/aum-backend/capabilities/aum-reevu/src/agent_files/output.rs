use super::{
    Artifact, ToolResult,
    input::{Table, cell_text},
};
use aum_compute::trait_stats::trait_correlations;
use base64::{Engine, engine::general_purpose::STANDARD};
use rust_xlsxwriter::{Format, Workbook, XlsxError};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fmt::Write;

fn artifact(
    name: &str,
    mime: &str,
    bytes: Vec<u8>,
    mut output: Value,
) -> Result<ToolResult, String> {
    if bytes.len() > 4 * 1024 * 1024 {
        return Err("Artifact exceeds 4 MiB. Select fewer rows.".into());
    }
    output["file_name"] = json!(name);
    output["size_bytes"] = json!(bytes.len());
    output["sha256"] = json!(
        Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    Ok(ToolResult {
        output,
        artifact: Some(Artifact {
            file_name: name.into(),
            mime_type: mime.into(),
            data_base64: STANDARD.encode(bytes),
        }),
    })
}

fn workbook(table: &Table) -> Result<Vec<u8>, XlsxError> {
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    let header = Format::new()
        .set_bold()
        .set_font_color(0xFFFFFF)
        .set_background_color(0x185747);
    sheet.set_freeze_panes(1, 0)?;
    for (col, name) in table.columns.iter().enumerate() {
        sheet.write_string_with_format(0, col as u16, name, &header)?;
    }
    for (index, row) in table.rows.iter().enumerate() {
        let r = index as u32 + 1;
        for (c, v) in row.iter().enumerate() {
            let c = c as u16;
            // Keep uploaded strings, URLs and formulas inert. Preserve identifiers
            // outside Excel's 15 decimal digits of precision as literal strings.
            match v {
                Value::Null => continue,
                Value::Bool(b) => sheet.write_boolean(r, c, *b)?,
                Value::Number(n)
                    if let Some(num) = n.as_f64()
                        && num.abs() < 1e15 =>
                {
                    sheet.write_number(r, c, num)?
                }
                _ => sheet.write_string(r, c, cell_text(v))?,
            };
        }
    }
    sheet.set_autofit_max_width(360).autofit();
    if table.truncated {
        let note = book.add_worksheet();
        note.set_name("Scope")?;
        note.write_string(
            0,
            0,
            "Partial input only. Some source rows or columns were unavailable.",
        )?;
        note.autofit();
    }
    book.save_to_buffer()
}

pub(super) fn excel(table: &Table) -> Result<ToolResult, String> {
    let bytes = workbook(table).map_err(|_| "Could not produce workbook")?;
    artifact(
        "reevu-export.xlsx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        bytes,
        json!({"source":table.source,"rows":table.rows.len(),"columns":table.columns,"truncated":table.truncated}),
    )
}

pub(super) fn report(
    args: &Value,
    previous: Option<&Value>,
    table: Option<&Table>,
) -> Result<ToolResult, String> {
    let title = args["title"].as_str().unwrap_or("REEVU report");
    let source = table
        .map(|t| t.source.as_str())
        .or_else(|| previous.and_then(|v| v["source"].as_str()))
        .unwrap_or(if previous.is_some() {
            "previous tool result"
        } else {
            "supplied text"
        });
    let truncated =
        table.is_some_and(|t| t.truncated) || previous.is_some_and(|d| d["truncated"] == true);
    let mut text = format!("{title}\nSource: {source}\n");
    if truncated {
        text.push_str("Partial input only. Some source data was unavailable.\n");
    }
    if let Some(body) = args["text"].as_str() {
        text.push_str(&format!("\n{body}\n"));
    }
    if let Some(data) = previous {
        text.push_str("\nTool evidence\n");
        if let Some(body) = data["text"].as_str() {
            text.push_str(body);
        } else {
            text.push_str(
                &serde_json::to_string_pretty(data).map_err(|_| "Cannot format evidence")?,
            );
        }
    }
    if let Some(t) = table {
        writeln!(
            text,
            "\n{} rows, {} columns\n",
            t.rows.len(),
            t.columns.len()
        )
        .map_err(|_| "Cannot format table")?;
        let mut writer = csv::WriterBuilder::new()
            .delimiter(b'\t')
            .from_writer(Vec::new());
        writer
            .write_record(&t.columns)
            .map_err(|_| "Cannot format columns")?;
        for row in &t.rows {
            writer
                .write_record(
                    (0..t.columns.len()).map(|i| cell_text(row.get(i).unwrap_or(&Value::Null))),
                )
                .map_err(|_| "Cannot format row")?;
        }
        let bytes = writer.into_inner().map_err(|_| "Cannot format table")?;
        text.push_str(std::str::from_utf8(&bytes).map_err(|_| "Invalid report encoding")?);
    }
    artifact(
        "reevu-report.txt",
        "text/plain",
        text.into_bytes(),
        json!({"title":title,"source":source,"truncated":truncated}),
    )
}

struct Series {
    name: String,
    unit: Option<String>,
    trait_name: Option<String>,
    values: Vec<(usize, f64)>,
}

fn series(table: &Table, args: &Value) -> Result<Series, String> {
    let name = args["column"].as_str().unwrap_or_else(|| {
        if table.columns.len() == 1 {
            &table.columns[0]
        } else {
            "value"
        }
    });
    let col = table
        .columns
        .iter()
        .position(|k| k == name)
        .ok_or("Select an existing numeric column")?;
    // Aggregating a generic observation column across unlike units or traits
    // produces misleading results even when every observation is numeric.
    let mut unit = None;
    let mut trait_name = None;
    if name.eq_ignore_ascii_case("value") {
        for key in ["trait_name", "variable_id", "field_trait_id", "unit"] {
            if let Some(index) = table
                .columns
                .iter()
                .position(|k| k.eq_ignore_ascii_case(key))
            {
                let mut groups = table
                    .rows
                    .iter()
                    .map(|r| r.get(index).unwrap_or(&Value::Null));
                let Some(first) = groups.next() else { continue };
                if groups.any(|other| other != first) {
                    return Err("Filter to one trait, variable and unit before analysis".into());
                }
                match key {
                    "unit" => unit = first.as_str().map(str::to_owned),
                    "trait_name" => trait_name = first.as_str().map(str::to_owned),
                    _ => {}
                }
            }
        }
    }
    let mut values = vec![];
    for (i, row) in table.rows.iter().enumerate() {
        let parsed = match row.get(col) {
            None | Some(Value::Null) => continue,
            Some(Value::String(s)) if s.trim().is_empty() => continue,
            Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
            Some(v) => v.as_f64(),
        };
        let value = parsed
            .filter(|n| n.is_finite())
            .ok_or("Non-numeric or non-finite value in selected column")?;
        values.push((i, value));
    }
    if values.is_empty() {
        return Err("No numeric observations".into());
    }
    Ok(Series {
        name: name.into(),
        trait_name,
        unit,
        values,
    })
}

pub(super) fn statistics(table: &Table, args: &Value) -> Result<ToolResult, String> {
    let data = series(table, args)?;
    let mut values: Vec<_> = data.values.iter().map(|(_, x)| *x).collect();
    let n = values.len();
    let stats = trait_correlations(&values, n, 1).map_err(|_| "Statistical summary overflow")?;
    let sum = values.iter().sum::<f64>();
    values.sort_by(f64::total_cmp);
    let median = values[(n - 1) / 2].midpoint(values[n / 2]);
    Ok(ToolResult::data(json!({
        "method":"aum-compute/trait_stats/trait_correlations (one column)",
        "source":table.source,"column":data.name,"truncated":table.truncated,
        "unit":data.unit,"trait_name":data.trait_name,"scope":"supplied rows only",
        "count":n,"missing":table.rows.len()-n,"missing_policy":"omit null and blank",
        "min":values[0],"max":values[n-1],"median":median,"sum":sum,
        "mean":stats.trait_means[0],"sample_std_dev":(n > 1).then(||stats.trait_variances[0].sqrt()),
        "variance_denominator":"n-1"
    })))
}

// SVG is a closed template. External values only enter escaped text nodes.
fn xml(text: &str, width: usize) -> String {
    text.chars()
        .take(width)
        .filter(|c| !c.is_control())
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub(super) fn chart(table: &Table, args: &Value) -> Result<ToolResult, String> {
    let data = series(table, args)?;
    let count = data.values.len();
    if count > 100 {
        return Err("Select at most 100 data points for a chart".into());
    }
    let label = args["label_column"]
        .as_str()
        .map(|name| {
            table
                .columns
                .iter()
                .position(|k| k == name)
                .ok_or("Label column not found")
        })
        .transpose()?;
    let metric = data.trait_name.as_deref().unwrap_or(&data.name);
    let title = args["title"].as_str().unwrap_or(metric);
    let min = data.values.iter().map(|(_, x)| *x).fold(0., f64::min);
    let max = data.values.iter().map(|(_, x)| *x).fold(0., f64::max);
    let range = max - min;
    if !range.is_finite() {
        return Err("Chart range overflow".into());
    }
    let x = |v: f64| {
        if range > 0. {
            185. + 470. * ((v - min) / range)
        } else {
            185.
        }
    };
    let zero = x(0.);
    let height = 114 + count * 30;
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="830" height="{height}" viewBox="0 0 830 {height}" font-family="sans-serif" font-size="13" fill="#192d30"><rect width="100%" height="100%" fill="white"/><text x="20" y="32" font-size="20" font-weight="bold">{}</text><text x="20" y="55">{} · {} · {}{}</text><path d="M{zero} 69v{}" stroke="#79918e"/>"##,
        xml(title, 64),
        xml(&table.source, 45),
        xml(data.unit.as_deref().unwrap_or(&data.name), 24),
        count,
        if table.truncated {
            " · partial input"
        } else {
            ""
        },
        count * 30
    );
    for (j, (index, v)) in data.values.iter().enumerate() {
        let caption = label
            .and_then(|c| table.rows[*index].get(c))
            .map(cell_text)
            .unwrap_or_else(|| (index + 1).to_string());
        let y = 74 + j * 30;
        let color = if *v < 0. { "#ad512a" } else { "#137467" };
        let value = if v.abs() >= 1e9 || v.abs() < 1e-5 && *v != 0. {
            format!("{v:.4e}")
        } else {
            v.to_string()
        };
        write!(
            svg,
            r#"<text x="20" y="{}">{}</text><rect x="{}" y="{y}" width="{}" height="19" rx="3" fill="{color}"/><text x="678" y="{}">{value}</text>"#,
            y + 14,
            xml(&caption, 18),
            x(*v).min(zero),
            (x(*v) - zero).abs(),
            y + 14,
        ).map_err(|_| "Cannot render chart")?;
    }
    svg.push_str("</svg>");
    artifact(
        "reevu-chart.svg",
        "image/svg+xml",
        svg.into_bytes(),
        json!({"source":table.source,"column":data.name,"unit":data.unit,"trait_name":data.trait_name,
            "count":count,"missing":table.rows.len()-count,"truncated":table.truncated}),
    )
}
