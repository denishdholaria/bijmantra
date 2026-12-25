use aum_contracts::{ContractError, Plate, PlateRegistrar, RegisterPlate, Result};

pub(crate) fn validate(mut input: RegisterPlate) -> Result<RegisterPlate> {
    input.name = input.name.trim().to_owned();
    if input.name.is_empty() || input.name.chars().count() > 120 {
        return Err(ContractError::Invalid(
            "Enter a plate name of up to 120 characters".into(),
        ));
    }
    if let Some(format) = input.plate_format.as_ref()
        && !matches!(format.as_str(), "PLATE_96" | "PLATE_384" | "TUBES")
    {
        return Err(ContractError::Invalid(
            "Choose a supported plate format".into(),
        ));
    }
    if let Some(sample_type) = input.sample_type.as_mut() {
        *sample_type = sample_type.trim().to_ascii_uppercase();
        if !matches!(sample_type.as_str(), "DNA" | "RNA" | "TISSUE" | "MIXED") {
            return Err(ContractError::Invalid(
                "Choose a supported sample type".into(),
            ));
        }
    }
    input.plate_barcode = input
        .plate_barcode
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    if input
        .plate_barcode
        .as_ref()
        .is_some_and(|value| value.chars().count() > 120)
    {
        return Err(ContractError::Invalid(
            "Enter a barcode of up to 120 characters".into(),
        ));
    }
    Ok(input)
}

pub(crate) fn replay(plate: Plate, input: &RegisterPlate, actor: &PlateRegistrar) -> Result<Plate> {
    if plate.registered_by.as_ref().is_some_and(|registrar| {
        registrar.subject == actor.subject && registrar.issuer == actor.issuer
    }) && plate.name == input.name
        && plate.plate_format == input.plate_format
        && plate.sample_type == input.sample_type
        && plate.plate_barcode == input.plate_barcode
    {
        Ok(plate)
    } else {
        Err(ContractError::Conflict(
            "This registration request was used for a different plate".into(),
        ))
    }
}

pub(crate) fn barcode_conflict() -> ContractError {
    ContractError::Conflict("This barcode is already registered in your organization".into())
}
