//! Controls the order of host I/O, raw MIR envelope checks, and seal verification.
use super::effect_preflight::validate_effect_handler_envelopes;
use super::function_preflight::validate_function_envelopes;
use super::metadata_preflight::validate_metadata_envelopes;
use super::native_preflight::validate_extern_native_envelopes;
use super::pattern_preflight::validate_pattern_match_envelopes;
use super::wire_preflight::{validate_pilot_subset_variants, validate_residual_wire_payloads};
use super::{MirModuleSpec, MirResidualWireError, MirSnapshotError};
use reml_mir::MirEnvelopeHeader;
use serde_json::Value;
use std::{fs::File, path::Path};
impl MirModuleSpec {
    /// Reads the MIR specification from a JSON file.
    pub(super) fn from_file<P: AsRef<Path>>(path: P) -> Result<Self, MirSnapshotError> {
        let file = File::open(path)?;
        let value: Value = serde_json::from_reader(file)?;
        let envelope_header = validate_raw_envelope(&value)?;
        deserialize_validated_module(value, envelope_header)
    }
}

fn validate_raw_envelope(value: &Value) -> Result<MirEnvelopeHeader, MirSnapshotError> {
    let envelope_header: MirEnvelopeHeader = serde_json::from_value(value.clone())?;
    envelope_header.compatibility()?;
    if let Some(target) = &envelope_header.target_contract {
        if !target.is_current() {
            let required = reml_mir::MirTargetContract::current();
            return Err(MirResidualWireError::new(
                "backend.mir.target_contract.unsupported",
                format!(
                    "未対応のMIRターゲット契約です: {} {}（要求: {} {}）",
                    target.name, target.version, required.name, required.version
                ),
            )
            .into());
        }
    }
    if ["invariant_enforcements", "loop_contracts"]
        .iter()
        .any(|field| value.get(*field).is_some())
    {
        return Err(MirResidualWireError::new(
            "backend.mir.retired_field",
            "旧証明情報を含むMIRです。必要な実行時検査をソースに記述して、再コンパイルしてください。",
        )
        .into());
    }
    validate_function_envelopes(value)?;
    validate_pattern_match_envelopes(value)?;
    validate_effect_handler_envelopes(value)?;
    validate_extern_native_envelopes(value)?;
    validate_metadata_envelopes(value)?;
    validate_pilot_subset_variants(value)?;
    validate_residual_wire_payloads(value)?;
    Ok(envelope_header)
}

fn deserialize_validated_module(
    value: Value,
    envelope_header: MirEnvelopeHeader,
) -> Result<MirModuleSpec, MirSnapshotError> {
    let mut spec: MirModuleSpec = serde_json::from_value(value)?;
    for function in &mut spec.functions {
        function.resolve_call_effects().map_err(|message| {
            MirResidualWireError::new(
                "backend.mir.effect_row_mismatch",
                format!(
                    "関数 `{}` のMIRを再ビルドしてください。{message}",
                    function.name
                ),
            )
        })?;
    }
    reml_contracts::target_layout::c_struct::validate_constructions(
        &spec.c_structs,
        spec.functions
            .iter()
            .map(|function| function.exprs.as_slice())
            .chain(
                spec.active_patterns
                    .iter()
                    .map(|pattern| pattern.executable.exprs.as_slice()),
            ),
    )
    .map_err(|error| {
        MirResidualWireError::new("backend.mir.c_struct.invalid_layout", error.to_string())
    })?;
    spec.envelope_header = envelope_header;
    Ok(spec)
}
