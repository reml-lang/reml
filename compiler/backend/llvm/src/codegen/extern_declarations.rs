//! C 関数の宣言を、リンク名ごとに1つへまとめる。
//!
//! LLVM のモジュールは同じ名前の関数を1つしか宣言できない。呼び出しは宣言と違う型で書けるので、
//! 型が複数ある C 関数には `declare void @name()` を置く。どれか1つの型を宣言に使うと、最適化が
//! 別の型の呼び出しを宣言の型に直し、`double` を整数レジスタで渡すなどして値を壊す。

use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::{address_check, sanitize_llvm_ident, LlvmBuilder, ModuleDecls};

/// モジュールが参照する C 関数と、その宣言。
#[derive(Clone, Debug, Default)]
pub(super) struct ExternDeclarations {
    /// リンク名ごとの宣言。C の境界関数だけから呼ぶ関数では空になる。
    signatures: BTreeMap<String, BTreeSet<String>>,
    /// 処理系の内部処理も同じ形で使う宣言。
    shared: HashSet<String>,
}

/// 1つにまとめられないリンク名。
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum SymbolConflict {
    /// 同じ名前の関数を Reml 側で定義している。
    Defined(String),
    /// 処理系の内部処理が使う名前で、別の型では宣言できない。
    Internal(String),
}

impl ExternDeclarations {
    /// 内部処理が、C 関数の宣言と同じ宣言を登録したことを記録する。
    pub(super) fn note_internal(&mut self, decl: &str) {
        if self.signatures.values().any(|known| known.contains(decl)) {
            self.shared.insert(decl.to_owned());
        }
    }

    /// 型が複数ある C 関数の宣言を置き換え、まとめられない名前を返す。
    pub(super) fn resolve(
        &self,
        decls: &mut Vec<String>,
        defined: &HashSet<String>,
    ) -> Vec<SymbolConflict> {
        let mut conflicts = Vec::new();
        for (symbol, signatures) in &self.signatures {
            let reference = format!("@{symbol}(");
            if defined.contains(symbol) {
                conflicts.push(SymbolConflict::Defined(symbol.clone()));
                continue;
            }
            if address_check::handles_boxes(&format!("@{symbol}")) {
                conflicts.push(SymbolConflict::Internal(symbol.clone()));
                continue;
            }
            let declares = |decl: &String| {
                decl.lines()
                    .next()
                    .is_some_and(|header| header.contains(&reference))
            };
            if decls.iter().filter(|decl| declares(decl)).count() < 2 {
                continue;
            }
            if decls.iter().any(|decl| {
                declares(decl) && (!signatures.contains(decl) || self.shared.contains(decl))
            }) {
                conflicts.push(SymbolConflict::Internal(symbol.clone()));
                continue;
            }
            let position = decls.iter().position(declares).expect("数えた宣言がある");
            decls.retain(|decl| !declares(decl));
            decls.insert(position, format!("declare void @{symbol}()"));
        }
        conflicts
    }
}

impl ModuleDecls {
    fn insert_extern(&mut self, symbol: &str, decl: String) {
        let signatures = self
            .externs
            .signatures
            .entry(symbol.to_owned())
            .or_default();
        if !signatures.insert(decl.clone()) {
            return;
        }
        if self.seen.insert(decl.clone()) {
            self.entries.push(decl);
        } else {
            self.externs.shared.insert(decl);
        }
    }
}

/// ソースで宣言した C 関数の型を登録する。
pub(super) fn register(ssa: &LlvmBuilder, name: &str, result: &str, parameters: &str) {
    let symbol = sanitize_llvm_ident(name);
    let decl = format!("declare {result} @{symbol}({parameters})");
    ssa.module_decls.borrow_mut().insert_extern(&symbol, decl);
}

/// C の境界関数から呼ぶ C 関数の名前だけを登録する。
pub(super) fn reference(ssa: &LlvmBuilder, name: &str) {
    ssa.module_decls
        .borrow_mut()
        .externs
        .signatures
        .entry(sanitize_llvm_ident(name))
        .or_default();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolved(
        build: impl FnOnce(&mut ModuleDecls),
        defined: &[&str],
    ) -> (Vec<String>, Vec<SymbolConflict>) {
        let mut decls = ModuleDecls::default();
        build(&mut decls);
        let defined = defined.iter().map(|name| (*name).to_owned()).collect();
        let mut entries = decls.entries.clone();
        let conflicts = decls.externs.resolve(&mut entries, &defined);
        (entries, conflicts)
    }

    #[test]
    fn one_signature_keeps_its_declaration() {
        let abs = "declare i32 @abs(i32)".to_owned();
        let (entries, conflicts) = resolved(
            |decls| {
                decls.insert_extern("abs", abs.clone());
                decls.insert_extern("abs", abs.clone());
                decls.insert("declare i32 @absolute(i32)".into());
            },
            &[],
        );
        assert_eq!(entries, [abs.as_str(), "declare i32 @absolute(i32)"]);
        assert!(conflicts.is_empty());
    }

    #[test]
    fn several_signatures_share_a_neutral_declaration() {
        let (entries, conflicts) = resolved(
            |decls| {
                decls.insert("declare void @first()".into());
                decls.insert_extern("probe", "declare i64 @probe(i64)".into());
                decls.insert("declare void @last()".into());
                decls.insert_extern("probe", "declare double @probe(double)".into());
                decls.insert_extern("probe", "declare i32 @probe(ptr, ...)".into());
            },
            &[],
        );
        assert_eq!(
            entries,
            [
                "declare void @first()",
                "declare void @probe()",
                "declare void @last()"
            ]
        );
        assert!(conflicts.is_empty());
    }

    #[test]
    fn internal_declarations_are_not_replaced() {
        let alloc = "declare ptr @reml_panic_finish(i64)";
        let other = "declare i64 @reml_panic_finish(i32)";
        let conflict = vec![SymbolConflict::Internal("reml_panic_finish".into())];
        // 内部処理だけが使う型と違う。
        let (_, conflicts) = resolved(
            |decls| {
                decls.insert_extern("reml_panic_finish", other.into());
                decls.insert(alloc.into());
            },
            &[],
        );
        assert_eq!(conflicts, conflict);
        // 内部処理と同じ型もあるが、別の型もある。登録の順によらない。
        for internal_first in [true, false] {
            let (_, conflicts) = resolved(
                |decls| {
                    if internal_first {
                        decls.insert(alloc.into());
                    }
                    decls.insert_extern("reml_panic_finish", alloc.into());
                    decls.insert_extern("reml_panic_finish", other.into());
                    if !internal_first {
                        decls.insert(alloc.into());
                    }
                },
                &[],
            );
            assert_eq!(conflicts, conflict);
        }
        // 同じ型だけなら共有できる。
        let (entries, conflicts) = resolved(
            |decls| {
                decls.insert(alloc.into());
                decls.insert_extern("reml_panic_finish", alloc.into());
            },
            &[],
        );
        assert_eq!(entries, [alloc]);
        assert!(conflicts.is_empty());
    }

    #[test]
    fn runtime_functions_that_handle_boxes_are_reserved() {
        for symbol in ["mem_alloc", "inc_ref", "reml_box_i64"] {
            let (_, conflicts) = resolved(
                |decls| decls.insert_extern(symbol, format!("declare ptr @{symbol}(i64)")),
                &[],
            );
            assert_eq!(conflicts, [SymbolConflict::Internal(symbol.into())]);
        }
    }

    #[test]
    fn a_defined_function_conflicts_even_without_a_direct_declaration() {
        let (_, conflicts) = resolved(
            |decls| {
                decls.externs.signatures.entry("div".into()).or_default();
            },
            &["div"],
        );
        assert_eq!(conflicts, [SymbolConflict::Defined("div".into())]);
    }
}
