-- 0006_compute_v6_pedigree_relationship.sql
-- Widen the scientific method vocabulary with pedigree-relationship
-- (kernel pedigree-1, covered by the same tolerance and provenance
-- contract). sqlx migrations are checksum-frozen once applied, so this
-- rides a new migration instead of editing 0002-0005.

alter table scientific_job drop constraint scientific_job_method_check;
alter table scientific_job add constraint scientific_job_method_check
    check (method in (
        'grm-vanraden1', 'gblup', 'diversity', 'fst', 'pca',
        'selection-rank', 'ld-pair', 'ld-matrix', 'align-global',
        'align-local', 'motif-scan', 'reml-ai', 'blup-mme',
        'pedigree-relationship'));
