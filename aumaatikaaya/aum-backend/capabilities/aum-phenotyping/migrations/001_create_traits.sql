CREATE TABLE IF NOT EXISTS traits (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT
);

CREATE TABLE IF NOT EXISTS methods (id UUID PRIMARY KEY, name TEXT NOT NULL, description TEXT);
CREATE TABLE IF NOT EXISTS variables (id UUID PRIMARY KEY, name TEXT NOT NULL, trait_id UUID);
CREATE TABLE IF NOT EXISTS observation_units (id UUID PRIMARY KEY, name TEXT NOT NULL, study_id UUID);
CREATE TABLE IF NOT EXISTS observations (id UUID PRIMARY KEY, observation_unit_id UUID, accession_id UUID, tenant_id UUID, variable_id UUID, value TEXT, unit TEXT);
