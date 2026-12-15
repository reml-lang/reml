//! Runs Clang with the selected C compilation conditions and tracks included files.

use super::{
    resolve_path, BindgenConfig, BindgenError, ClangContext, CompileContext, ManifestVariant,
};
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

pub(super) fn context(
    config: &BindgenConfig,
    config_dir: &Path,
    compilation: Option<&CompileContext>,
) -> Result<ClangContext, BindgenError> {
    let version = checked_output(Command::new("clang").arg("--version"))?;
    let mut flags = compilation.map_or_else(Vec::new, |context| context.driver_options.clone());
    if !flags.iter().any(|argument| argument.starts_with("-std=")) {
        flags.push("-std=c11".into());
    }
    if let Some(target) = &config.target {
        flags.push(format!("--target={target}"));
    }
    if let Some(sysroot) = &config.sysroot {
        flags.extend([
            "-isysroot".into(),
            resolve_path(config_dir, sysroot)
                .to_string_lossy()
                .into_owned(),
        ]);
    }
    for path in &config.include_paths {
        flags.extend([
            "-I".into(),
            resolve_path(config_dir, path)
                .to_string_lossy()
                .into_owned(),
        ]);
    }
    flags.extend(config.defines.iter().map(|define| format!("-D{define}")));
    let target = checked_output(
        Command::new("clang")
            .args(&flags)
            .arg("-print-target-triple"),
    )?;
    Ok(ClangContext {
        version: String::from_utf8_lossy(&version.stdout).trim().into(),
        target: String::from_utf8_lossy(&target.stdout).trim().into(),
        flags,
    })
}

pub(super) fn preprocess(
    header: &Path,
    compiler: &ClangContext,
    dependencies: &mut BTreeSet<PathBuf>,
) -> Result<(String, BTreeSet<PathBuf>), BindgenError> {
    let header = header
        .canonicalize()
        .map_err(|error| BindgenError::ParseFailed(format!("{}: {error}", header.display())))?;
    dependencies.insert(header.clone());
    let output = checked_output(
        Command::new("clang")
            .args(&compiler.flags)
            .args(["-E", "-x", "c"])
            .arg(header),
    )?;
    let marker = Regex::new(r#"^#\s+\d+\s+("(?:[^"\\]|\\.)*")(.*)$"#).expect("Clang の行指示子");
    let mut user_source = false;
    let mut user_headers = BTreeSet::new();
    let mut result = String::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        if let Some(parts) = marker.captures(line) {
            let path = serde_json::from_str::<String>(&parts[1]).unwrap_or_default();
            let physical_path = (!path.starts_with('<'))
                .then(|| PathBuf::from(path).canonicalize().ok())
                .flatten();
            if let Some(path) = physical_path {
                user_source = !parts[2].split_ascii_whitespace().any(|flag| flag == "3");
                if user_source {
                    user_headers.insert(path.clone());
                }
                dependencies.insert(path);
            } else {
                user_source = false;
            }
        } else if user_source {
            result.push_str(line);
            result.push('\n');
        }
    }
    Ok((result, user_headers))
}

#[derive(Clone, Debug, Serialize)]
pub struct Function {
    pub name: String,
    pub declaration: String,
    pub header: PathBuf,
    pub line: Option<u64>,
    pub result: String,
    pub parameters: Vec<(Option<String>, String)>,
    pub variadic: bool,
}

pub(super) struct Declarations {
    pub functions: Vec<Function>,
    pub aliases: BTreeMap<String, String>,
    pub enumerators: BTreeMap<String, EnumDefinition>,
    pub opaque_structs: BTreeSet<String>,
    pub bitfields: BTreeMap<String, Vec<Bitfield>>,
}

#[derive(Clone, Debug, Serialize)]
pub(super) struct Bitfield {
    pub name: String,
    pub c_type: String,
    pub width: u8,
    pub signed: bool,
}

pub(super) struct EnumDefinition {
    pub variants: Vec<ManifestVariant>,
    pub base: &'static str,
}

pub(super) fn declarations(
    header: &Path,
    compiler: &ClangContext,
    user_headers: &BTreeSet<PathBuf>,
) -> Result<Declarations, BindgenError> {
    let output = checked_output(
        Command::new("clang")
            .args(&compiler.flags)
            .args(["-fsyntax-only", "-x", "c", "-Xclang", "-ast-dump=json"])
            .arg(header),
    )?;
    let syntax: Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| BindgenError::ParseFailed(format!("Clang AST JSON: {error}")))?;
    let mut file = None;
    let mut line = None;
    let mut functions = Vec::new();
    let mut aliases = BTreeMap::new();
    let mut enum_candidates = BTreeMap::new();
    let mut opaque_structs = BTreeSet::new();
    let mut complete_structs = BTreeSet::new();
    let mut bitfields = BTreeMap::new();
    let enum_aliases: BTreeMap<_, _> = children(&syntax)
        .filter(|declaration| declaration["kind"] == "TypedefDecl")
        .filter_map(|declaration| {
            let alias = declaration["name"].as_str()?;
            let id = children(declaration)
                .find_map(|ty| (ty["ownedTagDecl"]["kind"] == "EnumDecl")
                    .then(|| ty["ownedTagDecl"]["id"].as_str()).flatten())?;
            Some((id, alias))
        })
        .collect();
    for declaration in children(&syntax) {
        let loc = &declaration["loc"];
        if let Some(path) = loc["expansionLoc"]["file"]
            .as_str()
            .or_else(|| loc["file"].as_str())
        {
            file = PathBuf::from(path).canonicalize().ok();
            line = None;
        }
        line = loc["expansionLoc"]["line"]
            .as_u64()
            .or_else(|| loc["line"].as_u64())
            .or(line);
        match declaration["kind"].as_str() {
            Some("RecordDecl")
                if declaration["tagUsed"] == "struct"
                    && file.as_ref().is_some_and(|path| user_headers.contains(path)) =>
            {
                if let Some(name) = declaration["name"].as_str() {
                    let target = if declaration["completeDefinition"] == true {
                        let fields = children(declaration).filter_map(|field| {
                            if field["kind"] != "FieldDecl" || field["isBitfield"] != true {
                                return None;
                            }
                            let name = field["name"].as_str()?;
                            let c_type = field["type"]["desugaredQualType"].as_str().or_else(|| spelled_type(field))?;
                            let width = u8::try_from(constant_value(field)?).ok()?;
                            let signed = match c_type {
                                "_Bool" => false,
                                "int" | "short" | "long" | "long long" | "signed char" => true,
                                other if other.starts_with("unsigned ") => false,
                                _ => return None,
                            };
                            Some(Bitfield { name: name.into(), c_type: c_type.into(), width, signed })
                        }).collect::<Vec<_>>();
                        if !fields.is_empty() {
                            bitfields.insert(name.to_owned(), fields);
                        }
                        &mut complete_structs
                    } else {
                        &mut opaque_structs
                    };
                    target.insert(name.to_owned());
                }
            }
            Some("TypedefDecl") => {
                if let (Some(name), Some(ty)) =
                    (declaration["name"].as_str(), spelled_type(declaration))
                {
                    aliases.insert(name.to_owned(), ty.to_owned());
                }
            }
            Some("EnumDecl")
                if file
                    .as_ref()
                    .is_some_and(|path| user_headers.contains(path)) =>
            {
                let mut next = 0_i128;
                let mut variants = Vec::new();
                for constant in
                    children(declaration).filter(|child| child["kind"] == "EnumConstantDecl")
                {
                    let Some(name) = constant["name"].as_str() else {
                        continue;
                    };
                    if let Some(value) = constant_value(constant) {
                        next = value;
                    }
                    variants.push(ManifestVariant {
                        name: name.into(),
                        discriminant: next,
                    });
                    next += 1;
                }
                if !variants.is_empty() {
                    let record = declaration["name"].as_str().map(|name| (name, format!("enum {name}")))
                        .or_else(|| enum_aliases.get(declaration["id"].as_str()?).map(|alias| (*alias, (*alias).into())));
                    if let Some((name, spelling)) = record {
                        enum_candidates.insert(name.into(), (spelling, variants));
                    }
                }
            }
            Some("FunctionDecl")
                if file
                    .as_ref()
                    .is_some_and(|path| user_headers.contains(path))
                    && declaration["storageClass"] != "static" =>
            {
                let Some((name, function_type)) =
                    declaration["name"].as_str().zip(spelled_type(declaration))
                else {
                    continue;
                };
                let (result, parameters_type) = function_type.split_once(" (").ok_or_else(|| {
                    BindgenError::ParseFailed(format!(
                        "Clang が返した {name} の型を分解できません: {function_type}"
                    ))
                })?;
                let parameters = children(declaration)
                    .filter(|child| child["kind"] == "ParmVarDecl")
                    .map(|parameter| {
                        Some((
                            parameter["name"].as_str().map(str::to_owned),
                            spelled_type(parameter)?.to_owned(),
                        ))
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| {
                        BindgenError::ParseFailed(format!(
                            "Clang AST に {name} の引数型がありません"
                        ))
                    })?;
                functions.push(Function {
                    name: name.into(),
                    declaration: function_type.into(),
                    header: file.clone().expect("対象ヘッダー"),
                    line,
                    result: if parameters_type.starts_with('*') || function_type.contains("__attribute__((") {
                        // 複合宣言子や明示的な呼出規約を通常の C スカラーへ誤変換しない。
                        function_type.into()
                    } else {
                        result.into()
                    },
                    parameters,
                    variadic: declaration["variadic"].as_bool().unwrap_or(false),
                });
            }
            _ => {}
        }
    }
    let enumerators = enum_bases(header, compiler, enum_candidates)?;
    Ok(Declarations {
        functions,
        aliases,
        enumerators,
        opaque_structs: opaque_structs.difference(&complete_structs).cloned().collect(),
        bitfields,
    })
}

fn enum_bases(
    header: &Path,
    compiler: &ClangContext,
    candidates: BTreeMap<String, (String, Vec<ManifestVariant>)>,
) -> Result<BTreeMap<String, EnumDefinition>, BindgenError> {
    if candidates.is_empty() {
        return Ok(BTreeMap::new());
    }
    const INTEGER_TYPES: &[&str] = &[
        "signed char", "unsigned char", "short", "unsigned short", "int", "unsigned int",
        "long", "unsigned long", "long long", "unsigned long long",
    ];
    let mut source = String::new();
    for (index, (spelling, _)) in candidates.values().enumerate() {
        source.push_str(&format!("const int __reml_bindgen_enum_base_{index} = _Generic(({spelling})0,"));
        for (tag, ty) in INTEGER_TYPES.iter().enumerate() {
            source.push_str(&format!("{ty}: {},", tag + 1));
        }
        source.push_str("default: 0);\n");
    }
    let mut child = Command::new("clang")
        .args(&compiler.flags)
        .arg("-include").arg(header)
        .args(["-x", "c", "-S", "-emit-llvm", "-o", "-", "-"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn()
        .map_err(|error| BindgenError::ParseFailed(format!("列挙基底型の Clang 照合: {error}")))?;
    let written = child.stdin.take().expect("Clang stdin").write_all(source.as_bytes());
    let output = child.wait_with_output()
        .map_err(|error| BindgenError::ParseFailed(format!("列挙基底型の Clang 照合: {error}")))?;
    if !output.status.success() {
        return Err(BindgenError::ParseFailed(String::from_utf8_lossy(&output.stderr).into_owned()));
    }
    written.map_err(|error| BindgenError::ParseFailed(format!("列挙基底型の照合入力: {error}")))?;
    let pattern = Regex::new(r"(?m)^@__reml_bindgen_enum_base_(\d+) = .*\bconstant i32 (\d+)\b")
        .expect("Clang の LLVM 定数");
    let llvm = String::from_utf8_lossy(&output.stdout);
    let bases: BTreeMap<usize, usize> = pattern.captures_iter(&llvm)
        .filter_map(|capture| Some((capture[1].parse().ok()?, capture[2].parse().ok()?)))
        .collect();
    candidates.into_iter().enumerate().map(|(index, (name, (_, variants)))| {
        let base = bases.get(&index).and_then(|tag| INTEGER_TYPES.get(tag.checked_sub(1)?)).copied()
            .ok_or_else(|| BindgenError::ParseFailed(format!("列挙 `{name}` の C 基底型は対象外です")))?;
        Ok((name, EnumDefinition { variants, base }))
    }).collect()
}

fn constant_value(node: &Value) -> Option<i128> {
    if node["kind"] == "ConstantExpr" {
        if let Some(value) = node["value"].as_str().and_then(|value| value.parse().ok()) {
            return Some(value);
        }
    }
    children(node).find_map(constant_value)
}

fn children(node: &Value) -> impl Iterator<Item = &Value> {
    node["inner"].as_array().into_iter().flatten()
}

fn spelled_type(node: &Value) -> Option<&str> {
    node["type"]["qualType"].as_str()
}

fn checked_output(command: &mut Command) -> Result<Output, BindgenError> {
    let output = command
        .output()
        .map_err(|error| BindgenError::ParseFailed(format!("Clang を起動できません: {error}")))?;
    if output.status.success() {
        Ok(output)
    } else {
        Err(BindgenError::ParseFailed(format!(
            "Clang {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim(),
        )))
    }
}
