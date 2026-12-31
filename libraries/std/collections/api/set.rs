//! persistent `std.collections.set` authoring source.
//!
//! `Set` shares its representation and execution contract with `base.builtin.map`.

use super::builtin_map_catalog::{
    native_abi, p, ptr, signature, type_frontend, type_surface, value_execution, value_frontend,
    value_surface,
};
use super::{AbiScalar, AbiType, ArtifactAbiContractV3, StdlibContractV3};
use crate::stdlib::{Ownership, PrimitiveType, Signature, TypeExpr};

const EMPTY: &str = "std.collections.set.empty";
const EMPTY_SET: &str = "std.collections.set.empty_set";
const INSERT: &str = "std.collections.set.insert";
const CONTAINS: &str = "std.collections.set.contains";
const IS_EMPTY: &str = "std.collections.set.is_empty";
const DIFFERENCE: &str = "std.collections.set.difference";
const INTERSECTION: &str = "std.collections.set.intersection";
const UNION: &str = "std.collections.set.union";
const FROM_LIST: &str = "std.collections.set.from_list";
const TO_LIST: &str = "std.collections.set.to_list";
const LEN: &str = "std.collections.set.len";

const VALUES: &[&str] = &[
    EMPTY,
    EMPTY_SET,
    INSERT,
    CONTAINS,
    IS_EMPTY,
    DIFFERENCE,
    INTERSECTION,
    UNION,
    FROM_LIST,
    TO_LIST,
    LEN,
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut contract = StdlibContractV3 {
        surfaces: vec![type_surface("Set", "std.collections.set", &["T"])],
        frontend: vec![type_frontend("Set")],
        ..StdlibContractV3::default()
    };
    for path in VALUES {
        let custom = matches!(*path, EMPTY | EMPTY_SET);
        contract
            .surfaces
            .push(value_surface(path, "set_persistent"));
        contract
            .frontend
            .push(value_frontend(path, set_signature(path)));
        contract
            .execution
            .push(value_execution(path, Some(source(path)), custom));
        contract.artifact_abis.push(abi(path));
    }
    contract
}

fn set_signature(path: &str) -> Signature {
    let t = || TypeExpr::variable("T");
    let set = || TypeExpr::named("Set", vec![t()]);
    let list = || TypeExpr::named("List", vec![t()]);
    let boolean = || TypeExpr::primitive(PrimitiveType::Bool);
    let (inputs, output) = match path {
        EMPTY | EMPTY_SET => (vec![], set()),
        INSERT => (vec![set(), t()], set()),
        CONTAINS => (vec![set(), t()], boolean()),
        IS_EMPTY => (vec![set()], boolean()),
        DIFFERENCE | INTERSECTION | UNION => (vec![set(), set()], set()),
        FROM_LIST => (vec![list()], set()),
        TO_LIST => (vec![set()], list()),
        LEN => (vec![set()], TypeExpr::primitive(PrimitiveType::Int)),
        _ => unreachable!("fixed set path"),
    };
    let compared = matches!(
        path,
        INSERT | CONTAINS | DIFFERENCE | INTERSECTION | UNION | FROM_LIST
    )
    .then_some("T");
    signature(path, &["T"], compared, inputs, output)
}

fn source(path: &str) -> &'static str {
    if matches!(path, EMPTY | EMPTY_SET | LEN) {
        "runtime/native/src/std_collections_exports.c"
    } else {
        "runtime/src/lib.rs"
    }
}

fn abi(path: &str) -> ArtifactAbiContractV3 {
    let parameters = match path {
        EMPTY | EMPTY_SET => vec![],
        INSERT | CONTAINS => vec![p("set"), p("value")],
        LEN => vec![p("set")],
        IS_EMPTY => vec![p("container")],
        DIFFERENCE | INTERSECTION | UNION => vec![p("left"), p("right")],
        FROM_LIST | TO_LIST => vec![p("input")],
        _ => unreachable!("direct set ABI"),
    };
    let scalar = match path {
        CONTAINS | IS_EMPTY => Some(AbiScalar::Bool),
        LEN => Some(AbiScalar::I64),
        _ => None,
    };
    let (result, ownership) = scalar.map_or((ptr(), Ownership::Owned), |scalar| {
        (AbiType::Scalar { scalar }, Ownership::Copy)
    });
    let name = path.rsplit('.').next().expect("set operation");
    native_abi(
        path,
        &format!("reml_std_collections_set_{name}"),
        source(path),
        parameters,
        result,
        ownership,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stdlib::v3::{validate_contract_v3, ArtifactProviderStrength, ExecutionRouteV3};

    #[test]
    fn set_contract_classifies_11_values_and_one_type() {
        let c = catalog_contract();
        validate_contract_v3(&c).unwrap();
        assert_eq!(c.surfaces.len(), 12);
        assert_eq!(c.artifact_abis.len(), 11);
        assert_eq!(
            c.execution
                .iter()
                .filter(|e| matches!(e.route, ExecutionRouteV3::CustomLlvm { .. }))
                .count(),
            2
        );
    }

    #[test]
    fn set_contains_has_a_unique_strong_rust_provider() {
        let contract = catalog_contract();
        let abi = contract
            .artifact_abis
            .iter()
            .find(|abi| abi.logical_operation == "std.collections.set.contains")
            .expect("set.contains ABI");
        assert_eq!(abi.providers.len(), 1);
        assert_eq!(
            abi.providers[0].strength,
            ArtifactProviderStrength::StrongRust
        );
        assert_eq!(abi.runtime_owner, "runtime/src/lib.rs");
        assert_eq!(abi.native_owner, "not-applicable");
    }

    #[test]
    fn set_insert_uses_strong_rust_and_empty_and_len_keep_weak_c_owners() {
        let contract = catalog_contract();
        for (operation, strength, runtime_owner, native_owner) in [
            (
                "std.collections.set.insert",
                ArtifactProviderStrength::StrongRust,
                "runtime/src/lib.rs",
                "not-applicable",
            ),
            (
                "std.collections.set.empty",
                ArtifactProviderStrength::WeakC,
                "not-applicable",
                "runtime/native/src/std_collections_exports.c",
            ),
            (
                "std.collections.set.len",
                ArtifactProviderStrength::WeakC,
                "not-applicable",
                "runtime/native/src/std_collections_exports.c",
            ),
        ] {
            let abi = contract
                .artifact_abis
                .iter()
                .find(|abi| abi.logical_operation == operation)
                .expect("set ABI");
            assert_eq!(abi.providers.len(), 1, "{operation}");
            assert_eq!(abi.providers[0].strength, strength, "{operation}");
            assert_eq!(abi.runtime_owner, runtime_owner, "{operation}");
            assert_eq!(abi.native_owner, native_owner, "{operation}");
        }
    }
}
