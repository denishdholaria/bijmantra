//! Request-local, deterministic file and analysis tools. Only the authenticated
//! runner supplies context and previous results. No names are used as paths.
mod input;
mod output;

use crate::tools::ToolSpec;
use input::{File, Table};
use serde::Serialize;
use serde_json::{Value, json};

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Artifact {
    pub file_name: String,
    pub mime_type: String,
    pub data_base64: String,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct ToolResult {
    pub output: Value,
    pub artifact: Option<Artifact>,
}

impl ToolResult {
    fn data(output: Value) -> Self {
        Self {
            output,
            artifact: None,
        }
    }
}

const TOOLS: [(&str, &str, &[&str]); 7] = [
    (
        "inspect_file",
        "Inspect an attachment by file_id or unique filename. Returns available sheet sizes and content status.",
        &["file_id"],
    ),
    (
        "read_spreadsheet",
        "Read attached CSV, TSV or worksheet rows. First row supplies column names. Zero-based data offset, default limit 20.",
        &["file_id", "sheet", "offset", "limit"],
    ),
    (
        "read_document",
        "Read attached document text by zero-based character offset. Default limit 6000.",
        &["file_id", "offset", "limit"],
    ),
    (
        "calculate_statistics",
        "Summarize a numeric column from a file, rows or prior result, or supply values. Use file_id for the entire supplied sheet.",
        &["file_id", "sheet", "column", "rows", "values"],
    ),
    (
        "generate_chart",
        "Download an SVG bar chart for up to 100 values or a numeric column from a file, rows or prior result.",
        &[
            "file_id",
            "sheet",
            "column",
            "label_column",
            "values",
            "rows",
            "title",
        ],
    ),
    (
        "export_excel",
        "Download an XLSX workbook from a file sheet, rows or prior tabular result. Strings remain literal.",
        &["file_id", "sheet", "rows"],
    ),
    (
        "generate_report",
        "Download a plain-text report of a supplied sheet, a document excerpt, a prior result or provided text.",
        &["file_id", "sheet", "title", "text"],
    ),
];

pub(crate) fn specs() -> Vec<ToolSpec> {
    TOOLS.iter().map(|&(name, description, fields)| {
        let mut properties = json!({});
        for &field in fields {
            properties[field] = match field {
                "values" => json!({"type":"array","items":{"type":"number"},"minItems":1,"maxItems":10000}),
                "rows" => json!({"type":"array","items":{"type":"object"},"minItems":1,"maxItems":10000}),
                "offset" => json!({"type":"integer","minimum":0}),
                "limit" => json!({"type":"integer","minimum":1,"maximum":if name == "read_document" {6000} else {100}}),
                "text" => json!({"type":"string","maxLength":64000}),
                _ => json!({"type":"string","minLength":1,"maxLength":512}),
            };
        }
        ToolSpec {
            name: name.into(),
            description: description.into(),
            input_schema: json!({"type":"object","properties":properties,"additionalProperties":false}),
            output_schema: json!({"type":"object"}),
        }
    }).collect()
}

fn validate(name: &str, args: &Value) -> Result<(), String> {
    let (_, _, fields) = TOOLS
        .iter()
        .find(|t| t.0 == name)
        .ok_or("Unknown file tool")?;
    for (field, value) in args.as_object().ok_or("Expected an object")? {
        let valid = fields.contains(&field.as_str())
            && match field.as_str() {
                "rows" => value.as_array().is_some_and(|a| {
                    (1..=10000).contains(&a.len()) && a.iter().all(Value::is_object)
                }),
                "values" => value.as_array().is_some_and(|a| {
                    (1..=10000).contains(&a.len()) && a.iter().all(Value::is_number)
                }),
                "offset" => value.as_u64().is_some_and(|n| n <= 2_097_152),
                "limit" => value.as_u64().is_some_and(|n| {
                    n > 0 && n <= if name == "read_document" { 6000 } else { 100 }
                }),
                "text" => value
                    .as_str()
                    .is_some_and(|s| !s.trim().is_empty() && s.chars().count() <= 64000),
                _ => value
                    .as_str()
                    .is_some_and(|s| !s.trim().is_empty() && s.chars().count() <= 512),
            };
        if !valid {
            return Err("Invalid or unsupported file tool argument".into());
        }
    }
    let sources = ["file_id", "rows", "values"]
        .iter()
        .filter(|s| args.get(**s).is_some())
        .count();
    if sources > 1
        || ((args.get("values").is_some() || args.get("rows").is_some())
            && args.get("sheet").is_some())
    {
        return Err("Choose one data source".into());
    }
    Ok(())
}

pub(crate) fn execute(
    name: &str,
    args: &Value,
    task_context: &Value,
    previous: Option<&Value>,
) -> Result<ToolResult, String> {
    validate(name, args)?;
    let file = || File::resolve(task_context, args["file_id"].as_str());
    match name {
        "inspect_file" => Ok(ToolResult::data(file()?.inspect()?)),
        "read_document" => Ok(ToolResult::data(file()?.document(args)?)),
        "read_spreadsheet" => Ok(ToolResult::data(file()?.table(args)?.page(args)?)),
        "generate_report"
            if args.get("file_id").is_none()
                && args.get("sheet").is_none()
                && (previous.is_some() || args.get("text").is_some()) =>
        {
            output::report(args, previous, None)
        }
        "generate_report" => {
            let file = file()?;
            if args.get("sheet").is_none() && file.is_document() {
                output::report(args, Some(&file.document(args)?), None)
            } else {
                output::report(args, None, Some(&file.table(args)?))
            }
        }
        _ => {
            let table = if let Some(rows) = args.get("rows") {
                Table::objects(rows, "supplied rows")?
            } else if let Some(values) = args["values"].as_array() {
                Table::values(values)
            } else if args.get("file_id").is_none()
                && args.get("sheet").is_none()
                && let Some(data) = previous
            {
                Table::objects(data, "previous tool result")?
            } else {
                file()?.table(args)?
            };
            match name {
                "export_excel" => output::excel(&table),
                "calculate_statistics" => output::statistics(&table, args),
                "generate_chart" => output::chart(&table, args),
                _ => Err("Unknown file tool".into()),
            }
        }
    }
}

#[cfg(test)]
mod tests;
