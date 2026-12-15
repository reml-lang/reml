//! Core Wasm と WIT をコンポーネントに変換する。ホストの生成やプログラムの起動はしない。

use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;
use std::path::Path;
pub use wasi_preview1_component_adapter_provider::{
    WASI_SNAPSHOT_PREVIEW1_ADAPTER_NAME, WASI_SNAPSHOT_PREVIEW1_REACTOR_ADAPTER,
};
use wasm_encoder::reencode::{Error as ReencodeError, Reencode};
use wit_component::{
    decode, embed_component_metadata, ComponentEncoder, DecodedWasm, StringEncoding,
};
use wit_parser::{Resolve, WorldKey};

struct LibraryExportRenamer<'a> {
    public_exports: &'a BTreeMap<String, String>,
}

impl Reencode for LibraryExportRenamer<'_> {
    type Error = Infallible;

    fn parse_export(
        &mut self,
        exports: &mut wasm_encoder::ExportSection,
        export: wasmparser::Export<'_>,
    ) -> Result<(), ReencodeError<Self::Error>> {
        if let Some(alignment) = export.name.strip_prefix("reml_component_guarded_post") {
            let kind = self.export_kind(export.kind)?;
            let index = self.external_index(export.kind, export.index)?;
            for name in self.public_exports.values() {
                let result_alignment = match name.as_str() {
                    "echo-string" | "echo-list" => "4",
                    _ => "8",
                };
                if alignment == result_alignment {
                    exports.export(&format!("cm32p2||{name}_post"), kind, index);
                }
            }
            return Ok(());
        }
        let canonical_name;
        let name = if export.name == "reml_component_run" {
            "cm32p2||run"
        } else if export.name == "reml_component_run_post_return" {
            "cm32p2||run_post"
        } else if export.name == "memory" {
            "cm32p2_memory"
        } else if export.name == "reml_component_realloc" {
            "cm32p2_realloc"
        } else if export.name == "reml_component_initialize" {
            "cm32p2_initialize"
        } else if export.name == "reml_component_prepare_launch_grants" {
            "cm32p2||prepare-launch-grants"
        } else if let Some(wit_name) = self.public_exports.get(export.name) {
            canonical_name = format!("cm32p2||{wit_name}");
            &canonical_name
        } else {
            export.name
        };
        exports.export(
            name,
            self.export_kind(export.kind)?,
            self.external_index(export.kind, export.index)?,
        );
        Ok(())
    }
}

fn rename_component_exports(
    core_module: &[u8],
    public_exports: &BTreeMap<String, String>,
) -> Result<Vec<u8>, String> {
    let mut encoded = wasm_encoder::Module::new();
    LibraryExportRenamer { public_exports }
        .parse_core_module(&mut encoded, wasmparser::Parser::new(0), core_module)
        .map_err(|error| error.to_string())?;
    Ok(encoded.finish())
}

fn validate_component_metadata(
    component: &[u8],
    expected_exports: &[String],
) -> Result<(), String> {
    let decoded = decode(component).map_err(|error| error.to_string())?;
    let DecodedWasm::Component(resolve, world_id) = decoded else {
        return Err("component artifact decoded as a WIT package".into());
    };
    let world = &resolve.worlds[world_id];
    for expected_export in expected_exports {
        if !world
            .exports
            .keys()
            .any(|key| matches!(key, WorldKey::Name(name) if name == expected_export))
        {
            return Err(format!(
                "component public surface is missing export {expected_export}"
            ));
        }
    }
    Ok(())
}

pub fn componentize(
    core_module: Vec<u8>,
    wit_directory: &Path,
    world_name: &str,
) -> Result<Vec<u8>, String> {
    componentize_with_exports(core_module, wit_directory, world_name, &BTreeMap::new())
}

pub fn componentize_with_exports(
    core_module: Vec<u8>,
    wit_directory: &Path,
    world_name: &str,
    public_exports: &BTreeMap<String, String>,
) -> Result<Vec<u8>, String> {
    let mut core_module = rename_component_exports(&core_module, public_exports)?;
    let mut resolve = Resolve::default();
    let (package, _) = resolve
        .push_dir(wit_directory)
        .map_err(|error| error.to_string())?;
    let world = resolve
        .select_world(&[package], Some(world_name))
        .map_err(|error| error.to_string())?;
    if resolve.worlds[world].name != world_name {
        return Err(format!(
            "WIT world mismatch: expected {world_name}, found {}",
            resolve.worlds[world].name
        ));
    }
    let expected_exports = resolve.worlds[world]
        .exports
        .keys()
        .filter_map(|key| match key {
            WorldKey::Name(name) => Some(name.clone()),
            WorldKey::Interface(_) => None,
        })
        .collect::<Vec<_>>();
    embed_component_metadata(&mut core_module, &resolve, world, StringEncoding::UTF8)
        .map_err(|error| error.to_string())?;
    let component = ComponentEncoder::default()
        .module(&core_module)
        .map_err(|error| error.to_string())?
        .validate(true)
        .reject_legacy_names(true)
        .encode()
        .map_err(|error| error.to_string())?;
    validate_component_metadata(&component, &expected_exports)?;
    Ok(component)
}

pub const COMMAND_WIT: &str =
    include_str!("../../../../runtime/abi/wit/reml-wasi-command/command.wit");

pub fn component_surface(component: &[u8]) -> Result<(BTreeSet<String>, BTreeSet<String>), String> {
    let DecodedWasm::Component(resolve, world) =
        decode(component).map_err(|error| error.to_string())?
    else {
        return Err("WASI command artifact decoded as a WIT package".into());
    };
    let world = &resolve.worlds[world];
    Ok((
        world
            .imports
            .keys()
            .map(|key| resolve.name_world_key(key))
            .collect(),
        world
            .exports
            .keys()
            .map(|key| resolve.name_world_key(key))
            .collect(),
    ))
}

pub fn componentize_command(mut core: Vec<u8>, uses_preview1: bool) -> Result<Vec<u8>, String> {
    let encoded = (|| {
        let mut resolve = Resolve::default();
        let package = resolve.push_str("command.wit", COMMAND_WIT)?;
        let world = resolve.select_world(&[package], Some("command"))?;
        embed_component_metadata(&mut core, &resolve, world, StringEncoding::UTF8)?;
        let mut encoder = ComponentEncoder::default().module(&core)?;
        if uses_preview1 {
            encoder = encoder.adapter(
                WASI_SNAPSHOT_PREVIEW1_ADAPTER_NAME,
                WASI_SNAPSHOT_PREVIEW1_REACTOR_ADAPTER,
            )?;
        }
        encoder.validate(true).encode()
    })();
    encoded.map_err(|error| format!("{error:#}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_exports_wasi_run() {
        let core = wat::parse_str(
            r#"(module (func (export "wasi:cli/run@0.2.12#run") (result i32) i32.const 0))"#,
        )
        .unwrap();
        let component = componentize_command(core, false).unwrap();
        let (_, exports) = component_surface(&component).unwrap();
        assert_eq!(exports, BTreeSet::from(["wasi:cli/run@0.2.12".to_string()]));
    }

    #[test]
    fn invalid_module_is_rejected_before_link_or_launch() {
        assert!(componentize_command(vec![0, 1], false).is_err());
        assert!(component_surface(&[]).is_err());
    }
}
