//! Tests native output, rejected inputs, and boundaries.
use super::*;

#[test]
fn native_operand_and_writeback_types_are_fail_closed() {
    use reml_mir::{
        NativeAggregatePassMode, NativeOperandType, NativePointerMutability, NativeWritebackMode,
    };

    assert_eq!(
        native_operand_llvm_type(&NativeOperandType::Integer {
            bits: 32,
            signedness: reml_mir::NativeIntegerSignedness::Signed,
        })
        .as_deref(),
        Some("i32")
    );
    assert_eq!(
        native_operand_llvm_type(&NativeOperandType::Float { bits: 64 }).as_deref(),
        Some("double")
    );
    assert_eq!(
        native_operand_llvm_type(&NativeOperandType::Pointer {
            address_space: 3,
            mutability: NativePointerMutability::Const,
        })
        .as_deref(),
        Some("ptr addrspace(3)")
    );
    assert_eq!(
        native_operand_llvm_type(&NativeOperandType::Aggregate {
            layout_id: "Pair<i64,i64>".to_string(),
            pass_mode: NativeAggregatePassMode::Indirect,
        })
        .as_deref(),
        Some("ptr")
    );
    assert!(native_operand_llvm_type(&NativeOperandType::Aggregate {
        layout_id: "Pair<i64,i64>".to_string(),
        pass_mode: NativeAggregatePassMode::Direct,
    })
    .is_none());
    assert_eq!(
        native_operand_llvm_type(&NativeOperandType::Unit).as_deref(),
        Some("void")
    );
    assert_eq!(
        native_writeback_mode(&NativeOperandType::Pointer {
            address_space: 0,
            mutability: NativePointerMutability::Mut,
        }),
        Some(NativeWritebackMode::Pointer)
    );
    assert_eq!(
        native_writeback_mode(&NativeOperandType::Pointer {
            address_space: 0,
            mutability: NativePointerMutability::Const,
        }),
        Some(NativeWritebackMode::Reference)
    );
    let data_layout = DataLayoutSpec::new("e-p:64:64-p3:32:32");
    assert_eq!(
        native_operand_alignment(
            &NativeOperandType::Pointer {
                address_space: 3,
                mutability: NativePointerMutability::Mut,
            },
            &data_layout,
        ),
        Some(4)
    );
    assert_eq!(
        writeback_store("i64".into(), "%slot".into(), "%value".into(), Some(8)).describe(),
        "store i64 %value, ptr %slot, align 8"
    );
    assert_eq!(
        llvm_placeholder_types("%0 = ptrtoint ptr addrspace(3) $0 to i64")
            .get(&0)
            .map(String::as_str),
        Some("ptr addrspace(3)")
    );
    assert_eq!(
        llvm_instruction_result_type("%0 = inttoptr i64 $0 to ptr addrspace(3)").as_deref(),
        Some("ptr addrspace(3)")
    );
    let renamed = rename_llvm_ir_ssa(
        "%0 = add i64 $0, 1 ; comment %0 $0\n; untouched %1 $1",
        "native_",
    );
    assert!(renamed.starts_with("%native__0 = add i64 $0, 1"));
    assert!(renamed.contains("; comment %0 $0\n; untouched %1 $1"));
    let (replaced, invalid) = replace_llvm_ir_placeholders(
        "%0 = add i64 $0, 1 ; comment $9\n; untouched $8",
        &["42".into()],
    );
    assert!(invalid.is_empty());
    assert!(replaced.contains("add i64 42, 1"));
    assert!(replaced.contains("comment $9"));
    assert!(replaced.contains("untouched $8"));
}
