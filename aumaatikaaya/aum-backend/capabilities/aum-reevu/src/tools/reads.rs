//! Application reads use the same owner stores as the mounted domain routes.
use super::filters::{
    accession, arguments, invalid, limit_schema, matching, observation, pages, rows_schema,
    text_schema,
};
use super::{Tool, ToolRegistry, tenant};
use async_trait::async_trait;
use aum_contracts::{
    ContractError, GermplasmStore, ObservationStore, ObservationUnitStore, ProgramStore, Result,
    StudyStore, TrialStore,
};
use aum_phenotyping::standard_variables::StandardVariableStore;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use uuid::Uuid;

pub struct ReadStores {
    pub programs: Arc<dyn ProgramStore>,
    pub studies: Arc<dyn StudyStore>,
    pub trials: Arc<dyn TrialStore>,
    pub germplasm: Arc<dyn GermplasmStore>,
    pub plots: Arc<dyn ObservationUnitStore>,
    pub observations: Arc<dyn ObservationStore>,
    pub standards: Option<Arc<dyn StandardVariableStore>>,
}

impl ReadStores {
    pub fn register(self, registry: &mut ToolRegistry) {
        let stores = Arc::new(self);
        for action in [
            Action::ListTrials,
            Action::TrialObservations,
            Action::Search,
            Action::Get,
            Action::Traits,
            Action::Ontology,
        ] {
            if matches!(action, Action::Ontology) && stores.standards.is_none() {
                continue;
            }
            registry.register(Arc::new(ReadTool {
                action,
                stores: stores.clone(),
            }));
        }
        register_library(registry);
    }

    async fn get(&self, tenant: Uuid, request: Record) -> Result<Value> {
        let id = request.id;
        let mut row = match request.kind {
            Kind::Trial => json!(self.trials.get(tenant, id).await?),
            Kind::Study => json!(self.studies.get(tenant, id).await?),
            Kind::Program => json!(self.programs.get(tenant, id).await?),
            Kind::Accession => {
                let item = self.germplasm.get(tenant, id).await?;
                if item.tenant_id != tenant {
                    return Err(ContractError::NotFound);
                }
                return Ok(accession(&item));
            }
        };
        row["source"] = json!("aum-core");
        Ok(row)
    }

    async fn search(&self, tenant: Uuid, kind: Kind, search: Search) -> Result<Value> {
        let limit = search.limit();
        let query = search.query();
        let rows: Vec<Value> = match kind {
            Kind::Accession => {
                let (items, _) = self.germplasm.search_accessions(tenant, &query, None, limit, 0).await?;
                items.iter().filter(|a| a.tenant_id == tenant).map(accession).collect()
            }
            Kind::Program => matching(limit,|size, offset| self.programs.list_paginated(tenant,size,offset),
                |p| p.name.to_lowercase().contains(&query).then(||json!({"id":p.id,"name":p.name,"crop":p.crop,"source":"aum-core"}))).await?,
            Kind::Study => matching(limit,|size, offset| self.studies.list_paginated(tenant,size,offset),
                |s| s.name.to_lowercase().contains(&query).then(||json!({"id":s.id,"name":s.name,"trial_id":s.trial_id,"source":"aum-core"}))).await?,
            Kind::Trial => matching(limit,|size, offset| self.trials.list_paginated(tenant,size,offset),
                |t| t.name.to_lowercase().contains(&query).then(||json!({"id":t.id,"name":t.name,"program_name":t.program_name,
                              "crop":t.details.common_crop_name,"active":t.details.active,"source":"aum-core"}))).await?,
        };
        Ok(Value::Array(rows))
    }

    async fn trial_readings(&self, tenant: Uuid, request: TrialReadings) -> Result<Value> {
        let trial = self.trials.get(tenant, request.trial_id).await?;
        // New studies link to the trial. A historical trial may hold the reverse link.
        let mut studies = HashSet::new();
        pages(
            |size, offset| self.studies.list_paginated(tenant, size, offset),
            |rows| {
                studies.extend(
                    rows.into_iter()
                        .filter(|s| {
                            s.trial_id == Some(trial.id)
                                || (s.trial_id.is_none() && trial.study_id == Some(s.id))
                        })
                        .map(|s| s.id),
                );
                true
            },
        )
        .await?;
        if studies.is_empty() {
            return Ok(json!([]));
        }
        let mut plots = HashMap::new();
        pages(
            |size, offset| self.plots.list_paginated(tenant, size, offset),
            |rows| {
                for plot in rows {
                    if plot.tenant_id == tenant
                        && let Some(id) = plot.study_id
                        && studies.contains(&id)
                    {
                        plots.insert(plot.id, id);
                    }
                }
                true
            },
        )
        .await?;
        if plots.is_empty() {
            return Ok(json!([]));
        }
        let readings = matching(
            request.limit.unwrap_or(50),
            |size, offset| self.observations.list_paginated(tenant, size, offset),
            |row| {
                if row.tenant_id != tenant {
                    return None;
                }
                let study_id = plots.get(&row.observation_unit_id?)?;
                let mut item = observation(row);
                item["study_id"] = json!(study_id);
                item["trial_id"] = json!(trial.id);
                Some(item)
            },
        )
        .await?;
        Ok(Value::Array(readings))
    }

    async fn ontology(&self, tenant: Uuid, search: Search) -> Result<Value> {
        let store = self.standards.as_ref().ok_or(ContractError::NotFound)?;
        let mut items = Vec::new();
        let mut offset = 0;
        let query = search.query();
        while items.len() < search.limit() {
            let (total, page) = store
                .definitions(tenant, Default::default(), 200, offset)
                .await?;
            if page.is_empty() {
                break;
            }
            offset += page.len();
            for entry in page {
                if entry.name.to_lowercase().contains(&query)
                    || entry.r#trait.name.to_lowercase().contains(&query)
                    || entry.external_reference.as_ref().is_some_and(|r| {
                        r.id.to_lowercase().contains(&query)
                            || r.source.to_lowercase().contains(&query)
                    })
                {
                    items.push(
                        json!({"id":entry.id,"name":entry.name,"trait":entry.r#trait.name,
                        "method":entry.method.name,"scale":entry.scale.name,"unit":entry.scale.unit,
                        "external_reference":entry.external_reference,"source":"aum-phenotyping"}),
                    );
                    if items.len() == search.limit() {
                        break;
                    }
                }
            }
            if offset >= total {
                break;
            }
        }
        Ok(Value::Array(items))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Trial,
    Study,
    Program,
    Accession,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    kind: Kind,
    id: Uuid,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Records {
    kind: Kind,
    query: Option<String>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TrialReadings {
    trial_id: Uuid,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    query: Option<String>,
    limit: Option<usize>,
}

impl Search {
    fn limit(&self) -> usize {
        self.limit.unwrap_or(50)
    }
    fn query(&self) -> String {
        self.query.as_deref().unwrap_or("").trim().to_lowercase()
    }
    fn schema() -> Value {
        json!({"type":"object","properties":{"query":text_schema(),"limit":limit_schema()},
            "additionalProperties":false})
    }
}

enum Action {
    ListTrials,
    TrialObservations,
    Search,
    Get,
    Traits,
    Ontology,
}
struct ReadTool {
    action: Action,
    stores: Arc<ReadStores>,
}

#[async_trait]
impl Tool for ReadTool {
    fn name(&self) -> &str {
        match self.action {
            Action::ListTrials => "list_trials",
            Action::TrialObservations => "get_trial_observations",
            Action::Get => "get_record",
            Action::Search => "search_records",
            Action::Traits => "search_traits",
            Action::Ontology => "search_ontology",
        }
    }

    fn description(&self) -> &str {
        match self.action {
            Action::ListTrials => {
                "List organization trials. Optionally filter by a trial name substring."
            }
            Action::TrialObservations => {
                "Read measurements linked through the organization's trial, studies and plots."
            }
            Action::Get => {
                "Read one program, trial, study or accession by UUID in this organization."
            }
            Action::Search => {
                "Search the organization's records by kind and optional name substring."
            }
            Action::Traits => "Search the organization's field trait definitions by name or unit.",
            Action::Ontology => {
                "Search organization standard variables by name, trait, source or external vocabulary ID."
            }
        }
    }

    fn input_schema(&self) -> Value {
        let kind = json!({"type":"string","enum":["trial","study","program","accession"]});
        let id = json!({"type":"string","format":"uuid"});
        match self.action {
            Action::Get => json!({"type":"object","properties":{"kind":kind,"id":id},
                "required":["kind","id"],"additionalProperties":false}),
            Action::Search => {
                json!({"type":"object","properties":{"kind":kind,"query":text_schema(),"limit":limit_schema()},
                "required":["kind"],"additionalProperties":false})
            }
            Action::TrialObservations => {
                json!({"type":"object","properties":{"trial_id":id,"limit":limit_schema()},
                "required":["trial_id"],"additionalProperties":false})
            }
            _ => Search::schema(),
        }
    }

    fn output_schema(&self) -> Value {
        match self.action {
            Action::Get => json!({"type":["object","null"]}),
            Action::TrialObservations => {
                json!({"type":["array","null"],"maxItems":100,"items":{"type":"object"}})
            }
            _ => rows_schema(),
        }
    }

    async fn call(&self, input: &str) -> Result<String> {
        let tenant = tenant()?;
        let stores = &self.stores;
        let value = match self.action {
            Action::Get => stores.get(tenant, arguments(input)?).await?,
            Action::Search => {
                let Records { kind, query, limit } = arguments(input)?;
                stores.search(tenant, kind, Search { query, limit }).await?
            }
            Action::ListTrials => {
                stores
                    .search(tenant, Kind::Trial, arguments(input)?)
                    .await?
            }
            Action::TrialObservations => stores.trial_readings(tenant, arguments(input)?).await?,
            Action::Ontology => stores.ontology(tenant, arguments(input)?).await?,
            Action::Traits => {
                let search: Search = arguments(input)?;
                let query = search.query();
                let mut traits = stores.observations.field_traits(tenant).await?;
                traits.sort_unstable_by_key(|item| item.id);
                Value::Array(
                    traits
                        .into_iter()
                        .filter(|item| {
                            item.name.to_lowercase().contains(&query)
                                || item.unit.to_lowercase().contains(&query)
                        })
                        .take(search.limit())
                        .map(|item| {
                            let mut row = json!(item);
                            row["source"] = json!("aum-phenotyping");
                            row
                        })
                        .collect(),
                )
            }
        };
        Ok(value.to_string())
    }
}

pub(super) fn register_library(registry: &mut ToolRegistry) {
    if let Some(path) = std::env::var_os("REEVU_SCIENTIFIC_LIBRARY_INDEX") {
        match Library::load(std::path::Path::new(&path)) {
            Ok(library) => registry.register(Arc::new(library)),
            Err(_) => tracing::warn!("REEVU scientific library index unavailable or invalid"),
        }
    }
}

// This is an operator-published metadata index shared by all organizations.
// No request can select a file, traverse the library or fetch a document.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Publication {
    id: String,
    title: String,
    source: String,
    status: String,
    summary: Option<String>,
}

struct Library(Vec<Publication>);
impl Library {
    fn load(path: &std::path::Path) -> Result<Self> {
        use std::io::Read;
        const MAX: u64 = 8 * 1024 * 1024;
        let error = || invalid("invalid scientific library index");
        let file = std::fs::File::open(path).map_err(|_| error())?;
        let metadata = file.metadata().map_err(|_| error())?;
        if !metadata.is_file() || metadata.len() > MAX {
            return Err(error());
        }
        let mut bytes = vec![];
        file.take(MAX + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| error())?;
        if bytes.len() as u64 > MAX {
            return Err(error());
        }
        let entries: Vec<Publication> = serde_json::from_slice(&bytes).map_err(|_| error())?;
        let mut ids = HashSet::new();
        for entry in &entries {
            if !ids.insert(&entry.id)
                || [&entry.id, &entry.title, &entry.source, &entry.status]
                    .iter()
                    .any(|s| s.trim().is_empty() || s.len() > 1024)
                || entry.summary.as_ref().is_some_and(|s| s.len() > 4096)
            {
                return Err(error());
            }
        }
        Ok(Self(entries))
    }
}

#[async_trait]
impl Tool for Library {
    fn name(&self) -> &str {
        "search_scientific_library"
    }
    fn description(&self) -> &str {
        "Search the shared scientific metadata index by title, summary, ID or source. Preserve the reported publication status."
    }
    fn input_schema(&self) -> Value {
        Search::schema()
    }
    fn output_schema(&self) -> Value {
        rows_schema()
    }
    async fn call(&self, input: &str) -> Result<String> {
        tenant()?;
        let search: Search = arguments(input)?;
        let query = search.query();
        let items: Vec<_> = self
            .0
            .iter()
            .filter(|entry| {
                [
                    &entry.title,
                    &entry.id,
                    &entry.source,
                    entry.summary.as_deref().unwrap_or(""),
                ]
                .iter()
                .any(|value| value.to_lowercase().contains(&query))
            })
            .take(search.limit())
            .collect();
        Ok(json!(items).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::with_tenant;

    #[tokio::test]
    async fn library_search_preserves_publication_status_and_refuses_paths() {
        let path = std::env::temp_dir().join(format!("reevu-index-{}.json", Uuid::now_v7()));
        std::fs::write(
            &path,
            r#"[{"id":"test","title":"Cotton","source":"fixture","status":"candidate"}]"#,
        )
        .unwrap();
        let library = Library::load(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        let tenant = Uuid::now_v7();
        let hit = with_tenant(Some(tenant), library.call(r#"{"query":"cotton"}"#))
            .await
            .unwrap();
        assert!(hit.contains("candidate"));
        assert!(library.call("{}").await.is_err());
        assert!(
            with_tenant(Some(tenant), library.call(r#"{"path":"other"}"#))
                .await
                .is_err()
        );
    }
}
