//! `@link` で指定したライブラリを、対象の OS のリンカの引数に変える。

use std::path::Path;

use reml_contracts::execution::ExecutionDiagnostic;
use reml_llvm_backend::runtime_link::Platform;
use reml_mir::extern_links::{used_extern_links, MirExternLink};
use serde_json::Value;

/// MIR が必要とするリンカの引数。
pub(crate) fn link_arguments(mir: &Path, target: &str) -> Result<Vec<String>, ExecutionDiagnostic> {
    arguments(&used(mir)?, platform(target))
}

/// 共有ライブラリを読み込まないエンジンで、`@link` のある関数を使う入力を拒否する。
pub(crate) fn unsupported_engine(mir: &Path, engine: &str) -> Option<ExecutionDiagnostic> {
    let links = match used(mir) {
        Ok(links) => links,
        Err(diagnostic) => return Some(diagnostic),
    };
    let first = links.first()?;
    let mut diagnostic = diagnostic(
        "execution.engine.unsupported",
        format!(
            "{engine} では `@link` で指定したライブラリを使えません ({})。AOT で実行してください",
            first.name()
        ),
    );
    diagnostic.details.extend([
        ("engine".into(), Value::from(engine)),
        ("feature".into(), "link".into()),
        ("supported_engine".into(), "aot".into()),
    ]);
    Some(diagnostic)
}

fn used(mir: &Path) -> Result<Vec<MirExternLink>, ExecutionDiagnostic> {
    // MIR が読めない場合は、後の段階がその理由を報告する。
    let Ok(mir) = std::fs::read(mir) else {
        return Ok(Vec::new());
    };
    used_extern_links(&mir).map_err(|error| diagnostic("ffi.link.invalid", error))
}

fn arguments(
    links: &[MirExternLink],
    platform: Platform,
) -> Result<Vec<String>, ExecutionDiagnostic> {
    let mut arguments = Vec::new();
    for link in links {
        let Some(link_arguments) = link.linker_arguments(platform.label()) else {
            return Err(diagnostic(
                "ffi.link.framework_unsupported",
                format!(
                    "フレームワーク `{}` は macOS でだけ使えます（対象: {}）。\
                     `extern` に `@cfg(target_os: \"macos\")` を付けてください",
                    link.name(),
                    platform.label()
                ),
            ));
        };
        arguments.extend(link_arguments);
    }
    Ok(arguments)
}

fn platform(target: &str) -> Platform {
    if target.contains("windows") {
        Platform::Windows
    } else if target.contains("linux") {
        Platform::Linux
    } else if target.contains("darwin") || target.contains("macos") {
        Platform::MacOS
    } else {
        Platform::detect()
    }
}

fn diagnostic(code: &str, message: String) -> ExecutionDiagnostic {
    ExecutionDiagnostic {
        code: code.into(),
        message,
        stage: Some("feature_preflight".into()),
        details: Default::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_platform_has_its_own_arguments() {
        let library = MirExternLink::Library("objc".into());
        let framework = MirExternLink::Framework("Foundation".into());
        for (target, expected) in [
            ("arm64-apple-darwin", "-lobjc"),
            ("x86_64-unknown-linux-gnu", "-lobjc"),
            ("x86_64-pc-windows-msvc", "objc.lib"),
        ] {
            let platform = platform(target);
            assert_eq!(
                arguments(std::slice::from_ref(&library), platform).unwrap(),
                [expected]
            );
            let result = arguments(&[framework.clone(), library.clone()], platform);
            if platform == Platform::MacOS {
                assert_eq!(result.unwrap(), ["-framework", "Foundation", "-lobjc"]);
            } else {
                assert_eq!(result.unwrap_err().code, "ffi.link.framework_unsupported");
            }
        }
    }

    #[test]
    fn engines_without_native_linking_reject_used_links() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let module = |name: &str| {
            serde_json::json!({
                "externs": [{"name": "f", "links": [{"library": "z"}]}],
                "functions": [{"exprs": [{"kind": {"kind": "call", "extern_binding": name}}]}]
            })
            .to_string()
        };
        std::fs::write(file.path(), module("f")).unwrap();
        let rejected = unsupported_engine(file.path(), "orc").unwrap();
        assert_eq!(rejected.details["feature"], "link");
        std::fs::write(file.path(), module("other")).unwrap();
        assert!(unsupported_engine(file.path(), "orc").is_none());
    }
}
