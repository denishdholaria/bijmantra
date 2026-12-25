#![allow(missing_docs)]
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
pub struct ModelRoute {
    pub task: String,
    pub provider: String,
    pub model: String,
    pub region: String,
}

pub struct ModelRouter {
    routes: HashMap<String, ModelRoute>,
    region: String,
}

impl Default for ModelRouter {
    fn default() -> Self {
        Self::new()
    }
}

impl ModelRouter {
    pub fn new() -> Self {
        let mut routes = HashMap::new();
        routes.insert(
            "chat".into(),
            ModelRoute {
                task: "chat".into(),
                provider: "registry".into(),
                model: "default".into(),
                region: "default".into(),
            },
        );
        routes.insert(
            "analysis".into(),
            ModelRoute {
                task: "analysis".into(),
                provider: "registry".into(),
                model: "default".into(),
                region: "default".into(),
            },
        );
        Self {
            routes,
            region: "default".into(),
        }
    }

    pub fn with_region(mut self, region: impl Into<String>) -> Self {
        self.region = region.into();
        for route in self.routes.values_mut() {
            route.region = self.region.clone();
        }
        self
    }

    pub fn region(&self) -> &str {
        &self.region
    }

    pub fn route(&self, task: &str) -> Option<ModelRoute> {
        self.routes
            .get(task)
            .cloned()
            .or_else(|| self.routes.get("chat").cloned())
    }

    pub fn register(&mut self, mut route: ModelRoute) {
        if route.region.is_empty() {
            route.region = self.region.clone();
        }
        self.routes.insert(route.task.clone(), route);
    }
}

/// Process-local usage counter.
///
/// Usage counts are an in-process metric, not authoritative data; they are
/// intentionally not persisted to PostgreSQL.
#[derive(Clone, Default)]
pub struct UsageTracker {
    counts: Arc<Mutex<HashMap<String, usize>>>,
}

impl UsageTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&self, task: &str) {
        let mut counts = self.counts.lock().unwrap();
        *counts.entry(task.to_string()).or_insert(0) += 1;
    }

    pub fn counts(&self) -> HashMap<String, usize> {
        self.counts.lock().unwrap().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_known_and_unknown_tasks() {
        let router = ModelRouter::new();
        assert_eq!(router.route("chat").unwrap().task, "chat");
        assert_eq!(router.route("chat").unwrap().region, "default");
        assert_eq!(router.route("missing").unwrap().task, "chat");
    }

    #[test]
    fn region_aware() {
        let router = ModelRouter::new().with_region("eu-west");
        assert_eq!(router.region(), "eu-west");
        assert_eq!(router.route("chat").unwrap().region, "eu-west");
    }

    #[test]
    fn tracks_usage() {
        let tracker = UsageTracker::new();
        tracker.record("chat");
        tracker.record("chat");
        assert_eq!(tracker.counts().get("chat"), Some(&2));
    }
}
