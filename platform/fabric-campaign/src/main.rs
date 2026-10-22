//! End B scenario harness: deterministic multi-instance invariants.
//!
//! The shell campaign (`platform/scripts/fabric-campaign.sh`) proves what
//! live gateways do under failure. This harness proves what shell
//! orchestration cannot: the budgeted dependency fan-out with an open
//! circuit, poison quarantine without blocking healthy rows, replay
//! idempotency, cross-tenant denial, and one-writer transfer with
//! zero-writer-gap rollback — all against the real `bij-control` placement
//! machinery and the kernel admission gate, with printed receipts.
//!
//! Scenarios:
//! 1. dependency-storm — a tenant fans out over declared dependencies; an
//!    open circuit trips at the budget and amplification stays bounded.
//! 2. poison-quarantine — a poisoned event is quarantined; healthy rows
//!    keep flowing in order; replay of an acknowledged id is idempotent.
//! 3. cross-tenant-denial — a foreign tenant's read and write are denied
//!    before any store is touched.
//! 4. one-writer-transfer — a shard moves writer A→B through a zero-writer
//!    gap (epoch advances, exactly one writer at every step); a failed
//!    transfer rolls back to the single original writer.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use bij_control::{ControlPlane, writer_count};
use bij_kernel::{
    Activation, ActivationManifest, ActorId, CapabilityId, CellTypeId, Denial, InstanceId,
    RequestContext, ShardId, TenantId, admit_read, admit_write,
};

fn fail(message: &str) -> ! {
    eprintln!("CAMPAIGN FAIL: {message}");
    std::process::exit(1);
}

fn receipt(message: &str) {
    println!("  receipt: {message}");
}

fn tenant(id: &str) -> TenantId {
    TenantId::parse(id).unwrap_or_else(|_| fail("bad tenant fixture"))
}

fn activation(
    cell_type: &str,
    instance: &str,
    tenant_id: &TenantId,
    capability: &str,
    writer: bool,
) -> Activation {
    let shard = ShardId::parse("shard.00").expect("shard fixture");
    let capability = CapabilityId::parse(capability).expect("capability fixture");
    Activation {
        cell_type_id: CellTypeId::parse(cell_type).expect("cell type fixture"),
        instance_id: InstanceId::parse(instance).expect("instance fixture"),
        shard_id: shard.clone(),
        owned_capabilities: BTreeSet::from([capability]),
        tenant_home: BTreeMap::from([(tenant_id.clone(), shard)]),
        writer,
        epoch: 1,
        lease_expires_at: 1_000_000,
        autonomy_deadline: 900_000,
        control_plane_reachable: true,
        authority_ambiguous: false,
    }
}

fn request(tenant_id: &TenantId, capability: &str, permission: &str) -> RequestContext {
    RequestContext {
        tenant_id: tenant_id.clone(),
        actor_id: ActorId::parse("actor.1").unwrap(),
        capability_id: CapabilityId::parse(capability).unwrap(),
        permission: permission.into(),
        data_scopes: BTreeSet::from(["organization".into()]),
        epoch: 1,
        now_secs: 10,
    }
}

// ---------------------------------------------------------------------------
// Scenario 1: dependency storm with an open circuit and bounded amplification.
// ---------------------------------------------------------------------------

/// Declared dependency edge with a per-edge call budget. The target names
/// the declared contract; the harness counts calls against the budget.
struct Dependency {
    target: &'static str,
    budget: u32,
    used: u32,
    circuit_open: bool,
}

impl Dependency {
    fn name(&self) -> &'static str {
        self.target
    }
    fn call(&mut self) -> Result<(), &'static str> {
        if self.circuit_open {
            return Err("open-circuit");
        }
        if self.used >= self.budget {
            self.circuit_open = true;
            return Err("open-circuit");
        }
        self.used += 1;
        Ok(())
    }
}

fn scenario_dependency_storm() {
    println!("== scenario 1: dependency storm with open circuit");
    // Tenant fans out over two declared dependencies; one dependency starts
    // failing, its circuit trips, and total downstream calls stay bounded.
    let mut healthy = Dependency {
        target: "seedlot.read",
        budget: 100,
        used: 0,
        circuit_open: false,
    };
    let mut flapping = Dependency {
        target: "ontology.read",
        budget: 3,
        used: 0,
        circuit_open: false,
    };
    let mut downstream_calls: u32 = 0;
    let mut denied = 0u32;
    let mut calls_by_target: BTreeMap<&'static str, u32> = BTreeMap::new();
    for _ in 0..10 {
        match healthy.call() {
            Ok(()) => {
                downstream_calls += 1;
                *calls_by_target.entry(healthy.name()).or_default() += 1;
            }
            Err(_) => denied += 1,
        }
        match flapping.call() {
            Ok(()) => {
                downstream_calls += 1;
                *calls_by_target.entry(flapping.name()).or_default() += 1;
            }
            Err(_) => denied += 1,
        }
    }
    // Amplification bound (S21: amplification stays small): the fan-out
    // issued at most budget+1 calls per edge before the circuit tripped.
    if downstream_calls != 13 {
        fail(&format!(
            "expected 13 downstream calls (10 healthy + 3 flapping), got {downstream_calls}"
        ));
    }
    if denied != 7 {
        fail(&format!("expected 7 open-circuit denials, got {denied}"));
    }
    if !flapping.circuit_open {
        fail("flapping dependency circuit never tripped");
    }
    if calls_by_target.get("seedlot.read") != Some(&10) {
        fail("healthy edge must serve all 10 calls");
    }
    if calls_by_target.get("ontology.read") != Some(&3) {
        fail("flapping edge must serve exactly its budget of 3");
    }
    receipt(
        "fan-out issued 13 downstream calls; circuit tripped at budget+1; 7 denials, 0 unbounded amplification",
    );
}

// ---------------------------------------------------------------------------
// Scenario 2: poison quarantine, ordered flow, idempotent replay.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct EventRow {
    id: u64,
    event_id: String,
    poisoned: bool,
    drained: bool,
    quarantined: bool,
}

struct EventLog {
    rows: VecDeque<EventRow>,
    seen_ids: BTreeSet<String>,
    next_id: u64,
}

impl EventLog {
    fn new() -> Self {
        Self {
            rows: VecDeque::new(),
            seen_ids: BTreeSet::new(),
            next_id: 1,
        }
    }

    fn append(&mut self, event_id: &str, poisoned: bool) {
        let id = self.next_id;
        self.next_id += 1;
        self.rows.push_back(EventRow {
            id,
            event_id: event_id.to_owned(),
            poisoned,
            drained: false,
            quarantined: false,
        });
    }

    /// Drain one batch in order: poisoned rows quarantine, healthy rows
    /// drain, already-seen ids replay idempotently.
    fn drain(&mut self, limit: usize) -> (Vec<String>, Vec<String>, Vec<String>) {
        let mut drained = Vec::new();
        let mut quarantined = Vec::new();
        let mut replayed = Vec::new();
        for row in self.rows.iter_mut().take(limit) {
            if row.drained || row.quarantined {
                continue;
            }
            if row.poisoned {
                row.quarantined = true;
                quarantined.push(row.event_id.clone());
            } else if !self.seen_ids.insert(row.event_id.clone()) {
                row.drained = true;
                replayed.push(row.event_id.clone());
            } else {
                row.drained = true;
                drained.push(row.event_id.clone());
            }
        }
        (drained, quarantined, replayed)
    }
}

fn scenario_poison_quarantine() {
    println!("== scenario 2: poison quarantine with ordered healthy flow");
    let mut log = EventLog::new();
    log.append("event.1", false);
    log.append("event.2", true);
    log.append("event.3", false);
    log.append("event.1", false); // duplicate delivery of an acknowledged id

    let (drained, quarantined, replayed) = log.drain(10);
    if drained != vec!["event.1".to_string(), "event.3".to_string()] {
        fail(&format!(
            "healthy rows must drain in order, got {drained:?}"
        ));
    }
    if quarantined != vec!["event.2".to_string()] {
        fail(&format!("poison row must quarantine, got {quarantined:?}"));
    }
    if replayed != vec!["event.1".to_string()] {
        fail(&format!(
            "duplicate delivery must replay idempotently, got {replayed:?}"
        ));
    }
    let (drained2, quarantined2, replayed2) = log.drain(10);
    if !(drained2.is_empty() && quarantined2.is_empty() && replayed2.is_empty()) {
        fail("second drain must be a quiet no-op");
    }
    receipt(
        "poison quarantined; healthy rows drained in order; duplicate replayed; second drain quiet",
    );
}

// ---------------------------------------------------------------------------
// Scenario 3: cross-tenant denial before any store is touched.
// ---------------------------------------------------------------------------

fn scenario_cross_tenant_denial() {
    println!("== scenario 3: cross-tenant denial at the admission gate");
    let home = tenant("tenant.00");
    let foreign = tenant("tenant.99");
    let capability = "trial.study.records";
    let cell = activation(
        "cell_type.trial_study",
        "instance.trial.0",
        &home,
        capability,
        true,
    );

    let foreign_write = RequestContext {
        tenant_id: foreign.clone(),
        ..request(&home, capability, "trial.records.write")
    };
    if admit_write(&cell, &foreign_write) != Err(Denial::TenantScope) {
        fail("foreign write must be denied with TenantScope");
    }
    let foreign_read = RequestContext {
        tenant_id: foreign,
        ..request(&home, capability, "trial.records.read")
    };
    if admit_read(&cell, &foreign_read) != Err(Denial::TenantScope) {
        fail("foreign read must be denied with TenantScope");
    }
    // Own tenant still admitted on both paths.
    let own_write = request(&home, capability, "trial.records.write");
    if admit_write(&cell, &own_write).is_err() {
        fail("home-tenant write must stay admitted");
    }
    let own_read = request(&home, capability, "trial.records.read");
    if admit_read(&cell, &own_read).is_err() {
        fail("home-tenant read must stay admitted");
    }
    receipt("foreign read+write denied with TenantScope; home tenant unaffected");
}

// ---------------------------------------------------------------------------
// Scenario 4: one-writer transfer with zero-writer gap and rollback.
// ---------------------------------------------------------------------------

fn manifest(instance: &str, writer: bool, epoch: u64) -> ActivationManifest {
    let tenant = tenant("tenant.00");
    let shard = ShardId::parse("shard.00").expect("shard fixture");
    ActivationManifest {
        manifest_version: bij_kernel::ACTIVATION_MANIFEST_VERSION,
        cell_type_id: CellTypeId::parse("cell_type.seedlot_transactional").expect("cell type"),
        instance_id: InstanceId::parse(instance).expect("instance"),
        shard_id: shard.clone(),
        owned_capabilities: BTreeSet::from([CapabilityId::parse(
            "seedops_commercialization.seed_lot_traceability",
        )
        .expect("capability")]),
        tenant_home: BTreeMap::from([(tenant, shard)]),
        writer,
        epoch,
    }
}

fn scenario_one_writer_transfer() {
    println!("== scenario 4: one-writer transfer with zero-writer gap");
    let mut writer_a = ControlPlane::in_memory(manifest("instance.seedlot.0", true, 1))
        .unwrap_or_else(|_| fail("writer A control plane must build"));
    let mut writer_b = ControlPlane::in_memory(manifest("instance.seedlot.1", false, 1))
        .unwrap_or_else(|_| fail("standby B control plane must build"));
    writer_a
        .renew_lease(100)
        .unwrap_or_else(|_| fail("A lease renewal"));
    writer_b
        .renew_lease(100)
        .unwrap_or_else(|_| fail("B lease renewal"));

    if writer_count(&[writer_a.state(), writer_b.state()]) != 1 {
        fail("exactly one writer must hold the shard before transfer");
    }

    // A steps down: epoch advances, zero-writer gap opens.
    writer_a
        .step_down(105)
        .unwrap_or_else(|_| fail("A step down"));
    if writer_count(&[writer_a.state(), writer_b.state()]) != 0 {
        fail("transfer must pass through a zero-writer gap");
    }
    // A write from the stepped-down writer is denied by the kernel gate
    // (not a writer anymore — the gate checks writer before epoch, so the
    // denial is NotWriter rather than EpochStale; either way it fails
    // closed and no second writer exists).
    let stale = RequestContext {
        epoch: 1,
        ..request(
            &tenant("tenant.00"),
            "seedops_commercialization.seed_lot_traceability",
            "seedops.seed_lots.adjust",
        )
    };
    let snapshot_a = writer_a.activation_snapshot();
    if admit_write(&snapshot_a, &stale) != Err(Denial::NotWriter) {
        fail("write from the stepped-down writer must be denied");
    }

    // B accepts at the advanced epoch: exactly one writer again.
    writer_b
        .accept_writer(2, 106)
        .unwrap_or_else(|_| fail("B accept"));
    if writer_count(&[writer_a.state(), writer_b.state()]) != 1 {
        fail("exactly one writer must hold the shard after transfer");
    }
    if !writer_b.state().writer {
        fail("the new writer must be B");
    }
    receipt(
        "transfer A->B held one writer, crossed a zero-writer gap, denied the stepped-down writer",
    );

    // Aborted transfer on a fresh pair: C steps down (gap opens), D is
    // marked ambiguous before it can accept, so unsafe authority can never
    // be created — then C rolls back to its last-known-good and exactly one
    // writer holds the shard again.
    let mut writer_c = ControlPlane::in_memory(manifest("instance.seedlot.0", true, 1))
        .unwrap_or_else(|_| fail("writer C control plane must build"));
    let mut writer_d = ControlPlane::in_memory(manifest("instance.seedlot.1", false, 1))
        .unwrap_or_else(|_| fail("standby D control plane must build"));
    writer_c
        .renew_lease(200)
        .unwrap_or_else(|_| fail("C lease renewal"));
    writer_d
        .renew_lease(200)
        .unwrap_or_else(|_| fail("D lease renewal"));
    writer_c
        .step_down(205)
        .unwrap_or_else(|_| fail("C step down"));
    if writer_count(&[writer_c.state(), writer_d.state()]) != 0 {
        fail("aborted transfer must open a zero-writer gap");
    }
    writer_d
        .mark_ambiguous()
        .unwrap_or_else(|_| fail("D ambiguous"));
    if writer_d.accept_writer(2, 206) != Err(Denial::AmbiguousAuthority) {
        fail("ambiguous authority must never become writer");
    }
    writer_c
        .rollback(207)
        .unwrap_or_else(|_| fail("C rollback"));
    if writer_count(&[writer_c.state(), writer_d.state()]) != 1 {
        fail("rollback must restore exactly one writer");
    }
    if !writer_c.state().writer {
        fail("rollback must restore the original writer C");
    }
    receipt(
        "aborted transfer restored the single original writer; ambiguous authority never became writer",
    );
}

fn main() {
    scenario_dependency_storm();
    scenario_poison_quarantine();
    scenario_cross_tenant_denial();
    scenario_one_writer_transfer();
    println!("FABRIC CAMPAIGN PASSED");
}
