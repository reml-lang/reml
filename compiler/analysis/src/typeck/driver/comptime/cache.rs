//! 型検査と依存解決を済ませたコンパイル時計算の確定値を再利用する。

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::Duration;

use super::EvaluationLimits;
use reml_contracts::trait_environment::PackageComptimeValue;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::super::{
    DeclKind, Type, TypeAnnot, TypeDeclBody, TypeEnv, TypeKind, TypeTupleElement, TypecheckConfig,
};
use super::{decode_package_value, encode_package_value, TypedExpr};
use crate::parser::ParserDriver;

const CACHE_SCHEMA: &str = "reml.comptime-cache/1";
const MAX_ENTRY_BYTES: u64 = 16 * 1024 * 1024;

pub(super) fn evaluation_budget() -> EvaluationLimits {
    EvaluationLimits {
        max_steps: 100_000,
        max_call_depth: 64,
        max_allocation_bytes: 16 * 1024 * 1024,
        wall_time: Duration::from_secs(5),
        max_cleanup_steps: 100_000,
        cleanup_wall_time: Duration::from_secs(5),
    }
}

#[derive(Debug)]
pub(in crate::typeck) struct ComptimeCache {
    evaluator: &'static str,
    directory: PathBuf,
    target: String,
    dependency_environment: Option<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Inputs {
    schema: String,
    evaluator: String,
    compiler: String,
    mir_schema: String,
    stdlib_schema: String,
    target: String,
    evaluation_host: (String, String),
    unicode_data: BTreeMap<String, String>,
    dependencies: Option<String>,
    result_type: String,
    initializer_sha256: String,
    budget: (u64, usize, u64, u128, u64, u128),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    inputs: Inputs,
    value: PackageComptimeValue,
    value_sha256: String,
}

impl ComptimeCache {
    pub(in crate::typeck) fn from_config(
        config: &TypecheckConfig,
        dependency_environment: Option<&str>,
    ) -> Option<Self> {
        let options = config.comptime_cache.as_ref()?;
        Some(Self {
            evaluator: config.comptime_evaluator?.version,
            directory: options.directory.clone(),
            target: serde_json::to_string(&(&options.target, &config.native_target)).ok()?,
            dependency_environment: dependency_environment.map(str::to_owned),
        })
    }

    pub(super) fn entry(
        &self,
        initializer: &[u8],
        ty: &str,
        budget: &EvaluationLimits,
    ) -> Option<CacheSlot> {
        let inputs = Inputs {
            schema: CACHE_SCHEMA.into(),
            evaluator: self.evaluator.into(),
            compiler: env!("CARGO_PKG_VERSION").into(),
            mir_schema: reml_mir::MIR_SCHEMA_VERSION.into(),
            stdlib_schema: reml_contracts::stdlib::v3::STDLIB_CONTRACT_V3_SCHEMA_VERSION.into(),
            target: self.target.clone(),
            evaluation_host: (std::env::consts::OS.into(), std::env::consts::ARCH.into()),
            // 現在の文字処理は UTF-8 の転記だけで、Unicode テーブルを参照しない。
            unicode_data: BTreeMap::new(),
            dependencies: self.dependency_environment.clone(),
            result_type: ty.into(),
            initializer_sha256: sha256(initializer),
            budget: (
                budget.max_steps,
                budget.max_call_depth,
                budget.max_allocation_bytes,
                budget.wall_time.as_nanos(),
                budget.max_cleanup_steps,
                budget.cleanup_wall_time.as_nanos(),
            ),
        };
        let key = sha256(&serde_json::to_vec(&inputs).ok()?);
        Some(CacheSlot {
            path: self.directory.join(format!("{key}.json")),
            inputs,
        })
    }
}

pub(super) struct CacheSlot {
    path: PathBuf,
    inputs: Inputs,
}

impl CacheSlot {
    pub(super) fn load(
        &self,
        expr: &TypedExpr,
        expected: Option<&Type>,
        env: &TypeEnv,
    ) -> Option<TypedExpr> {
        let mut bytes = Vec::new();
        let file = File::open(&self.path).ok()?;
        file.take(MAX_ENTRY_BYTES + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() as u64 > MAX_ENTRY_BYTES {
            return None;
        }
        let entry: Entry = serde_json::from_slice(&bytes).ok()?;
        if entry.inputs != self.inputs
            || entry.value_sha256 != sha256(&serde_json::to_vec(&entry.value).ok()?)
        {
            return None;
        }
        let inferred;
        let ty = match expected {
            Some(ty) => ty,
            None => {
                inferred = result_type(&expr.ty, env)?;
                &inferred
            }
        };
        decode_package_value(&entry.value, ty, expr.span).filter(|value| value.ty == expr.ty)
    }

    pub(super) fn publish(self, value: &TypedExpr) -> Option<()> {
        let value = encode_package_value(value)?;
        let entry = Entry {
            inputs: self.inputs,
            value_sha256: sha256(&serde_json::to_vec(&value).ok()?),
            value,
        };
        let bytes = serde_json::to_vec(&entry).ok()?;
        if bytes.len() as u64 > MAX_ENTRY_BYTES {
            return None;
        }
        let directory = self.path.parent()?;
        fs::create_dir_all(directory).ok()?;
        let mut temp = tempfile::NamedTempFile::new_in(directory).ok()?;
        temp.write_all(&bytes).ok()?;
        temp.as_file().sync_all().ok()?;
        temp.persist(self.path).ok()?;
        Some(())
    }
}

fn result_type(label: &str, env: &TypeEnv) -> Option<Type> {
    let parsed = ParserDriver::parse(&format!("type alias ComptimeResult = {label}"));
    if !parsed.diagnostics.is_empty() {
        return None;
    }
    let module = parsed.value?;
    let [decl] = module.decls.as_slice() else {
        return None;
    };
    let DeclKind::Type { decl } = &decl.kind else {
        return None;
    };
    let Some(TypeDeclBody::Alias { mut ty }) = decl.body.clone() else {
        return None;
    };
    restore_tuple_annotations(&mut ty);
    let mut violations = Vec::new();
    let result = super::super::type_from_annotation(&ty, None, env, &mut violations)?;
    violations.is_empty().then_some(result)
}

fn restore_tuple_annotations(annotation: &mut TypeAnnot) {
    match &mut annotation.kind {
        TypeKind::App { callee, args } => {
            args.iter_mut().for_each(restore_tuple_annotations);
            if callee.name == "Tuple" {
                annotation.kind = TypeKind::Tuple {
                    elements: std::mem::take(args)
                        .into_iter()
                        .map(|ty| TypeTupleElement { label: None, ty })
                        .collect(),
                };
            }
        }
        TypeKind::Array { element, .. } | TypeKind::Slice { element } => {
            restore_tuple_annotations(element);
        }
        TypeKind::Tuple { elements } => {
            for element in elements {
                restore_tuple_annotations(&mut element.ty);
            }
        }
        TypeKind::Record { fields } => {
            for field in fields {
                restore_tuple_annotations(&mut field.ty);
            }
        }
        _ => {}
    }
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
