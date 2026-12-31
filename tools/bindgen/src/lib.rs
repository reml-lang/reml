use regex::Regex;
use reml_mir::c_scalar::{CIntegerType, C_SCALAR_ALIASES, C_TYPES_NAMESPACE};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

mod clang;
mod bitfields;
pub use clang::Function as CDeclaration;

/// bindgen の設定ファイルから読み込む設定値。
#[derive(Debug, Deserialize, Clone, Default)]
pub struct BindgenConfig {
    pub headers: Vec<String>,
    #[serde(default)]
    pub include_paths: Vec<String>,
    pub compile_commands: Option<String>,
    pub target: Option<String>,
    pub sysroot: Option<String>,
    #[serde(default)]
    pub defines: Vec<String>,
    pub output: String,
    pub manifest: String,
    #[serde(default)]
    pub exclude: Vec<String>,
    #[serde(default)]
    pub borrowed_structs: BTreeMap<String, BTreeSet<String>>,
    #[serde(default)]
    pub buffers: BTreeMap<String, BufferBinding>,
    pub accessor_output: Option<String>,
    #[serde(default)]
    pub bitfield_accessors: BTreeMap<String, BTreeSet<String>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct BufferBinding {
    pub parameter: String,
    pub length: String,
    pub kind: BufferKind,
    #[serde(default)]
    pub empty: EmptyBuffer,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BufferKind {
    ReadOnlySlice,
    OutputBytes,
}

#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EmptyBuffer {
    Null,
    NonNull,
    #[default]
    Reject,
}

impl EmptyBuffer {
    fn source(self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::NonNull => "non_null",
            Self::Reject => "reject",
        }
    }
}

impl BindgenConfig {
    fn apply_overrides(&mut self, cli: &CliOptions) {
        self.headers.extend(cli.headers.clone());
        self.include_paths.extend(cli.include_paths.clone());
        self.defines.extend(cli.defines.clone());
        self.exclude.extend(cli.exclude.clone());

        if let Some(value) = &cli.compile_commands {
            self.compile_commands = Some(value.clone());
        }
        if let Some(value) = &cli.target {
            self.target = Some(value.clone());
        }
        if let Some(value) = &cli.sysroot {
            self.sysroot = Some(value.clone());
        }
        if let Some(value) = &cli.output {
            self.output = value.clone();
        }
        if let Some(value) = &cli.manifest {
            self.manifest = value.clone();
        }
    }
}

/// CLI から渡される上書き用のオプション。
#[derive(Debug, Default, Clone)]
pub struct CliOptions {
    pub config_path: Option<PathBuf>,
    pub headers: Vec<String>,
    pub include_paths: Vec<String>,
    pub compile_commands: Option<String>,
    pub target: Option<String>,
    pub sysroot: Option<String>,
    pub defines: Vec<String>,
    pub output: Option<String>,
    pub manifest: Option<String>,
    pub exclude: Vec<String>,
}

/// 診断ログの 1 エントリ。
#[derive(Debug, Serialize, Clone)]
pub struct DiagnosticEntry {
    pub code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub c_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// 生成結果のマニフェスト情報。
#[derive(Debug, Serialize)]
pub struct Manifest {
    pub version: String,
    pub headers: Vec<String>,
    pub generated: String,
    pub input_hash: String,
    pub compile_context: Option<CompileContext>,
    pub compiler: ClangContext,
    pub dependencies: Vec<String>,
    pub buffers: BTreeMap<String, BufferBinding>,
    pub declarations: Vec<CDeclaration>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accessor_output: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    bitfield_accessors: BTreeMap<String, Vec<clang::Bitfield>>,
    pub types: Vec<ManifestType>,
    pub aggregates: Vec<ManifestAggregate>,
    pub diagnostics: Vec<DiagnosticEntry>,
}

#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct CompileContext {
    pub command_file: String,
    pub include_paths: Vec<String>,
    pub defines: Vec<String>,
    pub language_mode: Option<String>,
    pub driver_options: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct ClangContext {
    pub version: String,
    pub target: String,
    pub flags: Vec<String>,
}

#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct ManifestAggregate {
    pub name: String,
    pub kind: String,
    pub repr: String,
    pub fields: Vec<ManifestField>,
    pub variants: Vec<ManifestVariant>,
}

#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct ManifestField {
    pub name: String,
    pub c_type: String,
    pub reml_type: String,
    pub order: usize,
}

#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct ManifestVariant {
    pub name: String,
    pub discriminant: i128,
}

/// マニフェストに載せる型情報。
#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct ManifestType {
    pub c: String,
    pub resolved_c: String,
    pub reml: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qualifiers: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pointer_qualifiers: Vec<Vec<String>>,
}

/// bindgen 実行の戻り値。
#[derive(Debug)]
pub struct RunResult {
    pub output_path: PathBuf,
    pub manifest_path: PathBuf,
    pub diagnostics: Vec<DiagnosticEntry>,
    pub manifest: Manifest,
}

/// bindgen 実行時のエラー。
#[derive(Debug, Error)]
pub enum BindgenError {
    #[error("設定ファイルが不正です: {0}")]
    ConfigInvalid(String),
    #[error("ヘッダ解析に失敗しました: {0}")]
    ParseFailed(String),
    #[error("未対応の C 宣言があります")]
    UnsupportedDeclarations(Vec<DiagnosticEntry>),
    #[error("生成に失敗しました: {0}")]
    GenerateFailed(String),
}

/// 設定ファイルを読み込み、必須項目を検証する。
pub fn load_config(config_path: &Path) -> Result<BindgenConfig, BindgenError> {
    let content = fs::read_to_string(config_path)
        .map_err(|err| BindgenError::ConfigInvalid(err.to_string()))?;
    let config: BindgenConfig =
        toml::from_str(&content).map_err(|err| BindgenError::ConfigInvalid(err.to_string()))?;

    if config.headers.is_empty() {
        return Err(BindgenError::ConfigInvalid("headers が空です".to_string()));
    }
    if config.output.trim().is_empty() {
        return Err(BindgenError::ConfigInvalid("output が空です".to_string()));
    }
    if config.manifest.trim().is_empty() {
        return Err(BindgenError::ConfigInvalid("manifest が空です".to_string()));
    }

    Ok(config)
}

/// 設定と CLI の上書きを反映して bindgen を実行する。
pub fn run_bindgen(config_path: &Path, cli: &CliOptions) -> Result<RunResult, BindgenError> {
    let mut config = load_config(config_path)?;
    config.apply_overrides(cli);

    if config.headers.is_empty() {
        return Err(BindgenError::ConfigInvalid("headers が空です".to_string()));
    }
    if config.output.trim().is_empty() {
        return Err(BindgenError::ConfigInvalid("output が空です".to_string()));
    }
    if config.manifest.trim().is_empty() {
        return Err(BindgenError::ConfigInvalid("manifest が空です".to_string()));
    }

    let config_dir = config_path.parent().unwrap_or_else(|| Path::new("."));
    let output_path = resolve_path(config_dir, &config.output);
    let manifest_path = resolve_path(config_dir, &config.manifest);
    let header_paths = resolve_paths(config_dir, &config.headers);

    let compile_context = load_compile_context(&config, config_dir, &header_paths)?;
    let compiler = clang::context(&config, config_dir, compile_context.as_ref())?;
    let plain_char = compiler.flags.iter().rev().find_map(|flag| match flag.as_str() {
        "-fsigned-char" | "-fno-unsigned-char" => Some("signed char"),
        "-funsigned-char" | "-fno-signed-char" => Some("unsigned char"),
        _ => None,
    });
    let mut dependencies = BTreeSet::new();

    let exclude_patterns = compile_excludes(&config.exclude);

    let mut diagnostics = Vec::new();
    let mut functions = Vec::new();
    let mut source_declarations = Vec::new();
    let mut aggregates = Vec::new();
    let mut types = Vec::new();
    let mut types_seen = BTreeSet::new();
    let mut discovered_bitfields = BTreeMap::new();

    for header in &header_paths {
        let (content, user_headers) = clang::preprocess(header, &compiler, &mut dependencies)?;
        let declarations = clang::declarations(header, &compiler, &user_headers)?;
        source_declarations.extend(
            declarations
                .functions
                .iter()
                .filter(|declaration| {
                    !exclude_patterns
                        .iter()
                        .any(|pattern| pattern.is_match(&declaration.name))
                })
                .cloned(),
        );
        let (mut header_aggregates, mut aggregate_names) =
            parse_aggregates(&content, Some(&declarations.enumerators), Some(&config.bitfield_accessors), plain_char, &mut diagnostics)?;
        discovered_bitfields.extend(declarations.bitfields);
        for tag in &declarations.opaque_structs {
            let name = opaque_name(tag);
            if aggregate_names.values().any(|existing| existing == &name) {
                return Err(BindgenError::ConfigInvalid(format!("C 不透明型 `{tag}` の名前が衝突しています ({name})")));
            }
            aggregate_names.insert(tag.clone(), name.clone());
            aggregate_names.insert(format!("struct {tag}"), name.clone());
            for (alias, spelling) in &declarations.aliases {
                if spelling == &format!("struct {tag}") {
                    aggregate_names.insert(alias.clone(), name.clone());
                }
            }
            header_aggregates.push(ManifestAggregate {
                name, kind: "opaque".into(), repr: "C/incomplete-struct".into(),
                fields: Vec::new(), variants: Vec::new(),
            });
        }
        let parsed = ParsedHeader {
            functions: parse_clang_functions(
                declarations.functions,
                &declarations.aliases,
                &aggregate_names,
                plain_char,
                &exclude_patterns,
                &mut diagnostics,
            ),
            aggregates: header_aggregates,
        };
        aggregates.extend(parsed.aggregates.clone());
        merge_parsed_functions(parsed, &mut functions, &mut types, &mut types_seen);
    }
    let input_hash =
        calculate_input_hash(&config, &dependencies, compile_context.as_ref(), &compiler)?;

    let module_name = infer_module_name(&output_path);
    if diagnostics.iter().any(|entry| {
        matches!(
            entry.code.as_str(),
            "ffi.bindgen.unsupported_aggregate" | "ffi.bindgen.unresolved_symbol"
        )
    }) {
        return Err(BindgenError::UnsupportedDeclarations(diagnostics));
    }
    validate_struct_borrows(&config.borrowed_structs, &aggregates, &functions)?;
    validate_buffers(&config.buffers, &config.borrowed_structs, &functions)?;
    let (bitfields, accessor_path) = bitfields::select(&config, config_dir, &discovered_bitfields)?;
    let mut reml_source = render_reml(
        &module_name,
        &aggregates,
        &functions,
        &config.borrowed_structs,
        &config.buffers,
        &source_declarations,
    );
    if let Some(path) = &accessor_path {
        let mut c_source = bitfields::c_prelude(&header_paths)?;
        bitfields::render(&bitfields, &aggregates, &mut reml_source, &mut c_source)?;
        write_file(path, &c_source, &mut diagnostics)?;
    }

    let manifest_diagnostics = diagnostics.clone();
    write_file(&output_path, &reml_source, &mut diagnostics)?;

    let manifest = Manifest {
        version: "0.2".to_string(),
        headers: header_paths
            .iter()
            .map(|path| path.to_string_lossy().to_string())
            .collect(),
        generated: output_path.to_string_lossy().to_string(),
        input_hash: input_hash.clone(),
        compile_context,
        compiler,
        dependencies: dependencies
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect(),
        buffers: config.buffers,
        declarations: source_declarations,
        accessor_output: accessor_path.map(|path| path.to_string_lossy().into_owned()),
        bitfield_accessors: bitfields,
        types,
        aggregates,
        diagnostics: manifest_diagnostics,
    };

    let manifest_json = serde_json::to_string_pretty(&manifest)
        .map_err(|err| BindgenError::GenerateFailed(err.to_string()))?;
    write_file(&manifest_path, &manifest_json, &mut diagnostics)?;

    Ok(RunResult {
        output_path,
        manifest_path,
        diagnostics,
        manifest,
    })
}

fn merge_parsed_functions(
    parsed: ParsedHeader,
    functions: &mut Vec<ParsedFunction>,
    types: &mut Vec<ManifestType>,
    types_seen: &mut BTreeSet<(String, String, Option<Vec<String>>)>,
) {
    for func in parsed.functions {
        for ty in &func.types {
            if types_seen.insert((ty.c.clone(), ty.reml.clone(), ty.qualifiers.clone())) {
                types.push(ty.clone());
            }
        }
        functions.push(func);
    }
}

fn resolve_path(base: &Path, value: &str) -> PathBuf {
    let path = Path::new(value);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

fn resolve_paths(base: &Path, values: &[String]) -> Vec<PathBuf> {
    values
        .iter()
        .map(|value| resolve_path(base, value))
        .collect()
}

#[derive(Debug, Deserialize)]
struct CompileCommandEntry {
    directory: String,
    file: String,
    #[serde(default)]
    arguments: Vec<String>,
    command: Option<String>,
}

fn load_compile_context(
    config: &BindgenConfig,
    config_dir: &Path,
    header_paths: &[PathBuf],
) -> Result<Option<CompileContext>, BindgenError> {
    let Some(value) = &config.compile_commands else {
        return Ok(None);
    };
    let path = resolve_path(config_dir, value);
    let bytes = fs::read(&path).map_err(|error| {
        BindgenError::ConfigInvalid(format!("compile_commands {}: {error}", path.display()))
    })?;
    let mut entries: Vec<CompileCommandEntry> = serde_json::from_slice(&bytes)
        .map_err(|error| BindgenError::ConfigInvalid(format!("compile_commands JSON: {error}")))?;
    entries.sort_by(|left, right| {
        (left.file.as_str(), left.directory.as_str())
            .cmp(&(right.file.as_str(), right.directory.as_str()))
    });
    let selected = entries
        .iter()
        .find(|entry| {
            let file = resolve_path(Path::new(&entry.directory), &entry.file);
            header_paths.iter().any(|header| same_path(&file, header))
        })
        .or_else(|| (entries.len() == 1).then(|| &entries[0]))
        .ok_or_else(|| {
            BindgenError::ConfigInvalid(
                "compile_commands に対象headerと一致するtranslation unitがありません".to_string(),
            )
        })?;
    let args = if selected.arguments.is_empty() {
        split_compile_command(selected.command.as_deref().unwrap_or_default())?
    } else {
        selected.arguments.clone()
    };
    let mut include_paths = Vec::new();
    let mut defines = Vec::new();
    let mut language_mode = None;
    let mut driver_options = Vec::new();
    let directory = Path::new(&selected.directory);
    let absolute = |arg: &str| resolve_path(directory, arg).to_string_lossy().into_owned();
    let mut index = 1;
    while index < args.len() {
        let arg = &args[index];
        let pair = |flag: &str| {
            args.get(index + 1).ok_or_else(|| {
                BindgenError::ConfigInvalid(format!(
                    "compile_commands の `{flag}` に値がありません"
                ))
            })
        };
        if matches!(
            arg.as_str(),
            "-I" | "-isystem" | "-iquote" | "-idirafter" | "-isysroot" | "--sysroot"
        ) {
            let path = absolute(pair(arg)?);
            if arg == "-I" {
                include_paths.push(path.clone());
            }
            driver_options.extend([arg.clone(), path]);
            index += 1;
        } else if let Some(value) = arg.strip_prefix("-I") {
            if !value.is_empty() {
                let path = absolute(value);
                include_paths.push(path.clone());
                driver_options.extend(["-I".into(), path]);
            }
        } else if matches!(
            arg.as_str(),
            "-D" | "-U" | "-target" | "--target" | "-arch" | "-include" | "-imacros"
        ) {
            let value = pair(arg)?;
            if arg == "-D" {
                defines.push(value.clone());
            }
            let value = if matches!(arg.as_str(), "-include" | "-imacros")
                && directory.join(value).is_file()
            {
                absolute(value)
            } else {
                value.clone()
            };
            driver_options.extend([arg.clone(), value]);
            index += 1;
        } else if let Some(value) = arg.strip_prefix("-D") {
            if !value.is_empty() {
                defines.push(value.to_string());
                driver_options.push(arg.clone());
            }
        } else if let Some(value) = arg.strip_prefix("--sysroot=") {
            driver_options.push(format!("--sysroot={}", absolute(value)));
        } else if arg.starts_with("-fpack-struct") {
            return Err(BindgenError::ConfigInvalid(format!(
                "C 構造体の自然配置を変更するコンパイラオプションには対応していません ({arg})"
            )));
        } else if let Some(value) = arg.strip_prefix("-std=") {
            language_mode = Some(value.to_string());
            driver_options.push(arg.clone());
        } else if [
            "--target=",
            "-U",
            "-mabi=",
            "-march=",
            "-mcpu=",
            "-mmacosx-version-min=",
        ]
        .iter()
        .any(|prefix| arg.starts_with(prefix))
            || matches!(
                arg.as_str(),
                "-m32" | "-m64" | "-fshort-enums" | "-fno-short-enums"
                    | "-fsigned-char" | "-funsigned-char" | "-fno-signed-char" | "-fno-unsigned-char"
            )
        {
            driver_options.push(arg.clone());
        }
        index += 1;
    }
    Ok(Some(CompileContext {
        command_file: path.to_string_lossy().into_owned(),
        include_paths,
        defines,
        language_mode,
        driver_options,
    }))
}

fn split_compile_command(command: &str) -> Result<Vec<String>, BindgenError> {
    let mut args = Vec::new();
    let mut argument = String::new();
    let mut quote = None;
    let mut escaped = false;
    let mut started = false;
    for ch in command.chars() {
        if escaped {
            argument.push(ch);
            escaped = false;
        } else if ch == '\\' && quote != Some('\'') {
            escaped = true;
            started = true;
        } else if quote == Some(ch) {
            quote = None;
        } else if let Some(_) = quote {
            argument.push(ch);
        } else if matches!(ch, '\'' | '"') {
            quote = Some(ch);
            started = true;
        } else if ch.is_whitespace() {
            if started {
                args.push(std::mem::take(&mut argument));
                started = false;
            }
        } else {
            argument.push(ch);
            started = true;
        }
    }
    if escaped || quote.is_some() {
        return Err(BindgenError::ConfigInvalid(
            "compile_commands の引用符が閉じていません".into(),
        ));
    }
    if started {
        args.push(argument);
    }
    Ok(args)
}

fn same_path(left: &Path, right: &Path) -> bool {
    match (left.canonicalize(), right.canonicalize()) {
        (Ok(left), Ok(right)) => left == right,
        _ => left == right,
    }
}

fn calculate_input_hash(
    config: &BindgenConfig,
    header_paths: &BTreeSet<PathBuf>,
    compile_context: Option<&CompileContext>,
    compiler: &ClangContext,
) -> Result<String, BindgenError> {
    let mut hasher = Sha256::new();
    hasher.update(env!("CARGO_PKG_VERSION").as_bytes());
    hasher.update(b"\n");
    for header in header_paths {
        hasher.update(header.to_string_lossy().as_bytes());
        hasher.update(b"\n");
        let content =
            fs::read(header).map_err(|error| BindgenError::ParseFailed(error.to_string()))?;
        hasher.update(&content);
        hasher.update(b"\n");
    }
    for include in &config.include_paths {
        hasher.update(include.as_bytes());
        hasher.update(b"\n");
    }
    if let Some(commands) = &config.compile_commands {
        hasher.update(commands.as_bytes());
        hasher.update(b"\n");
    }
    if let Some(context) = compile_context {
        let encoded = serde_json::to_vec(context)
            .map_err(|error| BindgenError::ConfigInvalid(error.to_string()))?;
        hasher.update(encoded);
        hasher.update(b"\n");
    }
    for define in &config.defines {
        hasher.update(define.as_bytes());
        hasher.update(b"\n");
    }
    for exclude in &config.exclude {
        hasher.update(exclude.as_bytes());
        hasher.update(b"\n");
    }
    hasher.update(
        serde_json::to_vec(compiler)
            .map_err(|error| BindgenError::ConfigInvalid(error.to_string()))?,
    );
    hasher.update(
        serde_json::to_vec(&config.borrowed_structs)
            .map_err(|error| BindgenError::ConfigInvalid(error.to_string()))?,
    );
    hasher.update(
        serde_json::to_vec(&config.buffers)
            .map_err(|error| BindgenError::ConfigInvalid(error.to_string()))?,
    );
    hasher.update(
        serde_json::to_vec(&(&config.accessor_output, &config.bitfield_accessors))
            .map_err(|error| BindgenError::ConfigInvalid(error.to_string()))?,
    );
    let digest = hasher.finalize();
    let mut hex = String::new();
    for byte in digest.iter().take(8) {
        hex.push_str(&format!("{:02x}", byte));
    }
    Ok(hex)
}

fn compile_excludes(excludes: &[String]) -> Vec<Regex> {
    excludes
        .iter()
        .filter_map(|pattern| Regex::new(pattern).ok())
        .collect()
}

fn opaque_name(tag: &str) -> String {
    tag.split('_').filter(|word| !word.is_empty()).map(|word| {
        let mut chars = word.chars();
        let first = chars.next().expect("空でない C 識別子");
        first.to_uppercase().chain(chars).collect::<String>()
    }).collect()
}

#[derive(Debug)]
struct ParsedHeader {
    functions: Vec<ParsedFunction>,
    aggregates: Vec<ManifestAggregate>,
}

#[derive(Debug, Clone)]
struct ParsedFunction {
    name: String,
    params: Vec<ParsedParam>,
    return_type: ParsedType,
    types: Vec<ManifestType>,
    variadic: bool,
}

#[derive(Debug, Clone)]
struct ParsedParam {
    name: Option<String>,
    ty: ParsedType,
}

#[derive(Debug, Clone)]
struct ParsedType {
    c_type: String,
    resolved_c: String,
    reml: String,
    manifest: String,
    qualifiers: Vec<String>,
}

fn parse_clang_functions(
    declarations: Vec<clang::Function>,
    aliases: &BTreeMap<String, String>,
    aggregates: &BTreeMap<String, String>,
    plain_char: Option<&str>,
    excludes: &[Regex],
    diagnostics: &mut Vec<DiagnosticEntry>,
) -> Vec<ParsedFunction> {
    let char_spelling = Regex::new(r"\b((?:signed|unsigned)\s+char)\b|\bchar\b").expect("C の char 型");
    declarations
        .into_iter()
        .filter_map(|declaration| {
            let name = declaration.name;
            if excludes.iter().any(|pattern| pattern.is_match(&name)) {
                return None;
            }
            if declaration.variadic && declaration.parameters.is_empty() {
                diagnostics.push(DiagnosticEntry {
                    code: "ffi.bindgen.unknown_type".into(),
                    symbol: Some(name),
                    c_type: None,
                    reason: Some("unsupported_variadic".into()),
                    hint: Some("固定引数の C ラッパーを使ってください".into()),
                });
                return None;
            }
            let mut parse = |spelling: &str| {
                let mut projected =
                    expand_aliases(spelling, aliases, Some(aggregates), &mut BTreeSet::new());
                if let Some(plain_char) = plain_char {
                    projected = char_spelling.replace_all(&projected, |capture: &regex::Captures<'_>| {
                        capture.get(1).map_or_else(|| plain_char.to_owned(), |whole| whole.as_str().to_owned())
                    }).into_owned();
                }
                let mut ty =
                    parse_type_with_aggregates(&projected, &name, aggregates, diagnostics)?;
                ty.resolved_c = expand_aliases(spelling, aliases, None, &mut BTreeSet::new());
                ty.c_type = spelling.into();
                Some(ty)
            };
            let return_type = parse(&declaration.result)?;
            let params = declaration
                .parameters
                .into_iter()
                .map(|(name, spelling)| {
                    Some(ParsedParam {
                        name,
                        ty: parse(&spelling)?,
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            let mut types = Vec::new();
            let mut seen = BTreeSet::new();
            for ty in std::iter::once(&return_type).chain(params.iter().map(|param| &param.ty)) {
                collect_type_entry(ty, &mut types, &mut seen);
            }
            Some(ParsedFunction {
                name,
                params,
                return_type,
                types,
                variadic: declaration.variadic,
            })
        })
        .collect()
}

fn expand_aliases(
    spelling: &str,
    aliases: &BTreeMap<String, String>,
    preserve: Option<&BTreeMap<String, String>>,
    active: &mut BTreeSet<String>,
) -> String {
    if spelling.contains(['(', '[']) {
        return spelling.into();
    }
    let (pointee, rest) = spelling.split_once('*').unwrap_or((spelling, ""));
    let (qualifiers, head): (Vec<_>, Vec<_>) = pointee
        .split_ascii_whitespace()
        .partition(|&token| is_c_qualifier(token));
    let base = head.join(" ");
    if preserve.is_some_and(|names| names.contains_key(&base) || standard_c_scalar(&base).is_some())
    {
        return spelling.into();
    }
    let Some(target) = aliases.get(&base) else {
        return spelling.into();
    };
    if !active.insert(base.clone()) {
        return spelling.into();
    }
    let mut expanded = expand_aliases(target, aliases, preserve, active);
    active.remove(&base);
    for qualifier in qualifiers {
        expanded.push(' ');
        expanded.push_str(qualifier);
    }
    if spelling.contains('*') {
        expanded.push_str(" *");
        expanded.push_str(rest);
    }
    expanded
}

fn is_c_qualifier(token: &str) -> bool {
    matches!(token, "const" | "volatile" | "restrict")
}

#[cfg(test)]
fn parse_header(
    content: &str,
    _header_path: &Path,
    excludes: &[Regex],
    diagnostics: &mut Vec<DiagnosticEntry>,
) -> Result<ParsedHeader, BindgenError> {
    let (aggregates, aggregate_names) = parse_aggregates(content, None, None, None, diagnostics)?;
    let function_re = Regex::new(r"^\s*([A-Za-z_][\w\s\*]*?)\s+([A-Za-z_]\w*)\s*\(([^)]*)\)\s*;")
        .map_err(|err| BindgenError::ParseFailed(err.to_string()))?;

    let mut functions = Vec::new();
    for line in content.lines() {
        let trimmed = strip_line_comment(line).trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(caps) = function_re.captures(trimmed) {
            let return_raw = caps.get(1).unwrap().as_str();
            let name = caps.get(2).unwrap().as_str();
            if excludes.iter().any(|regex| regex.is_match(name)) {
                continue;
            }
            let params_raw = caps.get(3).unwrap().as_str();

            let mut local_diagnostics = Vec::new();
            let return_type = match parse_type_with_aggregates(
                return_raw,
                name,
                &aggregate_names,
                &mut local_diagnostics,
            ) {
                Some(value) => value,
                None => {
                    diagnostics.append(&mut local_diagnostics);
                    continue;
                }
            };

            let params =
                match parse_params(params_raw, name, &aggregate_names, &mut local_diagnostics) {
                    Some(value) => value,
                    None => {
                        diagnostics.append(&mut local_diagnostics);
                        continue;
                    }
                };

            let mut types = Vec::new();
            let mut types_seen = BTreeSet::new();
            collect_type_entry(&return_type, &mut types, &mut types_seen);
            for param in &params {
                collect_type_entry(&param.ty, &mut types, &mut types_seen);
            }

            diagnostics.append(&mut local_diagnostics);
            functions.push(ParsedFunction {
                name: name.to_string(),
                params,
                return_type,
                types,
                variadic: false,
            });
        }
    }

    Ok(ParsedHeader {
        functions,
        aggregates,
    })
}

fn parse_aggregates(
    content: &str,
    enumerators: Option<&BTreeMap<String, clang::EnumDefinition>>,
    bitfield_accessors: Option<&BTreeMap<String, BTreeSet<String>>>,
    plain_char: Option<&str>,
    diagnostics: &mut Vec<DiagnosticEntry>,
) -> Result<(Vec<ManifestAggregate>, BTreeMap<String, String>), BindgenError> {
    let union_re = Regex::new(r"(?s)\b(?:typedef\s+)?union\b[^;{]*(?:\{.*?\})?\s*\w*\s*;")
        .map_err(|error| BindgenError::ParseFailed(error.to_string()))?;
    if let Some(found) = union_re.find(content) {
        diagnostics.push(DiagnosticEntry {
            code: "ffi.bindgen.unsupported_aggregate".to_string(),
            symbol: None,
            c_type: Some(found.as_str().trim().to_string()),
            reason: Some("unsupported_union".to_string()),
            hint: Some("use an opaque pointer wrapper".to_string()),
        });
    }

    let aggregate_re = Regex::new(
        r"(?s)\b(?:(typedef)\s+)?(struct|enum)\s*([A-Za-z_]\w*)?\s*\{(.*?)\}\s*([A-Za-z_]\w*)?\s*;",
    )
    .map_err(|error| BindgenError::ParseFailed(error.to_string()))?;
    let layout_modifier = Regex::new(
        r"(?m)^\s*#\s*pragma\s+pack\b|\b(?:__attribute__|_Alignas|alignas|__declspec)\s*\(",
    )
    .map_err(|error| BindgenError::ParseFailed(error.to_string()))?;
    if content.contains("struct") {
        if let Some(found) = layout_modifier.find(content) {
            diagnostics.push(unsupported_struct_field(
                None,
                found.as_str().trim(),
                "unsupported_layout_modifier",
            ));
        }
    }
    let mut raw = Vec::new();
    let mut struct_names = BTreeMap::new();
    let mut aggregate_names = BTreeMap::new();
    for captures in aggregate_re.captures_iter(content) {
        let kind = captures.get(2).unwrap().as_str();
        let tagged_name = captures.get(3).map(|value| value.as_str());
        let alias = captures
            .get(1)
            .and_then(|_| captures.get(5))
            .map(|value| value.as_str());
        let name = alias.or(tagged_name).ok_or_else(|| {
            BindgenError::ParseFailed("無名の構造体や列挙には typedef 名が必要です".into())
        })?;
        aggregate_names.insert(name.to_owned(), name.to_owned());
        if let Some(tag) = tagged_name {
            aggregate_names.insert(tag.to_owned(), name.to_owned());
        }
        if kind == "struct" {
            if let Some(alias) = alias {
                struct_names.insert(alias, name);
            }
            if let Some(tag) = tagged_name {
                struct_names.insert(tag, name);
            }
        }
        raw.push((
            kind.to_owned(),
            name.to_owned(),
            tagged_name,
            captures.get(4).unwrap().as_str(),
        ));
    }

    let trailing_array = Regex::new(r"\[\s*([0-9]+)\s*\]\s*$")
        .map_err(|error| BindgenError::ParseFailed(error.to_string()))?;
    let field_pattern = Regex::new(r"^([A-Za-z_]\w*(?:\s+[A-Za-z_]\w*)*)\s+([A-Za-z_]\w*)$")
        .map_err(|error| BindgenError::ParseFailed(error.to_string()))?;
    let mut aggregates = Vec::new();
    for (kind, name, tagged_name, body) in raw {
        if kind == "struct" && tagged_name.is_some_and(|tag| bitfield_accessors.is_some_and(|entries| entries.contains_key(tag))) {
            aggregates.push(ManifestAggregate {
                name, kind: "opaque".into(), repr: format!("C/bitfield/{}", tagged_name.expect("C 構造体タグ")),
                fields: Vec::new(), variants: Vec::new(),
            });
            continue;
        }
        if kind == "enum" {
            if let Some(definition) =
                enumerators.and_then(|entries| entries.get(tagged_name.unwrap_or(&name)))
            {
                let (base, _) = standard_c_scalar(definition.base).expect("C の列挙基底整数型");
                aggregates.push(ManifestAggregate {
                    name,
                    kind,
                    repr: format!("C/{base}"),
                    fields: Vec::new(),
                    variants: definition.variants.clone(),
                });
                continue;
            }
            let mut next = 0_i128;
            let mut variants = Vec::new();
            for item in body
                .split(',')
                .map(str::trim)
                .filter(|item| !item.is_empty())
            {
                let mut parts = item.splitn(2, '=').map(str::trim);
                let variant = parts.next().unwrap();
                if let Some(value) = parts.next() {
                    next = value.parse::<i128>().map_err(|_| {
                        BindgenError::ParseFailed(format!(
                            "enum `{name}` のdiscriminant `{value}` は整数定数ではありません"
                        ))
                    })?;
                }
                variants.push(ManifestVariant {
                    name: variant.to_string(),
                    discriminant: next,
                });
                next = next.checked_add(1).ok_or_else(|| {
                    BindgenError::ParseFailed(format!(
                        "enum `{name}` のdiscriminantがoverflowしました"
                    ))
                })?;
            }
            aggregates.push(ManifestAggregate {
                name,
                kind,
                repr: "C/i32".to_string(),
                fields: Vec::new(),
                variants,
            });
            continue;
        }

        let mut fields = Vec::new();
        for (order, declaration) in body
            .split(';')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .enumerate()
        {
            let field =
                parse_struct_field(declaration, &trailing_array, &field_pattern, &struct_names, plain_char);
            let (field_name, c_type, reml_type) = match field {
                Ok(field) => field,
                Err(reason) => {
                    diagnostics.push(unsupported_struct_field(Some(&name), declaration, reason));
                    continue;
                }
            };
            if fields
                .iter()
                .any(|field: &ManifestField| field.name == field_name)
            {
                diagnostics.push(unsupported_struct_field(
                    Some(&name),
                    declaration,
                    "duplicate_field",
                ));
                continue;
            }
            fields.push(ManifestField {
                name: field_name.into(),
                c_type,
                reml_type,
                order,
            });
        }
        if fields.is_empty() {
            diagnostics.push(unsupported_struct_field(
                Some(&name),
                body,
                "empty_structure",
            ));
        }
        aggregates.push(ManifestAggregate {
            name,
            kind,
            repr: "C/natural-alignment/field-order".to_string(),
            fields,
            variants: Vec::new(),
        });
    }
    Ok((aggregates, aggregate_names))
}

fn unsupported_struct_field(symbol: Option<&str>, c_type: &str, reason: &str) -> DiagnosticEntry {
    DiagnosticEntry {
        code: "ffi.bindgen.unsupported_aggregate".into(),
        symbol: symbol.map(str::to_owned),
        c_type: Some(c_type.into()),
        reason: Some(reason.into()),
        hint: Some("対応する自然配置のフィールドを公開する C ヘッダーを指定してください".into()),
    }
}

fn parse_struct_field<'a>(
    mut declaration: &'a str,
    trailing_array: &Regex,
    field_pattern: &Regex,
    struct_names: &BTreeMap<&str, &str>,
    plain_char: Option<&str>,
) -> Result<(&'a str, String, String), &'static str> {
    if declaration.contains(':') {
        return Err("unsupported_bitfield");
    }
    let mut lengths = Vec::new();
    while let Some(capture) = trailing_array.captures(declaration) {
        let length = capture[1]
            .parse::<u64>()
            .map_err(|_| "invalid_array_length")?;
        if length == 0 || length > i64::MAX as u64 {
            return Err("invalid_array_length");
        }
        lengths.push(length);
        declaration = declaration[..capture.get(0).unwrap().start()].trim_end();
    }
    let captures = field_pattern
        .captures(declaration)
        .ok_or("unsupported_field_declarator")?;
    let field_name = captures.get(2).unwrap().as_str();
    let mut base = captures[1].split_whitespace().collect::<Vec<_>>().join(" ");
    let abi_base = if base == "char" { plain_char.unwrap_or(&base) } else { &base };
    let c_scalar = standard_c_scalar(abi_base).map(|(_, reml)| reml);
    let reml = match base.as_str() {
        "int8_t" | "signed char" => "i8",
        "uint8_t" | "unsigned char" => "u8",
        "int16_t" | "short" | "signed short" | "short int" => "i16",
        "uint16_t" | "unsigned short" | "unsigned short int" => "u16",
        "int32_t" | "int" | "signed int" => "i32",
        "uint32_t" | "unsigned" | "unsigned int" => "u32",
        "int64_t" | "long long" | "long long int" => "i64",
        "uint64_t" | "unsigned long long" | "unsigned long long int" => "u64",
        "float" => "f32",
        "double" => "f64",
        "_Bool" | "bool" => "bool",
        ty => c_scalar.as_deref().or_else(|| {
            struct_names.get(ty.strip_prefix("struct ").unwrap_or(ty)).copied()
        }).ok_or("unsupported_field_type")?,
    };
    let mut reml = reml.to_owned();
    for length in &lengths {
        reml = format!("[{reml}; {length}]");
    }
    for length in lengths.into_iter().rev() {
        base.push_str(&format!("[{length}]"));
    }
    Ok((field_name, base, reml))
}

fn collect_type_entry(
    parsed: &ParsedType,
    types: &mut Vec<ManifestType>,
    types_seen: &mut BTreeSet<(String, String, Option<Vec<String>>)>,
) {
    let qualifiers = if parsed.qualifiers.is_empty() {
        None
    } else {
        Some(parsed.qualifiers.clone())
    };
    let entry = ManifestType {
        c: parsed.c_type.clone(),
        resolved_c: parsed.resolved_c.clone(),
        reml: parsed.manifest.clone(),
        qualifiers,
        pointer_qualifiers: parsed
            .resolved_c
            .split('*')
            .skip(1)
            .map(|part| {
                part.split_ascii_whitespace()
                    .filter(|token| is_c_qualifier(token))
                    .map(str::to_owned)
                    .collect()
            })
            .collect(),
    };
    if types_seen.insert((
        entry.c.clone(),
        entry.reml.clone(),
        entry.qualifiers.clone(),
    )) {
        types.push(entry);
    }
}

#[cfg(test)]
fn strip_line_comment(line: &str) -> &str {
    match line.find("//") {
        Some(index) => &line[..index],
        None => line,
    }
}

#[cfg(test)]
fn parse_params(
    raw: &str,
    symbol: &str,
    aggregates: &BTreeMap<String, String>,
    diagnostics: &mut Vec<DiagnosticEntry>,
) -> Option<Vec<ParsedParam>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "void" {
        return Some(Vec::new());
    }
    if trimmed.contains("...") {
        diagnostics.push(DiagnosticEntry {
            code: "ffi.bindgen.unknown_type".to_string(),
            symbol: Some(symbol.to_string()),
            c_type: Some(trimmed.to_string()),
            reason: Some("unsupported_variadic".to_string()),
            hint: Some("phase2".to_string()),
        });
        return None;
    }

    let mut params = Vec::new();
    for chunk in trimmed.split(',') {
        let chunk = chunk.trim();
        if chunk.is_empty() {
            continue;
        }
        let (type_part, name_part) = split_type_and_name(chunk);
        let parsed = parse_type_with_aggregates(&type_part, symbol, aggregates, diagnostics)?;
        params.push(ParsedParam {
            name: name_part,
            ty: parsed,
        });
    }

    Some(params)
}

#[cfg(test)]
fn split_type_and_name(raw: &str) -> (String, Option<String>) {
    let spaced = raw.replace('*', " * ");
    let tokens: Vec<&str> = spaced.split_whitespace().collect();
    if tokens.is_empty() {
        return (raw.to_string(), None);
    }

    let qualifiers = ["const", "volatile", "restrict"];
    let base_tokens = [
        "bool",
        "char",
        "signed",
        "unsigned",
        "short",
        "int",
        "long",
        "size_t",
        "ptrdiff_t",
        "intptr_t",
        "uintptr_t",
        "float",
        "double",
        "void",
    ];

    let last = tokens[tokens.len() - 1];
    let is_name = !qualifiers.contains(&last)
        && !base_tokens.contains(&last)
        && last != "*"
        && !last.contains('*');

    if tokens.len() >= 2 && is_name {
        let type_tokens = &tokens[..tokens.len() - 1];
        return (type_tokens.join(" "), Some(last.to_string()));
    }

    (raw.to_string(), None)
}

fn parse_type_with_aggregates(
    raw: &str,
    symbol: &str,
    aggregates: &BTreeMap<String, String>,
    diagnostics: &mut Vec<DiagnosticEntry>,
) -> Option<ParsedType> {
    let trimmed = raw.trim();
    if let Some(ty) = parse_function_or_row_pointer(trimmed) {
        return Some(ty);
    }
    if trimmed.contains('[') {
        diagnostics.push(DiagnosticEntry {
            code: "ffi.bindgen.unknown_type".to_string(),
            symbol: Some(symbol.to_string()),
            c_type: Some(trimmed.to_string()),
            reason: Some("unsupported_array".to_string()),
            hint: Some("phase2".to_string()),
        });
        return None;
    }
    if trimmed.contains("(*") {
        diagnostics.push(DiagnosticEntry {
            code: "ffi.bindgen.unknown_type".to_string(),
            symbol: Some(symbol.to_string()),
            c_type: Some(trimmed.to_string()),
            reason: Some("unsupported_fn_ptr".to_string()),
            hint: Some("phase2".to_string()),
        });
        return None;
    }

    let spaced = trimmed.replace('*', " * ");
    let tokens: Vec<&str> = spaced.split_whitespace().collect();
    if tokens.is_empty() {
        diagnostics.push(DiagnosticEntry {
            code: "ffi.bindgen.unknown_type".to_string(),
            symbol: Some(symbol.to_string()),
            c_type: Some(trimmed.to_string()),
            reason: Some("empty".to_string()),
            hint: Some("phase2".to_string()),
        });
        return None;
    }

    let mut qualifiers = Vec::new();
    let mut base_tokens = Vec::new();
    let mut pointer_count = 0;
    for token in tokens {
        match token {
            "const" | "volatile" | "restrict" => qualifiers.push(token.to_string()),
            "*" => pointer_count += 1,
            _ => base_tokens.push(token),
        }
    }

    if base_tokens.is_empty() {
        diagnostics.push(DiagnosticEntry {
            code: "ffi.bindgen.unknown_type".to_string(),
            symbol: Some(symbol.to_string()),
            c_type: Some(trimmed.to_string()),
            reason: Some("unsupported_type".to_string()),
            hint: Some("phase2".to_string()),
        });
        return None;
    }

    let base = base_tokens.join(" ");
    let mapped = match base.as_str() {
        "bool" | "_Bool" => Some(("Bool", "bool")),
        "int8_t" => Some(("I8", "i8")),
        "uint8_t" => Some(("U8", "u8")),
        "int16_t" => Some(("I16", "i16")),
        "uint16_t" => Some(("U16", "u16")),
        "int32_t" => Some(("I32", "i32")),
        "uint32_t" => Some(("U32", "u32")),
        "int64_t" => Some(("I64", "i64")),
        "uint64_t" => Some(("U64", "u64")),
        "char" => Some(("I8", "i8")),
        "signed char" => Some(("I8", "i8")),
        "unsigned char" => Some(("U8", "u8")),
        "short" => Some(("I16", "i16")),
        "unsigned short" => Some(("U16", "u16")),
        "int" => Some(("I32", "i32")),
        "unsigned int" => Some(("U32", "u32")),
        "long" => Some(("I64", "i64")),
        "unsigned long" => Some(("U64", "u64")),
        "long long" => Some(("I64", "i64")),
        "unsigned long long" => Some(("U64", "u64")),
        "size_t" => Some(("size_t", "std.interop.c.types.size_t")),
        "ptrdiff_t" => Some(("ptrdiff_t", "std.interop.c.types.ptrdiff_t")),
        "intptr_t" => Some(("ISize", "isize")),
        "uintptr_t" => Some(("USize", "usize")),
        "float" => Some(("F32", "f32")),
        "double" => Some(("F64", "f64")),
        "void" => Some(("Unit", "()")),
        _ => None,
    };

    let aggregate_name = base
        .strip_prefix("struct ")
        .or_else(|| base.strip_prefix("enum "))
        .unwrap_or(&base);
    let scalar_name = standard_c_scalar(&base).filter(|(name, _)| {
        pointer_count == 0 || matches!(name.as_str(), "c_char" | "c_long" | "c_ulong")
    });
    let resolved = scalar_name
        .or_else(|| mapped.map(|(manifest, reml)| (manifest.to_owned(), reml.to_owned())))
        .or_else(|| {
            aggregates
                .get(aggregate_name)
                .map(|name| (name.clone(), name.clone()))
        });
    let Some((manifest_base, reml_base)) = resolved else {
        diagnostics.push(DiagnosticEntry {
            code: "ffi.bindgen.unknown_type".into(),
            symbol: Some(symbol.into()),
            c_type: Some(trimmed.into()),
            reason: Some("unsupported_type".into()),
            hint: Some("phase2".into()),
        });
        return None;
    };

    let mut manifest_type = manifest_base;
    let mut reml_type = reml_base;
    for _ in 0..pointer_count {
        manifest_type = format!("Ptr<{}>", manifest_type);
        reml_type = format!("Ptr<{}>", reml_type);
    }

    Some(ParsedType {
        c_type: trimmed.to_string(),
        resolved_c: trimmed.to_string(),
        reml: reml_type,
        manifest: manifest_type,
        qualifiers,
    })
}

fn parse_function_or_row_pointer(spelling: &str) -> Option<ParsedType> {
    let (result, rest) = spelling.split_once("(*")?;
    let (qualifier, target) = rest.split_once(')')?;
    let result = result.trim();
    let qualifiers = qualifier.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
    if qualifiers.iter().any(|qualifier| !matches!(qualifier.as_str(), "const" | "restrict" | "volatile")) {
        return None;
    }
    let reml = if let Some(length) = target.strip_prefix('[').and_then(|target| target.strip_suffix(']')) {
        let length = length.parse::<u64>().ok().filter(|length| *length > 0)?;
        let scalar = fixed_callback_scalar(result.strip_prefix("const ")?)?;
        format!("Ptr<[{scalar}; {length}]>")
    } else {
        let args = target.strip_prefix('(')?.strip_suffix(')')?;
        if args.is_empty() {
            return None;
        }
        let params = if args == "void" {
            "()".into()
        } else {
            let args = args.split(',').map(|arg| fixed_callback_scalar(arg.trim())).collect::<Option<Vec<_>>>()?;
            if let [only] = args.as_slice() {
                format!("({only},)")
            } else {
                format!("({})", args.join(", "))
            }
        };
        let result = if result == "void" { "()" } else { fixed_callback_scalar(result)? };
        format!("std.interop.c.function.FnPtr<{params}, {result}>")
    };
    Some(ParsedType { c_type: spelling.into(), resolved_c: spelling.into(), manifest: reml.clone(), reml, qualifiers })
}

fn fixed_callback_scalar(spelling: &str) -> Option<&'static str> {
    Some(match spelling {
        "_Bool" | "bool" => "bool",
        "int8_t" | "signed char" => "i8",
        "uint8_t" | "unsigned char" => "u8",
        "int16_t" | "short" => "i16",
        "uint16_t" | "unsigned short" => "u16",
        "int32_t" | "int" => "i32",
        "uint32_t" | "unsigned int" => "u32",
        "int64_t" | "long long" => "i64",
        "uint64_t" | "unsigned long long" => "u64",
        "float" => "f32",
        "double" => "f64",
        _ => return None,
    })
}

fn standard_c_scalar(spelling: &str) -> Option<(String, String)> {
    let canonical = match spelling {
        "signed" | "signed int" => "int",
        "unsigned" => "unsigned int",
        "short int" | "signed short" | "signed short int" => "short",
        "unsigned short int" => "unsigned short",
        "long int" | "signed long" | "signed long int" => "long",
        "unsigned long int" => "unsigned long",
        "long long int" | "signed long long" | "signed long long int" => "long long",
        "unsigned long long int" => "unsigned long long",
        "float" => "c_float",
        "double" => "c_double",
        _ => spelling,
    };
    if let Some(ty) = CIntegerType::ALL.iter().find(|ty| ty.c_name() == canonical) {
        return Some((ty.source_name().into(), ty.mir_token().into()));
    }
    if !(spelling.ends_with("_t") || matches!(spelling, "float" | "double")) {
        return None;
    }
    C_SCALAR_ALIASES
        .iter()
        .find(|&&(name, _)| name == canonical)
        .map(|&(name, _)| (name.into(), format!("{C_TYPES_NAMESPACE}.{name}")))
}

fn validate_struct_borrows(
    contracts: &BTreeMap<String, BTreeSet<String>>,
    aggregates: &[ManifestAggregate],
    functions: &[ParsedFunction],
) -> Result<(), BindgenError> {
    for (symbol, params) in contracts {
        for name in params {
            let valid = functions
                .iter()
                .find(|function| function.name == *symbol && !function.variadic)
                .and_then(|function| {
                    function
                        .params
                        .iter()
                        .find(|param| param.name.as_ref() == Some(name))
                })
                .is_some_and(|param| {
                    param
                        .ty
                        .resolved_c
                        .split_once('*')
                        .is_some_and(|(pointee, _)| {
                            pointee.split_whitespace().any(|token| token == "const")
                        })
                        && !param
                            .ty
                            .qualifiers
                            .iter()
                            .any(|qualifier| qualifier == "volatile")
                        && aggregates
                            .iter()
                            .filter(|aggregate| aggregate.kind == "struct")
                            .any(|aggregate| param.ty.reml == format!("Ptr<{}>", aggregate.name))
                });
            if !valid {
                return Err(BindgenError::ConfigInvalid(format!(
                    "borrowed_structs の `{symbol}.{name}` には const 修飾の構造体ポインタが必要です"
                )));
            }
        }
    }
    Ok(())
}

fn render_reml(
    module_name: &str,
    aggregates: &[ManifestAggregate],
    functions: &[ParsedFunction],
    borrowed_structs: &BTreeMap<String, BTreeSet<String>>,
    buffers: &BTreeMap<String, BufferBinding>,
    declarations: &[CDeclaration],
) -> String {
    let mut output = String::new();
    output.push_str("module ");
    output.push_str(module_name);
    output.push_str("\n\n");
    output.push_str("// generated by reml-bindgen\n");
    for aggregate in aggregates {
        if aggregate.kind == "struct" {
            output.push_str("pub struct ");
            output.push_str(&aggregate.name);
            output.push_str(" {\n");
            for field in &aggregate.fields {
                output.push_str("  ");
                output.push_str(&field.name);
                output.push_str(": ");
                output.push_str(&field.reml_type);
                output.push_str(",\n");
            }
            output.push_str("}\n\n");
        } else if aggregate.kind == "opaque" {
            output.push_str("pub type ");
            output.push_str(&aggregate.name);
            output.push_str("\n\n");
        } else if let Some(base) = aggregate.repr.strip_prefix("C/") {
            let base = if base.starts_with("c_") { format!("{C_TYPES_NAMESPACE}.{base}") } else { base.into() };
            output.push_str(&format!("pub type {} = new {base}\n\n", aggregate.name));
            for variant in &aggregate.variants {
                let input = if variant.discriminant > i128::from(i64::MAX) { "u64" } else { "i64" };
                output.push_str(&format!(
                    "pub fn {}() -> {} {{\n  let value: Result<{base}, NumericConversionError> = base.intrinsics.convert.try_into({} as {input});\n  match value {{\n    | Ok(decoded) -> {}(decoded)\n    | Err(_) -> panic(\"C 列挙定数が対象の値域を超えています\")\n  }}\n}}\n\n",
                    variant.name, aggregate.name, variant.discriminant, aggregate.name,
                ));
            }
        }
    }
    if functions.is_empty() {
        return output;
    }
    let mut names = functions
        .iter()
        .map(|function| function.name.clone())
        .collect::<BTreeSet<_>>();
    let mut wrappers = Vec::new();
    let mut buffer_wrappers = Vec::new();
    output.push_str("extern \"C\" {\n");
    for func in functions {
        if let Some(declaration) = declarations
            .iter()
            .find(|declaration| declaration.name == func.name)
        {
            let metadata = serde_json::json!({
                "symbol": declaration.name,
                "declaration": declaration.declaration,
                "header": declaration.header,
                "line": declaration.line,
                "buffer": buffers.get(&func.name),
                "borrowed_structs": borrowed_structs.get(&func.name),
            });
            output.push_str(&format!("  // @reml-bindgen {metadata}\n"));
        }
        if let Some(buffer) = buffers.get(&func.name) {
            let entry = entry_name(&mut names, &func.name);
            let mut external = func.clone();
            let parameter = external
                .params
                .iter_mut()
                .find(|param| param.name.as_deref() == Some(buffer.parameter.as_str()))
                .expect("検証済みのポインタ引数");
            let unit = match buffer.kind {
                BufferKind::ReadOnlySlice => {
                    let element = pointer_element(&parameter.ty).expect("検証済みの要素型");
                    parameter.ty.reml = format!("&[{element}]");
                    "elements"
                }
                BufferKind::OutputBytes => {
                    parameter.ty.reml = reml_contracts::stdlib::v3::C_OUTPUT_BUFFER_TYPE.into();
                    "bytes"
                }
            };
            output.push_str(&format!("  @link_name(\"{}\")\n", func.name));
            output.push_str(&format!(
                "  @ownership(parameter: \"{}\", mode: \"borrowed\", length: \"{}\", unit: \"{unit}\", empty: \"{}\")\n",
                buffer.parameter, buffer.length, buffer.empty.source()
            ));
            output.push_str(&format!("  fn {};\n", signature(&external, &entry)));
            buffer_wrappers.push((func, entry, external, buffer));
            continue;
        }
        if let Some(params) = borrowed_structs
            .get(&func.name)
            .filter(|params| !params.is_empty())
        {
            output.push_str(&format!("  @link_name(\"{}\")\n", func.name));
            for name in params {
                output.push_str(&format!(
                    "  @ownership(parameter: \"{name}\", mode: \"borrowed\", lifetime: \"call\", mutability: \"const\")\n"
                ));
            }
            let entry = entry_name(&mut names, &func.name);
            output.push_str(&format!("  fn {};\n", signature(func, &entry)));
            wrappers.push((func, entry));
        } else {
            output.push_str(&format!("  pub fn {};\n", signature(func, &func.name)));
        }
    }
    output.push_str("}\n");
    for (func, entry) in wrappers {
        let parameters = func
            .params
            .iter()
            .enumerate()
            .map(parameter_name)
            .collect::<Vec<_>>()
            .join(", ");
        output.push_str(&format!(
            "\npub unsafe fn {} !{{ffi, unsafe}} = unsafe {{ {entry}({parameters}) }}\n",
            signature(func, &func.name),
        ));
    }
    for (func, entry, external, buffer) in buffer_wrappers {
        output.push_str(&render_buffer_wrapper(func, &entry, &external, buffer));
    }
    output
}

fn entry_name(names: &mut BTreeSet<String>, symbol: &str) -> String {
    let mut entry = format!("ffi_c_{symbol}");
    while !names.insert(entry.clone()) {
        entry.push('_');
    }
    entry
}

fn pointer_element(ty: &ParsedType) -> Option<&str> {
    ty.reml.strip_prefix("Ptr<")?.strip_suffix('>')
}

fn validate_buffers(
    buffers: &BTreeMap<String, BufferBinding>,
    borrowed_structs: &BTreeMap<String, BTreeSet<String>>,
    functions: &[ParsedFunction],
) -> Result<(), BindgenError> {
    use reml_mir::c_scalar::{c_array_row, CScalarType, C_SIZE_T};
    for (symbol, buffer) in buffers {
        let invalid = || {
            BindgenError::ConfigInvalid(format!(
                "`buffers.{symbol}` のポインタ、長さ、戻り値が選択した契約と一致しません"
            ))
        };
        if buffer.parameter == buffer.length || borrowed_structs.contains_key(symbol) {
            return Err(invalid());
        }
        let function = functions
            .iter()
            .find(|function| &function.name == symbol)
            .ok_or_else(invalid)?;
        let length = function
            .params
            .iter()
            .find(|param| param.name.as_ref() == Some(&buffer.length));
        let pointer = function
            .params
            .iter()
            .find(|param| param.name.as_ref() == Some(&buffer.parameter));
        let pointer = pointer.map(|param| &param.ty).ok_or_else(invalid)?;
        let element = pointer_element(pointer).ok_or_else(invalid)?;
        let pointee_const = pointer
            .resolved_c
            .split_once('*')
            .is_some_and(|(pointee, _)| {
                pointee.split_ascii_whitespace().any(|word| word == "const")
            });
        let valid = !function.variadic && length.is_some_and(|length| length.ty.reml == C_SIZE_T)
            && !pointer
                .qualifiers
                .iter()
                .any(|qualifier| qualifier == "volatile")
            && match buffer.kind {
                BufferKind::ReadOnlySlice => {
                    pointee_const && (CScalarType::from_type_token(element).is_some() || c_array_row(element).is_some())
                }
                BufferKind::OutputBytes => {
                    !pointee_const && element == "u8" && function.return_type.reml == C_SIZE_T
                }
            };
        if !valid {
            return Err(invalid());
        }
    }
    Ok(())
}

fn render_buffer_wrapper(
    function: &ParsedFunction,
    entry: &str,
    external: &ParsedFunction,
    buffer: &BufferBinding,
) -> String {
    use reml_mir::c_scalar::C_SIZE_T;
    use reml_contracts::stdlib::v3::C_OUTPUT_ERROR_TYPE;
    let mut used = function
        .params
        .iter()
        .enumerate()
        .map(parameter_name)
        .collect::<BTreeSet<_>>();
    let count = entry_name(&mut used, "count");
    let out = entry_name(&mut used, "output");
    let written = entry_name(&mut used, "written");
    let signed = entry_name(&mut used, "signed");
    let params = external
        .params
        .iter()
        .enumerate()
        .filter_map(|(index, param)| {
            let name = parameter_name((index, param));
            let excluded = match buffer.kind {
                BufferKind::ReadOnlySlice => name == buffer.length,
                BufferKind::OutputBytes => name == buffer.parameter,
            };
            (!excluded).then(|| format!("{name}: {}", param.ty.reml))
        })
        .collect::<Vec<_>>()
        .join(", ");
    let args = external
        .params
        .iter()
        .enumerate()
        .map(|(index, param)| {
            let name = parameter_name((index, param));
            if name == buffer.length {
                count.clone()
            } else if name == buffer.parameter && matches!(buffer.kind, BufferKind::OutputBytes) {
                out.clone()
            } else {
                name
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    match buffer.kind {
        BufferKind::ReadOnlySlice => format!(
            "\npub unsafe fn {}({params}) -> Result<{}, NumericConversionError> !{{ffi, panic, unsafe}} {{\n  let {written}: Result<{C_SIZE_T}, NumericConversionError> = base.intrinsics.convert.try_into({}.len);\n  match {written} {{\n    | Ok({count}) -> unsafe {{ Ok({entry}({args})) }}\n    | Err(error) -> Err(error)\n  }}\n}}\n",
            function.name, function.return_type.reml, buffer.parameter,
        ),
        BufferKind::OutputBytes => format!(
            "\npub unsafe fn {}({params}) -> Result<bytes, {C_OUTPUT_ERROR_TYPE}> !{{ffi, unsafe}} {{\n  unsafe {{\n    std.interop.c.memory.with_output({}, ({out}, {count}) => unsafe {{\n      let {written} = {entry}({args});\n      let {signed}: Result<i64, NumericConversionError> = base.intrinsics.convert.try_into({written});\n      match {signed} {{\n        | Ok(_) -> Ok({written})\n        | Err(_) -> Err({C_OUTPUT_ERROR_TYPE}.CallFailed)\n      }}\n    }})\n  }}\n}}\n",
            function.name, buffer.length,
        ),
    }
}

fn signature(func: &ParsedFunction, name: &str) -> String {
    let parameters = func
        .params
        .iter()
        .enumerate()
        .map(|(index, param)| format!("{}: {}", parameter_name((index, param)), param.ty.reml))
        .chain(func.variadic.then(|| "...".into()))
        .collect::<Vec<_>>()
        .join(", ");
    format!("{name}({parameters}) -> {}", func.return_type.reml)
}

fn parameter_name((index, param): (usize, &ParsedParam)) -> String {
    param.name.clone().unwrap_or_else(|| format!("arg{index}"))
}

fn infer_module_name(output_path: &Path) -> String {
    let repo_root = find_repo_root(output_path).unwrap_or_else(|| {
        output_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf()
    });
    let relative = output_path.strip_prefix(&repo_root).unwrap_or(output_path);
    let mut module = relative.to_string_lossy().replace(['/', '\\'], ".");
    if let Some(stripped) = module.strip_suffix(".reml") {
        module = stripped.to_string();
    }
    module
}

fn find_repo_root(start: &Path) -> Option<PathBuf> {
    let mut current = if start.is_dir() {
        start.to_path_buf()
    } else {
        start.parent()?.to_path_buf()
    };
    loop {
        // Git 管理外のソース配布物では xtask と同じマニフェストで本体を識別する。
        if current.join(".git").exists()
            || (current.join("Cargo.toml").is_file()
                && current.join("dev/xtask/Cargo.toml").is_file()
                && current.join("compiler/contracts/Cargo.toml").is_file())
        {
            return Some(current);
        }
        if !current.pop() {
            break;
        }
    }
    None
}

fn write_file(
    path: &Path,
    content: &str,
    diagnostics: &mut Vec<DiagnosticEntry>,
) -> Result<(), BindgenError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| BindgenError::GenerateFailed(err.to_string()))?;
    }
    if fs::read(path).is_ok_and(|existing| existing == content.as_bytes()) {
        return Ok(());
    }
    if path.exists() {
        diagnostics.push(DiagnosticEntry {
            code: "ffi.bindgen.output_overwrite".to_string(),
            symbol: None,
            c_type: None,
            reason: Some("output_exists".to_string()),
            hint: Some("overwrite".to_string()),
        });
    }
    fs::write(path, content).map_err(|err| BindgenError::GenerateFailed(err.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn module_name_uses_the_source_tree_root_without_git() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("reml-bindgen-root-{nonce}"));
        for dir in ["dev/xtask", "compiler/contracts"] {
            fs::create_dir_all(root.join(dir)).unwrap();
            fs::write(root.join(dir).join("Cargo.toml"), "").unwrap();
        }
        fs::write(root.join("Cargo.toml"), "").unwrap();
        let module = infer_module_name(&root.join("generated/api.reml"));
        fs::remove_dir_all(root).unwrap();
        assert_eq!(module, "generated.api");
    }

    #[test]
    fn merging_functions_preserves_functions_and_deduplicates_manifest_types() {
        let mut diagnostics = Vec::new();
        let parsed = parse_header(
            "int alpha(int value);\ndouble beta(int value);\n",
            Path::new("sample.h"),
            &[],
            &mut diagnostics,
        )
        .expect("header should parse");
        let mut functions = Vec::new();
        let mut types = Vec::new();
        let mut types_seen = BTreeSet::new();

        merge_parsed_functions(parsed, &mut functions, &mut types, &mut types_seen);

        assert!(diagnostics.is_empty());
        assert_eq!(functions.len(), 2);
        assert_eq!(functions[0].name, "alpha");
        assert_eq!(functions[1].name, "beta");
        assert_eq!(types.len(), 2);
        assert!(types.iter().any(|ty| ty.c == "int" && ty.reml == "c_int"));
        assert!(types
            .iter()
            .any(|ty| ty.c == "double" && ty.reml == "c_double"));
    }

    #[test]
    fn サイズとポインタ差分は公開の_c_abi_型名を使う() {
        let mut diagnostics = Vec::new();
        let header = parse_header(
            "int check_limit(uint32_t id, size_t limit);\nptrdiff_t byte_delta(size_t, size_t);\n",
            Path::new("sizes.h"),
            &[],
            &mut diagnostics,
        )
        .unwrap();
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(header.functions[0].params[1].ty.manifest, "size_t");
        assert_eq!(header.functions[1].return_type.manifest, "ptrdiff_t");
        let output = render_reml(
            "Sizes",
            &[],
            &header.functions,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &[],
        );
        assert!(output.contains(
            "fn check_limit(id: std.interop.c.types.uint32_t, limit: std.interop.c.types.size_t)"
        ));
        assert!(output.contains("-> std.interop.c.types.ptrdiff_t;"));
    }

    #[test]
    fn aggregateはfield順序とenum_discriminantをmanifestへ保持する() {
        let mut diagnostics = Vec::new();
        let parsed = parse_header(
            "typedef struct Point { int x; int y; } Point;\n\
       typedef enum Color { RED = 3, GREEN, BLUE = 9 } Color;\n\
       int move_point(Point *point, enum Color color);\n",
            Path::new("aggregate.h"),
            &[],
            &mut diagnostics,
        )
        .unwrap();

        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(parsed.aggregates.len(), 2);
        assert_eq!(parsed.aggregates[0].fields[0].name, "x");
        assert_eq!(parsed.aggregates[0].fields[1].order, 1);
        assert_eq!(parsed.aggregates[1].variants[1].discriminant, 4);
        assert_eq!(parsed.aggregates[1].variants[2].discriminant, 9);
        assert_eq!(parsed.functions.len(), 1);
        assert_eq!(parsed.functions[0].params[0].ty.reml, "Ptr<Point>");
    }

    #[test]
    fn 構造体の生成は宣言順と入れ子を保ち借用契約を明示する() {
        let mut diagnostics = Vec::new();
        let parsed = parse_header(
            "typedef struct ReadingTag { uint8_t z; uint32_t a; } Reading;\n\
             struct Packet { uint16_t marker; struct ReadingTag samples[2][3]; };\n\
             int64_t read_packet(const struct Packet *packet);\n\
             int64_t read_writable(struct Packet * const packet);",
            Path::new("packet.h"),
            &[],
            &mut diagnostics,
        )
        .unwrap();
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let contracts = BTreeMap::from([("read_packet".into(), BTreeSet::from(["packet".into()]))]);
        validate_struct_borrows(&contracts, &parsed.aggregates, &parsed.functions).unwrap();
        let output = render_reml(
            "Bindings",
            &parsed.aggregates,
            &parsed.functions,
            &contracts,
            &BTreeMap::new(),
            &[],
        );
        assert!(output.contains("pub struct Reading {\n  z: u8,\n  a: u32,"));
        assert!(output.contains("  samples: [[Reading; 3]; 2],"));
        assert!(output.contains("@ownership(parameter: \"packet\""));
        assert!(output.contains("@link_name(\"read_packet\")"));
        assert!(output.contains("pub fn read_writable("));
        assert!(!output.contains("@link_name(\"read_writable\")"));
        let invalid = BTreeMap::from([("read_writable".into(), BTreeSet::from(["packet".into()]))]);
        assert!(validate_struct_borrows(&invalid, &parsed.aggregates, &parsed.functions).is_err());
    }

    #[test]
    fn unionとbitfieldはaggregate固有診断になる() {
        let mut diagnostics = Vec::new();
        let _ = parse_header(
            "union Word { int i; float f; };\nstruct Flags { unsigned int ready:1; };\n\
             #pragma pack(push, 1)\nstruct Packed { int x; };\n#pragma pack(pop)\n\
             struct Unknown { custom_t value; };\nstruct Flexible { int values[]; };",
            Path::new("unsupported.h"),
            &[],
            &mut diagnostics,
        )
        .unwrap();
        let reasons = diagnostics
            .iter()
            .filter(|entry| entry.code == "ffi.bindgen.unsupported_aggregate")
            .filter_map(|entry| entry.reason.as_deref())
            .collect::<BTreeSet<_>>();
        assert!(reasons.contains("unsupported_union"));
        assert!(reasons.contains("unsupported_bitfield"));
        assert!(reasons.contains("unsupported_layout_modifier"));
        assert!(reasons.contains("unsupported_field_type"));
        assert!(reasons.contains("unsupported_field_declarator"));
    }

    #[test]
    fn compile_commandsのdefineを出力とhashへ反映する() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("reml-bindgen-{nonce}"));
        fs::create_dir_all(&root).unwrap();
        let header = root.join("api.h");
        let database = root.join("compile_commands.json");
        fs::write(
            &header,
            "#ifdef FAST_API\nint fast_call(void);\n#else\nint safe_call(void);\n#endif\n",
        )
        .unwrap();
        fs::write(
      root.join("reml-bindgen.toml"),
      "headers = [\"api.h\"]\ninclude_paths = [\".\"]\ncompile_commands = \"compile_commands.json\"\ndefines = []\noutput = \"bindings.reml\"\nmanifest = \"bindings.json\"\nexclude = []\n",
    )
    .unwrap();
        let write_database = |args: &[&str]| {
            fs::write(
                &database,
                serde_json::to_vec(&serde_json::json!([{
                  "directory": root,
                  "file": header,
                  "arguments": args
                }]))
                .unwrap(),
            )
            .unwrap();
        };
        write_database(&["clang", "-std=c11", "-DFAST_API", "api.h"]);
        let fast = run_bindgen(&root.join("reml-bindgen.toml"), &CliOptions::default()).unwrap();
        let fast_source = fs::read_to_string(&fast.output_path).unwrap();
        write_database(&["clang", "-std=c11", "api.h"]);
        let safe = run_bindgen(&root.join("reml-bindgen.toml"), &CliOptions::default()).unwrap();
        let safe_source = fs::read_to_string(&safe.output_path).unwrap();

        assert!(fast_source.contains("fast_call"));
        assert!(!fast_source.contains("safe_call"));
        assert!(safe_source.contains("safe_call"));
        assert_ne!(fast.manifest.input_hash, safe.manifest.input_hash);
        assert_eq!(
            fast.manifest
                .compile_context
                .unwrap()
                .language_mode
                .as_deref(),
            Some("c11")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn compile_commandsのinclude_pathを出力とhashへ反映する() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("reml-bindgen-include-{nonce}"));
        let fast_include = root.join("include-fast");
        let safe_include = root.join("include-safe");
        fs::create_dir_all(&fast_include).unwrap();
        fs::create_dir_all(&safe_include).unwrap();
        let header = root.join("api.h");
        let database = root.join("compile_commands.json");
        fs::write(&header, "#include \"feature.h\"\n").unwrap();
        fs::write(fast_include.join("feature.h"), "int fast_feature(void);\n").unwrap();
        fs::write(safe_include.join("feature.h"), "int safe_feature(void);\n").unwrap();
        fs::write(
            root.join("reml-bindgen.toml"),
            "headers = [\"api.h\"]\ninclude_paths = [\".\"]\ncompile_commands = \"compile_commands.json\"\ndefines = []\noutput = \"bindings.reml\"\nmanifest = \"bindings.json\"\nexclude = []\n",
        )
        .unwrap();
        let write_database = |include: &str| {
            fs::write(
                &database,
                serde_json::to_vec(&serde_json::json!([{
                    "directory": root,
                    "file": header,
                    "arguments": ["clang", format!("-I{include}"), "api.h"]
                }]))
                .unwrap(),
            )
            .unwrap();
        };

        write_database("include-fast");
        let fast = run_bindgen(&root.join("reml-bindgen.toml"), &CliOptions::default()).unwrap();
        let fast_source = fs::read_to_string(&fast.output_path).unwrap();
        write_database("include-safe");
        let safe = run_bindgen(&root.join("reml-bindgen.toml"), &CliOptions::default()).unwrap();
        let safe_source = fs::read_to_string(&safe.output_path).unwrap();

        assert!(fast_source.contains("fast_feature"));
        assert!(!fast_source.contains("safe_feature"));
        assert!(safe_source.contains("safe_feature"));
        assert_ne!(fast.manifest.input_hash, safe.manifest.input_hash);
        assert_eq!(
            fast.manifest.compile_context.unwrap().include_paths,
            vec![fast_include.display().to_string()]
        );
        fs::remove_dir_all(root).unwrap();
    }
}
