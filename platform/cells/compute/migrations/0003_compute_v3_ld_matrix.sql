-- 0003_compute_v3_ld_matrix.sql
-- Widen the scientific method vocabulary with ld-matrix (kernel ld-1,
-- already covered by the same tolerance and provenance contract).
-- sqlx migrations are checksum-frozen once applied, so this rides a new
-- migration instead of editing 0002.

alter table scientific_job drop constraint scientific_job_method_check;
alter table scientific_job add constraint scientific_job_method_check
    check (method in (
        'grm-vanraden1', 'gblup', 'diversity', 'fst', 'pca',
        'selection-rank', 'ld-pair', 'ld-matrix', 'align-global',
        'align-local', 'motif-scan'));
