//! パッケージのソースと検証済みの依存ロックを、編集中の内容を優先して名前解決へ渡す。

use super::imports::{source_imports, standard_target, SourceImport};
use super::{document_module_name, DependencyTraitCatalogEntry, JSONRPC_INVALID_PARAMS};
use crate::lsp::{protocol::JsonRpcError, session::DocumentStore};
use crate::parser::{ast::Module, ParseResult};
use crate::project_sources::ProjectSources;
use crate::typeck::{
    EditorImport, EditorImportQuery, EditorLocalSymbols, SourceModuleInput, TypecheckConfig,
    TypecheckDriver,
};
use reml_contracts::trait_environment::{
    merge_trait_environments, resolve_trait_artifact_graph, PackageResolutionLock,
    TraitEnvironmentArtifact, MAX_ARTIFACT_BYTES,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    borrow::Cow,
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    fs, io,
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Default)]
pub(super) struct ProjectContext {
    root: Option<PathBuf>,
    dependencies: Option<(PackageResolutionLock, Vec<TraitEnvironmentArtifact>)>,
    target: Option<String>,
    architecture_policy: Option<PathBuf>,
    imports: RefCell<ImportCache>,
}

#[derive(Clone, Default)]
struct ImportCache {
    revision: u64,
    documents: HashMap<String, CachedImports>,
}

#[derive(Clone)]
struct CachedImports {
    source_signature: [u8; 32],
    imports: BTreeMap<String, EditorImport>,
}

struct SourceSnapshot<'a> {
    scope: PathBuf,
    entry: Option<PathBuf>,
    others: BTreeMap<PathBuf, Cow<'a, str>>,
}

pub(super) struct WorkspaceSource<'a> {
    pub(super) uri: String,
    pub(super) name: String,
    pub(super) text: Cow<'a, str>,
    pub(super) parsed: ParseResult<Module>,
}

impl<'a> WorkspaceSource<'a> {
    pub(super) fn new(uri: String, text: Cow<'a, str>) -> Option<Self> {
        let parsed = crate::analysis::analyze_source(&text);
        let module = parsed
            .value
            .as_ref()
            .filter(|module| parsed.diagnostics.is_empty() && module.header.is_some())?;
        Some(Self {
            name: document_module_name(module, &uri),
            uri,
            text,
            parsed,
        })
    }

    pub(super) fn module(&self) -> &Module {
        self.parsed.value.as_ref().expect("検査済みのソース")
    }
}

impl SourceSnapshot<'_> {
    fn signature(&self) -> [u8; 32] {
        let mut digest = Sha256::new();
        let scope = self.scope.as_os_str().as_encoded_bytes();
        digest.update(scope.len().to_le_bytes());
        digest.update(scope);
        for (path, source) in &self.others {
            let path = path.as_os_str().as_encoded_bytes();
            digest.update(path.len().to_le_bytes());
            digest.update(path);
            digest.update(source.len().to_le_bytes());
            digest.update(source.as_bytes());
        }
        digest.finalize().into()
    }
}

impl ProjectContext {
    pub(super) fn initialize(
        params: Option<&Value>,
        catalog: &[DependencyTraitCatalogEntry],
    ) -> Result<Self, JsonRpcError> {
        let root = params
            .and_then(|value| value.get("rootUri"))
            .and_then(Value::as_str)
            .and_then(file_path);
        let target = params
            .and_then(|value| value.pointer("/initializationOptions/reml/target"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        let architecture_policy = params
            .and_then(|value| value.pointer("/initializationOptions/reml/architecturePolicy"))
            .and_then(Value::as_str)
            .filter(|path| !path.is_empty())
            .map(PathBuf::from);
        let Some(lock) =
            params.and_then(|value| value.pointer("/initializationOptions/reml/packageLock"))
        else {
            return Ok(Self {
                root,
                target,
                architecture_policy,
                ..Self::default()
            });
        };
        let lock = lock
            .as_str()
            .filter(|path| !path.is_empty())
            .ok_or_else(|| invalid_lock(None, "依存ロックのファイルパスを指定してください。"))?;
        let Some(root_path) = &root else {
            return Err(invalid_lock(
                Some(lock),
                "依存ロックの対象を rootUri で指定してください。",
            ));
        };
        let lock_file = root_path.join(lock);
        let metadata = fs::metadata(&lock_file)
            .map_err(|error| invalid_lock(Some(lock), &error.to_string()))?;
        if !metadata.is_file() || metadata.len() > MAX_ARTIFACT_BYTES as u64 {
            return Err(invalid_lock(
                Some(lock),
                "依存ロックのファイル形式またはサイズが不正です。",
            ));
        }
        let bytes =
            fs::read(&lock_file).map_err(|error| invalid_lock(Some(lock), &error.to_string()))?;
        let resolution = PackageResolutionLock::from_json(&bytes)
            .map_err(|error| invalid_lock(Some(lock), &error.to_string()))?;
        let available = catalog
            .iter()
            .map(|entry| entry.artifact.clone())
            .collect::<Vec<_>>();
        let resolved = resolve_trait_artifact_graph(&resolution, &available)
            .map_err(|error| invalid_lock(Some(lock), &error.to_string()))?;
        merge_trait_environments(&resolved)
            .map_err(|error| invalid_lock(Some(lock), &error.to_string()))?;
        Ok(Self {
            root,
            dependencies: Some((resolution, resolved)),
            target,
            architecture_policy,
            ..Self::default()
        })
    }

    pub(super) fn dependency_alias(&self, package: &str) -> Option<&str> {
        let (lock, _) = self.dependencies.as_ref()?;
        lock.direct_dependencies
            .iter()
            .filter(|edge| {
                lock.packages.iter().any(|node| {
                    node.identity.name == package && node.identity.canonical_id() == edge.package_id
                })
            })
            .map(|edge| edge.import_alias.as_str())
            .min()
    }

    pub(super) fn dependency_matches(&self, alias: &str, package: &str) -> bool {
        let Some((lock, _)) = &self.dependencies else {
            return false;
        };
        lock.direct_dependencies.iter().any(|edge| {
            edge.import_alias == alias
                && lock.packages.iter().any(|node| {
                    node.identity.name == package && node.identity.canonical_id() == edge.package_id
                })
        })
    }

    pub(super) fn target(&self) -> Option<&str> {
        self.target.as_deref()
    }

    pub(super) fn inspect_import(
        &self,
        documents: &DocumentStore,
        uri: &str,
        entry: &ParseResult<Module>,
        local_name: &str,
    ) -> Option<EditorImport> {
        let document = documents.get(uri)?;
        let snapshot = self.source_snapshot(documents, uri)?;
        let source_signature = snapshot.signature();
        let mut cache = self.imports.borrow_mut();
        if cache.revision != documents.revision() {
            cache.revision = documents.revision();
            cache.documents.clear();
        }
        if let Some(cached) = cache.documents.get(uri) {
            if cached.source_signature == source_signature {
                return cached.imports.get(local_name).cloned();
            }
        }
        let imports = self
            .resolve_imports(uri, entry, &document.text, &snapshot)
            .unwrap_or_default();
        let resolved = imports.get(local_name).cloned();
        cache.documents.insert(
            uri.to_owned(),
            CachedImports {
                source_signature,
                imports,
            },
        );
        resolved
    }

    pub(super) fn inspect_updated_import(
        &self,
        documents: &DocumentStore,
        uri: &str,
        entry: &ParseResult<Module>,
        source: &str,
        local_name: &str,
    ) -> Option<EditorImport> {
        let snapshot = self.source_snapshot(documents, uri)?;
        self.resolve_imports(uri, entry, source, &snapshot)?
            .remove(local_name)
    }

    pub(super) fn workspace_sources<'a>(
        &self,
        documents: &'a DocumentStore,
        uri: &str,
    ) -> Option<(PathBuf, Vec<WorkspaceSource<'a>>, usize)> {
        let snapshot = self.source_snapshot(documents, uri)?;
        let entry = snapshot.entry?;
        let selected = canonical_open_path(&file_path(uri)?)?;
        let mut entry_index = (entry == selected).then_some(0);
        let mut open_uris = BTreeMap::new();
        for (open_uri, _) in documents.iter() {
            if let Some(path) = file_path(open_uri).and_then(|path| canonical_open_path(&path)) {
                if open_uris.insert(path, open_uri).is_some() {
                    return None;
                }
            }
        }
        let mut sources = vec![WorkspaceSource::new(
            uri.to_owned(),
            Cow::Borrowed(&documents.get(uri)?.text),
        )?];
        for (path, text) in snapshot.others {
            let source_uri = match open_uris.get(&path) {
                Some(open_uri) => (*open_uri).to_owned(),
                None => file_uri(&path)?,
            };
            if path == entry {
                entry_index = Some(sources.len());
            }
            sources.push(WorkspaceSource::new(source_uri, text)?);
        }
        Some((snapshot.scope, sources, entry_index?))
    }

    pub(super) fn inspect_workspace_imports(
        &self,
        scope: &Path,
        sources: &[WorkspaceSource<'_>],
        index: usize,
    ) -> Option<BTreeMap<String, EditorImport>> {
        let (mut inputs, mut paths) = workspace_inputs(sources);
        inputs.swap(0, index);
        paths.swap(0, index);
        let bindings = source_imports(sources[index].module());
        let queries = editor_queries(&sources[index].parsed, &bindings);
        TypecheckDriver::inspect_source_imports(
            &inputs,
            &paths,
            self.scope_dependencies(scope),
            queries,
        )
        .ok()
    }

    pub(super) fn check_workspace(
        &self,
        scope: &Path,
        sources: &[WorkspaceSource<'_>],
        entry: usize,
    ) -> bool {
        let config = TypecheckConfig::default();
        let (inputs, paths) = workspace_inputs(sources);
        if let Some((lock, artifacts)) = self.scope_dependencies(scope) {
            TypecheckDriver::infer_source_modules_with_lock(
                &inputs, entry, &config, &paths, lock, artifacts,
            )
            .is_ok_and(|report| report.is_success())
        } else {
            TypecheckDriver::infer_source_modules_with_path_syntax(&inputs, entry, &config, &paths)
                .is_ok_and(|report| report.is_success())
        }
    }

    pub(super) fn inspect_workspace_types(
        &self,
        scope: &Path,
        sources: &[WorkspaceSource<'_>],
        entry: usize,
    ) -> Option<Vec<std::collections::HashSet<crate::typeck::env::EditorTypeReference>>> {
        let (inputs, paths) = workspace_inputs(sources);
        TypecheckDriver::inspect_source_type_references(
            &inputs,
            entry,
            &paths,
            self.scope_dependencies(scope),
        )
    }

    pub(super) fn inspect_workspace_labels(
        &self,
        scope: &Path,
        sources: &[WorkspaceSource<'_>],
        entry: usize,
        spelling: &str,
    ) -> Option<Vec<std::collections::HashSet<crate::typeck::env::EditorArgumentLabelReference>>>
    {
        let (inputs, paths) = workspace_inputs(sources);
        TypecheckDriver::inspect_source_argument_labels(
            &inputs,
            entry,
            &paths,
            self.scope_dependencies(scope),
            spelling,
        )
    }

    fn scope_dependencies(
        &self,
        scope: &Path,
    ) -> Option<(&PackageResolutionLock, &[TraitEnvironmentArtifact])> {
        let (lock, artifacts) = self.dependencies.as_ref()?;
        (self.root.as_deref() == Some(scope)).then_some((lock, artifacts.as_slice()))
    }

    fn source_snapshot<'a>(
        &self,
        documents: &'a DocumentStore,
        uri: &str,
    ) -> Option<SourceSnapshot<'a>> {
        let file = file_path(uri)?;
        let scope = self.package_scope(&file)?;
        let project = match fs::read_to_string(scope.join("reml.toml")) {
            Ok(text) => Some(ProjectSources::resolve(&scope, &text.parse().ok()?).ok()?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(_) => return None,
        };
        let entry = project.as_ref().map(|project| project.entry.clone());
        let mut others = BTreeMap::new();
        if let Some(project) = project {
            let file = canonical_open_path(&file)?;
            if !project.allows_open_source(&file) {
                return None;
            }
            for (other_uri, opened) in documents.iter().filter(|(other_uri, _)| *other_uri != uri) {
                let Some(path) = file_path(other_uri).and_then(|path| canonical_open_path(&path))
                else {
                    continue;
                };
                if path != file && project.allows_open_source(&path) {
                    let source = Cow::Borrowed(opened.text.as_str());
                    if let Some(previous) = others.insert(path, source) {
                        if previous != opened.text {
                            return None;
                        }
                    }
                }
            }
            for path in project.sources.into_iter().filter(|path| *path != file) {
                if let std::collections::btree_map::Entry::Vacant(next) = others.entry(path) {
                    let source = fs::read_to_string(next.key()).ok()?;
                    next.insert(Cow::Owned(source));
                }
            }
        } else {
            for (other_uri, opened) in documents.iter().filter(|(other_uri, _)| *other_uri != uri) {
                let Some(path) = file_path(other_uri) else {
                    continue;
                };
                if self.package_scope(&path).as_ref() == Some(&scope) {
                    others.insert(path, Cow::Borrowed(opened.text.as_str()));
                }
            }
        }
        Some(SourceSnapshot {
            scope,
            entry,
            others,
        })
    }

    fn resolve_imports(
        &self,
        uri: &str,
        entry: &ParseResult<Module>,
        entry_source: &str,
        snapshot: &SourceSnapshot<'_>,
    ) -> Option<BTreeMap<String, EditorImport>> {
        let bindings = source_imports(entry.value.as_ref()?);
        self.with_editor_sources(
            uri,
            entry,
            entry_source,
            snapshot,
            |source, paths, dependency| {
                TypecheckDriver::inspect_source_imports(
                    source,
                    paths,
                    dependency,
                    editor_queries(entry, &bindings),
                )
                .ok()
            },
        )
    }

    pub(super) fn inspect_local_symbols(
        &self,
        documents: &DocumentStore,
        uri: &str,
        parsed: &ParseResult<Module>,
        source: &str,
        spelling: &str,
    ) -> Option<EditorLocalSymbols> {
        self.inspect_editor_symbols(documents, uri, parsed, source, spelling, false)
    }

    pub(super) fn inspect_call_labels(
        &self,
        documents: &DocumentStore,
        uri: &str,
        parsed: &ParseResult<Module>,
        source: &str,
        spelling: &str,
    ) -> Option<std::collections::HashMap<crate::Span, Vec<String>>> {
        let symbols =
            self.inspect_editor_symbols(documents, uri, parsed, source, spelling, true)?;
        Some(symbols.call_label_candidates)
    }

    pub(super) fn inspect_c_struct_fields(
        &self,
        documents: &DocumentStore,
        uri: &str,
        parsed: &ParseResult<Module>,
        source: &str,
        spelling: &str,
        field_span: crate::Span,
    ) -> Option<Vec<String>> {
        self.inspect_editor_symbols(documents, uri, parsed, source, spelling, true)?
            .c_struct_field_candidates
            .remove(&field_span)
    }

    fn inspect_editor_symbols(
        &self,
        documents: &DocumentStore,
        uri: &str,
        parsed: &ParseResult<Module>,
        source: &str,
        spelling: &str,
        allow_type_errors: bool,
    ) -> Option<EditorLocalSymbols> {
        let Some(snapshot) = self.source_snapshot(documents, uri) else {
            return TypecheckDriver::inspect_local_symbols(
                parsed.value.as_ref()?,
                spelling,
                allow_type_errors,
            );
        };
        self.with_editor_sources(
            uri,
            parsed,
            source,
            &snapshot,
            |source, paths, dependency| {
                TypecheckDriver::inspect_source_symbols(
                    source,
                    paths,
                    dependency,
                    spelling,
                    allow_type_errors,
                )
            },
        )
    }

    fn with_editor_sources<T>(
        &self,
        uri: &str,
        entry: &ParseResult<Module>,
        entry_source: &str,
        snapshot: &SourceSnapshot<'_>,
        inspect: impl FnOnce(
            &[SourceModuleInput<'_>],
            &[&[crate::parser::path_syntax::PathSyntaxNode]],
            Option<(&PackageResolutionLock, &[TraitEnvironmentArtifact])>,
        ) -> Option<T>,
    ) -> Option<T> {
        let entry_module = entry.value.as_ref()?;
        let root_module = document_module_name(entry_module, uri);
        let mut other = Vec::new();
        for source in snapshot.others.values() {
            let parsed = crate::analysis::analyze_source(source);
            if let Some(module) = parsed
                .value
                .as_ref()
                .filter(|module| parsed.diagnostics.is_empty() && module.header.is_some())
            {
                other.push((document_module_name(module, ""), parsed, source));
            }
        }
        let mut source = vec![SourceModuleInput {
            module_path: &root_module,
            module: entry_module,
            source: Some(entry_source),
        }];
        let mut paths = vec![entry.path_syntax.as_slice()];
        for (name, parsed, text) in &other {
            source.push(SourceModuleInput {
                module_path: name,
                module: parsed.value.as_ref().expect("検査済みソースのAST"),
                source: Some(text),
            });
            paths.push(parsed.path_syntax.as_slice());
        }
        inspect(&source, &paths, self.scope_dependencies(&snapshot.scope))
    }

    pub(super) fn package_scope(&self, file: &Path) -> Option<PathBuf> {
        if self
            .root
            .as_ref()
            .is_some_and(|root| !file.starts_with(root))
        {
            return None;
        }
        let parent = file.parent()?;
        let manifest_parent = parent
            .ancestors()
            .take_while(|directory| {
                self.root
                    .as_ref()
                    .is_none_or(|root| directory.starts_with(root))
            })
            .find(|directory| directory.join("reml.toml").is_file());
        Some(
            manifest_parent
                .or(self.root.as_deref())
                .unwrap_or(parent)
                .to_owned(),
        )
    }

    pub(super) fn architecture_scope(&self, file: &Path) -> Option<(PathBuf, PathBuf)> {
        let scope = if self.architecture_policy.is_some() {
            if let Some(root) = self.root.as_ref().filter(|root| file.starts_with(root)) {
                root.clone()
            } else {
                self.package_scope(file)?
            }
        } else {
            self.package_scope(file)?
        };
        let policy = scope.join(
            self.architecture_policy
                .as_deref()
                .unwrap_or_else(|| Path::new("architecture-policy.json")),
        );
        (self.architecture_policy.is_some() || policy.is_file()).then_some((scope, policy))
    }
}

fn editor_queries<'a>(
    entry: &ParseResult<Module>,
    bindings: &'a [SourceImport<'a>],
) -> Vec<(&'a str, EditorImportQuery<'a>)> {
    bindings
        .iter()
        .map(|binding| {
            let local_name = binding.local.name.as_str();
            let query = standard_target(entry, binding)
                .map(|target| target.editor_query(&binding.target))
                .unwrap_or(EditorImportQuery::LocalName(local_name));
            (local_name, query)
        })
        .collect()
}

fn workspace_inputs<'a>(
    sources: &'a [WorkspaceSource<'_>],
) -> (
    Vec<SourceModuleInput<'a>>,
    Vec<&'a [crate::parser::path_syntax::PathSyntaxNode]>,
) {
    sources
        .iter()
        .map(|source| {
            let input = SourceModuleInput {
                module_path: &source.name,
                module: source.module(),
                source: Some(&source.text),
            };
            (input, source.parsed.path_syntax.as_slice())
        })
        .unzip()
}

pub(super) fn file_uri(path: &Path) -> Option<String> {
    use std::fmt::Write;

    let text = path.to_str()?;
    #[cfg(windows)]
    let text = text.replace('\\', "/");
    let mut uri = String::from("file://");
    if !text.starts_with('/') {
        uri.push('/');
    }
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~:".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            write!(uri, "%{byte:02X}").expect("文字列への書き込み");
        }
    }
    Some(uri)
}

pub(super) fn canonical_open_path(mut path: &Path) -> Option<PathBuf> {
    let mut names = Vec::new();
    loop {
        match path.canonicalize() {
            Ok(mut canonical) => {
                for name in names.into_iter().rev() {
                    canonical.push(name);
                }
                return Some(canonical);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                names.push(path.file_name()?);
                path = path.parent()?;
            }
            Err(_) => return None,
        }
    }
}

pub(super) fn file_path(uri: &str) -> Option<PathBuf> {
    let raw = uri.strip_prefix("file://")?;
    if !raw.starts_with('/') || raw.contains(['\0', '#', '?']) {
        return None;
    }
    let mut bytes = Vec::with_capacity(raw.len());
    let mut rest = raw.as_bytes();
    while let Some((&first, tail)) = rest.split_first() {
        if first == b'%' {
            let hex = std::str::from_utf8(tail.get(..2)?).ok()?;
            let decoded = u8::from_str_radix(hex, 16).ok()?;
            if matches!(decoded, 0 | b'/' | b'\\') {
                return None;
            }
            bytes.push(decoded);
            rest = &tail[2..];
        } else {
            bytes.push(first);
            rest = tail;
        }
    }
    let decoded = String::from_utf8(bytes).ok()?;
    #[cfg(windows)]
    let decoded = decoded.strip_prefix('/').unwrap_or(&decoded);
    let path = PathBuf::from(decoded);
    (path.is_absolute() && !path.components().any(|part| part == Component::ParentDir))
        .then_some(path)
}

fn invalid_lock(path: Option<&str>, detail: &str) -> JsonRpcError {
    JsonRpcError::new(
        JSONRPC_INVALID_PARAMS,
        "依存ロックを読み込めません。",
        Some(
            json!({ "code": "language.package.lsp.invalid_lock", "path": path, "detail": detail }),
        ),
    )
}
