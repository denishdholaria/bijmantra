CREATE INDEX IF NOT EXISTS field_measurement_batches_observations_idx
    ON field_measurement_batches USING gin (observation_ids);
