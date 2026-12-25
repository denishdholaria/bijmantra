use async_trait::async_trait;
use aum_contracts::{ContractError, ObservationEditor, ObservationUnit, PlotGridPosition, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use uuid::Uuid;

const HEADER: [&str; 5] = [
    "plot_name",
    "accession_number",
    "replicate",
    "grid_row",
    "grid_column",
];
const MAX_CSV_BYTES: usize = 128 * 1024;
const MAX_PLOTS: usize = 1000;

/// A normalized row of the operator-supplied layout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutRow {
    /// Plot label entered in the CSV.
    pub plot_name: String,
    /// Accession number, preserved as text.
    pub accession_number: String,
    /// Study grid coordinates and replicate.
    #[serde(flatten)]
    pub position: PlotGridPosition,
}

/// A layout row with the accession resolved in the active organization.
#[derive(Serialize)]
pub struct PreviewPlot {
    /// Source row.
    #[serde(flatten)]
    pub row: LayoutRow,
    /// Canonical accession ID resolved in preview.
    pub accession_id: Uuid,
}

/// Stable identity and confirmed plot IDs for a committed import.
#[derive(Serialize)]
pub struct LayoutReceipt {
    /// Import batch identifier.
    pub id: Uuid,
    /// Units created together in the requested study.
    pub plots: Vec<ObservationUnit>,
    /// Whether the original committed receipt was returned.
    pub replayed: bool,
}

/// Validated import request from the native route.
pub struct LayoutImport {
    /// Identifier retained by the client while retrying this import.
    pub request_id: Uuid,
    /// Trial displayed on the import form.
    pub trial_id: Uuid,
    /// Ordered, normalized source rows.
    pub rows: Vec<LayoutRow>,
    /// Ordered accession IDs accepted from the preview.
    pub accession_ids: Vec<Uuid>,
}

/// Transactions for the native grid layout workflow.
#[async_trait]
pub trait PlotLayoutStore: Send + Sync {
    /// Check the trial, accession assignments and layout conflicts.
    async fn preview(
        &self,
        tenant_id: Uuid,
        study_id: Uuid,
        trial_id: Uuid,
        rows: Vec<LayoutRow>,
    ) -> Result<Vec<PreviewPlot>>;

    /// Import a confirmed layout atomically or replay the matching receipt.
    async fn import(
        &self,
        tenant_id: Uuid,
        study_id: Uuid,
        input: LayoutImport,
        actor: ObservationEditor,
    ) -> Result<LayoutReceipt>;
}

pub(crate) fn row_error(index: usize, message: &str) -> String {
    format!("CSV record {}. {message}", index + 2)
}

pub(crate) fn parse_csv(source: &str) -> Result<Vec<LayoutRow>> {
    if source.len() > MAX_CSV_BYTES {
        return Err(ContractError::Invalid(
            "Choose a CSV no larger than 128 KiB".into(),
        ));
    }
    let mut csv = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_reader(source.as_bytes());
    let header = csv
        .headers()
        .map_err(|_| ContractError::Invalid("Could not read the layout CSV header".into()))?;
    if header.iter().ne(HEADER) {
        return Err(ContractError::Invalid(format!(
            "CSV header must be {}",
            HEADER.join(",")
        )));
    }
    let mut names = HashSet::new();
    let mut coordinates = HashSet::new();
    let mut rows = Vec::new();
    for (index, row) in csv.records().enumerate() {
        if index == MAX_PLOTS {
            return Err(ContractError::Invalid(format!(
                "A layout can contain at most {MAX_PLOTS} plots"
            )));
        }
        let invalid = |message: &str| ContractError::Invalid(row_error(index, message));
        let row = row.map_err(|_| invalid("Expected five fields"))?;
        let text = |field: usize, message: &str| {
            let value = &row[field];
            if value.is_empty()
                || value.chars().count() > 128
                || value.chars().any(char::is_control)
            {
                return Err(invalid(message));
            }
            Ok(value.to_owned())
        };
        let positive = |field: usize, message: &str| {
            row[field]
                .parse::<i32>()
                .ok()
                .filter(|value| *value > 0)
                .ok_or_else(|| invalid(message))
        };
        let plot_name = text(
            0,
            "Provide a plot name of 1 to 128 characters without control characters",
        )?;
        let accession_number = text(
            1,
            "Provide an accession number of 1 to 128 characters without control characters",
        )?;
        let replicate = positive(2, "Replicate must be a positive integer")?;
        let grid_row = positive(3, "Grid row must be a positive integer")?;
        let grid_column = positive(4, "Grid column must be a positive integer")?;
        if !names.insert(plot_name.to_lowercase()) {
            return Err(invalid("Plot name repeats in this file"));
        }
        if !coordinates.insert((grid_row, grid_column)) {
            return Err(invalid("Grid position repeats in this file"));
        }
        rows.push(LayoutRow {
            plot_name,
            accession_number,
            position: PlotGridPosition {
                replicate,
                grid_row,
                grid_column,
            },
        });
    }
    if rows.is_empty() {
        return Err(ContractError::Invalid(
            "Add at least one plot to the layout".into(),
        ));
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_quoted_labels_and_accession_numbers() {
        let csv = format!(
            "\u{feff}{}\r\n\"Plot, west\",0007,2,3,4\r\n",
            HEADER.join(",")
        );
        let rows = parse_csv(&csv).unwrap();
        assert_eq!(rows[0].plot_name, "Plot, west");
        assert_eq!(rows[0].accession_number, "0007");
        assert_eq!(
            rows[0].position,
            PlotGridPosition {
                replicate: 2,
                grid_row: 3,
                grid_column: 4
            }
        );
    }

    #[test]
    fn rejects_malformed_headers_incomplete_rows_and_invalid_coordinates() {
        assert!(parse_csv("plot_name,accession_number\nWest,0007\n").is_err());
        let header = HEADER.join(",");
        for row in [
            "West,0007,1,1",
            "West,0007,1,0,1",
            "West,0007,-1,1,1",
            "West,,1,1,1",
        ] {
            let error = parse_csv(&format!("{header}\n{row}\n")).unwrap_err();
            assert!(error.to_string().contains("CSV record 2"), "{error}");
        }
    }
}
