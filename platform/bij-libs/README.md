# bij-libs — Independent Capability Workshop

> **Build capability first. Architect integration later.**

---

## Purpose

`bij-libs/` is a **library laboratory** — not an architectural layer.

Each library here is developed, tested, and matured independently. Integration into the BijMantra cell platform is a separate decision made later, when both the library and the architecture are ready.

---

## What Qualifies as a Library? (The Gate)

Before creating a directory under `bij-libs/`, the capability must pass:

| Question | Must Be |
|----------|---------|
| Is the capability independently meaningful? | Yes |
| Does it have a stable conceptual boundary? | Yes |
| Can it be tested without BijMantra? | Yes |
| Can it avoid application-specific policy? | Yes |
| Would another component plausibly reuse it? | Yes |
| Is there a reason for it to exist as a library rather than experiment code? | Yes |

If the answer is mostly "no," it belongs in `experiments/`, not `bij-libs/`.

---

## Required for Every Library

- Clear purpose and non-goals (one sentence each)
- Explicit public API boundary (`src/lib.rs` exports only what consumers need)
- Documented invariants (what is always true)
- Documented errors (where errors exist)
- Independent tests (`cargo test` passes without any BijMantra runtime)
- Runnable documentation or examples where useful
- Contract document (`docs/contract.md`)
- Dependency justification (each dependency explained)

---

## Conditional (Add When Justified)

| Element | Add When |
|---------|----------|
| `error.rs` | Library has domain-specific errors beyond `Result<T, E>` |
| Property tests | Invariants are non-trivial and benefit from generated inputs |
| Benchmarks | Performance is a meaningful concern for the capability |
| Serialization (`serde`) | The capability's values cross process/network boundaries |
| `unsafe` analysis | `unsafe` is used (requires explicit justification) |
| Fixtures | Tests need realistic data that isn't trivially generated |
| Multiple source modules | Single `lib.rs` exceeds ~500 lines or logical separation clarifies |

**The template provides the minimal structure; the library demonstrates what it needs.**

---

## Dependency Tiers

```
Tier 0  →  Rust standard library only
Tier 1  →  Small, foundational crates (thiserror, tinyvec, bitflags, serde)
Tier 2  →  Domain infrastructure (regex, chrono, geo-types, units, schemars)
Tier 3  →  Heavy ecosystem integrations (gdal, tokio, sqlx, ndarray, candle)
```

**Rule:** A library should be reluctant to depend on a higher tier. A Tier 1 library acquiring a Tier 3 dependency defeats the purpose of isolation.

---

## Dependency Direction

```
┌─────────────────────┐
│   application       │  ← cells, runtime, integrations
│   cells / runtime   │
└──────────┬──────────┘
           │ depends on
           ▼
┌─────────────────────┐
│      bij-libs       │  ← independent, reusable capabilities
│   bij-* libraries   │
└──────────┬──────────┘
           │ depends on
           ▼
┌─────────────────────┐
│  external crates    │  ← crates.io, std
└─────────────────────┘
```

**Never the reverse.** A `bij-*` library never imports from `application/`, `cells/`, or future runtime crates.

---

## Library ↔ Library Dependencies

`bij-*` libraries **may** depend on each other, but:

- Declare explicitly in `Cargo.toml`
- Document *why* in `docs/contract.md`
- Avoid circular dependencies
- Prefer composition over deep dependency chains
- The dependency graph must be a DAG

---

## Lifecycle States

```
candidate
   ↓
experimental
   ↓
maturing
   ↓
stable
   ↓
integrated   (architectural decision, separate from maturity)

and from any state:
   ↓
retired      (moved to bij-libs/archive/)
```

A library that turns out to be the wrong abstraction should be allowed to die. That is a feature, not a failure.

---

## Maturity Gates

A library is **stable** when:

- [ ] `cargo test` passes on stable, beta, nightly
- [ ] `cargo doc` builds without warnings
- [ ] `examples/` run without error (where examples exist)
- [ ] `docs/contract.md` complete and accurate
- [ ] No forbidden dependencies (no application/runtime deps)
- [ ] Public API is intentionally designed (not "whatever compiled")
- [ ] Invariants are tested (unit + property where justified)

**Not required for every library:**
- Benchmarks (only when performance is a meaningful concern)
- Property tests (only when invariants justify them)
- Fuzzing (only when parsing untrusted input)

---

## `unsafe` Policy

**Prohibited by default.** If you need `unsafe`:

1. Document *why* in a `SAFETY` comment at the site
2. Add `#![forbid(unsafe_code)]` to `Cargo.toml` with explicit `allow` per module
3. Justify in `docs/contract.md` under "Safety"
4. Another reviewer must approve the PR

---

## Integration into BijMantra

A **mature** library means: *"This capability is well engineered."*

It does **not** mean: *"BijMantra architecture should use this capability."*

Integration requires a separate architectural decision:

```
bij-libs/identifiers (mature, stable)
           │
           ▼
    architectural evaluation
           │
    ┌──────┴──────┐
    ▼             ▼
integrate      remain standalone
```

Some libraries stay in `bij-libs/` forever.

---

## Creating a New Library

```bash
cp -r TEMPLATE/ bij-libs/new-capability/
# Edit Cargo.toml, README.md, docs/contract.md
# Implement in src/lib.rs
# Add tests, examples, modules ONLY when justified
# Run: cargo test && cargo doc && cargo run --example basic
# Submit PR for review against this constitution
```

---

## Template

See `TEMPLATE/` for the minimal starting structure. It enforces **required concepts**, not file structure.