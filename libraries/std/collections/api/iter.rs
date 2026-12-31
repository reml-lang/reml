//! `std.collections.iter` authoring source. `Iter` and its basic operations are in
//! `base.builtin.iter`.

use super::builtin_iter_catalog::{
    count, native_abi, parameter, signature, type_parameter, value_execution, value_frontend,
    value_surface, IterSupport,
};
use super::StdlibContractV3;
use crate::stdlib::{EffectSet, Ownership, PrimitiveType, Signature, TypeExpr, TypeParameter};

pub const ITER_MAX_WITH_KEY: &str = "std.collections.iter.max_with_key";
const CHUNKS: &str = "std.collections.iter.chunks";
const WINDOWS: &str = "std.collections.iter.windows";
const COLLECT_SET: &str = "std.collections.iter.collect_set";
const COLLECT_TABLE: &str = "std.collections.iter.collect_table";

const VALUES: &[(&str, &str)] = &[
    (CHUNKS, "iter_transform"),
    (WINDOWS, "iter_transform"),
    (ITER_MAX_WITH_KEY, "iter_terminal"),
    (COLLECT_SET, "iter_collector"),
    (COLLECT_TABLE, "iter_collector"),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut contract = StdlibContractV3::default();
    for (path, subfamily) in VALUES {
        let source = if *path == ITER_MAX_WITH_KEY {
            "runtime/src/collections_iter_abi.rs"
        } else {
            "runtime/src/lib.rs"
        };
        let (symbol, parameters) = match *path {
            CHUNKS => (
                "reml_std_collections_iter_chunks",
                vec![parameter("iter"), count()],
            ),
            WINDOWS => (
                "reml_std_collections_iter_windows",
                vec![parameter("iter"), count()],
            ),
            ITER_MAX_WITH_KEY => (
                "reml_std_collections_iter_max_with_key_v1",
                vec![parameter("iter"), parameter("closure")],
            ),
            COLLECT_SET => (
                "reml_std_collections_iter_collect_set",
                vec![parameter("iter")],
            ),
            COLLECT_TABLE => (
                "reml_std_collections_iter_collect_table_v2",
                vec![parameter("iter")],
            ),
            _ => unreachable!("fixed iter path"),
        };
        let mut abi = native_abi(path, symbol, source, parameters);
        if *path == COLLECT_TABLE {
            abi.providers[0].abi_variant = "std-collections-iter-table-v2".into();
        }
        contract.surfaces.push(value_surface(path, subfamily));
        contract
            .frontend
            .push(value_frontend(path, iter_signature(path)));
        contract
            .execution
            .push(value_execution(path, Some(source), support(path)));
        contract.artifact_abis.push(abi);
    }
    contract
}

fn support(path: &str) -> IterSupport {
    match path {
        ITER_MAX_WITH_KEY => IterSupport {
            mir_evidence: Some(
                "tools/reml/tests/fixtures/reliability/modules/iter_max_with_key.reml",
            ),
            ..IterSupport::default()
        },
        COLLECT_TABLE => IterSupport {
            mir_evidence: Some(
                "tools/reml/tests/fixtures/reliability/collections/table_storage.reml",
            ),
            wasm_unsupported: true,
            apple_silicon_only: true,
            ..IterSupport::default()
        },
        _ => IterSupport::default(),
    }
}

fn iter_signature(path: &str) -> Signature {
    let v = |name: &str| TypeExpr::variable(name);
    let named = |name: &str, arguments| TypeExpr::named(name, arguments);
    let iter = |value| named("Iter", vec![value]);
    let tuple = |left, right| named("Tuple", vec![left, right]);
    let fallible = |value| named("Result", vec![value, named("CollectError", vec![])]);
    let collected = |value| fallible(named("CollectOutcome", vec![value]));
    let constrained = |name: &str, constraints: &[&str]| TypeParameter {
        constraints: constraints.iter().map(|name| (*name).into()).collect(),
        ..type_parameter(name)
    };
    let argument = |index: usize, ty| (format!("arg{index}"), ty);
    let mut effects: &[&str] = &[];
    let (type_parameters, inputs, output) = match path {
        CHUNKS | WINDOWS => (
            vec![type_parameter("T")],
            vec![
                argument(0, iter(v("T"))),
                argument(1, TypeExpr::primitive(PrimitiveType::Int)),
            ],
            fallible(iter(named("List", vec![v("T")]))),
        ),
        ITER_MAX_WITH_KEY => {
            effects = &["mem", "panic"];
            let key = TypeExpr::Function {
                parameters: vec![v("T")],
                result: Box::new(v("K")),
                effects: EffectSet::default(),
            };
            (
                vec![
                    constrained("T", &["Shareable"]),
                    constrained("K", &["CollectionKey"]),
                ],
                vec![("self".into(), iter(v("T"))), ("key".into(), key)],
                named("Option", vec![tuple(v("T"), v("K"))]),
            )
        }
        COLLECT_SET => (
            vec![constrained("T", &["CollectionKey"])],
            vec![argument(0, iter(v("T")))],
            collected(named("Set", vec![v("T")])),
        ),
        COLLECT_TABLE => (
            vec![constrained("K", &["CollectionKey"]), type_parameter("V")],
            vec![argument(0, iter(tuple(v("K"), v("V"))))],
            collected(named("Table", vec![v("K"), v("V")])),
        ),
        _ => unreachable!("fixed iter path"),
    };
    signature(
        path,
        type_parameters,
        inputs,
        output,
        effects,
        Ownership::Owned,
    )
}
