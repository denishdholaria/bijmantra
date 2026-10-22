-- 0005_compute_v5_blup_mme.sql
-- Widen the scientific method vocabulary with blup-mme (kernel blup-1,
-- shared with gblup under the one-version-per-module rule, and covered
-- by the same tolerance and provenance contract).
-- sqlx migrations are checksum-frozen once applied, so this rides a new
-- migration instead of editing 0002-0004.

alter table scientific_job drop constraint scientific_job_method_check;
alter table scientific_job add constraint scientific_job_method_check
    check (method in (
        'grm-vanraden1', 'gblup', 'diversity', 'fst', 'pca',
        'selection-rank', 'ld-pair', 'ld-matrix', 'align-global',
        'align-local', 'motif-scan', 'reml-ai', 'blup-mme'));
