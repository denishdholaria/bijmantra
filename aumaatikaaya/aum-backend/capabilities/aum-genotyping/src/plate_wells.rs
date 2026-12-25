use aum_contracts::{
    AssignPlateWell, ContractError, CorrectPlateWell, Plate, PlateRegistrar, PlateWellAssignment,
    PlateWellCorrection, Result, Sample,
};
use uuid::Uuid;

pub(crate) fn canonical_well(value: &str) -> Result<String> {
    let bytes = value.trim().as_bytes();
    if let [row, column @ ..] = bytes {
        let row = row.to_ascii_uppercase();
        if (b'A'..=b'H').contains(&row)
            && (1..=2).contains(&column.len())
            && column.iter().all(u8::is_ascii_digit)
        {
            let column = column
                .iter()
                .fold(0, |number, digit| number * 10 + digit - b'0');
            if (1..=12).contains(&column) {
                return Ok(format!("{}{column}", row as char));
            }
        }
    }
    Err(ContractError::Invalid(
        "Choose a well from A1 to H12".into(),
    ))
}

pub(crate) fn require_96(plate: &Plate) -> Result<()> {
    if plate.plate_format.as_deref() == Some("PLATE_96") {
        return Ok(());
    }
    Err(ContractError::Invalid(
        "Well assignment is available for 96-well plates".into(),
    ))
}

pub(crate) fn accession(tenant: Uuid, sample: &Sample, sample_id: Uuid) -> Result<Uuid> {
    if tenant != sample.tenant_id || sample.id != sample_id {
        return Err(ContractError::NotFound);
    }
    sample.germplasm_id.ok_or_else(|| {
        ContractError::Invalid("Choose a sample linked to a Seed Bank accession".into())
    })
}

pub(crate) fn replay(
    existing: PlateWellAssignment,
    existing_request: Uuid,
    input: &AssignPlateWell,
    actor: &PlateRegistrar,
) -> Result<PlateWellAssignment> {
    if existing_request == input.request_id {
        if existing.well == input.well
            && existing.sample_id == input.sample_id
            && existing.assigned_by.issuer == actor.issuer
            && existing.assigned_by.subject == actor.subject
        {
            return Ok(existing);
        }
        return Err(ContractError::Conflict(
            "This request was used for a different well assignment".into(),
        ));
    }
    Err(ContractError::Conflict(format!(
        "Well {} already has a sample",
        input.well
    )))
}

pub(crate) fn validate_correction(input: &mut CorrectPlateWell) -> Result<()> {
    let reason = input.reason.trim();
    if reason.is_empty() || reason.chars().count() > 500 {
        return Err(ContractError::Invalid(
            "Enter a correction reason of 1 to 500 characters".into(),
        ));
    }
    if input.expected_revision < 0 {
        return Err(ContractError::Invalid("Invalid well revision".into()));
    }
    input.reason = reason.to_owned();
    Ok(())
}

pub(crate) fn stale_correction() -> ContractError {
    ContractError::Conflict("The well assignment changed. Review it before correcting it.".into())
}

pub(crate) fn next_revision(
    current: &PlateWellAssignment,
    input: &CorrectPlateWell,
) -> Result<i32> {
    if current.revision != input.expected_revision {
        return Err(stale_correction());
    }
    if current.sample_id == input.sample_id {
        return Err(ContractError::Invalid("Choose a different sample".into()));
    }
    current.revision.checked_add(1).ok_or_else(stale_correction)
}

pub(crate) fn replay_correction(
    existing: PlateWellCorrection,
    well: &str,
    input: &CorrectPlateWell,
    actor: &PlateRegistrar,
) -> Result<PlateWellCorrection> {
    let assignment = &existing.assignment;
    if assignment.well == well
        && assignment.revision - 1 == input.expected_revision
        && assignment.sample_id == input.sample_id
        && assignment.assigned_by.issuer == actor.issuer
        && assignment.assigned_by.subject == actor.subject
        && existing.reason == input.reason
    {
        return Ok(existing);
    }
    Err(ContractError::Conflict(
        "This request was used for a different well correction".into(),
    ))
}
