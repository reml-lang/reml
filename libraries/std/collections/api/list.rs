//! `std.collections.list` authoring source. `List` and its basic operations are in
//! `base.builtin.list`.

use super::builtin_list_catalog::{
    native_abi, pointer, pointer_result, type_parameter, value_execution, value_frontend,
    value_surface,
};
use super::StdlibContractV3;
use crate::stdlib::{EffectSet, Ownership, OwnershipContract, Parameter, Signature, TypeExpr};

const SORT_BY: &str = "std.collections.list.sort_by";
const SOURCE: &str = "runtime/src/lib.rs";

pub fn catalog_contract() -> StdlibContractV3 {
    let t = || TypeExpr::variable("T");
    let list = || TypeExpr::named("List", vec![t()]);
    let selector = TypeExpr::Function {
        parameters: vec![t()],
        result: Box::new(TypeExpr::variable("K")),
        effects: EffectSet::default(),
    };
    let parameter = |index: usize, ty| Parameter {
        name: format!("arg{index}"),
        ty,
    };
    let signature = Signature {
        id: "std-collections-list-sort_by-v1".into(),
        type_parameters: vec![type_parameter("T"), type_parameter("K")],
        parameters: vec![parameter(0, list()), parameter(1, selector)],
        result: list(),
        effects: EffectSet::default(),
        ownership: OwnershipContract {
            parameters: vec![Ownership::Owned; 2],
            result: Ownership::Owned,
        },
    };
    StdlibContractV3 {
        surfaces: vec![value_surface(SORT_BY, "list_transform")],
        frontend: vec![value_frontend(SORT_BY, signature)],
        execution: vec![value_execution(SORT_BY, Some(SOURCE))],
        artifact_abis: vec![native_abi(
            SORT_BY,
            "reml_std_collections_list_sort_by",
            SOURCE,
            vec![pointer("list"), pointer("selector")],
            pointer_result(),
            Ownership::Owned,
        )],
    }
}
