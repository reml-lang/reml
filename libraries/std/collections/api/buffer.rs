//! `std.collections.buffer` の標準契約。`Buffer` の型と基本操作は `base.builtin.buffer` にある。

use super::builtin_storage_catalog::{
    add_operation, parameter, signature, storage_abi, value, value_type,
};
use super::StdlibContractV3;
use crate::stdlib::{EffectSet, Ownership, TypeExpr, TypeParameter};

pub const BUFFER_MAX_BY_KEY: &str = "std.collections.buffer.max_by_key";

pub fn catalog_contract() -> StdlibContractV3 {
    use Ownership::{Borrowed, Owned};

    let t = || TypeExpr::variable("T");
    let key = TypeExpr::Function {
        parameters: vec![t()],
        result: Box::new(TypeExpr::variable("K")),
        effects: EffectSet::default(),
    };
    let mut catalog = StdlibContractV3::default();
    add_operation(
        &mut catalog,
        BUFFER_MAX_BY_KEY,
        Vec::new(),
        signature(
            BUFFER_MAX_BY_KEY,
            vec![
                parameter(Some("Copy")),
                TypeParameter {
                    name: "K".into(),
                    constraints: vec!["Integer".into()],
                },
            ],
            vec![
                ("buffer", TypeExpr::named("Buffer", vec![t()]), Borrowed),
                ("key", key, Borrowed),
            ],
            TypeExpr::named("Option", vec![t()]),
            &["read", "mem", "panic"],
            Owned,
        ),
        storage_abi(
            BUFFER_MAX_BY_KEY,
            "buffer_max_by_key",
            vec![value("handle", Borrowed), value("key", Borrowed)],
            value_type(),
            Owned,
        ),
    );
    catalog
}
