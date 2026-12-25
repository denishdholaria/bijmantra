# Crop Ontology Trait Dictionary 5.2 — browser quality preview

**Feature:** protected `/variables/td-preview`, linked from the existing `/variables` screen. **State:** product candidate, no backend writes or schema changes.

## Scientific input and precedence

Source files supplied by the operator and inspected on 2026-12-11:

| Reference | Role | SHA-256 (Secure Hash Algorithm 256-bit) |
| --- | --- | --- |
| `Crop Ontology Guidelines_version 2.2_04072024(1).pdf` | **Normative for this product slice**: 2024 guidance, particularly pp. 21–23 and 31–38 (PDF pages 22–24, 32–39), tables 14–18 | `ce3a8e4d91fb31c829e3a7156331cfb74c1d6ca17a40ca256a50cacb4de1613a` |
| `Guidelines Crop Ontology_Version 2.1_24012022.pdf` | Historical comparison; v5.2 template introduced its quality-control settings | `d37e02bf3e9ce93a0ab00444c001b0265b5c71f933fd1e0c224fdf0ebbf7222d` |
| `TD Template v 5.2 with QC Testing.xlsm` | **Actual template specimen**: `READ ME`, `Template for submission`, `Test settings`, `Test results`, 20 demonstration variable rows, 16 selected QC test configurations, embedded Excel macro project | `2e95552dd93bb59163776abbac1d2ee98123e4716a7add9ff9adf0d541b4bb13` |

The source files are **not checked into this application repository**; the checksum ledger is sufficient to identify exactly which files informed this implementation.

### A discovered incompatibility to avoid

The workbook's default `Test settings` row for **Method class** includes only five values:
`Measurement;Counting;Estimation;Computation;Prediction;`.

The 2024 guidance **Table 7**, however, classifies observation methods into **eight**:
`Measurement`, `Counting`, `Estimation`, `Comparative ranking`, `Computation`,
`Prediction`, `Description`, and `Classification`. Therefore, copying the workbook's
old default rule without reconciliation would reject three legitimate methods.
The browser preview follows the **2024 guideline** and makes that discrepancy explicit.

## Product scope

- Accept `.xlsx` and `.xlsm` in a local browser file picker (10-megabyte limit).
- Read the `Template for submission` worksheet without running Excel macros.
- Validate header structure, required fields, variable names and labels, reused term
  consistency, method/trait/scale classes, identifiers, status, category code–description
  pairing, date formatting, per-file language consistency, and leading/trailing spaces.
- Display issue counts and worksheet row/column references; filter by severity; export a
  comma-separated value (CSV) file of findings; preview up to 12 example rows.
- No automatic generation of official Crop Ontology identifiers, no cross-crop term
  equivalence inference, no execution of macros, no source term publication, no database
  writes, and no authority to import bulk source observations.

## Important limits

This is **an independently implemented subset and extension of the template's QC checks,
not exact emulation of its 16 configurable macro rules**. The PDF specifies more detailed
semantic requirements, and some template example rows are intentionally demonstration
data; a report with zero blocking findings is **not** a curator's approval.

Dates may be returned by a spreadsheet reader as date objects; badly formatted numeric
Excel date serials are only flagged for manual inspection. Large files stop after 20,000
rows and 1,000 rendered findings to avoid unbounded browser processing. Users retain
the source workbook and can correct it offline.

## Verification and next milestone

- The pure validation module was compiled with `tsc --strict --target es2022` in a local
  standalone environment and passed **11 Node.js assertions**, including the eight
  2024 method classes, duplicate variables, reused-term consistency, category code zero,
  bad identifiers, multiple languages and malformed headers.
- The actual uploaded workbook structure was inspected as Office Open XML (OOXML)
  without running its macro contents; the 20 demonstration rows were passed into the
  validation algorithm. That exercise is **not** a parity test with Microsoft Excel's QC
  macros and must not be represented as one.
- The committed Vitest suite and page are prepared for normal repository validation;
  full Bun/Vitest, typecheck, browser workflow and actual reader parsing of the macro
  workbook have **not yet been verified here**.

**Next, after browser test:** build a controlled term-proposal import from an error-free
reviewable workbook into the existing tenant-scoped trait/method/scale/variable flow.
It must use the existing authenticated APIs and a review stage; do not bulk-register
external CO terms or bypass the source vocabulary boundary.

## Scientist-selected variable handoff

In the quality preview, a workbook with zero blocking findings can supply a candidate for review. Select **Prepare draft** to see its source row, local code, and measurement components. Choose the vocabulary trait, measurement method, and numerical scale and explicitly confirm the mapping. Changing any component requires a fresh confirmation.

The form records the tenant-owned definition through `POST /api/v2/phenotyping/standard-variables`, the same route as the study fieldbook. The default name combines the local workbook code and label. The preview does not declare an external scientific identifier or publish an equivalence.

After registration, choose a study, open **Field Measurements**, and link the approved variable to a field trait with the same unit. Select an assigned plot and record the measurement. The study fieldbook reads the saved measurement back from PostgreSQL when reopened.

The [synthetic cotton acceptance scenario](../../../../../module-assurance/field-observations.md) exercises the real workbook reader, authenticated API, study fieldbook and restricted PostgreSQL.
