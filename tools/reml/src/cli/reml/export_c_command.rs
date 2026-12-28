//! Exports fixed-width Reml functions with a C status-returning interface.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;
use std::process::Command;

use reml_mir::c_scalar::CScalarType;
use reml_runtime_core::config::decode_manifest;
use serde_json::Value;

use reml_execution::compile_run::CompileRunToolchain;

pub(super) fn run(args: &[String]) {
    if matches!(args, [help] if help == "--help" || help == "-h") {
        println!("使用法 reml export-c <プロジェクト> --output-dir <出力ディレクトリ>");
        return;
    }
    let [root, flag, output] = args else {
        super::fail("使用法 reml export-c <プロジェクト> --output-dir <出力ディレクトリ>".into());
    };
    if flag != "--output-dir" {
        super::fail("ffi.export.config_invalid: --output-dir が必要です".into());
    }
    if let Err(error) = export(Path::new(root), Path::new(output)) {
        super::fail(format!("ffi.export.failed: {error}"));
    }
}

struct Export {
    symbol: String,
    function: String,
    input: Vec<String>,
    output: Option<String>,
}

fn export(root: &Path, output: &Path) -> Result<(), String> {
    if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        return Err("C 用静的ライブラリの初回対象は macOS arm64 です".into());
    }
    let project = reml_execution::project::load_project_build_context(root)?;
    let manifest_path = project.root.join("reml.toml");
    let manifest = std::fs::read_to_string(&manifest_path).map_err(|error| error.to_string())?;
    let ffi = decode_manifest(&manifest, &manifest_path)
        .map_err(|error| error.message)?
        .ffi
        .filter(|ffi| !ffi.exports.is_empty())
        .ok_or("[ffi.exports] に公開関数を指定してください")?;
    let tools = CompileRunToolchain::discover()?;
    let work = tempfile::Builder::new()
        .prefix("reml-c-export-")
        .tempdir()
        .map_err(|error| error.to_string())?;
    let mir = work.path().join("module.mir.json");
    let ir = work.path().join("module.ll");
    let code = work.path().join("module.o");
    let bridge = work.path().join("bridge.c");
    let bridge_object = work.path().join("bridge.o");
    let header_file = work.path().join("reml_exports.h");
    let archive = work.path().join("libreml_exports.a");
    checked(
        Command::new(&tools.frontend)
            .args(["--output", "json", "--emit-mir"])
            .arg(&mir)
            .arg(&project.root),
    )?;
    let mir_bytes = std::fs::read(&mir).map_err(|error| error.to_string())?;
    let mir_data: Value = serde_json::from_slice(&mir_bytes).map_err(|error| error.to_string())?;
    let links = reml_mir::extern_links::used_extern_links(&mir_bytes)?
        .iter()
        .filter_map(|link| link.linker_arguments("macos"))
        .flatten()
        .collect::<Vec<_>>();
    let exports = select_exports(&mir_data, &ffi.exports)?;
    let (header, implementation) = render(&exports);
    std::fs::write(&header_file, header).map_err(|error| error.to_string())?;
    std::fs::write(&bridge, implementation).map_err(|error| error.to_string())?;
    checked(
        Command::new(&tools.backend)
            .arg("--mir")
            .arg(&mir)
            .args(["--target", "arm64-apple-darwin", "--emit-llvm"])
            .arg(&ir),
    )?;
    checked(
        Command::new(&tools.llc)
            .args([
                "-filetype=obj",
                "-relocation-model=pic",
                "-mtriple=arm64-apple-macosx11.0.0",
            ])
            .arg(&ir)
            .arg("-o")
            .arg(&code),
    )?;
    checked(
        Command::new(&tools.linker)
            .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-c"])
            .arg(&bridge)
            .arg("-o")
            .arg(&bridge_object),
    )?;
    checked(
        Command::new("xcrun")
            .args(["libtool", "-static", "-o"])
            .arg(&archive)
            .arg(&code)
            .arg(&bridge_object)
            .arg(&tools.runtime_rust)
            .args(ffi.objects.iter().map(|object| project.root.join(object))),
    )?;
    std::fs::create_dir_all(output).map_err(|error| error.to_string())?;
    let publish = tempfile::Builder::new()
        .prefix(".reml-exports-")
        .tempdir_in(output)
        .map_err(|error| error.to_string())?;
    for artifact in [header_file, archive] {
        let name = artifact.file_name().expect("生成したファイル名");
        let staged = publish.path().join(name);
        std::fs::copy(&artifact, &staged).map_err(|error| error.to_string())?;
        std::fs::rename(staged, output.join(name)).map_err(|error| error.to_string())?;
    }
    if !links.is_empty() {
        // 静的ライブラリには、依存するライブラリの指定を残せない。
        println!("`@link` により、利用側のリンクに追加する引数: {}", links.join(" "));
    }
    Ok(())
}

fn select_exports(mir: &Value, exports: &BTreeMap<String, String>) -> Result<Vec<Export>, String> {
    let functions = mir["functions"]
        .as_array()
        .ok_or("MIR に関数一覧がありません")?;
    let names = functions
        .iter()
        .filter_map(|function| function["name"].as_str())
        .collect::<Vec<_>>();
    if names.contains(&"main") {
        return Err("C ライブラリ用モジュールには main を宣言できません".into());
    }
    if names.contains(&"__reml_module_init") {
        return Err("C ライブラリでは、初期化が必要なモジュール変数を使えません".into());
    }
    exports
        .iter()
        .map(|(symbol, name)| {
            if !c_identifier(symbol)
                || !c_identifier(name)
                || names.contains(&symbol.as_str())
                || matches!(
                    symbol.as_str(),
                    "reml_export_initialize" | "reml_export_shutdown"
                )
            {
                return Err(format!(
                    "C 公開名または Reml 関数名が不正です ({symbol}, {name})"
                ));
            }
            let function = functions
                .iter()
                .find(|function| function["name"] == name.as_str() && function["is_public"] == true)
                .ok_or_else(|| format!("公開関数 `{name}` がありません"))?;
            let parameter_type = |ty: &Value| {
                ty.as_str()
                    .and_then(CScalarType::from_type_token)
                    .filter(|ty| ty.ffi_descriptor_tag().is_some())
                    .map(c_scalar_type)
                    .ok_or_else(|| format!("`{name}` の C ABI 型を確定できません ({ty})"))
            };
            let input = function["params"]
                .as_array()
                .ok_or("MIR に引数一覧がありません")?
                .iter()
                .map(|parameter| parameter_type(&parameter["ty"]))
                .collect::<Result<Vec<_>, _>>()?;
            let ret = &function["return_type"];
            let output = (!matches!(ret.as_str(), Some("()" | "Unit" | "unit")))
                .then(|| parameter_type(ret))
                .transpose()?;
            Ok(Export {
                symbol: symbol.clone(),
                function: name.clone(),
                input,
                output,
            })
        })
        .collect()
}

fn c_identifier(name: &str) -> bool {
    let mut chars = name.bytes();
    chars
        .next()
        .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == b'_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == b'_')
}

fn c_scalar_type(ty: CScalarType) -> String {
    match ty {
        CScalarType::Integer(value) => {
            format!("{}int{}_t", if value.signed { "" } else { "u" }, value.bits)
        }
        CScalarType::Bool => "bool".into(),
        CScalarType::Float32 => "float".into(),
        CScalarType::Float64 => "double".into(),
    }
}

fn render(exports: &[Export]) -> (String, String) {
    let mut header = String::from(concat!(
        "#ifndef REML_EXPORTS_H\n#define REML_EXPORTS_H\n#include <stdbool.h>\n#include <stdint.h>\n",
        "#ifdef __cplusplus\nextern \"C\" {\n#endif\n",
        "enum reml_export_status { REML_EXPORT_OK, REML_EXPORT_PANIC, REML_EXPORT_INVALID };\n",
        "enum reml_export_status reml_export_initialize(void);\n",
        "void reml_export_shutdown(void);\n",
    ));
    let mut bridge = String::from(concat!(
        "#include \"reml_exports.h\"\n#include <stddef.h>\n",
        "extern uint64_t reml_panic_generation(void);\n",
        "extern bool reml_c_export_clear_panic_v1(void);\n",
        "extern void *reml_effect_stack_swap_stack_base_v1(void *);\n",
        "static _Thread_local bool ready;\n",
        "enum reml_export_status reml_export_initialize(void) {\n",
        "  if (reml_panic_generation()) return REML_EXPORT_PANIC;\n",
        "  ready = true;\n",
        "  return REML_EXPORT_OK;\n}\n",
        "void reml_export_shutdown(void) { ready = false; }\n",
    ));
    for export in exports {
        let function = &export.function;
        let mut parameters = export
            .input
            .iter()
            .enumerate()
            .map(|(index, ty)| format!("{ty} arg{index}"))
            .collect::<Vec<_>>();
        let internal = parameters.join(", ");
        let return_type = export.output.as_deref().unwrap_or("void *");
        let internal = if internal.is_empty() {
            "void"
        } else {
            &internal
        };
        writeln!(bridge, "extern {return_type} {function}({internal});").expect("String");
        if let Some(ty) = &export.output {
            parameters.push(format!("{ty} *out"));
        }
        let parameters = if parameters.is_empty() {
            "void".into()
        } else {
            parameters.join(", ")
        };
        let declaration = format!("enum reml_export_status {}({parameters})", export.symbol);
        writeln!(header, "{declaration};").expect("String");
        writeln!(bridge, "{declaration} {{").expect("String");
        bridge.push_str("  if (!ready) return REML_EXPORT_INVALID;\n");
        bridge.push_str("  if (reml_panic_generation()) return REML_EXPORT_PANIC;\n");
        if export.output.is_some() {
            bridge.push_str("  if (!out) return REML_EXPORT_INVALID;\n");
        }
        bridge.push_str("  char stack_boundary;\n  void *previous_stack = reml_effect_stack_swap_stack_base_v1(&stack_boundary);\n");
        let forwarded = (0..export.input.len())
            .map(|index| format!("arg{index}"))
            .collect::<Vec<_>>()
            .join(", ");
        if let Some(ty) = &export.output {
            writeln!(bridge, "  {ty} result = {function}({forwarded});").expect("String");
        } else {
            writeln!(bridge, "  (void){function}({forwarded});").expect("String");
        }
        bridge.push_str("  (void)reml_effect_stack_swap_stack_base_v1(previous_stack);\n");
        bridge.push_str("  if (reml_c_export_clear_panic_v1()) return REML_EXPORT_PANIC;\n");
        if export.output.is_some() {
            bridge.push_str("  *out = result;\n");
        }
        bridge.push_str("  return REML_EXPORT_OK;\n}\n");
    }
    header.push_str("#ifdef __cplusplus\n}\n#endif\n#endif\n");
    (header, bridge)
}

fn checked(command: &mut Command) -> Result<(), String> {
    let output = command
        .output()
        .map_err(|error| format!("{:?}: {error}", command.get_program()))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{:?} {}\n{}\n{}",
            command.get_program(),
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        ))
    }
}
