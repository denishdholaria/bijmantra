# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- Core identifier types: FieldId, SampleId, DeviceId, BatchId, OrganizationId, UserId, AssetId, ExperimentId, GenericId
- Validation with regex patterns per type
- Serde serialization support (optional, enabled by default)
- Property tests for validation invariants
- Display, FromStr, Serialize, Deserialize implementations