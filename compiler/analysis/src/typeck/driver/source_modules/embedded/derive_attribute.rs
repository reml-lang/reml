//! `@derive(Encode, Decode)` を付けた型の実装を、その型のモジュールに加える。

use super::{root_in_package, visit, TypecheckReport};
use crate::parser::{
    ast::{
        Attribute, Decl, DeclKind, Expr, ExprKind, Ident, Module, ModulePath, Literal, LiteralKind, RelativeHead,
        TypeDeclBody, TypeDeclVariantPayload, TypeKind, TypeRecordField, UseDecl, UseItem, UseTree,
        VariantPayload,
    },
    ParserDriver,
};
use crate::span::Span;
use serde_json::Value;

const OWNER: &str = "std.encode.data";
/// 生成したコードから `std.encode.data` を参照する名前。
const ALIAS: &str = "__encode_data";
/// 生成したコードの位置は、ソースのどの位置とも重ならないように、この位置より後に置く。
const GENERATED: u32 = 1 << 30;

/// 生成したコードの範囲と、そのもとになった属性の位置。
pub(in crate::typeck::driver) type Origin = (Span, Span);

/// 生成したコードの診断と実行位置を、属性の位置に付ける。
pub(in crate::typeck::driver) fn restore_spans(report: &mut TypecheckReport, origins: &[Origin]) {
    if origins.is_empty() {
        return;
    }
    let restore = |span: &mut Span| {
        if span.start < GENERATED {
            return;
        }
        let origin = origins
            .iter()
            .find(|(generated, _)| generated.start <= span.start && span.start < generated.end);
        if let Some((_, attribute)) = origin {
            *span = *attribute;
        }
    };
    report
        .violations
        .iter_mut()
        .filter_map(|violation| violation.span.as_mut())
        .for_each(restore);
    for function in &mut report.mir.functions {
        restore(&mut function.span);
        function
            .exprs
            .iter_mut()
            .for_each(|expression| restore(&mut expression.span));
    }
}

pub(super) fn is_used(module: &Module) -> bool {
    module.decls.iter().any(|decl| attribute(decl).is_some())
}

fn attribute(declaration: &Decl) -> Option<&Attribute> {
    declaration
        .attrs
        .iter()
        .find(|attribute| attribute.name.name == "derive")
}

/// 属性を実装に置き換える。作れない属性は残し、後の検査が理由を示す。
pub(super) fn expand(module: &mut Module, origins: &mut Vec<Origin>) {
    let mut generated = Vec::new();
    let mut reasons = Vec::new();
    for declaration in &module.decls {
        let Some(attribute) = attribute(declaration) else {
            continue;
        };
        let source = match implementations(module, declaration, attribute) {
            Ok(source) => source,
            Err(reason) => {
                reasons.push((attribute.span, reason));
                continue;
            }
        };
        let start = origins
            .last()
            .map_or(GENERATED, |(generated, _)| generated.end);
        origins.push((
            Span::new(start, start + source.len() as u32 + 1),
            attribute.span,
        ));
        generated.push((declaration.span, start, source));
    }
    // `use` は後で解決済みの形に変わるので、理由をここで属性に書き残す。
    for attribute in module.decls.iter_mut().flat_map(|decl| &mut decl.attrs) {
        if let Some((_, reason)) = reasons.iter().find(|(span, _)| *span == attribute.span) {
            if attribute.name.name == "derive" {
                attribute.args = vec![Expr::string(reason.clone(), attribute.span)];
            }
        }
    }
    if generated.is_empty() {
        return;
    }
    for (declaration, start, source) in generated {
        let parsed = ParserDriver::parse(&source);
        assert!(
            parsed.diagnostics.is_empty(),
            "@derive: {:?}\n{source}",
            parsed.diagnostics
        );
        let implementations = parsed.value.map(|module| module.decls).unwrap_or_default();
        module
            .decls
            .extend(implementations.iter().map(|decl| shifted(decl, start)));
        for owner in &mut module.decls {
            if owner.span == declaration {
                owner.attrs.retain(|attribute| attribute.name.name != "derive");
            }
        }
    }
    let span = Span::new(0, 0);
    let ident = |name: &str| Ident {
        name: name.to_owned(),
        span,
    };
    let mut path = ModulePath::Relative {
        head: RelativeHead::PlainIdent(ident("std")),
        segments: OWNER.split('.').skip(1).map(ident).collect(),
    };
    root_in_package(&mut path);
    module.uses.push(UseDecl {
        is_pub: false,
        tree: UseTree::Path {
            path,
            alias: Some(ident(ALIAS)),
        },
        span,
    });
}

/// 実装に置き換えられなかった属性と、その理由。
pub(in crate::typeck::driver) fn rejected(module: &Module) -> Vec<(Span, String)> {
    module
        .decls
        .iter()
        .filter_map(|declaration| {
            let attribute = attribute(declaration)?;
            let reason = match attribute.args.first().map(|argument| &argument.kind) {
                Some(ExprKind::Literal(Literal {
                    value: LiteralKind::String { value, .. },
                })) => value.clone(),
                // 内蔵モジュールを導入していないので、属性を実装に置き換えていない。
                _ => implementations(module, declaration, attribute).err()?,
            };
            Some((attribute.span, reason))
        })
        .collect()
}

/// 宣言の位置を `offset` だけ後ろへずらす。
fn shifted(declaration: &Decl, offset: u32) -> Decl {
    fn shift(value: &mut Value, offset: u32) {
        match value {
            Value::Array(values) => values.iter_mut().for_each(|value| shift(value, offset)),
            Value::Object(entries) => {
                let is_span = entries.len() == 2
                    && ["start", "end"]
                        .iter()
                        .all(|key| entries.get(*key).is_some_and(Value::is_u64));
                for value in entries.values_mut() {
                    if let (true, Some(position)) = (is_span, value.as_u64()) {
                        *value = (position + u64::from(offset)).into();
                    } else {
                        shift(value, offset);
                    }
                }
            }
            _ => {}
        }
    }
    let mut value = serde_json::to_value(declaration).expect("生成した宣言を値にする");
    shift(&mut value, offset);
    serde_json::from_value(value).expect("生成した宣言を値から戻す")
}

/// 変種の中身。欄の名前か、位置の引数の数。
enum Payload {
    Unit,
    Positional(usize),
    Named(Vec<String>),
}

enum Body {
    Fields {
        constructor: Option<String>,
        names: Vec<String>,
    },
    Variants(Vec<(String, Payload)>),
}

fn implementations(
    module: &Module,
    declaration: &Decl,
    attribute: &Attribute,
) -> Result<String, String> {
    let (name, generics, body) = body(declaration)?;
    let mut source = String::new();
    let mut derived = Vec::new();
    for argument in &attribute.args {
        let written = argument_name(argument)
            .ok_or("`@derive` には、変換のトレイトの名前を書いてください。")?;
        let kind = resolve(module, &written).ok_or_else(|| {
            format!(
                "`{written}` は自動で実装できません。`use {OWNER}.{{Encode, Decode}}` で導入した `Encode` と `Decode` だけを指定できます。"
            )
        })?;
        if derived.contains(&kind) {
            return Err(format!("`{written}` を2回指定しています。"));
        }
        derived.push(kind);
        let parameters = generics.join(", ");
        let (parameters, bounds) = if generics.is_empty() {
            (String::new(), String::new())
        } else {
            let bounds = generics
                .iter()
                .map(|generic| format!("{generic}: {written}"))
                .collect::<Vec<_>>()
                .join(", ");
            (format!("<{parameters}>"), format!(" where {bounds}"))
        };
        let function = match kind {
            Kind::Encode => encode(name, &body),
            Kind::Decode => decode(name, &body),
        };
        source.push_str(&format!(
            "impl{parameters} {written} for {name}{parameters}{bounds} {{\n{function}}}\n"
        ));
    }
    Ok(source)
}

fn body(declaration: &Decl) -> Result<(&str, Vec<&str>, Body), String> {
    let labels = |fields: &[TypeRecordField]| {
        fields
            .iter()
            .map(|field| field.label.name.clone())
            .collect::<Vec<_>>()
    };
    let (name, generics, body) = match &declaration.kind {
        DeclKind::Struct(decl) => (
            &decl.name,
            &decl.generics,
            Body::Fields {
                constructor: Some(decl.name.name.clone()),
                names: labels(&decl.fields),
            },
        ),
        DeclKind::Enum(decl) => (
            &decl.name,
            &decl.generics,
            Body::Variants(
                decl.variants
                    .iter()
                    .map(|variant| {
                        let payload = match &variant.payload {
                            None => Payload::Unit,
                            Some(VariantPayload::Tuple { elements }) => {
                                Payload::Positional(elements.len())
                            }
                            Some(VariantPayload::Record { fields }) => {
                                Payload::Named(labels(fields))
                            }
                        };
                        (variant.name.name.clone(), payload)
                    })
                    .collect(),
            ),
        ),
        DeclKind::Type { decl } => {
            let body = match &decl.body {
                Some(TypeDeclBody::Sum { variants }) => Body::Variants(
                    variants
                        .iter()
                        .map(|variant| {
                            let payload = match &variant.payload {
                                None => Payload::Unit,
                                Some(TypeDeclVariantPayload::Tuple { elements }) => {
                                    Payload::Positional(elements.len())
                                }
                                Some(TypeDeclVariantPayload::Record {
                                    has_rest: false,
                                    fields,
                                }) => Payload::Named(labels(fields)),
                                Some(TypeDeclVariantPayload::Record { .. }) => {
                                    return Err(format!(
                                        "変種 `{}` は `..` を含むので、自動で変換できません。",
                                        variant.name.name
                                    ))
                                }
                            };
                            Ok((variant.name.name.clone(), payload))
                        })
                        .collect::<Result<_, _>>()?,
                ),
                Some(TypeDeclBody::Alias { ty }) => match &ty.kind {
                    TypeKind::Record { fields } => Body::Fields {
                        constructor: None,
                        names: labels(fields),
                    },
                    _ => {
                        return Err(
                            "`@derive` は、レコード、`struct`、直和型の宣言に付けてください。".into(),
                        )
                    }
                },
                _ => {
                    return Err(
                        "`@derive` は、レコード、`struct`、直和型の宣言に付けてください。".into(),
                    )
                }
            };
            (&decl.name, &decl.generics, body)
        }
        _ => return Err("`@derive` は型の宣言に付けてください。".into()),
    };
    Ok((
        &name.name,
        generics.iter().map(|generic| generic.name.as_str()).collect(),
        body,
    ))
}

fn list<T>(items: impl IntoIterator<Item = T>, render: impl Fn(T) -> String) -> String {
    items.into_iter().map(render).collect::<Vec<_>>().join(", ")
}

/// 引数のない変種だけの型は、変種の名前の文字列で表す。
fn is_plain(variants: &[(String, Payload)]) -> bool {
    variants
        .iter()
        .all(|(_, payload)| matches!(payload, Payload::Unit))
}

fn encode(name: &str, body: &Body) -> String {
    let body = match body {
        Body::Fields { names, .. } => format!(
            "Ok({ALIAS}.record([{}]))",
            list(names, |name| format!("(\"{name}\", try self.{name}.encode())"))
        ),
        Body::Variants(variants) => {
            let plain = is_plain(variants);
            let arms = variants
                .iter()
                .map(|(variant, payload)| {
                    let (pattern, entries) = match payload {
                        Payload::Unit => (String::new(), String::new()),
                        Payload::Positional(1) => (
                            "(v0)".into(),
                            ", (\"value\", try v0.encode())".into(),
                        ),
                        Payload::Positional(count) => (
                            format!("({})", list(0..*count, |index| format!("v{index}"))),
                            format!(
                                ", (\"values\", {ALIAS}.Data.Items([{}]))",
                                list(0..*count, |index| format!("try v{index}.encode()"))
                            ),
                        ),
                        Payload::Named(names) => (
                            format!(
                                " {{ {} }}",
                                list(names.iter().enumerate(), |(index, name)| format!(
                                    "{name}: v{index}"
                                ))
                            ),
                            names
                                .iter()
                                .enumerate()
                                .map(|(index, name)| {
                                    format!(", (\"{name}\", try v{index}.encode())")
                                })
                                .collect(),
                        ),
                    };
                    let text = format!("{ALIAS}.Data.Text(\"{variant}\")");
                    if plain {
                        format!("    | {name}.{variant} -> Ok({text})\n")
                    } else {
                        format!(
                            "    | {name}.{variant}{pattern} -> Ok({ALIAS}.record([(\"type\", {text}){entries}]))\n"
                        )
                    }
                })
                .collect::<String>();
            format!("match self with\n{arms}")
        }
    };
    format!("  fn encode(self: Self) -> Result<{ALIAS}.Data, EncodeError> = {body}\n")
}

fn decode(name: &str, body: &Body) -> String {
    let field = |field: &String| format!("{field}: try {ALIAS}.field(data, \"{field}\")");
    let body = match body {
        Body::Fields { constructor, names } => format!(
            "Ok({}{{ {} }})",
            constructor
                .as_ref()
                .map(|name| format!("{name} "))
                .unwrap_or_default(),
            list(names, field)
        ),
        Body::Variants(variants) => {
            let arms = variants
                .iter()
                .map(|(variant, payload)| {
                    let value = match payload {
                        Payload::Unit => String::new(),
                        Payload::Positional(1) => {
                            format!("(try {ALIAS}.field(data, \"value\"))")
                        }
                        Payload::Positional(count) => format!(
                            "({})",
                            list(0..*count, |index| format!(
                                "try {ALIAS}.element(data, \"values\", {index}, {count})"
                            ))
                        ),
                        Payload::Named(names) => format!(" {{ {} }}", list(names, field)),
                    };
                    format!("    | \"{variant}\" -> Ok({name}.{variant}{value})\n")
                })
                .collect::<String>();
            let expected = list(variants, |(variant, _)| format!("\"{variant}\""));
            let (read, place) = if is_plain(variants) {
                (format!("{ALIAS}.text(data)"), "")
            } else {
                (format!("{ALIAS}.field(data, \"type\")"), ".type")
            };
            format!(
                "{{\n    let variant: string = try {read}\n    match variant with\n{arms}    | _ -> Err({ALIAS}.unknown_variant(\"{place}\", variant, [{expected}]))\n  }}"
            )
        }
    };
    format!("  fn decode(data: {ALIAS}.Data) -> Result<Self, DecodeError> = {body}\n")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Encode,
    Decode,
}

fn argument_name(argument: &Expr) -> Option<String> {
    match &argument.kind {
        ExprKind::Identifier(name) => Some(name.name.clone()),
        ExprKind::ModulePath(path) => Some(path.render().replace("::", ".")),
        ExprKind::FieldAccess { target, field, .. } => {
            Some(format!("{}.{}", argument_name(target)?, field.name))
        }
        _ => None,
    }
}

/// `use` で導入した名前が、`std.encode.data` のどちらのトレイトを指すか調べる。
fn resolve(module: &Module, written: &str) -> Option<Kind> {
    fn items(owner: &str, group: &[UseItem], name: &str) -> Option<String> {
        group.iter().find_map(|item| {
            let declared = item.name.as_ref()?;
            let path = format!("{owner}.{}", declared.name);
            let visible = item.alias.as_ref().unwrap_or(declared);
            if item.nested.is_empty() && visible.name == name {
                return Some(path);
            }
            items(&path, &item.nested, name)
        })
    }
    let (first, rest) = written.split_once('.').unwrap_or((written, ""));
    let path = module.uses.iter().find_map(|declaration| {
        let mut owner = None;
        visit(&declaration.tree, &mut |path| {
            owner.get_or_insert_with(|| path.replace("::", "."));
        });
        let owner = owner?;
        match &declaration.tree {
            UseTree::Path { alias, .. } => {
                let visible = alias
                    .as_ref()
                    .map_or_else(|| owner.rsplit('.').next().unwrap_or(&owner), |alias| &alias.name);
                (visible == first).then(|| owner.clone())
            }
            UseTree::Brace { items: group, .. } => items(&owner, group, first),
            _ => None,
        }
    })?;
    let path = if rest.is_empty() {
        path
    } else {
        format!("{path}.{rest}")
    };
    match path
        .strip_prefix("package.")
        .unwrap_or(&path)
        .strip_prefix(OWNER)?
    {
        ".Encode" => Some(Kind::Encode),
        ".Decode" => Some(Kind::Decode),
        _ => None,
    }
}
