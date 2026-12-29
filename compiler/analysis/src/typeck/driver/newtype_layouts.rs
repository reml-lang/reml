//! 型検査で保つニュータイプの同一性を、MIRの実行レイアウトに変換する。

use super::{
    build_generic_map, mir, type_from_annotation, Decl, DeclKind, Type, TypeDeclBody, TypeEnv,
    TypeVarGen, TypecheckViolation,
};
use reml_mir::rewrite_type_identifiers;
use std::collections::HashMap;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct NewtypeLayout {
    parameters: Vec<String>,
    pub(super) carrier: String,
}

pub(super) type NewtypeLayouts = HashMap<String, NewtypeLayout>;

pub(super) fn collect<'a>(
    decls: impl Iterator<Item = &'a Decl>,
    env: &TypeEnv,
    violations: &mut Vec<TypecheckViolation>,
) -> NewtypeLayouts {
    let mut layouts = HashMap::new();
    for declaration in decls {
        let DeclKind::Type { decl } = &declaration.kind else {
            continue;
        };
        let Some(TypeDeclBody::Newtype { ty }) = &decl.body else {
            continue;
        };
        let generics = build_generic_map(&decl.generics, &mut TypeVarGen::default());
        let Some(carrier) = type_from_annotation(ty, Some(&generics), env, violations) else {
            continue;
        };
        let parameters = decl
            .generics
            .iter()
            .map(|parameter| Type::var(generics[&parameter.name]).label())
            .collect();
        layouts.insert(
            decl.name.name.clone(),
            NewtypeLayout {
                parameters,
                carrier: mir::normalize_mir_type_label(&carrier.label()),
            },
        );
    }
    layouts
}

pub(super) fn rewrite(label: &str, layouts: &NewtypeLayouts) -> String {
    expand(label, layouts, &mut Vec::new())
}

fn expand<'a>(mut rest: &str, layouts: &'a NewtypeLayouts, active: &mut Vec<&'a str>) -> String {
    let mut output = String::with_capacity(rest.len());
    while !rest.is_empty() {
        let end = rest
            .find(|ch: char| !(ch.is_alphanumeric() || matches!(ch, '_' | '.' | '\'')))
            .unwrap_or(rest.len());
        if end == 0 {
            let ch = rest.chars().next().expect("残りの型表記が空でない");
            output.push(ch);
            rest = &rest[ch.len_utf8()..];
            continue;
        }
        let (name, tail) = rest.split_at(end);
        let after = tail.trim_start();
        let field_name = after.starts_with(':') && !after.starts_with("::");
        if let Some((key, layout)) = layouts.get_key_value(name) {
            if !field_name && !active.contains(&key.as_str()) {
                if let Some((arguments, following)) = type_arguments(tail, layout.parameters.len())
                {
                    // 入れ子の実引数は先に解決する。宣言から再帰するレイアウトは展開しない。
                    let arguments = arguments
                        .iter()
                        .map(|argument| expand(argument, layouts, active))
                        .collect::<Vec<_>>();
                    let carrier = rewrite_type_identifiers(&layout.carrier, |name| {
                        layout
                            .parameters
                            .iter()
                            .position(|parameter| parameter == name)
                            .map(|position| arguments[position].clone())
                    });
                    active.push(key);
                    output.push_str(&expand(&carrier, layouts, active));
                    active.pop();
                    rest = following;
                    continue;
                }
            }
        }
        output.push_str(name);
        rest = tail;
    }
    output
}

fn type_arguments(tail: &str, arity: usize) -> Option<(Vec<&str>, &str)> {
    let arguments = tail.trim_start().strip_prefix('<');
    if arity == 0 {
        return arguments.is_none().then(|| (Vec::new(), tail));
    }
    let arguments = arguments?;
    let mut items = Vec::new();
    let mut begin = 0;
    let mut depth = 0usize;
    for (index, ch) in arguments.char_indices() {
        match ch {
            '<' | '(' | '[' | '{' => depth += 1,
            '>' if arguments[..index].ends_with('-') => {}
            '>' if depth == 0 => {
                items.push(arguments[begin..index].trim());
                return (items.len() == arity && items.iter().all(|item| !item.is_empty()))
                    .then(|| (items, &arguments[index + 1..]));
            }
            '>' | ')' | ']' | '}' => depth = depth.checked_sub(1)?,
            ',' if depth == 0 => {
                items.push(arguments[begin..index].trim());
                begin = index + 1;
            }
            _ => {}
        }
    }
    None
}
