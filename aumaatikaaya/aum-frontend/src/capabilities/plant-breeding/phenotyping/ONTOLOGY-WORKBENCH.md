# Phenotyping reference ontology workbench

This feature extends the existing `/ontologies` view and `/variables/setup` page within AuMaatiKaaya's phenotyping capability. It does not introduce another registry, route family, Rust service, or scientific publishing authority.

## Scientist journey

1. Open **Ontologies**. Choose Plant Ontology, Plant Trait Ontology, Plant Experimental Conditions Ontology, or Plant Stress Ontology.
2. Click **Load pinned release** (HTTPS access to `raw.githubusercontent.com` required), or select the same previously downloaded `.obo` file. The entire source file must match its PLANT-002 byte length and SHA-256 before its terms are shown.
3. Search identifiers, names or synonyms. Inspect direct `is_a` and `part_of` relations and distinguish imported/obsolete terms.
4. From an active native Plant Trait Ontology (TO) term, click **Prepare trait in Variable Setup**. The existing editor is prefilled with the source term, label and release. The scientist must still choose a local trait code/class and press **Record Trait** on the existing authenticated registration API; methods and scales are recorded separately.

**No automatic equivalence is inferred.** Parent relations shown are only direct assertions in the source file. This is a research-friendly reference lookup and editor prefill, not a curator-approved global vocabulary import. PO, PECO and PSO terms remain context and cannot be registered as measurable traits from this screen. No raw ontology text is checked into the application repo, and source bytes are handled in the browser rather than uploaded to the server.

## Current boundary

This is a usable read-and-suggest slice of the existing frontend, not a backend-integrated approval queue, collaborative curation service or deployed validation. Check the existing authorization and availability of `/api/v2/ontology/traits` when clicking the registration action. Any future review workflow belongs in the authorized terminology capability, not in browser-local data.

## Verification

Run the repository's normal checks in `aum-frontend`:

```bash
bun run typecheck
bun run test:run -- src/capabilities/plant-breeding/phenotyping/data/ontologyExplorer.test.ts
bun run lint
```

The first source fetch requires an HTTPS browser with Web Crypto support. Tests exercise parsing, provenance limits, search, non-equivalence and candidate handoff using deterministic local fixtures, without network calls.
