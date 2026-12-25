ALTER TABLE field_measurement_reads
    ADD COLUMN IF NOT EXISTS source text NOT NULL DEFAULT 'native_plot',
    ALTER COLUMN study_id DROP NOT NULL,
    ALTER COLUMN plot_id DROP NOT NULL;

ALTER TABLE field_measurement_reads
    DROP CONSTRAINT IF EXISTS field_measurement_reads_revisions_check,
    DROP CONSTRAINT IF EXISTS field_measurement_reads_source_scope_check;

ALTER TABLE field_measurement_reads
    ADD CONSTRAINT field_measurement_reads_source_scope_check CHECK (
        CASE WHEN jsonb_typeof(revisions) <> 'array' THEN false
        ELSE CASE source
            WHEN 'native_plot' THEN study_id IS NOT NULL AND plot_id IS NOT NULL
                AND jsonb_array_length(revisions) BETWEEN 1 AND 200
            WHEN 'brapi_list' THEN jsonb_array_length(revisions) BETWEEN 1 AND 1000
            WHEN 'brapi_detail' THEN jsonb_array_length(revisions) = 1
            ELSE false
        END END
    );
