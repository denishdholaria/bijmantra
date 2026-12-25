//! Strict inputs and tenant-scoped filters for application records.
use super::{Tool, tenant};
use async_trait::async_trait;
use aum_contracts::{
    Accession, ContractError, GermplasmStore, Observation, ObservationStore, Result,
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use uuid::Uuid;

// Keep each PostgreSQL fetch bounded. The callback returns false once the
// requested matches are complete. Never truncate the source before filtering.
pub(super) async fn pages<T, F: Future<Output = Result<Vec<T>>>>(
    mut fetch: impl FnMut(usize, usize) -> F,
    mut consume: impl FnMut(Vec<T>) -> bool,
) -> Result<()> {
    const PAGE: usize = 512;
    let mut offset = 0;
    loop {
        let rows = fetch(PAGE, offset).await?;
        let count = rows.len();
        if !consume(rows) || count < PAGE {
            return Ok(());
        }
        offset += count;
    }
}

pub(super) async fn matching<T, F: Future<Output = Result<Vec<T>>>>(
    limit: usize,
    fetch: impl FnMut(usize, usize) -> F,
    mut project: impl FnMut(&T) -> Option<Value>,
) -> Result<Vec<Value>> {
    let mut matches = Vec::new();
    pages(fetch, |rows| {
        matches.extend(
            rows.iter()
                .filter_map(&mut project)
                .take(limit - matches.len()),
        );
        matches.len() < limit
    })
    .await?;
    Ok(matches)
}

pub(super) fn invalid(message: &str) -> ContractError {
    ContractError::Invalid(message.to_owned())
}

// Do not coerce malformed optional filters into a broader query.
pub(super) fn arguments<T: DeserializeOwned>(input: &str) -> Result<T> {
    let input = if input.trim().is_empty() { "{}" } else { input };
    let args: T = serde_json::from_str(input).map_err(|_| invalid("invalid tool arguments"))?;
    let fields = serde_json::from_str::<serde_json::Map<String, Value>>(input)
        .map_err(|_| invalid("expected object arguments"))?;
    for (key, value) in fields {
        // Record kind must have the same scalar shape the permission guard sees.
        // Serde unit enums can otherwise also accept object representations.
        if !(value.is_number() || value.is_string())
            || value
                .as_str()
                .is_some_and(|s| s.trim().is_empty() || s.chars().count() > 256)
            || (key == "limit" && !matches!(value.as_u64(), Some(1..=100)))
        {
            return Err(invalid("invalid filter or limit (1–100)"));
        }
    }
    Ok(args)
}

pub(super) fn limit_schema() -> Value {
    json!({"type":"integer","minimum":1,"maximum":100,"default":50})
}

pub(super) fn rows_schema() -> Value {
    json!({"type":"array","maxItems":100,"items":{"type":"object"}})
}

pub(super) fn text_schema() -> Value {
    json!({"type":"string","minLength":1,"maxLength":256})
}

pub(super) fn accession(row: &Accession) -> Value {
    json!({"id":row.id,"number":row.number,"name":row.name,"tenant_id":row.tenant_id,
           "lifecycle_status":row.lifecycle_status, "source":"aum-germplasm"})
}

pub(super) fn observation(row: &Observation) -> Value {
    json!({"id":row.id, "observation_unit_id":row.observation_unit_id, "accession_id":row.accession_id,
           "variable_id":row.variable_id, "trait_name":row.trait_name, "field_trait_id":row.field_trait_id,
           "value":row.value, "unit":row.unit, "revision":row.revision, "source":"aum-phenotyping"})
}

fn numeric_value(row: &Observation) -> Option<f64> {
    row.value
        .as_deref()?
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
}

fn matches_trait(row: &Observation, name: &str) -> bool {
    row.trait_name
        .as_ref()
        .is_some_and(|actual| actual.trim().to_lowercase() == name.trim().to_lowercase())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GermplasmFilter {
    name: Option<String>,
    number: Option<String>,
    #[serde(rename = "trait")]
    trait_name: Option<String>,
    trait_threshold: Option<f64>,
    trait_operator: Option<String>,
    limit: Option<usize>,
}

pub struct GermplasmSearchTool {
    pub store: Arc<dyn GermplasmStore>,
    pub observations: Arc<dyn ObservationStore>,
}

#[async_trait]
impl Tool for GermplasmSearchTool {
    fn name(&self) -> &str {
        "search_germplasm"
    }
    fn description(&self) -> &str {
        "Search accessions by number or name substring. An optional exact recorded trait label can restrict observations by numeric threshold (default >=)."
    }
    fn input_schema(&self) -> Value {
        json!({"type":"object","properties":{
            "number":text_schema(), "name":text_schema(), "trait":text_schema(),
            "trait_threshold":{"type":"number"},
            "trait_operator":{"type":"string","enum":[">",">=","<","<=","="],"default":">="},
            "limit":limit_schema()
        },"additionalProperties":false})
    }
    fn output_schema(&self) -> Value {
        rows_schema()
    }
    async fn call(&self, input: &str) -> Result<String> {
        let tenant = tenant()?;
        let filter: GermplasmFilter = arguments(input)?;
        let op = filter.trait_operator.as_deref().unwrap_or(">=");
        if (filter.trait_threshold.is_some() && filter.trait_name.is_none())
            || (filter.trait_operator.is_some() && filter.trait_threshold.is_none())
            || !matches!(op, ">" | ">=" | "<" | "<=" | "=")
        {
            return Err(invalid("invalid trait threshold or operator"));
        }
        let mut qualifying = HashSet::new();
        if let Some(label) = &filter.trait_name {
            pages(
                |size, offset| self.observations.list_paginated(tenant, size, offset),
                |rows| {
                    for obs in rows {
                        if obs.tenant_id != tenant || !matches_trait(&obs, label) {
                            continue;
                        }
                        let Some(id) = obs.accession_id else {
                            continue;
                        };
                        if let Some(threshold) = filter.trait_threshold {
                            let Some(n) = numeric_value(&obs) else {
                                continue;
                            };
                            let matches = match op {
                                ">" => n > threshold,
                                ">=" => n >= threshold,
                                "<" => n < threshold,
                                "<=" => n <= threshold,
                                _ => n == threshold,
                            };
                            if !matches {
                                continue;
                            }
                        }
                        qualifying.insert(id);
                    }
                    true
                },
            )
            .await?;
        }
        let name = filter.name.map(|name| name.to_lowercase());
        let matches = matching(
            filter.limit.unwrap_or(50),
            |size, offset| self.store.list_paginated(tenant, size, offset),
            |row| {
                (row.tenant_id == tenant
                    && filter
                        .number
                        .as_ref()
                        .is_none_or(|number| row.number.contains(number))
                    && name.as_ref().is_none_or(|n| {
                        row.name
                            .as_deref()
                            .unwrap_or_default()
                            .to_lowercase()
                            .contains(n)
                    })
                    && (filter.trait_name.is_none() || qualifying.contains(&row.id)))
                .then(|| accession(row))
            },
        )
        .await?;
        Ok(Value::Array(matches).to_string())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AccessionId {
    id: Uuid,
}

pub struct AccessionGetTool {
    pub store: Arc<dyn GermplasmStore>,
    pub observations: Arc<dyn ObservationStore>,
}

#[async_trait]
impl Tool for AccessionGetTool {
    fn name(&self) -> &str {
        "get_accession"
    }
    fn description(&self) -> &str {
        "Get an accession by ID and up to 100 of its tenant-scoped observations."
    }
    fn input_schema(&self) -> Value {
        json!({"type":"object","properties":{"id":{"type":"string","format":"uuid"}},
               "required":["id"],"additionalProperties":false})
    }
    fn output_schema(&self) -> Value {
        json!({"type":["object","null"]})
    }
    async fn call(&self, input: &str) -> Result<String> {
        let tenant = tenant()?;
        let AccessionId { id } = arguments(input)?;
        let row = match self.store.get(tenant, id).await {
            Ok(row) if row.tenant_id == tenant => row,
            Ok(_) | Err(ContractError::NotFound) => return Ok("null".into()),
            Err(error) => return Err(error),
        };
        let mut readings = Vec::new();
        let mut count = 0usize;
        pages(
            |size, offset| self.observations.list_paginated(tenant, size, offset),
            |rows| {
                for obs in rows {
                    if obs.tenant_id == tenant && obs.accession_id == Some(id) {
                        count += 1;
                        if readings.len() < 100 {
                            readings.push(observation(&obs));
                        }
                    }
                }
                true
            },
        )
        .await?;
        let mut out = accession(&row);
        out["observation_count"] = json!(count);
        out["trait_observations"] = Value::Array(readings);
        Ok(out.to_string())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ObservationFilter {
    accession_id: Option<Uuid>,
    accession_number: Option<String>,
    variable_id: Option<Uuid>,
    #[serde(rename = "trait")]
    trait_name: Option<String>,
    min_value: Option<f64>,
    max_value: Option<f64>,
    limit: Option<usize>,
}

pub struct TraitObservationSearchTool {
    pub observations: Arc<dyn ObservationStore>,
    pub germplasm: Arc<dyn GermplasmStore>,
    // Retained for constructor compatibility. Global variables cannot authorize a tenant read.
    pub variables: Arc<dyn aum_contracts::VariableStore>,
}

#[async_trait]
impl Tool for TraitObservationSearchTool {
    fn name(&self) -> &str {
        "search_trait_observations"
    }
    fn description(&self) -> &str {
        "Find observations by exact accession number, IDs, recorded trait label or numeric range."
    }
    fn input_schema(&self) -> Value {
        json!({"type":"object","properties":{
            "accession_id":{"type":"string","format":"uuid"},
            "accession_number":text_schema(), "variable_id":{"type":"string","format":"uuid"},
            "trait":text_schema(), "min_value":{"type":"number"},"max_value":{"type":"number"},
            "limit":limit_schema()
        },"additionalProperties":false})
    }
    fn output_schema(&self) -> Value {
        rows_schema()
    }
    async fn call(&self, input: &str) -> Result<String> {
        let tenant = tenant()?;
        let filter: ObservationFilter = arguments(input)?;
        if let (Some(low), Some(high)) = (filter.min_value, filter.max_value)
            && low > high
        {
            return Err(invalid("min_value exceeds max_value"));
        }
        let mut numbers = HashMap::new();
        pages(
            |size, offset| self.germplasm.list_paginated(tenant, size, offset),
            |rows| {
                for row in rows {
                    if row.tenant_id == tenant
                        && filter.accession_id.is_none_or(|id| id == row.id)
                        && filter
                            .accession_number
                            .as_ref()
                            .is_none_or(|n| n == &row.number)
                    {
                        numbers.insert(row.id, row.number);
                    }
                }
                filter.accession_id.is_none() || numbers.is_empty()
            },
        )
        .await?;
        if (filter.accession_id.is_some() || filter.accession_number.is_some())
            && numbers.is_empty()
        {
            return Ok("[]".into());
        }
        let results = matching(
            filter.limit.unwrap_or(50),
            |size, offset| self.observations.list_paginated(tenant, size, offset),
            |obs| {
                let number = obs.accession_id.and_then(|id| numbers.get(&id));
                if obs.tenant_id != tenant
                    || filter
                        .accession_id
                        .is_some_and(|id| obs.accession_id != Some(id))
                    || filter
                        .accession_number
                        .as_ref()
                        .is_some_and(|n| number != Some(n))
                    || filter
                        .variable_id
                        .is_some_and(|id| obs.variable_id != Some(id))
                    || filter
                        .trait_name
                        .as_ref()
                        .is_some_and(|label| !matches_trait(obs, label))
                {
                    return None;
                }
                if filter.min_value.is_some() || filter.max_value.is_some() {
                    let n = numeric_value(obs)?;
                    if filter.min_value.is_some_and(|low| n < low)
                        || filter.max_value.is_some_and(|high| n > high)
                    {
                        return None;
                    }
                }
                let mut item = observation(obs);
                item["accession_number"] = json!(number);
                item["tenant_id"] = json!(tenant);
                Some(item)
            },
        )
        .await?;
        Ok(Value::Array(results).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn filters_across_page_boundaries_and_stops_at_result_limit() {
        let mut calls = 0;
        let items = matching(
            2,
            |size, offset| {
                calls += 1;
                std::future::ready(Ok((offset..offset + size).collect()))
            },
            |id| (*id >= 511).then(|| json!(id)),
        )
        .await
        .unwrap();
        assert_eq!(items, vec![json!(511), json!(512)]);
        assert_eq!(calls, 2);
    }
}
