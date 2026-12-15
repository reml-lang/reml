//! Connects generators and terminal operations to the shared native ownership and failure propagation ABI.

use super::*;
use reml_contracts::stdlib::{
    v3::{
        collections_iter_catalog_contract, errors_catalog_contract, system_audit_catalog_contract,
        RecordLayout, SurfaceDeclaration, TypeDeclarationKind,
    },
    PrimitiveType, TypeExpr,
};
use reml_mir::collection_key::{typed_collection_symbol, CollectionKeyLayout};
use std::sync::LazyLock;

pub(super) const FOLD_API: StdApiId = StdApiId::from_canonical_path("std.collections.iter.fold");
pub(super) const TRY_FOLD_API: StdApiId =
    StdApiId::from_canonical_path("std.collections.iter.try_fold");
pub(super) const TRY_COLLECT_API: StdApiId =
    StdApiId::from_canonical_path("std.collections.iter.try_collect");
const COLLECT_LIST_API: StdApiId =
    StdApiId::from_canonical_path("std.collections.iter.collect_list");
const COLLECT_SET_API: StdApiId = StdApiId::from_canonical_path("std.collections.iter.collect_set");
const COLLECT_MAP_API: StdApiId = StdApiId::from_canonical_path("std.collections.iter.collect_map");
const MAP_CONTAINS_KEY_API: StdApiId =
    StdApiId::from_canonical_path("std.collections.map.contains_key");
const MAP_CONTAINS_API: StdApiId = StdApiId::from_canonical_path("std.collections.map.contains");
const MAP_TO_LIST_API: StdApiId = StdApiId::from_canonical_path("std.collections.map.to_list");
const MAP_GET_API: StdApiId = StdApiId::from_canonical_path("std.collections.map.get");
const MAP_FROM_PAIRS_API: StdApiId =
    StdApiId::from_canonical_path("std.collections.map.from_pairs");
const SET_LEN_API: StdApiId = StdApiId::from_canonical_path("std.collections.set.len");
const SET_CONTAINS_API: StdApiId = StdApiId::from_canonical_path("std.collections.set.contains");
const SET_TO_LIST_API: StdApiId = StdApiId::from_canonical_path("std.collections.set.to_list");
const TAKE_API: StdApiId = StdApiId::from_canonical_path("std.collections.iter.take");
const MAP_API: StdApiId = StdApiId::from_canonical_path("std.collections.iter.map");
const FILTER_API: StdApiId = StdApiId::from_canonical_path("std.collections.iter.filter");
const FROM_GENERATOR_API: StdApiId =
    StdApiId::from_canonical_path("std.collections.iter.from_generator");
const ITER_EMPTY_API: StdApiId = StdApiId::from_canonical_path("std.collections.iter.empty");
const ITER_ONCE_API: StdApiId = StdApiId::from_canonical_path("std.collections.iter.once");
const TRY_UNFOLD_API: StdApiId = StdApiId::from_canonical_path("std.collections.iter.try_unfold");
const LIST_EMPTY_API: StdApiId = StdApiId::from_canonical_path("std.collections.list.empty");
const LIST_IS_EMPTY_API: StdApiId = StdApiId::from_canonical_path("std.collections.list.is_empty");
const LIST_APPEND_API: StdApiId = StdApiId::from_canonical_path("std.collections.list.append");
const LIST_LEN_API: StdApiId = StdApiId::from_canonical_path("std.collections.list.len");
const LIST_LENGTH_API: StdApiId = StdApiId::from_canonical_path("std.collections.list.length");
const LIST_POP_FRONT_API: StdApiId =
    StdApiId::from_canonical_path("std.collections.list.pop_front");
const LIST_SINGLETON_API: StdApiId =
    StdApiId::from_canonical_path("std.collections.list.singleton");
const LIST_PUSH_FRONT_API: StdApiId =
    StdApiId::from_canonical_path("std.collections.list.push_front");
const LIST_ITER_API: StdApiId = StdApiId::from_canonical_path("std.collections.list.iter");
const LIST_FROM_ITER_API: StdApiId =
    StdApiId::from_canonical_path("std.collections.list.from_iter");
const DIAGNOSTIC_FROM_ERROR_API: StdApiId =
    StdApiId::from_canonical_path("std.errors.diagnostic.from_error");

#[derive(Clone, Copy)]
pub(super) enum SequenceRuntime {
    FromFn,
    FromGenerator,
    IterEmpty,
    IterOnce,
    IterForOpen,
    IterForNext,
    TryUnfold,
    Map,
    Filter,
    Take,
    Fold,
    TryFold,
    TryCollect,
    TryCollectAudited,
    CollectList,
    CollectSet,
    CollectMap,
    MapContainsKey,
    MapGet,
    MapFromPairs,
    MapToList,
    SetLen,
    SetContains,
    SetToList,
    ListEmpty,
    ListIsEmpty,
    ListAppend,
    ListLen,
    ListPopFront,
    ListSingleton,
    ListPushFront,
    ListIter,
    ListFromIter,
    DiagnosticFromError,
}

impl SequenceRuntime {
    pub(super) fn from_api(api: StdApiId) -> Option<Self> {
        match api {
            FOLD_API => Some(Self::Fold),
            TRY_FOLD_API => Some(Self::TryFold),
            TRY_COLLECT_API => Some(Self::TryCollect),
            COLLECT_LIST_API => Some(Self::CollectList),
            COLLECT_SET_API => Some(Self::CollectSet),
            COLLECT_MAP_API => Some(Self::CollectMap),
            MAP_CONTAINS_KEY_API | MAP_CONTAINS_API => Some(Self::MapContainsKey),
            MAP_GET_API => Some(Self::MapGet),
            MAP_FROM_PAIRS_API => Some(Self::MapFromPairs),
            MAP_TO_LIST_API => Some(Self::MapToList),
            SET_LEN_API => Some(Self::SetLen),
            SET_CONTAINS_API => Some(Self::SetContains),
            SET_TO_LIST_API => Some(Self::SetToList),
            TAKE_API => Some(Self::Take),
            MAP_API => Some(Self::Map),
            FILTER_API => Some(Self::Filter),
            FROM_GENERATOR_API => Some(Self::FromGenerator),
            ITER_EMPTY_API => Some(Self::IterEmpty),
            ITER_ONCE_API => Some(Self::IterOnce),
            TRY_UNFOLD_API => Some(Self::TryUnfold),
            LIST_EMPTY_API => Some(Self::ListEmpty),
            LIST_IS_EMPTY_API => Some(Self::ListIsEmpty),
            LIST_APPEND_API => Some(Self::ListAppend),
            LIST_LEN_API | LIST_LENGTH_API => Some(Self::ListLen),
            LIST_POP_FRONT_API => Some(Self::ListPopFront),
            LIST_SINGLETON_API => Some(Self::ListSingleton),
            LIST_PUSH_FRONT_API => Some(Self::ListPushFront),
            LIST_ITER_API => Some(Self::ListIter),
            LIST_FROM_ITER_API => Some(Self::ListFromIter),
            DIAGNOSTIC_FROM_ERROR_API => Some(Self::DiagnosticFromError),
            _ => None,
        }
    }

    pub(super) fn symbol(self) -> &'static str {
        match self {
            Self::FromFn => "Generator_u002Efrom_fn",
            Self::FromGenerator => "reml_std_collections_iter_from_generator",
            Self::IterEmpty => "reml_std_collections_iter_empty",
            Self::IterOnce => "reml_std_collections_iter_once",
            Self::IterForOpen => reml_mir::ITER_FOR_OPEN_SYMBOL,
            Self::IterForNext => reml_mir::ITER_FOR_NEXT_SYMBOL,
            Self::TryUnfold => "reml_std_collections_iter_try_unfold",
            Self::Map => "reml_std_collections_iter_map",
            Self::Filter => "reml_std_collections_iter_filter",
            Self::Take => "reml_std_collections_iter_take",
            Self::Fold => "reml_iter_fold_propagating",
            Self::TryFold => "reml_iter_try_fold_propagating",
            Self::TryCollect => "reml_iter_try_collect_propagating",
            Self::TryCollectAudited => "reml_iter_try_collect_audited",
            Self::CollectList => "reml_iter_collect_list_propagating",
            Self::CollectSet => "reml_iter_collect_set_propagating",
            Self::CollectMap => "reml_iter_collect_map_propagating",
            Self::MapContainsKey => "reml_std_collections_map_contains_key",
            Self::MapGet => "reml_std_collections_map_get",
            Self::MapFromPairs => "reml_std_collections_map_from_pairs",
            Self::MapToList => "reml_std_collections_map_to_list",
            Self::SetLen => "reml_std_collections_set_len",
            Self::SetContains => "reml_std_collections_set_contains",
            Self::SetToList => "reml_std_collections_set_to_list",
            Self::ListEmpty => "reml_std_collections_list_empty",
            Self::ListIsEmpty => "std_u002Ecollections_u002Elist_u002Eis_empty",
            Self::ListAppend => "reml_std_collections_list_append",
            Self::ListLen => "reml_std_collections_list_len",
            Self::ListPopFront => "std_u002Ecollections_u002Elist_u002Epop_front",
            Self::ListSingleton => "reml_std_collections_list_singleton",
            Self::ListPushFront => "reml_std_collections_list_push_front",
            Self::ListIter => "reml_std_collections_list_iter",
            Self::ListFromIter => "reml_std_collections_list_from_iter",
            Self::DiagnosticFromError => "reml_diagnostic_from_collect_error",
        }
    }

    pub(super) fn returns_bool(self) -> bool {
        matches!(
            self,
            Self::SetContains | Self::MapContainsKey | Self::ListIsEmpty
        )
    }
}

impl TypeTable {
    // Key type that preserves value equality, iteration order, and collision reporting after type erasure.
    fn supports_collection_key(&self, ty: ScalarType) -> bool {
        self.collection_key_supported(ty, &mut std::collections::BTreeSet::new())
    }

    fn collection_key_supported(
        &self,
        ty: ScalarType,
        active: &mut std::collections::BTreeSet<usize>,
    ) -> bool {
        match ty {
            ScalarType::Tuple(layout) => self.tuples[layout]
                .iter()
                .all(|field| self.collection_key_supported(*field, active)),
            ScalarType::Record(layout) => self.records[layout]
                .iter()
                .all(|(_, field)| self.collection_key_supported(*field, active)),
            ScalarType::Option(layout) => {
                self.collection_key_supported(self.options[layout], active)
            }
            ScalarType::Result(layout) => self.results[layout]
                .iter()
                .all(|field| self.collection_key_supported(*field, active)),
            ScalarType::Sum(index) => {
                if !active.insert(index) {
                    return true;
                }
                let supported = self.sum_key_fields[index].as_ref().is_some_and(|fields| {
                    fields
                        .iter()
                        .all(|field| self.collection_key_supported(*field, active))
                });
                active.remove(&index);
                supported
            }
            ScalarType::Int(_)
            | ScalarType::Float32
            | ScalarType::Float64
            | ScalarType::Str
            | ScalarType::Bool
            | ScalarType::Char
            | ScalarType::Unit => true,
            _ => false,
        }
    }
}

struct CollectorContract {
    records: BTreeMap<String, RecordLayout>,
    tags: BTreeMap<String, i32>,
}

static DIAGNOSTIC_LAYOUT: LazyLock<RecordLayout> = LazyLock::new(|| {
    errors_catalog_contract()
        .surfaces
        .into_iter()
        .find_map(|entry| match entry.declaration {
            SurfaceDeclaration::Type(declaration) if entry.canonical_path == "Diagnostic" => {
                let TypeDeclarationKind::Record { fields } = declaration.declaration else {
                    return None;
                };
                RecordLayout::from_fields(fields).ok()
            }
            _ => None,
        })
        .expect("Diagnostic の ABI 配置")
});

static COLLECTOR_CONTRACT: LazyLock<CollectorContract> = LazyLock::new(|| {
    let mut records = BTreeMap::new();
    let mut tags = BTreeMap::new();
    for entry in collections_iter_catalog_contract()
        .surfaces
        .into_iter()
        .chain(system_audit_catalog_contract().surfaces)
    {
        let path = entry.canonical_path;
        match entry.declaration {
            SurfaceDeclaration::Type(declaration)
                if matches!(
                    path.as_str(),
                    "CollectOutcome" | "CollectFailure" | "CollectError" | "AuditEnvelope"
                ) =>
            {
                if let TypeDeclarationKind::Record { fields } = declaration.declaration {
                    records.insert(
                        path,
                        RecordLayout::from_fields(fields).expect("収集結果の ABI 配置"),
                    );
                }
            }
            SurfaceDeclaration::Constructor(declaration) => {
                if let Some(tag) = declaration.explicit_tag {
                    tags.insert(path, i32::try_from(tag).expect("収集エラーの ABI タグ"));
                }
            }
            _ => {}
        }
    }
    CollectorContract { records, tags }
});

pub(super) fn collect_error_tag(name: &str) -> Option<i32> {
    collector_tag("CollectErrorKind", name)
}

pub(super) fn try_collect_error_tag(name: &str) -> Option<i32> {
    collector_tag("TryCollectError", name)
}

fn collector_tag(owner: &str, name: &str) -> Option<i32> {
    let leaf = match name.split_once("::") {
        Some((actual, leaf)) if actual == owner => leaf,
        Some(_) => return None,
        None => name,
    };
    COLLECTOR_CONTRACT
        .tags
        .get(&format!("{owner}::{leaf}"))
        .copied()
}

impl TypeTable {
    pub(super) fn diagnostic_field(&mut self, name: &str) -> Result<(usize, ScalarType), String> {
        let (slot, field) = DIAGNOSTIC_LAYOUT
            .fields()
            .iter()
            .enumerate()
            .find(|(_, field)| field.name == name)
            .ok_or_else(|| format!("Diagnostic に {name} フィールドがありません"))?;
        let ty = self
            .collector_field_type(&field.ty, None)
            .map_err(|_| format!("この代替バックエンドでは Diagnostic.{name} の型は未対応です"))?;
        Ok((slot, ty))
    }

    pub(super) fn collector_type(
        &mut self,
        token: &str,
        level: usize,
    ) -> Result<Option<ScalarType>, String> {
        for (prefix, name) in [
            ("CollectOutcome<", "CollectOutcome"),
            ("CollectFailure<", "CollectFailure"),
        ] {
            if let Some(payload) = token
                .strip_prefix(prefix)
                .and_then(|ty| ty.strip_suffix('>'))
            {
                let value = self.parse(payload, level + 1)?;
                return self.collector_record(name, Some(value)).map(Some);
            }
        }
        if let Some(arguments) = token
            .strip_prefix("TryCollectError<")
            .and_then(|ty| ty.strip_suffix('>'))
        {
            let [item, builder] = split_fields(arguments)?[..] else {
                return Err("TryCollectError の型引数が不正です".into());
            };
            let types = [
                self.parse(item, level + 1)?,
                self.parse(builder, level + 1)?,
                self.collector_record("CollectError", None)?,
            ];
            return Ok(Some(ScalarType::TryCollectError(intern_layout(
                &mut self.try_collect_errors,
                types,
            ))));
        }
        if let Some(arguments) = token
            .strip_prefix("Map<")
            .and_then(|ty| ty.strip_suffix('>'))
        {
            let [key, value] = split_fields(arguments)?[..] else {
                return Err("キーと値の型引数が必要です".into());
            };
            let layout = [self.parse(key, level + 1)?, self.parse(value, level + 1)?];
            return Ok(Some(ScalarType::Map(intern_layout(
                &mut self.entries,
                layout,
            ))));
        }
        Ok(Some(match token {
            "CollectErrorKind" => ScalarType::CollectErrorKind,
            "Json" => ScalarType::AuditJson,
            reml_contracts::stdlib::v3::AUDIT_ENVELOPE_TYPE => {
                self.collector_record("AuditEnvelope", None)?
            }
            "AuditEnvelope" => {
                let standard = self.collector_record(token, None)?;
                if let Some(fields) = self.named_fields.get(token).cloned() {
                    let source = self.record(fields, level)?;
                    if let (ScalarType::Record(source), ScalarType::Record(standard)) =
                        (source, standard)
                    {
                        let source = &self.records[source];
                        let standard = &self.records[standard];
                        // Match legacy MIR short names to standard layouts while preserving user-defined layouts.
                        if source.len() != standard.len()
                            || !source.iter().all(|field| standard.contains(field))
                        {
                            return Ok(None);
                        }
                    }
                }
                standard
            }
            "CollectError" => self.collector_record(token, None)?,
            _ => return Ok(None),
        }))
    }

    fn collector_record(
        &mut self,
        name: &str,
        value: Option<ScalarType>,
    ) -> Result<ScalarType, String> {
        let layout = COLLECTOR_CONTRACT
            .records
            .get(name)
            .ok_or("収集結果の ABI 配置がありません")?;
        // Access read-only values from the C runtime by public contract slot order.
        let fields = layout
            .fields()
            .iter()
            .map(|field| {
                let ty = self.collector_field_type(&field.ty, value)?;
                Ok((field.name.clone(), ty))
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(ScalarType::Record(intern_layout(&mut self.records, fields)))
    }

    fn collector_field_type(
        &mut self,
        ty: &TypeExpr,
        value: Option<ScalarType>,
    ) -> Result<ScalarType, String> {
        match ty {
            TypeExpr::Variable { name } if matches!(name.as_str(), "T" | "E") => {
                value.ok_or("収集結果の型引数がありません".into())
            }
            TypeExpr::Primitive {
                primitive: PrimitiveType::String,
            } => Ok(ScalarType::Str),
            TypeExpr::Named { path, arguments } => match (path.as_str(), arguments.as_slice()) {
                ("Uuid" | "CapabilityId", []) => Ok(ScalarType::Str),
                ("Json", []) => Ok(ScalarType::AuditJson),
                ("CollectErrorKind", []) => Ok(ScalarType::CollectErrorKind),
                ("AuditEnvelope", []) => self.collector_record(path, None),
                ("Option", [inner]) => {
                    let inner = self.collector_field_type(inner, value)?;
                    Ok(ScalarType::Option(intern_layout(&mut self.options, inner)))
                }
                ("Map", [key, element]) => {
                    let layout = [
                        self.collector_field_type(key, value)?,
                        self.collector_field_type(element, value)?,
                    ];
                    Ok(ScalarType::Map(intern_layout(&mut self.entries, layout)))
                }
                ("Str", []) => Ok(ScalarType::Str),
                _ => Err(format!("収集結果のフィールド型 {ty:?} は未対応です")),
            },
            _ => Err(format!("収集結果のフィールド型 {ty:?} は未対応です")),
        }
    }

    fn collection_result(&mut self, value: ScalarType) -> Result<ScalarType, String> {
        let outcome = self.collector_record("CollectOutcome", Some(value))?;
        let error = self.collector_record("CollectError", None)?;
        Ok(ScalarType::Result(intern_layout(
            &mut self.results,
            [outcome, error],
        )))
    }
}

impl Lowerer<'_> {
    pub(super) fn sequence_call(
        &mut self,
        id: usize,
        runtime: SequenceRuntime,
        args: &[usize],
        ty: ScalarType,
        scope: &Scope,
        depth: usize,
    ) -> Result<Value, LowerError> {
        use ScalarType::{
            Closure, Generator, Iter, List, Map as MapType, Option as OptionType, Set, Tuple,
        };
        use SequenceRuntime::*;

        let runtime = match (runtime, args.len()) {
            (TryCollect, 5) => TryCollectAudited,
            _ => runtime,
        };
        let mut values = Vec::new();
        let mut types = Vec::new();
        for arg in args {
            let (value, ty) = self.expression(*arg, scope, depth)?;
            values.push(self.track_temporary(value));
            types.push(ty);
        }
        let table = &self.module.types;
        let boxed_indices: &[usize] = match (runtime, types.as_slice(), ty) {
            (FromFn, [Closure(callback)], Generator(element))
                if table.callables[*callback].params.is_empty()
                    && matches!(table.callables[*callback].result, OptionType(payload)
                        if table.options[payload] == table.sequence_elements[element]) =>
            {
                &[]
            }
            (FromGenerator, [Generator(element)], Iter(result))
            | (ListIter, [List(element)], Iter(result))
            | (Take, [Iter(element), ScalarType::Int(INT64)], Iter(result))
                if *element == result =>
            {
                &[]
            }
            (Map, [Iter(element), Closure(callback)], Iter(result))
                if table.callables[*callback].params == [table.sequence_elements[*element]]
                    && table.callables[*callback].result == table.sequence_elements[result] =>
            {
                &[]
            }
            (Filter, [Iter(element), Closure(callback)], Iter(result))
                if *element == result
                    && table.callables[*callback].params == [table.sequence_elements[*element]]
                    && table.callables[*callback].result == ScalarType::Bool =>
            {
                &[]
            }
            (ListEmpty, [], List(_)) | (IterEmpty, [], Iter(_)) => &[],
            (ListLen, [List(_)], ScalarType::Int(INT64)) => &[],
            (ListIsEmpty, [List(_)], ScalarType::Bool) => &[],
            (ListAppend, [List(left), List(right)], List(result))
                if *left == result && *right == result =>
            {
                &[]
            }
            (ListPopFront, [list @ List(element)], OptionType(result))
                if matches!(table.options[result], Tuple(pair)
                    if table.tuples[pair].as_slice() == [table.sequence_elements[*element], *list]) =>
            {
                &[]
            }
            (ListSingleton, [argument], List(result)) | (IterOnce, [argument], Iter(result))
                if *argument == table.sequence_elements[result] =>
            {
                &[0]
            }
            (TryUnfold, [state, Closure(callback)], Iter(element)) => {
                let callback = &table.callables[*callback];
                let (ScalarType::Result(step), ScalarType::Result(item)) =
                    (callback.result, table.sequence_elements[element])
                else {
                    return Err(
                        self.error(id, "try_unfold のコールバックと要素には Result が必要です")
                    );
                };
                let [step_value, step_error] = table.results[step];
                let [value, error] = table.results[item];
                if callback.params != [*state]
                    || step_error != error
                    || !matches!(step_value, OptionType(option)
                        if matches!(table.options[option], Tuple(pair)
                            if table.tuples[pair].as_slice() == [value, *state]))
                {
                    return Err(self.error(id, "try_unfold の状態・要素・エラー型が一致しません"));
                }
                &[0]
            }
            (ListPushFront, [List(element), argument], List(result))
                if *element == result && *argument == table.sequence_elements[result] =>
            {
                &[1]
            }
            (Fold, [Iter(element), initial, Closure(callback)], result)
                if *initial == result
                    && table.callables[*callback].params
                        == [result, table.sequence_elements[*element]]
                    && table.callables[*callback].result == result =>
            {
                &[1]
            }
            (TryFold, [Iter(element), initial, Closure(callback)], ScalarType::Result(result))
                if *initial == table.results[result][0]
                    && table.callables[*callback].params
                        == [*initial, table.sequence_elements[*element]]
                    && table.callables[*callback].result == ty =>
            {
                &[1]
            }
            (
                TryCollect | TryCollectAudited,
                [Iter(element), builder, Closure(push), Closure(finish), audit @ ..],
                ScalarType::Result(result),
            ) if matches!(audit, [] | [ScalarType::Int(INT64)]) => {
                let (ScalarType::Result(input), ScalarType::Record(failure)) =
                    (table.sequence_elements[*element], table.results[result][1])
                else {
                    return Err(self.error(id, "try_collect の入力と公開結果型が一致しません"));
                };
                let Some((field, ScalarType::TryCollectError(errors))) =
                    table.records[failure].first()
                else {
                    return Err(self.error(id, "try_collect の失敗結果にエラーがありません"));
                };
                let [item, item_error] = table.results[input];
                let [reported_item, collector_error, _] = table.try_collect_errors[*errors];
                let push = &table.callables[*push];
                let finish = &table.callables[*finish];
                if field != "error"
                    || item_error != reported_item
                    || push.params != [*builder, item]
                    || !matches!(push.result, ScalarType::Result(index)
                        if table.results[index] == [ScalarType::Unit, collector_error])
                    || finish.params != [*builder]
                {
                    return Err(
                        self.error(id, "try_collect の静的 Collector シグネチャが一致しません")
                    );
                }
                self.check_type(id, finish.result, table.results[result][0])?;
                &[1]
            }
            (ListFromIter, [Iter(element)], ScalarType::Result(result)) => {
                let [value, error] = table.results[result];
                self.check_type(id, value, List(*element))?;
                let expected = self
                    .module
                    .types
                    .collector_record("CollectError", None)
                    .map_err(|message| self.error(id, message))?;
                self.check_type(id, error, expected)?;
                &[]
            }
            (CollectList | CollectSet | CollectMap, [Iter(element)], result) => {
                let container = match runtime {
                    CollectList => List(*element),
                    CollectSet
                        if table.supports_collection_key(table.sequence_elements[*element]) =>
                    {
                        Set(*element)
                    }
                    CollectSet => {
                        return Err(
                            self.error(id, "collect_set の要素型に対応する値比較がありません")
                        )
                    }
                    CollectMap => {
                        let Tuple(pair) = table.sequence_elements[*element] else {
                            return Err(self.error(id, "collect_map にはキーと値の組が必要です"));
                        };
                        let [key, value] = table.tuples[pair][..] else {
                            return Err(self.error(id, "collect_map にはキーと値の組が必要です"));
                        };
                        if !table.supports_collection_key(key) {
                            return Err(
                                self.error(id, "collect_map のキー型に対応する値比較がありません")
                            );
                        }
                        let layout = intern_layout(&mut self.module.types.entries, [key, value]);
                        MapType(layout)
                    }
                    _ => unreachable!("収集操作は照合済み"),
                };
                let expected = self
                    .module
                    .types
                    .collection_result(container)
                    .map_err(|message| self.error(id, message))?;
                self.check_type(id, result, expected)?;
                &[]
            }
            (SetLen, [Set(_)], ScalarType::Int(INT64)) => &[],
            (SetToList, [Set(element)], List(result)) if *element == result => &[],
            (SetContains, [Set(element), argument], ScalarType::Bool)
                if *argument == table.sequence_elements[*element]
                    && table.supports_collection_key(*argument) =>
            {
                &[1]
            }
            (MapContainsKey, [MapType(map), key], ScalarType::Bool)
                if *key == table.entries[*map][0] && table.supports_collection_key(*key) =>
            {
                &[1]
            }
            (MapGet, [MapType(map), key], OptionType(result))
                if table.entries[*map] == [*key, table.options[result]]
                    && table.supports_collection_key(*key) =>
            {
                &[1]
            }
            (MapFromPairs, [List(element)], ScalarType::Result(result)) => {
                let [value, error] = table.results[result];
                if !matches!(value, MapType(map) if matches!(table.sequence_elements[*element], Tuple(pair)
                    if table.tuples[pair].as_slice() == table.entries[map]
                        && table.supports_collection_key(table.entries[map][0])))
                {
                    return Err(
                        self.error(id, "map.from_pairs には比較できるキーと値の組が必要です")
                    );
                }
                let expected = self
                    .module
                    .types
                    .collector_record("CollectError", None)
                    .map_err(|message| self.error(id, message))?;
                self.check_type(id, error, expected)?;
                &[]
            }
            (MapToList, [MapType(map)], List(element))
                if matches!(table.sequence_elements[element], Tuple(pair)
                    if table.tuples[pair].as_slice() == table.entries[*map]
                        && table.supports_collection_key(table.entries[*map][0])) =>
            {
                &[]
            }
            (DiagnosticFromError, [error], ScalarType::Diagnostic) => {
                let expected = self
                    .module
                    .types
                    .collector_record("CollectError", None)
                    .map_err(|message| self.error(id, message))?;
                self.check_type(id, *error, expected)?;
                &[]
            }
            _ => return Err(self.error(id, format!("{} の型付き引数が不正です", runtime.symbol()))),
        };
        let mut arguments = values.clone();
        let mut boxed_temporaries = Vec::new();
        for &index in boxed_indices {
            let original = values[index];
            let ty = types[index];
            // Keep references to both the Str buffer owned by the box and the buffer owned by the original argument.
            if ty == ScalarType::Str {
                self.retain(original);
            }
            let boxed = self.box_field(original, ty);
            arguments[index] = boxed;
            if boxed != original {
                boxed_temporaries.push(self.track_temporary(boxed));
            }
        }
        let fold = matches!(runtime, Fold);
        let result = self.value(if fold {
            Self::field_storage_type(ty)
        } else {
            ty
        });
        if matches!(runtime, TryCollect | TryCollectAudited) {
            // The runtime consumes the builder. Clean up the original reference as an ordinary temporary.
            self.retain(arguments[1]);
        }
        if matches!(runtime, TryCollectAudited) {
            arguments.push(self.constant(1, ScalarType::Int(INT64)));
        }
        let layout = if typed_collection_symbol(runtime.symbol()).is_some() {
            let result_ty =
                super::specialize::apply_arguments(&self.expr(id)?.ty, self.type_arguments);
            CollectionKeyLayout::for_collection(
                &result_ty,
                &self.module.types.named_fields,
                &self.module.types.sums,
            )
            .map(|layout| {
                let index = self.module.strings.len();
                self.module
                    .strings
                    .push(serde_json::to_string(&layout).expect("MIR キーレイアウトの直列化"));
                index
            })
        } else {
            None
        };
        let call = Operation::SequenceCall(result, runtime, arguments, layout);
        if matches!(
            runtime,
            Fold | TryFold
                | TryCollect
                | TryCollectAudited
                | CollectList
                | ListFromIter
                | CollectSet
                | CollectMap
        ) {
            self.call_operation(call)?;
        } else {
            self.push(call);
        }
        for boxed in boxed_temporaries.into_iter().rev() {
            self.release(boxed);
        }
        for value in values.into_iter().rev() {
            self.release(value);
        }
        Ok(if fold {
            self.take_aggregate_field(result, result, ty)
        } else {
            result
        })
    }
}
