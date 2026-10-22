# {{lib_name}} Contract

## Purpose

{{one_line_purpose}}

## Non-Goals

- {{non_goal_1}}
- {{non_goal_2}}

## Public API

| Item | Type | Description |
|------|------|-------------|
| `{{MainType}}` | struct | {{main_type_purpose}} |
| `Error` | enum | All possible errors |
| `Result<T>` | type alias | `std::result::Result<T, Error>` |

## Inputs

| Parameter | Type | Validation | Constraints |
|-----------|------|------------|-------------|
| {{param}} | {{type}} | {{validation}} | {{constraints}} |

## Outputs

| Return | Type | Guarantees |
|--------|------|------------|
| {{method}} | {{type}} | {{guarantee}} |

## Invariants

1. {{invariant_1}}
2. {{invariant_2}}

**Type-enforced:** {{type_enforced}}
**Runtime-enforced:** {{runtime_enforced}}

## Errors

| Variant | When | Recoverable |
|---------|------|-------------|
| `Error::{{Variant}}` | {{condition}} | {{yes/no}} |

## Dependencies

| Crate | Version | Why |
|-------|---------|-----|
| {{crate}} | {{ver}} | {{reason}} |

## Testing

- Unit tests: `tests/integration.rs` (public API tests)
- Property tests: `tests/property.rs` (when invariants justify)
- Benchmarks: `benches/` (when performance is a meaningful concern)

## Safety

No `unsafe` code. `#![forbid(unsafe_code)]` enforced.
If `unsafe` becomes necessary:
1. Add `#![allow(unsafe_code)]` to specific module
2. Document `SAFETY` at each site
3. Justify in this contract
4. Require explicit PR review approval

## Maturity Checklist

- [ ] `cargo test` passes
- [ ] `cargo doc` builds without warnings
- [ ] `examples/basic.rs` runs (if example exists)
- [ ] `docs/contract.md` accurate
- [ ] No forbidden dependencies
- [ ] Public API intentionally designed
- [ ] Invariants tested