//! 実際に参照されたランタイムプロファイルを検証済みMIRから報告する。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use reml_api_ids::StdApiId;
use reml_contracts::build::{
    RuntimeProfileEnvironment, RuntimeProfileSelection, RuntimeProfileSupport,
};
use reml_contracts::execution::ExecutionDiagnostic;
use reml_contracts::stdlib::v3::{
    graphics_desktop_target, graphics_profile_abi, graphics_target_supported,
    runtime_profile_operation, GraphicsProfileProvider, AUDIO_SYSTEM_MASK, GPU_SYSTEM_MASK,
    GUI_SYSTEM_MASK, MEDIA_SYSTEM_MASK, NATIVE_FIXTURE_PROVIDER, PROFILE_AUDIO_ID, PROFILE_GPU_ID,
    PROFILE_GUI_ID, PROFILE_MEDIA_ID, SYSTEM_AUDIO_LAUNCH_SYMBOL, SYSTEM_GRAPHICS_LAUNCH_SYMBOL,
    SYSTEM_GUI_LAUNCH_SYMBOL, SYSTEM_MEDIA_LAUNCH_SYMBOL,
};
use reml_mir::MirDebugInfo;
use serde_json::{json, Value};

use crate::native_aot::{NativeAotTarget, NativeBackend};

struct Reference<'a> {
    profile: &'static str,
    api: &'static str,
    function: &'a str,
    expression: &'a Value,
}

fn references(module: &Value) -> impl Iterator<Item = Reference<'_>> {
    module["functions"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|function| {
            let name = function["name"].as_str().unwrap_or_default();
            function["exprs"]
                .as_array()
                .into_iter()
                .flatten()
                .rev()
                .filter_map(move |expression| {
                    let id = StdApiId(expression["std_api_id"].as_u64()?);
                    let (profile, api) = runtime_profile_operation(id)?;
                    Some(Reference {
                        profile,
                        api,
                        function: name,
                        expression,
                    })
                })
        })
}

fn graphics_provider(module: &Value, profile: &str) -> Option<GraphicsProfileProvider> {
    serde_json::from_value(module["graphics_profiles"][profile].clone()).ok()
}

// 仮想機器の試験から、同じ OS の実機録音や出力の確認を推定しない。
fn audio_support(
    os: &str,
    arch: &str,
    gnu: bool,
    provider: Option<GraphicsProfileProvider>,
    system_launch: bool,
    captures: bool,
) -> RuntimeProfileSupport {
    let mac = graphics_target_supported(PROFILE_AUDIO_ID, os, arch);
    let linux = (os, arch, gnu) == ("linux", "aarch64", true);
    if !mac && !linux {
        return RuntimeProfileSupport::Unsupported;
    }
    match provider {
        Some(GraphicsProfileProvider::Conformance) => RuntimeProfileSupport::ConformanceVerified,
        Some(GraphicsProfileProvider::System) if mac && system_launch && !captures => {
            RuntimeProfileSupport::RealOsVerified
        }
        _ => RuntimeProfileSupport::NotAudited,
    }
}

fn provider_name(profile: &str, provider: Option<GraphicsProfileProvider>) -> &'static str {
    if graphics_profile_abi(profile).is_some() {
        provider.map_or("unresolved", GraphicsProfileProvider::name)
    } else {
        NATIVE_FIXTURE_PROVIDER
    }
}

pub(crate) fn selection_audit(
    mir: &Path,
    llvm: Option<&Path>,
    execution_target: &str,
    backend: NativeBackend,
) -> Option<Value> {
    let module: Value = serde_json::from_slice(&std::fs::read(mir).ok()?).ok()?;
    let profiles = references(&module)
        .map(|reference| reference.profile)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|profile| {
            let provider = graphics_provider(&module, profile);
            let environment = graphics_profile_abi(profile).map(|_| {
                let os = std::env::consts::OS;
                let arch = std::env::consts::ARCH;
                let support = if NativeAotTarget::host().is_none() || backend != NativeBackend::Llvm
                {
                    RuntimeProfileSupport::Unsupported
                } else if profile == PROFILE_AUDIO_ID {
                    audio_support(
                        os,
                        arch,
                        cfg!(target_env = "gnu"),
                        provider,
                        has_system_graphics_launch(llvm, profile),
                        references(&module).any(|r| r.api == "profile.audio.start_input"),
                    )
                } else if graphics_target_supported(profile, os, arch) {
                    match provider {
                        Some(GraphicsProfileProvider::Conformance) => {
                            RuntimeProfileSupport::ConformanceVerified
                        }
                        Some(GraphicsProfileProvider::System)
                            if has_system_graphics_launch(llvm, profile) =>
                        {
                            RuntimeProfileSupport::RealOsVerified
                        }
                        _ => RuntimeProfileSupport::NotAudited,
                    }
                } else if provider == Some(GraphicsProfileProvider::System)
                    && graphics_desktop_target(
                        profile,
                        std::env::var_os("REML_GUI_RESKIA_BUILD_DIR")
                            .is_some_and(|path| !path.is_empty()),
                    )
                {
                    RuntimeProfileSupport::NotAudited
                } else {
                    RuntimeProfileSupport::Unsupported
                };
                RuntimeProfileEnvironment {
                    os: os.into(),
                    cpu: arch.into(),
                    execution_mode: format!("{}-aot", backend.as_str()),
                    support,
                }
            });
            RuntimeProfileSelection {
                profile: profile.into(),
                provider: provider_name(profile, provider).into(),
                execution_target: execution_target.into(),
                environment,
            }
        })
        .collect::<Vec<_>>();
    audit_event(&profiles)
}

fn has_system_graphics_launch(llvm: Option<&Path>, profile: &str) -> bool {
    let (mask, symbols): (u64, &[&str]) = match profile {
        PROFILE_GPU_ID => (
            GPU_SYSTEM_MASK,
            &[
                SYSTEM_GRAPHICS_LAUNCH_SYMBOL,
                SYSTEM_MEDIA_LAUNCH_SYMBOL,
                SYSTEM_GUI_LAUNCH_SYMBOL,
                SYSTEM_AUDIO_LAUNCH_SYMBOL,
            ],
        ),
        PROFILE_MEDIA_ID => (
            MEDIA_SYSTEM_MASK,
            &[
                SYSTEM_MEDIA_LAUNCH_SYMBOL,
                SYSTEM_GUI_LAUNCH_SYMBOL,
                SYSTEM_AUDIO_LAUNCH_SYMBOL,
            ],
        ),
        PROFILE_GUI_ID => (
            GUI_SYSTEM_MASK,
            &[SYSTEM_GUI_LAUNCH_SYMBOL, SYSTEM_AUDIO_LAUNCH_SYMBOL],
        ),
        PROFILE_AUDIO_ID => (AUDIO_SYSTEM_MASK, &[SYSTEM_AUDIO_LAUNCH_SYMBOL]),
        _ => return false,
    };
    let Some(llvm) = llvm.and_then(|path| std::fs::read_to_string(path).ok()) else {
        return false;
    };
    symbols.iter().any(|symbol| {
        let call = format!("call i64 @{symbol}(i64 ");
        llvm.lines().any(|line| {
            line.split_once(&call)
                .and_then(|(_, arguments)| arguments.split_once(')'))
                .and_then(|(value, _)| value.trim().parse::<u64>().ok())
                .is_some_and(|value| value & mask != 0)
        })
    })
}

#[cfg(test)]
mod graphics_launch_tests {
    use super::*;

    #[test]
    fn audio_reports_only_checked_devices_and_targets() {
        use GraphicsProfileProvider::{Conformance, System};
        use RuntimeProfileSupport::{ConformanceVerified, NotAudited, RealOsVerified, Unsupported};
        let mac = |capture, launch| {
            audio_support("macos", "aarch64", false, Some(System), launch, capture)
        };
        assert_eq!(mac(false, true), RealOsVerified);
        assert_eq!(mac(true, true), NotAudited);
        assert_eq!(mac(false, false), NotAudited);
        let linux = |gnu, p| audio_support("linux", "aarch64", gnu, Some(p), true, false);
        assert_eq!(linux(true, System), NotAudited);
        assert_eq!(linux(true, Conformance), ConformanceVerified);
        assert_eq!(linux(false, Conformance), Unsupported);
        assert_eq!(
            audio_support("windows", "x86_64", false, Some(Conformance), false, false),
            Unsupported
        );
    }

    #[test]
    fn identifies_only_system_profiles_selected_by_a_compatible_launch_abi() {
        let ir = tempfile::NamedTempFile::new().unwrap();
        let launch = |symbol, mask| format!("  %id = call i64 @{symbol}(i64 {mask})");
        let all = GPU_SYSTEM_MASK | MEDIA_SYSTEM_MASK | GUI_SYSTEM_MASK;
        let old = launch("reml_capture_graphics_launch_v1", all);
        let conformance = launch(SYSTEM_GRAPHICS_LAUNCH_SYMBOL, 1);
        let metal = launch(SYSTEM_GRAPHICS_LAUNCH_SYMBOL, all);
        let imageio = launch(SYSTEM_MEDIA_LAUNCH_SYMBOL, MEDIA_SYSTEM_MASK);
        let combined = launch(SYSTEM_MEDIA_LAUNCH_SYMBOL, all);
        let appkit = launch(SYSTEM_GUI_LAUNCH_SYMBOL, GUI_SYSTEM_MASK);
        let combined_appkit = launch(SYSTEM_GUI_LAUNCH_SYMBOL, all);
        for (contents, gpu, gui, media) in [
            (old, false, false, false),
            (conformance, false, false, false),
            (metal, true, false, false),
            (imageio, false, false, true),
            (combined, true, false, true),
            (appkit, false, true, false),
            (combined_appkit, true, true, true),
        ] {
            std::fs::write(ir.path(), contents).unwrap();
            assert_eq!(
                has_system_graphics_launch(Some(ir.path()), PROFILE_GPU_ID),
                gpu
            );
            assert_eq!(
                has_system_graphics_launch(Some(ir.path()), PROFILE_MEDIA_ID),
                media
            );
            assert_eq!(
                has_system_graphics_launch(Some(ir.path()), PROFILE_GUI_ID),
                gui
            );
        }
    }
}

pub(crate) fn audit_event(profiles: &[RuntimeProfileSelection]) -> Option<Value> {
    (!profiles.is_empty()).then(|| {
        json!({
            "event": "execution.runtime_profiles", "profiles": profiles,
        })
    })
}

pub fn read_audit(audit: &[Value]) -> Vec<RuntimeProfileSelection> {
    audit
        .iter()
        .find(|event| event["event"] == "execution.runtime_profiles")
        .and_then(|event| serde_json::from_value(event["profiles"].clone()).ok())
        .unwrap_or_default()
}

pub(super) fn wasm_diagnostics(mir: &Path, target: &str) -> Vec<ExecutionDiagnostic> {
    let Some(module) = std::fs::read(mir)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
    else {
        return Vec::new();
    };
    let debug: Option<MirDebugInfo> = serde_json::from_value(module["debug"].clone()).ok();
    let mut uses = BTreeMap::new();
    // 式IDを逆順に読み、関数の参照と呼び出しの開始位置が同じときは呼び出し全体を採る。
    for reference in references(&module) {
        let span_start = reference.expression["span"]["start"].as_u64();
        uses.entry((reference.function, span_start, reference.api))
            .or_insert(reference);
    }
    uses.into_values()
        .map(|reference| {
            let provider = provider_name(
                reference.profile,
                graphics_provider(&module, reference.profile),
            );
            let mut details = BTreeMap::from([
                ("api".into(), json!(reference.api)),
                ("package".into(), json!(reference.profile)),
                ("provider".into(), json!(provider)),
                ("target".into(), json!(target)),
            ]);
            if graphics_profile_abi(reference.profile).is_some() {
                details.insert("support".into(), json!(RuntimeProfileSupport::Unsupported));
            }
            let mut message = format!(
                "対象 `{target}` では `{}` を利用できません。選択した提供元は `{provider}` です。",
                reference.api,
            );
            if let Some((source, range)) = debug.as_ref().and_then(|debug| {
                let expression_id = reference.expression["id"].as_u64()? as usize;
                let location = debug.locations.iter().find(|location| {
                    location.scope.function == reference.function
                        && location.mir_id == Some(expression_id)
                })?;
                let source = debug
                    .sources
                    .iter()
                    .find(|source| source.id == location.source.file_id)?;
                Some((source, location.source))
            }) {
                details.insert(
                    "source".into(),
                    json!({
                        "file": source.path, "line": range.start_line, "column": range.start_column,
                        "start": range.start, "end": range.end,
                    }),
                );
                message = format!(
                    "{}:{}:{}: {message}",
                    source.path, range.start_line, range.start_column
                );
            }
            ExecutionDiagnostic {
                code: "profile.target.unsupported".into(),
                message,
                stage: Some("feature_preflight".into()),
                details,
            }
        })
        .collect()
}
