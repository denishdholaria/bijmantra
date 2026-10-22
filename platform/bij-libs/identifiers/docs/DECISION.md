# Decision Record: bij-identifiers

**Date:** 2026-08-19
**Status:** Accepted (with revisions to method)
**Library:** `bij-identifiers` (first bij-libs library)

---

## What We Built

Typed domain identifiers for BijMantra:
- 7 standard types (`FieldId`, `SampleId`, `DeviceId`, `OrganizationId`, `UserId`, `AssetId`, `GenericId`)
- 2 patterned types (`BatchId`, `ExperimentId`)
- Validation on construction, zero-cost wrappers, `Display`/`FromStr`/`Serialize`/`Deserialize`

---

## What Worked

| Aspect | Result |
|--------|--------|
| **Discipline validation** | The full lifecycle (contract → API → invariants → tests → docs) exposed gaps in the method |
| **Zero-cost abstraction** | Each type is a transparent `String` wrapper — no runtime overhead |
| **Construction = validation** | Invalid identifiers cannot exist; compile-time + runtime guarantees |
| **Property testing** | Proptest caught edge cases and confirmed pattern acceptance |
| **Dependency discipline** | Only `thiserror`, `regex`, `once_cell`, `serde` (optional) — all Tier 1 |

---

## What We Revised

| Issue | Original | Revised |
|-------|----------|---------|
| **GenericId complexity** | Generic + custom regex + serde wrapper + PartialEq/Hash manual impl | **Removed from required API** — individual newtypes are simpler and clearer |
| **Mandatory file structure** | Template required `error.rs`, `types.rs`, `validation.rs`, `benches/`, `property.rs` | **Conditional** — add only when library justifies it |
| **Serialization coupling** | `serde` default feature, `From<serde_json::Error>` in Error | **Optional feature** — capability shouldn't depend on serialization ecosystem |
| **Maturity gate** | `cargo bench` mandatory | **Conditional** — only when performance is a meaningful concern |
| **Lifecycle** | `immature → mature → integrated` | **Candidate → experimental → maturing → stable → integrated** (with `retired` from any state) |
| **Integration trigger** | Maturity = integration readiness | **Separate architectural decision** — mature ≠ integrate |

---

## Design Decisions Recorded

### 1. Individual Newtypes Over Generic Abstraction

**Decision:** Use explicit newtypes (`FieldId`, `SampleId`, etc.) rather than `GenericId<FieldTag>`.

**Reasoning:**
- Generic version required manual `PartialEq`/`Eq`/`Hash` impls (Regex doesn't implement them)
- Generic version complicated serde (needed wrapper with pattern string)
- Generic version made `FromStr` impossible without default pattern
- Individual newtypes: 90 lines each, obvious behavior, zero surprises
- Macro-generated newtypes (`define_std_id!`) keep repetition low without abstraction cost

**Lesson:** For foundational libraries, **simplicity beats abstraction density**.

### 2. Conditional Structure Over Mandatory Template

**Decision:** Template provides minimal structure; libraries add `error.rs`, `types.rs`, `validation.rs`, `benches/`, `property.rs` only when justified.

**Reasoning:**
- `identifiers` needed `validation.rs` (shared regex logic) — justified
- `identifiers` didn't need `benches/` — no meaningful perf concern
- `identifiers` didn't need `property.rs` as separate file — inline proptest sufficient
- Forcing empty files creates bureaucracy, not discipline

**Lesson:** The library demonstrates its structure; the template enforces concepts.

### 3. Dependency Minimization

**Decision:** `serde` as optional feature; `serde_json::Error` converted to string, not wrapped.

**Reasoning:**
- An identifier library is Tier 1 (foundational)
- Pulling `serde_json` (Tier 2+) into every downstream consumer propagates heavy deps
- Converting to `String` keeps error handling local without coupling to serde ecosystem

**Lesson:** Ask "Is this dependency intrinsic to the capability?" not "Can we conveniently support this ecosystem?"

### 4. Separate Maturity From Integration

**Decision:** Stable library ≠ architectural adoption.

**Reasoning:**
- `identifiers` is stable (tests pass, docs build, invariants tested)
- But BijMantra architecture may choose different ID strategy (UUIDs, ULIDs, etc.)
- Integration requires explicit architectural evaluation, not automatic promotion

**Lesson:** Maturity is engineering quality; integration is architectural fit.

---

## Method Changes Applied

The `bij-libs/README.md` (constitution) and `bij-libs/TEMPLATE/` have been updated with:

1. **Required vs conditional** checklist
2. **Dependency tiers** (0–3) with reluctance rule
3. **Lifecycle states** including `retired`
4. **Integration gate** separate from maturity
5. **Library qualification gate** (6 questions)
6. **Conditional elements** table

---

## Next Library: `units`

The method is now validated and revised. Next candidate:

- **`units`** — Compile-time dimensional analysis (Length, Area, Mass, Temperature, Concentration)
- Still small enough to challenge the method
- Exposes: traits, type-level constraints, conversions, numerical representation, interoperability
- Intrinsic to spatial/agronomy — will be heavily reused

---

## Files Updated

- `bij-libs/README.md` — constitution with all revisions
- `bij-libs/TEMPLATE/` — minimal, concept-enforcing template
- `bij-libs/identifiers/docs/contract.md` — updated to reflect actual implementation