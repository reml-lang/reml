//! Field order of the records that `std.gpu`, `std.gui`, and `std.audio` build in native code.
use std::collections::{BTreeMap, BTreeSet};

use super::{RecordField, StdlibContractV3, SurfaceDeclaration, TypeDeclarationKind};
use crate::stdlib::signature::TypeExpr;

/// Records that native code builds in declaration order. The AOT backend reads every other
/// graphics or audio record in lexical field order.
pub fn declaration_order_record(name: &str) -> bool {
    declaration_order_audio_record(name)
        || matches!(
            name,
            "AccessibilityTree"
                | "GuiMessage"
                | "GameFrame"
                | "GameTick"
                | "GuiSelection"
                | "WindowKey"
                | "GpuDeviceInfo"
                | "GpuError"
                | "GuiError"
        )
}

/// `declaration_order_record` limited to `std.audio`, with or without its namespace.
pub fn declaration_order_audio_record(name: &str) -> bool {
    matches!(
        name.strip_prefix("std.audio.").unwrap_or(name),
        "AudioRender"
            | "AudioNotice"
            | "AudioError"
            | "AudioPosition"
            | "AudioLevel"
            | "AudioTakeResult"
            | "AudioSavedTake"
            | "AudioGap"
            | "AudioRange"
            | "AudioBlock"
    )
}

/// Records that programs also build in their own order. The AOT backend looks up their fields by
/// name instead of relying on either order.
pub fn named_lookup_record(name: &str) -> bool {
    declaration_order_audio_record(name)
        || matches!(
            name,
            "GuiMessage" | "GameFrame" | "GameTick" | "WindowKey"
        )
}

/// Records of `std.audio` and `std.gui.native`. The runtime reads the fields of its arguments by
/// name, so the AOT backend passes them in whatever order the program built them.
pub fn reads_fields_by_name(name: &str) -> bool {
    static NAMES: std::sync::OnceLock<BTreeSet<String>> = std::sync::OnceLock::new();
    let names = NAMES.get_or_init(|| {
        [super::audio_catalog_contract, super::gui_catalog_contract]
            .into_iter()
            .flat_map(|contract| &super::catalog_ref(contract).surfaces)
            .filter(|surface| {
                matches!(
                    &surface.declaration,
                    SurfaceDeclaration::Type(declaration)
                        if matches!(declaration.declaration, TypeDeclarationKind::Record { .. })
                )
            })
            .map(|surface| type_name(&surface.key.0).to_owned())
            .collect()
    });
    names.contains(
        ["std.audio.", "std.gui.native."]
            .iter()
            .find_map(|module| name.strip_prefix(module))
            .unwrap_or(name),
    )
}

/// Reports records returned by native operations whose fields the AOT backend would misread.
pub fn validate_native_record_order(contract: &StdlibContractV3) -> Result<(), String> {
    let mut records = BTreeMap::<&str, &[RecordField]>::new();
    let mut constructors = BTreeMap::<&str, Vec<&TypeExpr>>::new();
    for surface in &contract.surfaces {
        match &surface.declaration {
            SurfaceDeclaration::Type(declaration) => {
                if let TypeDeclarationKind::Record { fields } = &declaration.declaration {
                    records.insert(type_name(&surface.key.0), fields);
                }
            }
            SurfaceDeclaration::Constructor(constructor) => constructors
                .entry(type_name(&constructor.owner_type.0))
                .or_default()
                .extend(&constructor.parameters),
            SurfaceDeclaration::ValueIdentity => {}
        }
    }

    let mut pending = contract
        .frontend
        .iter()
        .filter_map(|entry| entry.signature.as_ref())
        .map(|signature| &signature.result)
        .collect::<Vec<_>>();
    let mut visited = BTreeSet::new();
    let mut misordered = Vec::new();
    while let Some(ty) = pending.pop() {
        match ty {
            TypeExpr::Named { path, arguments } => {
                pending.extend(arguments);
                let name = type_name(path);
                if !visited.insert(name) {
                    continue;
                }
                pending.extend(constructors.get(name).into_iter().flatten());
                if let Some(fields) = records.get(name) {
                    pending.extend(fields.iter().map(|field| &field.ty));
                    let mut ordered = fields.iter().collect::<Vec<_>>();
                    ordered.sort_by_key(|field| field.layout_index);
                    if !declaration_order_record(name)
                        && !named_lookup_record(name)
                        && !ordered.is_sorted_by_key(|field| &field.name)
                    {
                        misordered.push(name);
                    }
                }
            }
            TypeExpr::Tuple { elements } => pending.extend(elements),
            TypeExpr::Record { .. }
            | TypeExpr::Function { .. }
            | TypeExpr::Primitive { .. }
            | TypeExpr::Variable { .. } => {}
        }
    }
    if misordered.is_empty() {
        return Ok(());
    }
    misordered.sort_unstable();
    Err(format!(
        "ランタイムが返すレコードのフィールドが名前順ではありません: {}。\
         契約とランタイムを名前順にするか、宣言順のレコードとして登録してください",
        misordered.join(", ")
    ))
}

fn type_name(path: &str) -> &str {
    let path = path.strip_prefix("type:").unwrap_or(path);
    path.rsplit('.').next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stdlib::v3::{audio_catalog_contract, gpu_catalog_contract, gui_catalog_contract};

    #[test]
    fn returned_profile_records_use_an_order_the_backend_knows() {
        for contract in [
            gpu_catalog_contract(),
            gui_catalog_contract(),
            audio_catalog_contract(),
        ] {
            validate_native_record_order(&contract).unwrap();
        }
    }

    #[test]
    fn an_unregistered_declaration_order_is_rejected() {
        let mut contract = gpu_catalog_contract();
        let fields = contract
            .surfaces
            .iter_mut()
            .find_map(|surface| match &mut surface.declaration {
                SurfaceDeclaration::Type(declaration) if surface.key.0 == "type:GpuError" => {
                    match &mut declaration.declaration {
                        TypeDeclarationKind::Record { fields } => Some(fields),
                        _ => None,
                    }
                }
                _ => None,
            })
            .expect("GpuError is a record");
        fields.sort_by(|left, right| right.name.cmp(&left.name));
        for (index, field) in fields.iter_mut().enumerate() {
            field.layout_index = index;
        }
        // A registered record may use any order. The same record under another name may not.
        validate_native_record_order(&contract).unwrap();
        let text = serde_json::to_string(&contract).unwrap();
        let renamed = serde_json::from_str(&text.replace("GpuError", "GpuFailure")).unwrap();
        let error = validate_native_record_order(&renamed).unwrap_err();
        assert!(error.contains("GpuFailure"), "{error}");
    }
}
