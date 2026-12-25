use aum_contracts::{
    ContractError, CorrectObservation, FieldTrait, Observation, ObservationCorrection,
    ObservationEditor, ObservationUnit, RegisterFieldMeasurementBatch, RegisterFieldTrait, Result,
};
use std::collections::HashSet;

pub(crate) fn validate_batch(input: &mut RegisterFieldMeasurementBatch) -> Result<()> {
    if !(1..=100).contains(&input.rows.len()) {
        return Err(ContractError::Invalid(
            "Enter 1 to 100 readings per batch".into(),
        ));
    }
    let mut cells = HashSet::new();
    for (index, row) in input.rows.iter_mut().enumerate() {
        row.value = row.value.trim().to_owned();
        if row.value.len() > 64 || !row.value.parse::<f64>().ok().is_some_and(f64::is_finite) {
            return Err(batch_row_error(index, "Enter a finite numeric value"));
        }
        if !cells.insert((row.observation_unit_id, row.field_trait_id)) {
            return Err(batch_row_error(
                index,
                "This plot and trait are already in the batch",
            ));
        }
    }
    Ok(())
}

pub(crate) fn batch_row_error(index: usize, message: &str) -> ContractError {
    ContractError::Invalid(format!("Reading {}. {message}", index + 1))
}

pub(crate) fn same_batch(
    study: uuid::Uuid,
    rows: &[aum_contracts::FieldMeasurementRow],
    original_actor: &ObservationEditor,
    input: &RegisterFieldMeasurementBatch,
    actor: &ObservationEditor,
) -> bool {
    study == input.study_id
        && rows == input.rows
        && original_actor.subject == actor.subject
        && original_actor.issuer == actor.issuer
}

pub(crate) fn validate_trait(input: RegisterFieldTrait) -> Result<RegisterFieldTrait> {
    let name = input.name.trim();
    let unit = input.unit.trim();
    if name.is_empty() || name.chars().count() > 128 || unit.is_empty() || unit.chars().count() > 32
    {
        return Err(ContractError::Invalid(
            "Enter a trait name of up to 128 characters and a unit of up to 32 characters".into(),
        ));
    }
    Ok(RegisterFieldTrait {
        name: name.into(),
        unit: unit.into(),
    })
}

pub(crate) fn trait_conflict(unit: &str) -> ContractError {
    ContractError::Conflict(format!(
        "This trait already uses {unit} as its standard unit"
    ))
}

pub(crate) fn request_conflict() -> ContractError {
    ContractError::Conflict("Measurement request ID was already used".into())
}

pub(crate) fn validate_correction(input: &mut CorrectObservation) -> Result<()> {
    input.reason = input.reason.trim().to_owned();
    input.value = input.value.trim().to_owned();
    if input.reason.is_empty() || input.reason.chars().count() > 1000 {
        return Err(ContractError::Invalid(
            "Enter a correction reason of up to 1000 characters".into(),
        ));
    }
    if !input.value.parse::<f64>().ok().is_some_and(f64::is_finite) {
        return Err(ContractError::Invalid(
            "Enter a finite numeric value".into(),
        ));
    }
    Ok(())
}

pub(crate) fn is_retry(
    entry: &ObservationCorrection,
    input: &CorrectObservation,
    actor: &ObservationEditor,
) -> bool {
    entry.actor.subject == actor.subject
        && entry.actor.issuer == actor.issuer
        && entry.before.revision == input.expected_revision
        && entry.after.observation_unit_id == Some(input.observation_unit_id)
        && entry.after.field_trait_id == Some(input.field_trait_id)
        && entry.after.value.as_deref() == Some(input.value.as_str())
        && entry.reason == input.reason
}

pub(crate) fn corrected(
    before: &Observation,
    input: &CorrectObservation,
    target: &ObservationUnit,
    field_trait: FieldTrait,
) -> Result<Observation> {
    if before.revision != input.expected_revision {
        return Err(ContractError::Conflict(
            "This measurement changed since you opened it. Reload before correcting it.".into(),
        ));
    }
    if before.trait_name.is_none() || before.accession_id.is_none() {
        return Err(ContractError::Invalid(
            "Only assigned field measurements can be corrected here".into(),
        ));
    }
    let accession = target.accession_id.ok_or_else(|| {
        ContractError::Invalid("The destination plot needs an assigned accession".into())
    })?;
    if before.observation_unit_id == Some(target.id)
        && before.field_trait_id == Some(field_trait.id)
        && before.value.as_deref() == Some(input.value.as_str())
    {
        return Err(ContractError::Invalid(
            "Change a measurement field before saving a correction".into(),
        ));
    }
    let revision = before.revision.checked_add(1).ok_or_else(|| {
        ContractError::Conflict("The measurement has reached its revision limit".into())
    })?;
    let variable_id = if before.field_trait_id == Some(field_trait.id) {
        before.variable_id
    } else {
        field_trait.variable.as_ref().map(|link| link.id)
    };
    Ok(Observation {
        observation_unit_id: Some(target.id),
        accession_id: Some(accession),
        value: Some(input.value.clone()),
        trait_name: Some(field_trait.name),
        unit: Some(field_trait.unit),
        field_trait_id: Some(field_trait.id),
        variable_id,
        revision,
        ..before.clone()
    })
}
