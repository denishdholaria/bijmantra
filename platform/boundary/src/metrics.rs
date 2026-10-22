//! Bounded in-process metrics.
//!
//! Labels are a frozen, bounded set: `method`, `route` (the axum matched
//! path template, never a concrete URL), `status`, and `denial_code`.
//! Tenant, user, lot, and event ids are never metric labels — an unbounded
//! label set is a cardinality failure mode, not an observability feature.
//!
//! Counters live in memory and render as a Prometheus text exposition so a
//! later scrape integration can consume them without a format change.

use std::collections::BTreeMap;
use std::sync::Mutex;

#[derive(Debug, Default)]
pub struct Metrics {
    counters: Mutex<BTreeMap<String, u64>>,
}

/// Maximum distinct label combinations retained. The label set is bounded by
/// construction (method x route x status x denial), so this cap is a guard
/// against future unbounded additions, not a normal operating limit.
const MAX_SERIES: usize = 4_096;

impl Metrics {
    /// Record one HTTP response. `route` must be the matched path template.
    pub fn record_request(
        &self,
        method: &str,
        route: &str,
        status: u16,
        denial_code: Option<&str>,
    ) {
        let mut counters = self.counters.lock().unwrap();
        if counters.len() < MAX_SERIES {
            let key = format!(
                "bijmantra_http_requests_total{{method=\"{method}\",route=\"{route}\",status=\"{status}\"}}"
            );
            *counters.entry(key).or_default() += 1;
        }
        if let Some(code) = denial_code
            && counters.len() < MAX_SERIES
        {
            let key = format!("bijmantra_denials_total{{denial_code=\"{code}\"}}");
            *counters.entry(key).or_default() += 1;
        }
    }

    /// Prometheus text exposition of the current counters.
    pub fn render(&self) -> String {
        let counters = self.counters.lock().unwrap();
        let mut lines: Vec<String> = counters
            .iter()
            .map(|(key, value)| format!("{key} {value}"))
            .collect();
        lines.sort();
        lines.join("\n") + "\n"
    }

    pub fn counter_count(&self) -> usize {
        self.counters.lock().unwrap().len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_bounded_and_never_contain_identity() {
        let metrics = Metrics::default();
        // A hostile tenant or lot id must never reach the label surface:
        // the API takes method/route/status/denial only, so identity data
        // cannot enter the key set through this interface.
        metrics.record_request("POST", "/api/v2/seed-inventory/adjustments", 200, None);
        metrics.record_request(
            "POST",
            "/api/v2/seed-inventory/adjustments",
            409,
            Some("idempotency_conflict"),
        );
        metrics.record_request(
            "POST",
            "/api/v2/seed-inventory/adjustments",
            409,
            Some("idempotency_conflict"),
        );

        let rendered = metrics.render();
        assert!(rendered.contains(
            "bijmantra_http_requests_total{method=\"POST\",route=\"/api/v2/seed-inventory/adjustments\",status=\"200\"} 1"
        ));
        assert!(rendered.contains(
            "bijmantra_http_requests_total{method=\"POST\",route=\"/api/v2/seed-inventory/adjustments\",status=\"409\"} 2"
        ));
        assert!(
            rendered.contains("bijmantra_denials_total{denial_code=\"idempotency_conflict\"} 2")
        );
        assert_eq!(metrics.counter_count(), 3);
    }
}
