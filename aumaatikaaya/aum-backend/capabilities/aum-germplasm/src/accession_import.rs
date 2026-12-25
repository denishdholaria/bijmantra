use std::collections::HashSet;

use aum_contracts::{ContractError, RegisterAccession, Result};

pub(crate) const MAX_CSV_BYTES: usize = 256 * 1024;
pub(crate) const MAX_ACCESSIONS: usize = 1_000;

pub(crate) fn decode_csv(bytes: &[u8]) -> Result<&str> {
    std::str::from_utf8(bytes)
        .map_err(|_| invalid("CSV encoding is invalid. Save the file as CSV UTF-8 and try again."))
}

pub(crate) fn parse_accession_csv(csv: &str) -> Result<Vec<RegisterAccession>> {
    let mut reader = csv_reader(csv)?;
    let headers = reader
        .headers()
        .map_err(|_| invalid("Could not read the CSV header"))?;
    if headers.iter().ne(["number", "name"]) {
        return Err(invalid("CSV header must be number,name"));
    }

    let mut accessions = Vec::new();
    let mut numbers = HashSet::new();
    for (index, record) in reader.records().enumerate() {
        if index == MAX_ACCESSIONS {
            return Err(invalid(format!(
                "A CSV can contain at most {MAX_ACCESSIONS} accessions"
            )));
        }
        let row = index + 2;
        let record =
            record.map_err(|_| invalid(format!("CSV record {row} must have two fields")))?;
        let number = validate_field(&record[0], 128, row, "number")?;
        let name = validate_field(&record[1], 256, row, "name")?;
        if number.is_empty() {
            return Err(invalid(format!(
                "CSV record {row} requires an accession number"
            )));
        }
        if !numbers.insert(number.to_owned()) {
            return Err(invalid(format!(
                "CSV record {row} repeats an accession number"
            )));
        }
        accessions.push(RegisterAccession {
            number: number.to_owned(),
            name: (!name.is_empty()).then(|| name.to_owned()),
        });
    }
    if accessions.is_empty() {
        return Err(invalid("Add at least one accession to the CSV"));
    }
    Ok(accessions)
}

pub(crate) fn csv_reader(source: &str) -> Result<csv::Reader<&[u8]>> {
    // The CSV reader decodes fields but accepts truncated and stray quotes.
    validate_quote_syntax(source.strip_prefix('\u{feff}').unwrap_or(source))?;
    Ok(csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_reader(source.as_bytes()))
}

fn validate_quote_syntax(source: &str) -> Result<()> {
    enum Field {
        Start,
        Unquoted,
        Quoted,
        Closed,
        Padding,
    }

    use Field::*;
    let mut field = Start;
    let mut record = 1;
    let mut has_content = false;
    for byte in source.bytes() {
        field = match (field, byte) {
            (Quoted, b'"') => Closed,
            (Quoted, _) | (Closed, b'"') => Quoted,
            (_, b',') => {
                has_content = true;
                Start
            }
            (_, b'\r' | b'\n') => {
                // Empty lines and the LF portion of CRLF do not start a record.
                record += usize::from(has_content);
                has_content = false;
                Start
            }
            (Start, b'"') => {
                has_content = true;
                Quoted
            }
            (Unquoted, b'"') => {
                return Err(invalid(format!(
                    "CSV record {record} has a quote inside an unquoted field"
                )));
            }
            (Closed | Padding, b' ' | b'\t') => Padding,
            (Closed | Padding, _) => {
                return Err(invalid(format!(
                    "CSV record {record} has unexpected text after a closing quote"
                )));
            }
            (Start | Unquoted, _) => {
                has_content = true;
                Unquoted
            }
        };
    }
    if matches!(field, Quoted) {
        return Err(invalid(format!(
            "CSV record {record} has an unclosed quoted field"
        )));
    }
    Ok(())
}

pub(crate) fn validate_field<'a>(
    value: &'a str,
    max: usize,
    row: usize,
    field: &str,
) -> Result<&'a str> {
    let value = value.trim();
    if value.chars().count() > max || value.chars().any(char::is_control) {
        return Err(invalid(format!(
            "CSV record {row} {field} must be at most {max} characters and contain no control characters"
        )));
    }
    Ok(value)
}

fn invalid(message: impl Into<String>) -> ContractError {
    ContractError::Invalid(message.into())
}

pub(crate) fn import_attempt_conflict() -> ContractError {
    ContractError::Conflict(
        "This import request identifier already belongs to a different submission".into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_leading_zeroes_quoted_fields_and_blank_names() {
        let rows = parse_accession_csv(
            "\u{feff}number,name\r\n001,\"A, \"\"quoted\"\" name\"\r\n002,\r\n",
        )
        .unwrap();
        assert_eq!(rows[0].number, "001");
        assert_eq!(rows[0].name.as_deref(), Some("A, \"quoted\" name"));
        assert_eq!(rows[1].name, None);
    }

    #[test]
    fn rejects_empty_duplicate_and_unsupported_records() {
        for csv in [
            "number,name\n",
            "number,name\n,Name\n",
            "number,name\nA,N\n A,M\n",
            "number,name,species\nA,M,X\n",
            "number,name\nA\n",
        ] {
            assert!(parse_accession_csv(csv).is_err(), "accepted {csv:?}");
        }
    }

    #[test]
    fn rejects_malformed_quoted_fields_at_the_csv_record() {
        for (row, reason) in [
            ("002,\"Truncated", "has an unclosed quoted field"),
            ("002,Unit\"B", "has a quote inside an unquoted field"),
            (
                "002,\"Unit B\"extra",
                "has unexpected text after a closing quote",
            ),
        ] {
            let csv = format!("\u{feff}number,name\r\n001,Valid\r\n\r\n{row}");
            assert!(matches!(
                parse_accession_csv(&csv),
                Err(ContractError::Invalid(message)) if message == format!("CSV record 3 {reason}")
            ));
        }
    }

    #[test]
    fn accepts_doubled_quotes_and_whitespace_after_the_closing_quote() {
        let rows = parse_accession_csv("number,name\r\n001,\"Rice \"\"A\"\"\" \t\r\n002,").unwrap();
        assert_eq!(rows[0].name.as_deref(), Some("Rice \"A\""));
        assert_eq!(rows[1].name, None);
    }
}
