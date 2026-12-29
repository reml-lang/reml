//! C の番地と、番地を入れた箱の取り違えを、生成した関数ごとに調べる。
//!
//! どちらも LLVM では同じ `ptr` なので、LLVM の検証では見つからない。番地には型の別名を付けて
//! 生成し、箱を受け取る関数へ渡していないかをここで確かめる。
use super::{LlvmFunction, LlvmInstr, LlvmTerminator};
use crate::type_mapping::c_address_llvm_type;
use std::collections::HashSet;

/// 箱を返すランタイム関数。結果を番地として使ってはならない。
const BOX_SOURCES: [&str; 7] = [
    "@mem_alloc",
    "@reml_option_payload",
    "@reml_adt_payload",
    "@reml_tuple_get",
    "@reml_record_from",
    "@reml_held_read_v1",
    "@reml_held_take_v1",
];

/// 番地の型の別名か。
fn is_address(ty: &str) -> bool {
    [false, true]
        .into_iter()
        .any(|nullable| ty == c_address_llvm_type(nullable))
}

fn plain(mut instr: &LlvmInstr) -> &LlvmInstr {
    while let LlvmInstr::Located { instr: inner, .. } = instr {
        instr = inner;
    }
    instr
}

/// 箱を受け取るランタイム関数か、同じモジュールで定義した関数か。C の関数は番地を受け取る。
fn takes_boxes(callee: &str, defined: &HashSet<String>) -> bool {
    runtime_takes_boxes(callee) || defined.contains(callee) && !borrows_for_c(callee)
}

/// 文字列や領域を借りてから C の関数を呼ぶ補助関数か。引数の番地は C の関数と同じ形で受け取る。
fn borrows_for_c(callee: &str) -> bool {
    callee.starts_with("@__reml_c_borrow_")
}

fn runtime_takes_boxes(callee: &str) -> bool {
    matches!(callee, "@inc_ref" | "@dec_ref" | "@reml_held_new_v1")
        || callee.starts_with("@reml_box_")
        || callee.starts_with("@reml_unbox_")
        || callee.starts_with("@reml_option_")
        || callee.starts_with("@reml_result_")
}

/// 箱を扱うランタイム関数か。番地を扱う C 関数としては宣言できない。
pub(super) fn handles_boxes(callee: &str) -> bool {
    BOX_SOURCES.contains(&callee) || runtime_takes_boxes(callee)
}

/// 番地の型の引数を持てる関数か。C の関数には、別名を外した `ptr` で渡す。
fn takes_addresses(callee: &str, defined: &HashSet<String>) -> bool {
    callee.starts_with("@__reml_") || defined.contains(callee)
}

/// 取り違えがあれば、その命令を返す。
pub(super) fn find_mismatch(function: &LlvmFunction, defined: &HashSet<String>) -> Option<String> {
    let mut addresses = HashSet::new();
    let mut boxes = HashSet::new();
    for param in &function.params {
        if let Some((_, name)) = param.split_once(' ').filter(|(ty, _)| is_address(ty)) {
            addresses.insert(name.trim());
        }
    }
    let instrs = || {
        function
            .blocks
            .iter()
            .flat_map(|block| &block.instrs)
            .map(plain)
    };
    for instr in instrs() {
        match instr {
            LlvmInstr::Load { result, ty, .. }
            | LlvmInstr::Select { result, ty, .. }
            | LlvmInstr::Phi { result, ty, .. }
                if is_address(ty) =>
            {
                addresses.insert(result);
            }
            LlvmInstr::Call {
                result: Some(result),
                ret_ty,
                callee,
                ..
            } => {
                if is_address(ret_ty) {
                    addresses.insert(result);
                } else if BOX_SOURCES.contains(&callee.as_str()) {
                    boxes.insert(result.as_str());
                }
            }
            // 番地として書き込んだ値は、別の箇所で箱として使えない。
            LlvmInstr::Store { ty, value, .. } if is_address(ty) && value.starts_with('%') => {
                addresses.insert(value);
            }
            LlvmInstr::Raw(text) => {
                if let Some((result, operation)) = text.split_once(" = ") {
                    let operation = operation.split_once(' ').map_or("", |(_, rest)| rest);
                    if operation.split([',', ' ']).next().is_some_and(is_address) {
                        addresses.insert(result.trim());
                    }
                }
            }
            _ => {}
        }
    }
    if addresses.is_empty() {
        return None;
    }
    let confused = |ty: &str, value: &str| {
        ty == "ptr" && addresses.contains(value) || is_address(ty) && boxes.contains(value)
    };
    for instr in instrs() {
        let mismatch = match instr {
            LlvmInstr::Call { callee, args, .. } => {
                takes_boxes(callee, defined) && args.iter().any(|(ty, value)| confused(ty, value))
                    || !takes_addresses(callee, defined)
                        && args.iter().any(|(ty, _)| is_address(ty))
            }
            LlvmInstr::Store { ty, value, .. } => is_address(ty) && boxes.contains(value.as_str()),
            LlvmInstr::Phi { ty, incomings, .. } => {
                incomings.iter().any(|(value, _)| confused(ty, value))
            }
            LlvmInstr::Select {
                ty,
                then_val,
                else_val,
                ..
            } => confused(ty, then_val) || confused(ty, else_val),
            _ => false,
        };
        if mismatch {
            return Some(instr.describe());
        }
    }
    function.blocks.iter().find_map(|block| {
        let mut terminator = &block.terminator;
        while let LlvmTerminator::Located {
            terminator: inner, ..
        } = terminator
        {
            terminator = inner;
        }
        let (LlvmTerminator::Ret(Some(value)) | LlvmTerminator::ExplicitReturn(Some(value))) =
            terminator
        else {
            return None;
        };
        let (ty, operand) = value.rsplit_once(' ')?;
        // null は、番地でも箱でも `None` を表す。
        let mixed = operand != "null"
            && function.ret != ty
            && (is_address(&function.ret) || is_address(ty));
        (confused(ty, operand) || mixed).then(|| format!("ret {value}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen::LlvmBlock;
    use crate::type_mapping::{
        C_ADDRESS_LLVM_TYPE as ADDRESS, NULLABLE_C_ADDRESS_LLVM_TYPE as NULLABLE,
    };

    fn function(instrs: Vec<LlvmInstr>, ret: &str, value: &str) -> LlvmFunction {
        LlvmFunction {
            name: "sample".into(),
            params: vec![
                format!("{ADDRESS} %address"),
                format!("{NULLABLE} %nullable"),
                "ptr %boxed".into(),
            ],
            ret: ret.into(),
            attributes: Vec::new(),
            blocks: vec![LlvmBlock {
                label: "entry".into(),
                instrs,
                terminator: LlvmTerminator::Ret(Some(format!("{ret} {value}"))),
            }],
        }
    }

    fn call(callee: &str, ty: &str, value: &str) -> LlvmInstr {
        LlvmInstr::Call {
            result: None,
            ret_ty: "void".into(),
            callee: callee.into(),
            args: vec![(ty.into(), value.into())],
        }
    }

    #[test]
    fn rejects_addresses_used_as_boxes() {
        let defined = HashSet::from(["@reads_box".into()]);
        for callee in ["@inc_ref", "@dec_ref", "@reml_option_payload", "@reads_box"] {
            for address in ["%address", "%nullable"] {
                let misuse = function(vec![call(callee, "ptr", address)], "ptr", "%boxed");
                assert!(
                    find_mismatch(&misuse, &defined).is_some(),
                    "{callee} {address}"
                );
            }
            let correct = function(vec![call(callee, "ptr", "%boxed")], "ptr", "%boxed");
            assert_eq!(find_mismatch(&correct, &defined), None, "{callee}");
        }
        // 番地をそのまま受け取るのは、同じモジュールの関数だけになる。
        for (callee, blocked) in [("@Option_u002Emap", true), ("@reads_box", false)] {
            let passed = function(vec![call(callee, ADDRESS, "%address")], "ptr", "%boxed");
            assert_eq!(
                find_mismatch(&passed, &defined).is_some(),
                blocked,
                "{callee}"
            );
        }
        // C の関数には番地を渡す。
        let external = function(vec![call("@free", "ptr", "%address")], "ptr", "%boxed");
        assert_eq!(find_mismatch(&external, &defined), None);
        // 文字列などを借りる補助関数も、番地は C の関数と同じ形で受け取る。
        let borrowing = HashSet::from(["@__reml_c_borrow_0".into()]);
        let borrowed = function(
            vec![call("@__reml_c_borrow_0", "ptr", "%address")],
            "ptr",
            "%boxed",
        );
        assert_eq!(find_mismatch(&borrowed, &borrowing), None);
    }

    #[test]
    fn rejects_boxes_used_as_addresses_and_wrong_returns() {
        let defined = HashSet::from(["@reads_address".into()]);
        let allocate = LlvmInstr::Call {
            result: Some("%fresh".into()),
            ret_ty: "ptr".into(),
            callee: "@mem_alloc".into(),
            args: Vec::new(),
        };
        let misuse = vec![allocate, call("@reads_address", ADDRESS, "%fresh")];
        assert!(find_mismatch(&function(misuse, "ptr", "%boxed"), &defined).is_some());
        assert!(find_mismatch(&function(Vec::new(), "ptr", "%address"), &defined).is_some());
        assert_eq!(
            find_mismatch(&function(Vec::new(), ADDRESS, "%address"), &defined),
            None
        );
    }

    #[test]
    fn a_confused_function_blocks_the_build() {
        use crate::{codegen::CodegenContext, target_machine::TargetMachineBuilder};
        for (value, blocked) in [("%address", true), ("%boxed", false)] {
            let mut codegen = CodegenContext::new(TargetMachineBuilder::new().build(), Vec::new());
            let release = call("@dec_ref", "ptr", value);
            codegen
                .llvm_functions
                .push(function(vec![release], "ptr", "%boxed"));
            let diagnostics = codegen.finish_module("sample").lowering_diagnostics;
            assert_eq!(
                diagnostics.iter().any(|item| item.publish_blocking
                    && item.code == "backend.c_pointer.address_confused"),
                blocked,
                "{value}"
            );
        }
    }
}
