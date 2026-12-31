//! `std.collections.queue` の標準契約。

use super::builtin_storage_catalog::{
    add_operation, add_type, parameter, signature, storage_abi, value, value_type,
};
use super::{AbiScalar, AbiType, StdlibContractV3};
use crate::stdlib::{Ownership, PrimitiveType, TypeExpr};

pub const QUEUE_NEW: &str = "std.collections.queue.new";
pub const QUEUE_PUSH_BACK: &str = "std.collections.queue.push_back";
pub const QUEUE_POP_FRONT: &str = "std.collections.queue.pop_front";
pub const QUEUE_LEN: &str = "std.collections.queue.len";

pub fn catalog_contract() -> StdlibContractV3 {
    use Ownership::{Borrowed, BorrowedMut, Copy, Owned};

    let t = || TypeExpr::variable("T");
    let queue = || TypeExpr::named("Queue", vec![t()]);
    let scalar = |scalar| AbiType::Scalar { scalar };
    let mut catalog = StdlibContractV3::default();
    add_type(&mut catalog, "Queue", "std.collections.queue");
    let mut add = |path, inputs, result, effects: &[&str], ownership, abi| {
        add_operation(
            &mut catalog,
            path,
            Vec::new(),
            signature(
                path,
                vec![parameter(None)],
                inputs,
                result,
                effects,
                ownership,
            ),
            abi,
        );
    };
    add(
        QUEUE_NEW,
        vec![],
        queue(),
        &["mem", "panic"],
        Owned,
        storage_abi(QUEUE_NEW, "queue_new", vec![], value_type(), Owned),
    );
    add(
        QUEUE_PUSH_BACK,
        vec![("queue", queue(), BorrowedMut), ("value", t(), Owned)],
        TypeExpr::primitive(PrimitiveType::Unit),
        &["write", "mem", "panic"],
        Copy,
        storage_abi(
            QUEUE_PUSH_BACK,
            "queue_push_back",
            vec![value("handle", BorrowedMut), value("value", Owned)],
            scalar(AbiScalar::Void),
            Copy,
        ),
    );
    add(
        QUEUE_POP_FRONT,
        vec![("queue", queue(), BorrowedMut)],
        TypeExpr::named("Option", vec![t()]),
        &["write", "mem", "panic"],
        Owned,
        storage_abi(
            QUEUE_POP_FRONT,
            "queue_pop_front",
            vec![value("handle", BorrowedMut)],
            value_type(),
            Owned,
        ),
    );
    add(
        QUEUE_LEN,
        vec![("queue", queue(), Borrowed)],
        TypeExpr::primitive(PrimitiveType::Int),
        &["read", "panic"],
        Copy,
        storage_abi(
            QUEUE_LEN,
            "queue_len",
            vec![value("handle", Borrowed)],
            scalar(AbiScalar::I64),
            Copy,
        ),
    );
    catalog
}
