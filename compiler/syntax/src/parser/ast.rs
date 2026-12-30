//! Abstract syntax tree and helpers for the Reml frontend.
//!
//! Collects the declarations, expressions, and types produced by the parser.
//! The rendering helpers produce simplified output for debugging and tests.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::span::Span;

/// Writes the content of an enum variant under `value`.
///
/// For a variant whose content has a `kind` of its own. Writing both side by side would repeat the
/// key, and the JSON could not be read back.
pub mod nested_value {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    struct Nested<T> {
        value: T,
    }

    pub fn serialize<T: Serialize, S: Serializer>(
        value: &T,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        Nested { value }.serialize(serializer)
    }

    pub fn deserialize<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<T, D::Error> {
        Ok(Nested::deserialize(deserializer)?.value)
    }
}

/// Root node of a complete module AST.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Module {
    /// 回復によって補った、元の入力上の区切り記号。
    #[serde(default, skip_deserializing, skip_serializing_if = "Vec::is_empty")]
    pub inserted_delimiters: Vec<InsertedDelimiter>,
    /// 条件不成立で除去した名前と、その参照を診断するための位置。
    #[serde(skip)]
    pub cfg_exclusions: Vec<crate::cfg::CfgExclusion>,
    /// The `module` declaration header.
    pub header: Option<ModuleHeader>,
    /// The `use` declarations.
    pub uses: Vec<UseDecl>,
    /// The `effect` declarations.
    pub effects: Vec<EffectDecl>,
    /// Top-level function definitions.
    pub functions: Vec<Function>,
    /// Active pattern declarations.
    pub active_patterns: Vec<ActivePatternDecl>,
    /// Other top-level declarations.
    pub decls: Vec<Decl>,
    /// Expressions directly in the module.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exprs: Vec<Expr>,
}

/// 構文木に補った区切り記号と、元の入力上の挿入位置。
#[derive(Debug, Clone, Serialize)]
pub struct InsertedDelimiter {
    pub span: Span,
    pub text: &'static str,
}

impl Module {
    /// Produces a simplified rendering of the AST.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::Module;
    ///
    /// let module = Module {
    ///     inserted_delimiters: Vec::new(),
    ///     cfg_exclusions: Vec::new(),
    ///     header: None,
    ///     uses: Vec::new(),
    ///     effects: Vec::new(),
    ///     functions: Vec::new(),
    ///     active_patterns: Vec::new(),
    ///     decls: Vec::new(),
    ///     exprs: Vec::new(),
    /// };
    /// assert_eq!(module.render(), "");
    /// ```
    pub fn render(&self) -> String {
        let mut rendered = Vec::new();
        if let Some(header) = &self.header {
            rendered.push(format!("module {}", header.path.render()));
        }
        for use_decl in &self.uses {
            rendered.push(use_decl.render());
        }
        for effect in &self.effects {
            rendered.push(format!("effect {}", effect.name.name));
        }
        for active_pattern in &self.active_patterns {
            rendered.push(active_pattern.render());
        }
        for decl in &self.decls {
            rendered.push(decl.render());
        }
        rendered.extend(
            self.functions
                .iter()
                .map(Function::render)
                .collect::<Vec<_>>(),
        );
        rendered.extend(self.exprs.iter().map(Expr::render));
        rendered.join("\n")
    }
}

/// AST of a module body.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleBody {
    /// The `effect` declarations.
    pub effects: Vec<EffectDecl>,
    /// The function definitions.
    pub functions: Vec<Function>,
    /// Active pattern declarations.
    pub active_patterns: Vec<ActivePatternDecl>,
    /// Top-level declarations.
    pub decls: Vec<Decl>,
    /// Expressions directly in the module.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exprs: Vec<Expr>,
}

/// AST of a `module` declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleDecl {
    /// The module path.
    pub path: ModulePath,
    /// The module body.
    pub body: ModuleBody,
    /// Span of the entire module declaration.
    pub span: Span,
}

/// Checks whether Serde should omit a false value.
fn is_false(value: &bool) -> bool {
    !*value
}

/// Formats the type parameters as `<T, U>`.
fn render_generics(generics: &[Ident]) -> String {
    if generics.is_empty() {
        String::new()
    } else {
        format!(
            "<{}>",
            generics
                .iter()
                .map(|ident| ident.name.clone())
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}

/// AST of a module header.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleHeader {
    /// The module path.
    pub path: ModulePath,
    /// The module visibility.
    pub visibility: Visibility,
    /// Attributes attached to the module.
    pub attrs: Vec<Attribute>,
    /// Span of the entire header.
    pub span: Span,
}

/// AST of a `use` declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UseDecl {
    /// Whether the declaration is marked `pub`.
    pub is_pub: bool,
    /// Tree representation of the import.
    pub tree: UseTree,
    /// Span of the entire `use` declaration.
    pub span: Span,
}

impl UseDecl {
    /// Produces a simplified rendering of the `use` declaration.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Ident, ModulePath, UseDecl, UseTree};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let path = ModulePath::Root {
    ///     segments: vec![Ident {
    ///         name: "foo".into(),
    ///         span,
    ///     }],
    /// };
    /// let tree = UseTree::Path { path, alias: None };
    /// let decl = UseDecl {
    ///     is_pub: true,
    ///     tree,
    ///     span,
    /// };
    /// assert_eq!(decl.render(), "pub use ::foo");
    /// ```
    pub fn render(&self) -> String {
        let mut text = String::new();
        if self.is_pub {
            text.push_str("pub ");
        }
        text.push_str("use ");
        text.push_str(&self.tree.render());
        text
    }
}

/// Tree representation of a `use` declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UseTree {
    /// A path import written as `use foo.bar`.
    Path {
        /// The imported path.
        path: ModulePath,
        /// The alias specified with `as`, if any.
        alias: Option<Ident>,
    },
    /// A static item import written as `use module.path::item`.
    Item {
        /// Path to the module that owns the item.
        path: ModulePath,
        /// Item selected from the static slot.
        item: Ident,
        /// The alias specified with `as`, if any.
        alias: Option<Ident>,
    },
    /// A brace import written as `use foo.{bar, baz}`.
    Brace {
        /// The leading module path.
        path: ModulePath,
        /// The items inside the braces.
        items: Vec<UseItem>,
    },
    /// A static item group written as `use module.path::{item, item as alias}`.
    ///
    /// This form tracks its own provenance and import semantics. The [`UseTree::Brace`]
    /// form (`.{...}`) expands module entries.
    StaticItems {
        /// Path to the module that owns the static items.
        path: ModulePath,
        /// The static items to import explicitly.
        items: Vec<UseItem>,
    },
}

impl UseTree {
    /// Produces a simplified rendering of the import tree.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Ident, ModulePath, UseItem, UseTree};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let path = ModulePath::Root {
    ///     segments: vec![Ident {
    ///         name: "foo".into(),
    ///         span,
    ///     }],
    /// };
    /// let item = UseItem {
    ///     name: Some(Ident {
    ///         name: "bar".into(),
    ///         span,
    ///     }),
    ///     alias: None,
    ///     nested: Vec::new(),
    ///     glob: false,
    ///     span,
    /// };
    /// let tree = UseTree::Brace {
    ///     path,
    ///     items: vec![item],
    /// };
    /// assert_eq!(tree.render(), "::foo.{bar}");
    /// ```
    pub fn render(&self) -> String {
        match self {
            UseTree::Path { path, alias } => {
                let mut text = path.render();
                if let Some(alias_ident) = alias {
                    text.push_str(" as ");
                    text.push_str(&alias_ident.name);
                }
                text
            }
            UseTree::Item { path, item, alias } => {
                let mut text = format!("{}::{}", path.render(), item.name);
                if let Some(alias_ident) = alias {
                    text.push_str(" as ");
                    text.push_str(&alias_ident.name);
                }
                text
            }
            UseTree::Brace { path, items } => {
                let rendered_items = items
                    .iter()
                    .map(UseItem::render)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{}.{{{rendered_items}}}", path.render())
            }
            UseTree::StaticItems { path, items } => {
                let rendered_items = items
                    .iter()
                    .map(UseItem::render)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{}::{{{rendered_items}}}", path.render())
            }
        }
    }
}

/// An item within an import tree.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UseItem {
    /// The import item's name.
    pub name: Option<Ident>,
    /// The alias specified with `as`, if any.
    pub alias: Option<Ident>,
    /// A nested import item, if any.
    pub nested: Vec<UseItem>,
    /// Whether this is a glob import (`*`).
    pub glob: bool,
    /// Span of the entire import item.
    pub span: Span,
}

impl UseItem {
    pub fn static_leaf_name(&self) -> Option<&Ident> {
        if self.glob || !self.nested.is_empty() {
            return None;
        }
        self.name.as_ref()
    }

    /// Produces a simplified rendering of the import item.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::UseItem;
    /// use reml_syntax::Span;
    ///
    /// let item = UseItem {
    ///     name: None,
    ///     alias: None,
    ///     nested: Vec::new(),
    ///     glob: true,
    ///     span: Span::new(0, 0),
    /// };
    /// assert_eq!(item.render(), "*");
    /// ```
    pub fn render(&self) -> String {
        if self.glob {
            return "*".to_string();
        }
        let mut text = self
            .name
            .as_ref()
            .map(|ident| ident.name.clone())
            .unwrap_or_default();
        if let Some(alias_ident) = &self.alias {
            text.push_str(" as ");
            text.push_str(&alias_ident.name);
        }
        if !self.nested.is_empty() {
            let nested = self
                .nested
                .iter()
                .map(UseItem::render)
                .collect::<Vec<_>>()
                .join(", ");
            text.push_str(&format!(".{{{nested}}}"));
        }
        text
    }
}

/// Operator fixity and associativity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FixityKind {
    /// A prefix operator.
    Prefix,
    /// A postfix operator.
    Postfix,
    /// A left-associative binary operator.
    InfixLeft,
    /// A right-associative binary operator.
    InfixRight,
    /// A non-associative binary operator.
    InfixNonassoc,
    /// A ternary operator.
    Ternary,
}

impl FixityKind {
    /// Returns the fixity label.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::FixityKind;
    ///
    /// assert_eq!(FixityKind::Prefix.label(), "prefix");
    /// ```
    pub fn label(&self) -> &'static str {
        match self {
            FixityKind::Prefix => "prefix",
            FixityKind::Postfix => "postfix",
            FixityKind::InfixLeft => "infix_left",
            FixityKind::InfixRight => "infix_right",
            FixityKind::InfixNonassoc => "infix_nonassoc",
            FixityKind::Ternary => "ternary",
        }
    }

    /// Returns the keyword spelling.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::FixityKind;
    ///
    /// assert_eq!(FixityKind::Prefix.keyword(), ":prefix");
    /// ```
    pub fn keyword(&self) -> &'static str {
        match self {
            FixityKind::Prefix => ":prefix",
            FixityKind::Postfix => ":postfix",
            FixityKind::InfixLeft => ":infix_left",
            FixityKind::InfixRight => ":infix_right",
            FixityKind::InfixNonassoc => ":infix_nonassoc",
            FixityKind::Ternary => ":ternary",
        }
    }
}
/// AST of an effect declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EffectDecl {
    /// Attributes attached to the effect declaration.
    pub attrs: Vec<Attribute>,
    /// The effect name.
    pub name: Ident,
    /// Span of the entire declaration.
    pub span: Span,
    /// Tags attached to the effect.
    pub tag: Option<Ident>,
    /// Operations declared by the effect.
    pub operations: Vec<OperationDecl>,
}

/// AST of an effect operation declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationDecl {
    /// Attributes attached to the operation.
    pub attrs: Vec<Attribute>,
    /// The operation name.
    pub name: Ident,
    /// The operation's type signature.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signature: Option<TypeAnnot>,
    /// Span of the entire declaration.
    pub span: Span,
}

/// AST of a handler declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandlerDecl {
    /// The handler name.
    pub name: Ident,
    /// Entries in the handler body.
    pub entries: Vec<HandlerEntry>,
    /// Span of the entire declaration.
    pub span: Span,
}

/// An entry in a handler body.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HandlerEntry {
    /// A clause that handles an effect operation.
    Operation {
        /// Attributes attached to the entry.
        attrs: Vec<Attribute>,
        /// The operation name.
        name: Ident,
        /// The operation parameters.
        params: Vec<Param>,
        /// The expression that implements the operation.
        body: Expr,
        /// Span of the entire entry.
        span: Span,
    },
    /// A `return` clause.
    Return {
        /// Name bound to the return value.
        value_ident: Ident,
        /// The return clause body.
        body: Expr,
        /// Span of the entire entry.
        span: Span,
    },
}

/// Common wrapper for a top-level declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Decl {
    /// Attributes attached to the declaration.
    pub attrs: Vec<Attribute>,
    /// The declaration visibility.
    pub visibility: Visibility,
    /// The declaration kind.
    pub kind: DeclKind,
    /// Span of the entire declaration.
    pub span: Span,
}

impl Decl {
    /// Produces a simplified rendering of the declaration.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Decl, DeclKind, Ident, Pattern, PatternKind, Visibility};
    /// use reml_syntax::parser::ast::Expr;
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let pattern = Pattern {
    ///     kind: PatternKind::Var(Ident {
    ///         name: "x".into(),
    ///         span,
    ///     }),
    ///     span,
    /// };
    /// let decl = Decl {
    ///     attrs: Vec::new(),
    ///     visibility: Visibility::Private,
    ///     kind: DeclKind::Let {
    ///         comptime: false,
    ///         pattern,
    ///         value: Expr::int(1, "1".into(), span),
    ///         type_annotation: None,
    ///     },
    ///     span,
    /// };
    /// assert_eq!(decl.render(), "let x = int(1:base10)");
    /// ```
    pub fn render(&self) -> String {
        let visibility = match self.visibility {
            Visibility::Public => "pub ",
            Visibility::Private => "",
        };
        match &self.kind {
            DeclKind::Let {
                pattern,
                value,
                comptime,
                ..
            } => {
                let stage = if *comptime { "comptime " } else { "" };
                format!(
                    "{visibility}{stage}let {} = {}",
                    pattern.render(),
                    value.render()
                )
            }
            DeclKind::Var { pattern, value, .. } => {
                format!("{visibility}var {} = {}", pattern.render(), value.render())
            }
            DeclKind::Const {
                name,
                value,
                comptime,
                ..
            } => {
                let head = if *comptime { "comptime let" } else { "const" };
                format!("{visibility}{head} {} = {}", name.name, value.render())
            }
            DeclKind::Fn { signature } => format!("{visibility}{}", signature.render()),
            DeclKind::Test(test) => format!("test {}", test.identifier.name),
            DeclKind::Effect(effect) => format!("{visibility}effect {}", effect.name.name),
            DeclKind::Type { decl } => format!("{visibility}{}", decl.render()),
            DeclKind::Struct(decl) => format!("{visibility}struct {}", decl.name.name),
            DeclKind::Enum(decl) => format!("{visibility}enum {}", decl.name.name),
            DeclKind::Trait(trait_decl) => format!("{visibility}trait {}", trait_decl.name.name),
            DeclKind::Impl(impl_decl) => {
                let mut label = String::from("impl");
                if let Some(trait_ref) = &impl_decl.trait_ref {
                    label.push(' ');
                    label.push_str(&trait_ref.render());
                    label.push(' ');
                    label.push_str("for ");
                } else {
                    label.push(' ');
                }
                label.push_str(&impl_decl.target.render());
                format!("{visibility}{label}")
            }
            DeclKind::Extern { abi, .. } => format!("{visibility}extern \"{abi}\" ..."),
            DeclKind::Handler(handler) => format!("{visibility}handler {}", handler.name.name),
            DeclKind::Module(decl) => format!("{visibility}module {}", decl.path.render()),
        }
    }
}

/// Kind of top-level declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DeclKind {
    /// A `let` declaration.
    Let {
        /// 初期化式の評価をコンパイル時に要求する。
        #[serde(default, skip_serializing_if = "is_false")]
        comptime: bool,
        /// The binding pattern.
        pattern: Pattern,
        /// The initializer expression.
        value: Expr,
        /// An optional type annotation.
        type_annotation: Option<TypeAnnot>,
    },
    /// A `var` declaration.
    Var {
        /// The binding pattern.
        pattern: Pattern,
        /// The initializer expression.
        value: Expr,
        /// An optional type annotation.
        type_annotation: Option<TypeAnnot>,
    },
    /// A `const` declaration.
    Const {
        /// Whether the declaration requires an embedded compile-time value.
        #[serde(default, skip_serializing_if = "is_false")]
        comptime: bool,
        /// The constant name.
        name: Ident,
        /// The initializer expression.
        value: Expr,
        /// The type annotation.
        type_annotation: TypeAnnot,
    },
    /// A function signature declaration.
    Fn {
        /// The function signature.
        signature: FunctionSignature,
    },
    /// A first-class `test` declaration.
    Test(TestDecl),
    /// A `type` declaration.
    Type {
        /// The type declaration body.
        #[serde(flatten)]
        decl: TypeDecl,
    },
    /// A `struct` declaration.
    Struct(StructDecl),
    /// An `enum` declaration.
    Enum(EnumDecl),
    /// A `trait` declaration.
    Trait(TraitDecl),
    /// An `impl` declaration.
    Impl(ImplDecl),
    /// An `extern` block.
    Extern {
        /// The ABI name.
        abi: String,
        /// The external function declarations.
        functions: Vec<ExternItem>,
        /// Span of the entire block.
        span: Span,
    },
    /// An `effect` declaration.
    Effect(EffectDecl),
    /// A `handler` declaration.
    Handler(HandlerDecl),
    /// A `module` declaration.
    Module(ModuleDecl),
}

/// A first-class test declared at module scope.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestDecl {
    /// The source identifier used for the machine-readable test identity.
    pub identifier: Ident,
    /// An optional display name independent of the test identity.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// The test body. The grammar requires a block expression.
    pub body: Expr,
    /// Span of the entire declaration.
    pub span: Span,
}

/// AST of a type declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypeDecl {
    /// The type name.
    pub name: Ident,
    /// The generic parameter names.
    pub generics: Vec<Ident>,
    /// The type declaration body.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<TypeDeclBody>,
    /// Span of the entire declaration.
    pub span: Span,
    /// Span of the body.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_span: Option<Span>,
}

impl TypeDecl {
    /// Produces a simplified rendering of the type declaration.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Ident, TypeDecl};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let decl = TypeDecl {
    ///     name: Ident {
    ///         name: "MyType".into(),
    ///         span,
    ///     },
    ///     generics: Vec::new(),
    ///     body: None,
    ///     span,
    ///     body_span: None,
    /// };
    /// assert_eq!(decl.render(), "type MyType");
    /// ```
    pub fn render(&self) -> String {
        let generics = render_generics(&self.generics);
        match &self.body {
            Some(TypeDeclBody::Alias { ty }) => {
                format!(
                    "type alias {}{} = {}",
                    self.name.name,
                    generics,
                    ty.render()
                )
            }
            Some(TypeDeclBody::Newtype { ty }) => {
                format!("type {}{} = new {}", self.name.name, generics, ty.render())
            }
            Some(TypeDeclBody::Sum { variants }) => format!(
                "type {}{} = {}{}",
                self.name.name,
                generics,
                // 1つだけのバリアントは、先頭の `|` がないと型の式として読まれる。
                if variants.len() == 1 { "| " } else { "" },
                variants
                    .iter()
                    .map(TypeDeclVariant::render)
                    .collect::<Vec<_>>()
                    .join(" | ")
            ),
            None => format!("type {}{}", self.name.name, generics),
        }
    }
}

/// Body of a type declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TypeDeclBody {
    /// A type alias.
    Alias {
        /// The aliased type.
        ty: TypeAnnot,
    },
    /// A newtype declaration.
    Newtype {
        /// The wrapped type.
        ty: TypeAnnot,
    },
    /// A sum type.
    Sum {
        /// The variants.
        variants: Vec<TypeDeclVariant>,
    },
}

/// A variant in a type declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypeDeclVariant {
    /// The variant name.
    pub name: Ident,
    /// The payload, if present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payload: Option<TypeDeclVariantPayload>,
    /// Span of the entire variant.
    pub span: Span,
}

impl TypeDeclVariant {
    /// Produces a simplified rendering of the variant.
    fn render(&self) -> String {
        match &self.payload {
            Some(TypeDeclVariantPayload::Record { .. }) => {
                format!("{} {}", self.name.name, self.payload_render())
            }
            Some(TypeDeclVariantPayload::Tuple { .. }) => {
                format!("{}{}", self.name.name, self.payload_render())
            }
            None => self.name.name.clone(),
        }
    }

    /// Renders the variant payload.
    fn payload_render(&self) -> String {
        self.payload
            .as_ref()
            .map(TypeDeclVariantPayload::render)
            .unwrap_or_default()
    }
}

/// Payload of a variant in a type declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TypeDeclVariantPayload {
    /// A record payload.
    Record {
        /// The record fields.
        fields: Vec<TypeRecordField>,
        /// Whether the record includes `..`.
        #[serde(default, skip_serializing_if = "is_false")]
        has_rest: bool,
    },
    /// A tuple payload.
    Tuple {
        /// The tuple elements.
        elements: Vec<TypeTupleElement>,
    },
}

impl TypeDeclVariantPayload {
    /// Produces a simplified rendering of the payload.
    fn render(&self) -> String {
        match self {
            TypeDeclVariantPayload::Record { fields, has_rest } => {
                let mut entries = fields
                    .iter()
                    .map(TypeRecordField::render)
                    .collect::<Vec<_>>();
                if *has_rest {
                    entries.push("..".to_string());
                }
                let joined = entries.join(", ");
                if joined.is_empty() {
                    "{}".to_string()
                } else {
                    format!("{{ {} }}", joined)
                }
            }
            TypeDeclVariantPayload::Tuple { elements } => {
                let entries = elements
                    .iter()
                    .map(TypeTupleElement::render)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("({})", entries)
            }
        }
    }
}

/// A function declared in an `extern` block.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternItem {
    /// Attributes attached to the external function.
    pub attrs: Vec<Attribute>,
    /// The external function's visibility.
    pub visibility: Visibility,
    /// The external function's signature.
    pub signature: FunctionSignature,
    /// Span of the entire declaration.
    pub span: Span,
}

/// AST of an effect annotation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EffectAnnotation {
    /// The effect tags.
    pub tags: Vec<Ident>,
    /// Span of the entire annotation.
    pub span: Span,
}

impl EffectAnnotation {
    /// Produces a simplified rendering of the effect annotation.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{EffectAnnotation, Ident};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let annotation = EffectAnnotation {
    ///     tags: vec![
    ///         Ident {
    ///             name: "io".into(),
    ///             span,
    ///         },
    ///         Ident {
    ///             name: "fs".into(),
    ///             span,
    ///         },
    ///     ],
    ///     span,
    /// };
    /// assert_eq!(annotation.render(), "io, fs");
    /// ```
    pub fn render(&self) -> String {
        self.tags
            .iter()
            .map(|ident| ident.name.clone())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// AST of a function signature.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FunctionSignature {
    /// The function name.
    pub name: Ident,
    /// The qualified function name, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qualified_name: Option<QualifiedName>,
    /// The generic parameter names.
    pub generics: Vec<Ident>,
    /// The parameters.
    pub params: Vec<Param>,
    /// Whether the function accepts variadic arguments.
    #[serde(default, skip_serializing_if = "is_false")]
    pub varargs: bool,
    /// The return type annotation.
    pub ret_type: Option<TypeAnnot>,
    /// The predicates in the `where` clause.
    pub where_clause: Vec<WherePredicate>,
    /// The effect annotation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effect: Option<EffectAnnotation>,
    /// Whether the function is marked `unsafe`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_unsafe: bool,
    /// 算出プロパティ `prop` として宣言したか。
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_prop: bool,
    /// Span of the entire signature.
    pub span: Span,
}

impl FunctionSignature {
    /// Returns the identifier used as the binding key.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{FunctionSignature, Ident};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let signature = FunctionSignature {
    ///     name: Ident {
    ///         name: "foo".into(),
    ///         span,
    ///     },
    ///     qualified_name: None,
    ///     generics: Vec::new(),
    ///     params: Vec::new(),
    ///     varargs: false,
    ///     ret_type: None,
    ///     where_clause: Vec::new(),
    ///     effect: None,
    ///     is_unsafe: false,
    ///     is_prop: false,
    ///     span,
    /// };
    /// assert_eq!(signature.binding_key(), "foo");
    /// ```
    pub fn binding_key(&self) -> String {
        self.qualified_name
            .as_ref()
            .map(QualifiedName::render)
            .unwrap_or_else(|| self.name.name.clone())
    }

    /// Produces a simplified rendering of the function signature.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{FunctionSignature, Ident};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let signature = FunctionSignature {
    ///     name: Ident {
    ///         name: "foo".into(),
    ///         span,
    ///     },
    ///     qualified_name: None,
    ///     generics: Vec::new(),
    ///     params: Vec::new(),
    ///     varargs: false,
    ///     ret_type: None,
    ///     where_clause: Vec::new(),
    ///     effect: None,
    ///     is_unsafe: false,
    ///     is_prop: false,
    ///     span,
    /// };
    /// assert_eq!(signature.render(), "fn foo()");
    /// ```
    pub fn render(&self) -> String {
        let params = self
            .params
            .iter()
            .map(Param::render)
            .collect::<Vec<_>>()
            .join(", ");
        let generics = if self.generics.is_empty() {
            String::new()
        } else {
            format!(
                "<{}>",
                self.generics
                    .iter()
                    .map(|ident| ident.name.clone())
                    .collect::<Vec<_>>()
                    .join(", "),
            )
        };
        let ret = self
            .ret_type
            .as_ref()
            .map(|ty| format!(" -> {}", ty.render()))
            .unwrap_or_default();
        let where_clause = if self.where_clause.is_empty() {
            String::new()
        } else {
            format!(
                " where {}",
                self.where_clause
                    .iter()
                    .map(WherePredicate::render)
                    .collect::<Vec<_>>()
                    .join(", "),
            )
        };
        let effect = self
            .effect
            .as_ref()
            .map(|annot| format!(" !{{{}}}", annot.render()))
            .unwrap_or_default();
        let unsafe_prefix = if self.is_unsafe { "unsafe " } else { "" };
        format!(
            "{unsafe_prefix}fn {}{}({}){}{}{}",
            self.name.name, generics, params, ret, where_clause, effect
        )
    }
}

/// AST of a trait declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraitDecl {
    /// The trait name.
    pub name: Ident,
    /// The generic parameter names.
    pub generics: Vec<Ident>,
    /// The predicates in the `where` clause.
    pub where_clause: Vec<WherePredicate>,
    /// The trait items.
    pub items: Vec<TraitItem>,
    /// Span of the entire declaration.
    pub span: Span,
}

/// AST of a struct declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StructDecl {
    /// The struct name.
    pub name: Ident,
    /// The generic parameter names.
    pub generics: Vec<Ident>,
    /// The record fields.
    pub fields: Vec<TypeRecordField>,
    /// Span of the entire declaration.
    pub span: Span,
}

impl StructDecl {
    pub fn render(&self) -> String {
        let fields = self
            .fields
            .iter()
            .map(TypeRecordField::render)
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "struct {}{} {{ {fields} }}",
            self.name.name,
            render_generics(&self.generics)
        )
    }
}

/// AST of an enum declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnumDecl {
    /// An enum declaration represents a sum type.
    /// The enum name.
    pub name: Ident,
    /// The generic parameter names.
    pub generics: Vec<Ident>,
    /// The variants.
    pub variants: Vec<EnumVariant>,
    /// Span of the entire declaration.
    pub span: Span,
}

impl EnumDecl {
    pub fn render(&self) -> String {
        let variants = self
            .variants
            .iter()
            .map(|variant| {
                let mut rendered = variant.name.name.clone();
                if let Some(payload) = &variant.payload {
                    rendered.push_str(&payload.render());
                }
                rendered
            })
            .collect::<Vec<_>>()
            .join(" | ");
        format!(
            "enum {}{} = {variants}",
            self.name.name,
            render_generics(&self.generics)
        )
    }
}

/// Payload of an enum variant.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VariantPayload {
    /// A record payload.
    Record {
        /// The record fields.
        fields: Vec<TypeRecordField>,
    },
    /// A tuple payload.
    Tuple {
        /// The tuple elements.
        elements: Vec<TypeTupleElement>,
    },
}

impl VariantPayload {
    /// Produces a simplified rendering of the payload.
    fn render(&self) -> String {
        match self {
            VariantPayload::Record { fields } => {
                let entries = fields
                    .iter()
                    .map(TypeRecordField::render)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{{ {} }}", entries)
            }
            VariantPayload::Tuple { elements } => {
                let entries = elements
                    .iter()
                    .map(TypeTupleElement::render)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("({})", entries)
            }
        }
    }
}

/// AST of an enum variant.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnumVariant {
    /// The variant name.
    pub name: Ident,
    /// The payload, if present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payload: Option<VariantPayload>,
    /// Span of the entire variant.
    pub span: Span,
}

/// An item declared in a trait.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraitItem {
    /// Attributes attached to the item.
    pub attrs: Vec<Attribute>,
    /// The item kind.
    pub kind: TraitItemKind,
    /// Span of the entire item.
    pub span: Span,
}

/// Kind of trait item.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TraitItemKind {
    /// A function signature with an optional default implementation.
    Function {
        /// The function signature.
        signature: Box<FunctionSignature>,
        /// The default function body, if any.
        #[serde(skip_serializing_if = "Option::is_none")]
        default_body: Option<Box<Expr>>,
    },
    /// An associated constant declaration.
    AssociatedConst {
        /// Whether the implementing item must provide a compile-time value.
        #[serde(default, skip_serializing_if = "is_false")]
        comptime: bool,
        /// The associated constant's name.
        name: Ident,
        /// The constant's type.
        type_annotation: TypeAnnot,
        /// The default value, if any.
        #[serde(skip_serializing_if = "Option::is_none")]
        default: Option<Box<Expr>>,
    },
    /// An associated type declaration.
    AssociatedType {
        /// The associated type's name.
        name: Ident,
        /// Trait bounds on the associated type.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        bounds: Vec<TraitRef>,
        /// The default type, if any.
        #[serde(skip_serializing_if = "Option::is_none")]
        default: Option<TypeAnnot>,
    },
}

/// AST of an impl declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImplDecl {
    /// The generic parameter names.
    pub generics: Vec<Ident>,
    /// The trait being implemented, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trait_ref: Option<TraitRef>,
    /// The type this implementation applies to.
    pub target: TypeAnnot,
    /// The predicates in the `where` clause.
    pub where_clause: Vec<WherePredicate>,
    /// The items in the implementation.
    pub items: Vec<ImplItem>,
    /// Span of the entire declaration.
    pub span: Span,
}

/// An item in an impl declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ImplItem {
    /// A function definition.
    Function(Function),
    /// A declaration.
    #[serde(with = "nested_value")]
    Decl(Decl),
}

/// A predicate in a `where` clause.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WherePredicate {
    /// A trait bound on a type.
    TypeBound {
        /// The type subject to the bound.
        target: TypeAnnot,
        /// The trait the type must implement.
        bounds: Vec<TraitRef>,
        /// Span of the entire predicate.
        span: Span,
    },
    /// A supertrait lowered from a trait header (`trait Child<T>: Parent<T>`).
    /// A `where` clause cannot be written in this form.
    Trait {
        /// The trait reference.
        trait_ref: TraitRef,
    },
}

impl WherePredicate {
    /// Produces a simplified rendering of the where predicate.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Ident, TraitRef, TypeAnnot, TypeKind, WherePredicate};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let predicate = WherePredicate::TypeBound {
    ///     target: TypeAnnot {
    ///         kind: TypeKind::Ident {
    ///             name: Ident {
    ///                 name: "T".into(),
    ///                 span,
    ///             },
    ///         },
    ///         annotation_kind: None,
    ///         span,
    ///     },
    ///     bounds: vec![TraitRef {
    ///         name: Ident {
    ///             name: "Show".into(),
    ///             span,
    ///         },
    ///         args: Vec::new(),
    ///         span,
    ///     }],
    ///     span,
    /// };
    /// assert_eq!(predicate.render(), "T: Show");
    /// ```
    pub fn render(&self) -> String {
        match self {
            WherePredicate::TypeBound { target, bounds, .. } => {
                let target = target.render();
                bounds
                    .iter()
                    .map(|bound| format!("{target}: {}", bound.render()))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
            WherePredicate::Trait { trait_ref } => trait_ref.render(),
        }
    }
}

/// AST of a trait reference.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraitRef {
    /// The trait name.
    pub name: Ident,
    /// The type arguments.
    pub args: Vec<TypeAnnot>,
    /// Span of the entire reference.
    pub span: Span,
}

impl TraitRef {
    /// Produces a simplified rendering of the trait reference.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Ident, TraitRef};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let trait_ref = TraitRef {
    ///     name: Ident {
    ///         name: "Show".into(),
    ///         span,
    ///     },
    ///     args: Vec::new(),
    ///     span,
    /// };
    /// assert_eq!(trait_ref.render(), "Show");
    /// ```
    pub fn render(&self) -> String {
        if self.args.is_empty() {
            self.name.name.clone()
        } else {
            let args = self
                .args
                .iter()
                .map(TypeAnnot::render)
                .collect::<Vec<_>>()
                .join(", ");
            format!("{}<{}>", self.name.name, args)
        }
    }

    /// Extracts a trait reference from a type annotation.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Ident, TraitRef, TypeAnnot, TypeKind};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let ty = TypeAnnot {
    ///     kind: TypeKind::Ident {
    ///         name: Ident {
    ///             name: "Show".into(),
    ///             span,
    ///         },
    ///     },
    ///     annotation_kind: None,
    ///     span,
    /// };
    /// let trait_ref = TraitRef::from_type_annotation(&ty);
    /// assert!(trait_ref.is_some());
    /// ```
    pub fn from_type_annotation(ty: &TypeAnnot) -> Option<Self> {
        match &ty.kind {
            TypeKind::Ident { name } => Some(TraitRef {
                name: name.clone(),
                args: Vec::new(),
                span: ty.span,
            }),
            TypeKind::App { callee, args } => Some(TraitRef {
                name: callee.clone(),
                args: args.clone(),
                span: ty.span,
            }),
            _ => None,
        }
    }
}

/// AST of an attribute.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Attribute {
    /// The attribute name.
    pub name: Ident,
    /// The attribute arguments.
    pub args: Vec<Expr>,
    /// Span of the entire attribute.
    pub span: Span,
}

/// Visibility of a declaration.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    /// Public visibility (`pub`).
    Public,
    /// Private visibility.
    Private,
}

/// AST of an expression.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Expr {
    /// The expression kind.
    pub kind: ExprKind,
    /// Span of the entire expression.
    pub span: Span,
}

/// 前置伝播、局所宣言と自動伝播の範囲を区別する。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Propagation {
    /// 式の外側を一層開く。
    Explicit,
    /// 初期化式全体を一層開く。
    Binding,
    /// 初期化式の結果を保持する。
    Keep,
    /// ブロック内の文ごとに判定する。
    Block,
}

/// Kind of expression.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExprKind {
    /// A literal expression.
    Literal(Literal),
    /// An interpolated string expression.
    InterpolatedString {
        /// The string fragments.
        segments: Vec<InterpolatedStringSegment>,
        /// The string literal kind.
        string_kind: StringKind,
    },
    /// A fixity literal expression.
    FixityLiteral(FixityKind),
    /// An identifier expression.
    Identifier(Ident),
    /// A module path expression.
    ModulePath(ModulePath),
    /// `type(T).item` で型の項目を選択する式。
    TypeSelection {
        /// 選択の起点になる型。
        owner: Box<TypeAnnot>,
        /// 選択する項目名。
        item: Ident,
    },
    /// A static selection with an explicit trait witness.
    WitnessSelection {
        /// The trait reference.
        trait_ref: Box<TypeAnnot>,
        /// The type that fixes `Self`.
        self_type: Box<TypeAnnot>,
        /// The selected trait item.
        item: Ident,
    },
    /// A function call expression.
    Call {
        /// The callee expression.
        callee: Box<Expr>,
        /// Argument expressions.
        args: Vec<Expr>,
    },
    /// A `perform` expression.
    PerformCall {
        /// The effect invocation.
        call: EffectCall,
    },
    /// A `resume` expression.
    Resume {
        /// The value passed to `resume`.
        value: Box<Expr>,
    },
    /// A lambda expression.
    Lambda {
        /// The parameters.
        params: Vec<Param>,
        /// The optional return type.
        ret_type: Option<TypeAnnot>,
        /// The body expression.
        body: Box<Expr>,
        /// 引数が2個以上の `=>` 形式か。1引数の関数が期待される場所では、引数をタプル1個の分解として扱う。
        /// 引数が0個か1個なら書き方で意味が変わらないので、偽にする。
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        arrow: bool,
    },
    /// A pipe expression.
    Pipe {
        /// The left operand.
        left: Box<Expr>,
        /// The right operand.
        right: Box<Expr>,
        /// The source span of a backward pipe operator, when present.
        #[serde(skip_serializing_if = "Option::is_none")]
        backward_operator: Option<Span>,
    },
    /// A binary operator expression.
    Binary {
        /// The operator.
        operator: BinaryOp,
        /// The left operand.
        left: Box<Expr>,
        /// The right operand.
        right: Box<Expr>,
    },
    /// A unary operator expression.
    Unary {
        /// The operator.
        operator: UnaryOp,
        /// The operand.
        expr: Box<Expr>,
    },
    /// An explicit type cast.
    AsCast {
        /// The expression being cast.
        expr: Box<Expr>,
        /// The target type annotation.
        target: TypeAnnot,
    },
    /// A recursive expression.
    Rec {
        /// The expression tied to the recursive binding.
        expr: Box<Expr>,
    },
    /// A field access expression.
    FieldAccess {
        /// The receiver expression.
        target: Box<Expr>,
        /// The selected field name.
        field: Ident,
        /// Whether the source selected the member with `::`.
        #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
        static_access: bool,
    },
    /// 既存のレコードを元に、指定したフィールドだけを置き換える式。
    RecordUpdate {
        target: Box<Expr>,
        fields: Vec<RecordField>,
    },
    /// A tuple element access expression.
    TupleAccess {
        /// The tuple expression.
        target: Box<Expr>,
        /// The selected element index.
        index: u32,
    },
    /// An array or slice indexing expression.
    Index {
        /// The indexed expression.
        target: Box<Expr>,
        /// The index expression.
        index: Box<Expr>,
    },
    /// 伝播と保持の指定。
    Propagate {
        /// どの位置で適用するか。
        mode: Propagation,
        /// The operand whose result is propagated.
        expr: Box<Expr>,
    },
    /// An if-else expression.
    IfElse {
        /// The condition expression.
        condition: Box<Expr>,
        /// The then branch.
        then_branch: Box<Expr>,
        /// The else branch, if any.
        else_branch: Option<Box<Expr>>,
    },
    /// A `match` expression.
    Match {
        /// The matched expression.
        target: Box<Expr>,
        /// The match arms.
        arms: Vec<MatchArm>,
    },
    /// A `while` expression.
    While {
        /// Pattern bound on a successful `while let` condition.
        #[serde(skip_serializing_if = "Option::is_none")]
        pattern: Option<Pattern>,
        /// The loop condition.
        condition: Box<Expr>,
        /// The loop body.
        body: Box<Expr>,
    },
    /// A `for` clause.
    For {
        /// The loop variable pattern.
        pattern: Pattern,
        /// The starting value expression.
        start: Box<Expr>,
        /// The ending value expression.
        end: Box<Expr>,
    },
    /// A `loop` expression.
    Loop {
        /// The loop body.
        body: Box<Expr>,
    },
    /// A `break` expression.
    Break {
        /// The value passed to `break`, if any.
        value: Option<Box<Expr>>,
    },
    /// A `handle` expression.
    Handle {
        /// The `handle` body.
        handle: HandleExpr,
    },
    /// An effect block expression.
    EffectBlock {
        /// The upper bound written as `effect {tags}`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<Ident>,
        /// The restricted expression or block.
        body: Box<Expr>,
    },
    /// A `yield` expression.
    Yield {
        /// The yielded expression.
        expr: Box<Expr>,
    },
    /// A `spawn` expression.
    Spawn {
        /// The expression to spawn.
        expr: Box<Expr>,
    },
    /// A `join` expression.
    Join {
        /// The expression to join.
        expr: Box<Expr>,
    },
    /// 起動したタスクの終わりを待つ `scope` 式。
    Scope {
        /// 本体で `TaskScope` を借用する名前。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<Ident>,
        /// The scope body.
        body: Box<Expr>,
    },
    /// 最初に終わった枝を選ぶ `race` 式。
    Race {
        /// The arms in source order.
        arms: Vec<RaceArm>,
    },
    /// A `continue` expression.
    Continue,
    /// A block expression.
    Block {
        /// このブロックの評価をコンパイル時に要求する。
        #[serde(default, skip_serializing_if = "is_false")]
        comptime: bool,
        /// Attributes attached to the block.
        attrs: Vec<Attribute>,
        /// The statements in the block.
        statements: Vec<Stmt>,
        /// Defer expressions in this block scope, in source order.
        defers: Vec<Expr>,
    },
    /// An unsafe block expression.
    Unsafe {
        /// The block body.
        body: Box<Expr>,
    },
    /// A `return` expression.
    Return {
        /// The returned value, if any.
        value: Option<Box<Expr>>,
    },
    /// A `defer` expression.
    Defer {
        /// The deferred expression.
        body: Box<Expr>,
    },
    /// An assignment expression.
    Assign {
        /// The assignment target.
        target: Box<Expr>,
        /// The value to assign.
        value: Box<Expr>,
    },
    /// An `asm` expression.
    Asm(AsmExpr),
    /// An embedded LLVM IR expression.
    LlvmIr(LlvmIrExpr),
}

/// A component of an interpolated string.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InterpolatedStringSegment {
    /// A literal text fragment.
    Text {
        /// The string value.
        value: String,
    },
    /// An embedded expression.
    Expr {
        /// The expression to interpolate.
        expr: Box<Expr>,
    },
}

/// Kind of binary operator.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum BinaryOp {
    /// Addition operator.
    Add,
    /// Subtraction operator.
    Sub,
    /// Multiplication operator.
    Mul,
    /// Division operator.
    Div,
    /// Remainder operator.
    Mod,
    /// Exponentiation operator.
    Pow,
    BitAnd,
    BitOr,
    BitXor,
    ShiftLeft,
    ShiftRight,
    /// Equality operator.
    Eq,
    /// Inequality operator.
    Ne,
    /// Less-than operator.
    Lt,
    /// Less-than-or-equal operator.
    Le,
    /// Greater-than operator.
    Gt,
    /// Greater-than-or-equal operator.
    Ge,
    /// Logical AND operator.
    And,
    /// Logical OR operator.
    Or,
    /// Pipe operator.
    PipeOp,
    /// Custom operator.
    Custom(String),
}

impl BinaryOp {
    /// Builds a binary operator from its symbol.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::BinaryOp;
    ///
    /// let op = BinaryOp::from_symbol("+".to_string());
    /// assert!(matches!(op, BinaryOp::Add));
    /// ```
    pub fn from_symbol(symbol: String) -> Self {
        match symbol.as_str() {
            "+" => BinaryOp::Add,
            "-" => BinaryOp::Sub,
            "*" => BinaryOp::Mul,
            "/" => BinaryOp::Div,
            "%" => BinaryOp::Mod,
            "**" => BinaryOp::Pow,
            "&" => BinaryOp::BitAnd,
            "|" => BinaryOp::BitOr,
            "^" => BinaryOp::BitXor,
            "<<" => BinaryOp::ShiftLeft,
            ">>" => BinaryOp::ShiftRight,
            "==" => BinaryOp::Eq,
            "!=" => BinaryOp::Ne,
            "<" => BinaryOp::Lt,
            "<=" => BinaryOp::Le,
            ">" => BinaryOp::Gt,
            ">=" => BinaryOp::Ge,
            "&&" => BinaryOp::And,
            "||" => BinaryOp::Or,
            "|>" => BinaryOp::PipeOp,
            other => BinaryOp::Custom(other.to_string()),
        }
    }

    /// Returns the operator's symbol.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::BinaryOp;
    ///
    /// assert_eq!(BinaryOp::And.symbol(), "&&");
    /// ```
    pub fn symbol(&self) -> &str {
        match self {
            BinaryOp::Add => "+",
            BinaryOp::Sub => "-",
            BinaryOp::Mul => "*",
            BinaryOp::Div => "/",
            BinaryOp::Mod => "%",
            BinaryOp::Pow => "**",
            BinaryOp::BitAnd => "&",
            BinaryOp::BitOr => "|",
            BinaryOp::BitXor => "^",
            BinaryOp::ShiftLeft => "<<",
            BinaryOp::ShiftRight => ">>",
            BinaryOp::Eq => "==",
            BinaryOp::Ne => "!=",
            BinaryOp::Lt => "<",
            BinaryOp::Le => "<=",
            BinaryOp::Gt => ">",
            BinaryOp::Ge => ">=",
            BinaryOp::And => "&&",
            BinaryOp::Or => "||",
            BinaryOp::PipeOp => "|>",
            BinaryOp::Custom(value) => value,
        }
    }
}

/// Kind of unary operator.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum UnaryOp {
    /// Logical negation operator.
    Not,
    /// Complement of a fixed-width integer.
    BitNot,
    /// Arithmetic negation operator.
    Neg,
    /// Dereference operator for pointer-like values such as `Box`.
    Deref,
    /// Custom operator.
    Custom(String),
}

impl UnaryOp {
    /// Builds a unary operator from its symbol.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::UnaryOp;
    ///
    /// let op = UnaryOp::from_symbol("-");
    /// assert!(matches!(op, UnaryOp::Neg));
    /// ```
    pub fn from_symbol(symbol: &str) -> Self {
        match symbol {
            "!" => UnaryOp::Not,
            "~" => UnaryOp::BitNot,
            "-" => UnaryOp::Neg,
            "*" => UnaryOp::Deref,
            other => UnaryOp::Custom(other.to_string()),
        }
    }

    /// Returns the operator's symbol.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::UnaryOp;
    ///
    /// assert_eq!(UnaryOp::Not.symbol(), "!");
    /// ```
    pub fn symbol(&self) -> &str {
        match self {
            UnaryOp::Not => "!",
            UnaryOp::BitNot => "~",
            UnaryOp::Neg => "-",
            UnaryOp::Deref => "*",
            UnaryOp::Custom(value) => value,
        }
    }
}

/// An arm of a `match` expression.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchArm {
    /// The pattern to match.
    pub pattern: Pattern,
    /// The guard condition, if any.
    pub guard: Option<Expr>,
    /// Whether the guard uses the `if` syntax.
    pub guard_used_if: bool,
    /// The body expression of the arm.
    pub body: Expr,
    /// The alias bound with `as`, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alias: Option<Ident>,
    /// `let ... else` の `else` 側。本体は通常の完了をせず、制御を抜ける必要がある。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub requires_exit: bool,
    /// Span of the entire arm.
    pub span: Span,
}

/// `race` 式の枝。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RaceArm {
    /// 起動した式の値を受けるパターン。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<Pattern>,
    /// ほかの枝と同時に始める式。
    pub work: Expr,
    /// 選ばれた後に評価する `->` の右側。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<Expr>,
    /// Span of the entire arm.
    pub span: Span,
}

impl RaceArm {
    /// 枝が持つ式を書いた順に返す。
    pub fn expressions(&self) -> impl Iterator<Item = &Expr> {
        std::iter::once(&self.work).chain(&self.body)
    }

    /// 枝が持つ式を書いた順に、書き換えられる形で返す。
    pub fn expressions_mut(&mut self) -> impl Iterator<Item = &mut Expr> {
        std::iter::once(&mut self.work).chain(&mut self.body)
    }
}

/// Body of a `handle` expression.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandleExpr {
    /// The expression handled.
    pub target: Box<Expr>,
    /// The associated handler definition.
    pub handler: HandlerDecl,
    /// Whether this form uses the `with` keyword.
    pub with_keyword: bool,
}

/// AST of a `perform` invocation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EffectCall {
    /// Name of the effect to invoke.
    pub effect: Ident,
    /// Argument expression for the effect invocation.
    pub argument: Box<Expr>,
}

/// How an operand reaches the template of an `asm` expression.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AsmOperandMode {
    /// The value is passed in.
    #[default]
    Value,
    /// The place is read before the template and written back after it.
    Var,
    /// The storage of the place is passed as an address to read from.
    Mem,
    /// The storage of the place is passed as an address to read and write.
    VarMem,
    /// The value is a compile-time integer written into the template.
    Const,
}

/// An operand of an `asm` expression.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AsmOperand {
    /// The name used by the template. A bare variable gives its own name, and a fixed register
    /// needs none.
    pub name: Option<Ident>,
    /// How the operand reaches the template.
    pub mode: AsmOperandMode,
    /// The operand value or place.
    pub value: Expr,
    /// The fixed register, if one is requested.
    pub register: Option<Ident>,
    /// Whether the operand is a variable that only the template names.
    #[serde(default, skip_serializing_if = "is_false")]
    pub implicit: bool,
}

/// A result or scratch register of an `asm` expression.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AsmRegister {
    /// The name used by the template.
    pub name: Ident,
    /// The type, or `simd` for a scratch vector register.
    pub ty: TypeAnnot,
    /// The fixed register, if one is requested.
    pub register: Option<Ident>,
}

/// The instructions of an `asm` expression.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AsmTemplate {
    /// The text after string escapes are decoded.
    pub text: String,
    /// The position of the string literal.
    pub span: Span,
    /// Pairs of an offset in the text and its position in the source. The text between two pairs
    /// has the same length in both. Left out of the serialized tree, which is compared without
    /// positions.
    #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
    pub offsets: Vec<(u32, u32)>,
}

impl AsmTemplate {
    /// Finds the source position of a part of the text.
    pub fn span_of(&self, range: std::ops::Range<usize>) -> Span {
        let position = |offset: usize| {
            let index = self
                .offsets
                .partition_point(|&(text, _)| text as usize <= offset);
            let (text, source) = self.offsets.get(index.checked_sub(1)?)?;
            Some(source + (offset as u32 - text))
        };
        match (position(range.start), position(range.end)) {
            (Some(start), Some(end)) => Span::new(start, end),
            _ => self.span,
        }
    }
}

/// AST of an `asm` expression.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AsmExpr {
    /// The operands in source order.
    pub operands: Vec<AsmOperand>,
    /// The registers that become the value of the expression.
    pub results: Vec<AsmRegister>,
    /// The registers used only inside the template.
    pub scratch: Vec<AsmRegister>,
    /// Registers changed without being listed elsewhere.
    pub clobbers: Vec<Ident>,
    /// Guarantees given by the author.
    pub options: Vec<Ident>,
    /// The instructions.
    pub template: AsmTemplate,
}

/// AST of an embedded LLVM IR expression.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlvmIrExpr {
    /// The result type annotation.
    pub result_type: TypeAnnot,
    /// The LLVM IR template string.
    pub template: String,
    /// Input expressions.
    pub inputs: Vec<Expr>,
}

/// AST of a literal expression.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Literal {
    /// The literal kind.
    pub value: LiteralKind,
}

fn deserialize_i128_literal<'de, D: serde::Deserializer<'de>>(d: D) -> Result<i128, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    if let Some(n) = value.as_i64() {
        return Ok(i128::from(n));
    }
    if let Some(n) = value.as_u64() {
        return Ok(i128::from(n));
    }
    if let Some(s) = value.as_str() {
        if let Ok(n) = s.parse::<i128>() {
            return Ok(n);
        }
    }
    Err(serde::de::Error::custom(format!(
        "integer literal out of range: {value}"
    )))
}

/// Kind of literal.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LiteralKind {
    /// An integer literal.
    Int {
        /// The numeric value.
        #[serde(deserialize_with = "deserialize_i128_literal")]
        value: i128,
        /// The literal's spelling in the source.
        raw: String,
        /// The radix.
        base: IntBase,
    },
    /// A floating-point literal.
    Float {
        /// The literal's spelling in the source.
        raw: String,
    },
    /// A character literal.
    Char {
        /// The character value represented as a string.
        value: String,
    },
    /// A string literal.
    String {
        /// The string value.
        value: String,
        /// The string literal kind.
        string_kind: StringKind,
    },
    /// コンパイル時評価で確定したバイト列。ソースからは直接生成しない。
    Bytes { value: Vec<u8> },
    /// A Boolean literal.
    Bool {
        /// The Boolean value.
        value: bool,
    },
    /// A unit literal.
    Unit,
    /// A tuple literal.
    Tuple {
        /// The tuple elements.
        elements: Vec<Expr>,
    },
    /// An array literal.
    Array {
        /// The array elements.
        elements: Vec<Expr>,
    },
    /// 一つの値を繰り返す固定長配列 `[値; 長さ]`。
    Repeat {
        /// 一度だけ評価する値。
        value: Box<Expr>,
        /// コンパイル時に決まる長さ。
        length: TypeArrayLength,
    },
    /// 末尾の `*` で伸縮可能な Buffer を構築するリテラル。
    Buffer {
        /// 初期要素。末尾の `*` は要素に含めない。
        elements: Vec<Expr>,
    },
    /// A set literal.
    Set {
        /// The set elements.
        elements: Vec<Expr>,
    },
    /// A record literal.
    Record {
        /// The name of the record type, if any.
        #[serde(skip_serializing_if = "Option::is_none")]
        type_name: Option<Ident>,
        /// The record fields.
        fields: Vec<RecordField>,
    },
}

/// A field in a record literal.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordField {
    /// The field name.
    pub key: Ident,
    /// 名前を `"content-type"` のように文字列で書いたか。
    #[serde(default, skip_serializing_if = "is_false")]
    pub quoted: bool,
    /// The field value.
    pub value: Expr,
}

impl Literal {
    /// Produces a simplified rendering of the literal.
    fn render(&self) -> String {
        match &self.value {
            LiteralKind::Int { value, base, .. } => format!("int({value}:{})", base.label()),
            LiteralKind::Bool { value } => format!("bool({value})"),
            LiteralKind::String { value, .. } => format!("str(\"{}\")", value),
            LiteralKind::Bytes { value } => format!("bytes({} bytes)", value.len()),
            LiteralKind::Char { value } => format!("char('{}')", value),
            LiteralKind::Float { raw } => format!("float({raw})"),
            LiteralKind::Unit => "unit".to_string(),
            LiteralKind::Tuple { elements } => format!(
                "tuple({})",
                elements
                    .iter()
                    .map(Expr::render)
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            LiteralKind::Array { elements } => format!(
                "array([{}])",
                elements
                    .iter()
                    .map(Expr::render)
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            LiteralKind::Repeat { value, length } => {
                format!("array([{}; {}])", value.render(), length.raw)
            }
            LiteralKind::Buffer { elements } => format!(
                "buffer([{}])",
                elements
                    .iter()
                    .map(Expr::render)
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            LiteralKind::Set { elements } => format!(
                "set([{}])",
                elements
                    .iter()
                    .map(Expr::render)
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            LiteralKind::Record { fields, .. } => {
                let entries = fields
                    .iter()
                    .map(|field| format!("{}: {}", field.key.name, field.value.render()))
                    .collect::<Vec<_>>()
                    .join(", ");
                let prefix = match &literal_type_name(self) {
                    Some(type_name) => format!("{} ", type_name),
                    None => String::new(),
                };
                format!("record({}{{{}}})", prefix, entries)
            }
        }
    }
}

/// Returns the record literal's type name as a string.
fn literal_type_name(literal: &Literal) -> Option<String> {
    match &literal.value {
        LiteralKind::Record { type_name, .. } => type_name.as_ref().map(|ident| ident.name.clone()),
        _ => None,
    }
}

/// Radix of an integer literal.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntBase {
    /// Binary notation.
    Base2,
    /// Octal notation.
    Base8,
    /// Decimal notation.
    Base10,
    /// Hexadecimal notation.
    Base16,
}

impl IntBase {
    /// Returns the radix label.
    fn label(&self) -> &'static str {
        match self {
            IntBase::Base2 => "base2",
            IntBase::Base8 => "base8",
            IntBase::Base10 => "base10",
            IntBase::Base16 => "base16",
        }
    }
}

/// Kind of string literal.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StringKind {
    /// A regular string.
    Normal,
    /// A raw string.
    Raw,
    /// A multiline string.
    Multiline,
    /// A UTF-8 string with a C NUL terminator.
    C,
}

/// AST of a pattern.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pattern {
    /// The pattern kind.
    pub kind: PatternKind,
    /// Span of the entire pattern.
    pub span: Span,
}

impl Pattern {
    /// Produces a simplified rendering of the pattern.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Ident, Pattern, PatternKind};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let pattern = Pattern {
    ///     kind: PatternKind::Var(Ident {
    ///         name: "x".into(),
    ///         span,
    ///     }),
    ///     span,
    /// };
    /// assert_eq!(pattern.render(), "x");
    /// ```
    pub fn render(&self) -> String {
        match &self.kind {
            PatternKind::Literal(literal) => literal.render(),
            PatternKind::Var(ident) => ident.name.clone(),
            PatternKind::Wildcard => "_".to_string(),
            PatternKind::Tuple { elements } => format!(
                "({})",
                elements
                    .iter()
                    .map(Pattern::render)
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            PatternKind::Record {
                fields, has_rest, ..
            } => {
                let mut parts = fields
                    .iter()
                    .map(|field| match &field.value {
                        Some(pat) => format!("{}: {}", field.key.name, pat.render()),
                        None => field.key.name.clone(),
                    })
                    .collect::<Vec<_>>();
                if *has_rest {
                    parts.push("..".to_string());
                }
                format!("{{{}}}", parts.join(", "))
            }
            PatternKind::Constructor { name, args, .. } => format!(
                "{}({})",
                name.name,
                args.iter()
                    .map(Pattern::render)
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            PatternKind::Guard { pattern, guard } => {
                format!("{} if {}", pattern.render(), guard.render())
            }
            PatternKind::Binding { name, pattern } => {
                let parenthesize = matches!(
                    pattern.kind,
                    PatternKind::Or { .. }
                        | PatternKind::Range { .. }
                        | PatternKind::Binding { .. }
                );
                let inner = pattern.render();
                let inner = if parenthesize {
                    format!("({inner})")
                } else {
                    inner
                };
                format!("{inner} as {}", name.name)
            }
            PatternKind::Or { variants } => variants
                .iter()
                .map(Pattern::render)
                .collect::<Vec<_>>()
                .join(" | "),
            PatternKind::Slice { elements } => {
                let rendered = elements
                    .iter()
                    .map(|elem| match elem {
                        SlicePatternItem::Element(pat) => pat.render(),
                        SlicePatternItem::Rest { ident: None } => "..".to_string(),
                        SlicePatternItem::Rest { ident: Some(ident) } => {
                            format!("..{}", ident.name)
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("[{}]", rendered)
            }
            PatternKind::Range {
                start,
                end,
                inclusive,
            } => {
                let start_display = start
                    .as_ref()
                    .map(|pat| pat.render())
                    .unwrap_or_else(|| "".to_string());
                let end_display = end
                    .as_ref()
                    .map(|pat| pat.render())
                    .unwrap_or_else(|| "".to_string());
                let eq = if *inclusive { "=" } else { "" };
                format!("{start_display}..{eq}{end_display}")
            }
            PatternKind::Regex {
                pattern,
                string_kind,
            } => match string_kind {
                StringKind::Raw => format!("r\"{pattern}\""),
                StringKind::Multiline => format!("\"\"\"{pattern}\"\"\""),
                StringKind::Normal => format!("\"{pattern}\""),
                StringKind::C => format!("c\"{pattern}\""),
            },
            PatternKind::ActivePattern {
                name,
                is_partial,
                argument,
            } => {
                let head = if *is_partial {
                    format!("(|{}|_|)", name.name)
                } else {
                    format!("(|{}|)", name.name)
                };
                match argument {
                    Some(arg) => format!("{head} {}", arg.render()),
                    None => head,
                }
            }
        }
    }
}

/// Kind of pattern.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PatternKind {
    /// A literal pattern.
    Literal(Literal),
    /// A variable pattern.
    Var(Ident),
    /// A wildcard pattern.
    Wildcard,
    /// A tuple pattern.
    Tuple {
        /// The element patterns.
        elements: Vec<Pattern>,
    },
    /// A record pattern.
    Record {
        /// The field patterns.
        fields: Vec<PatternRecordField>,
        /// Whether the record pattern includes `..`.
        has_rest: bool,
        /// The struct name in `Point { x, y }`, resolved during type checking.
        #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
        nominal: Option<Ident>,
    },
    /// A constructor pattern.
    Constructor {
        /// The constructor name.
        name: Ident,
        /// The argument patterns.
        args: Vec<Pattern>,
        /// The written path before dotted separators were normalized.
        #[serde(default, skip_serializing_if = "crate::private_fields::omitted")]
        source_spelling: Option<String>,
    },
    /// A guarded pattern.
    Guard {
        /// The underlying pattern.
        pattern: Box<Pattern>,
        /// The guard expression.
        guard: Box<Expr>,
    },
    /// A binding pattern.
    Binding {
        /// The binding name.
        name: Ident,
        /// The nested pattern.
        pattern: Box<Pattern>,
    },
    /// An or-pattern.
    Or {
        /// The alternative patterns.
        variants: Vec<Pattern>,
    },
    /// A slice pattern.
    Slice {
        /// The slice elements.
        elements: Vec<SlicePatternItem>,
    },
    /// A range pattern.
    Range {
        /// The start pattern.
        start: Option<Box<Pattern>>,
        /// The end pattern.
        end: Option<Box<Pattern>>,
        /// Whether the upper bound is inclusive.
        inclusive: bool,
    },
    /// A regular expression pattern.
    Regex {
        /// The regular expression string.
        pattern: String,
        /// The string literal kind.
        string_kind: StringKind,
    },
    /// An active pattern.
    ActivePattern {
        /// The active pattern name.
        name: Ident,
        /// Whether the active pattern is partial.
        is_partial: bool,
        /// The optional argument pattern.
        #[serde(skip_serializing_if = "Option::is_none")]
        argument: Option<Box<Pattern>>,
    },
}

/// A field in a record pattern.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatternRecordField {
    /// The field name.
    pub key: Ident,
    /// The optional field pattern.
    pub value: Option<Box<Pattern>>,
}

/// An element of a slice pattern.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SlicePatternItem {
    /// An ordinary element pattern.
    #[serde(with = "nested_value")]
    Element(Pattern),
    /// A rest pattern written with `..`.
    Rest {
        /// The identifier bound by `..name`, if any.
        #[serde(skip_serializing_if = "Option::is_none")]
        ident: Option<Ident>,
    },
}

/// AST of an identifier.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ident {
    /// The identifier text.
    pub name: String,
    /// Span of the entire identifier.
    pub span: Span,
}

impl Ident {
    /// Returns the identifier name.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::Ident;
    /// use reml_syntax::Span;
    ///
    /// let ident = Ident {
    ///     name: "foo".into(),
    ///     span: Span::new(0, 0),
    /// };
    /// assert_eq!(ident.as_str(), "foo");
    /// ```
    pub fn as_str(&self) -> &str {
        &self.name
    }
}

/// A qualified name.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QualifiedName {
    /// The qualified name's segments.
    pub segments: Vec<Ident>,
    /// Span of the entire qualified name.
    pub span: Span,
}

impl QualifiedName {
    /// Produces a simplified rendering of the qualified name.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Ident, QualifiedName};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let name = QualifiedName {
    ///     segments: vec![
    ///         Ident {
    ///             name: "foo".into(),
    ///             span,
    ///         },
    ///         Ident {
    ///             name: "bar".into(),
    ///             span,
    ///         },
    ///     ],
    ///     span,
    /// };
    /// assert_eq!(name.render(), "foo.bar");
    /// ```
    pub fn render(&self) -> String {
        self.segments
            .iter()
            .map(|segment| segment.name.clone())
            .collect::<Vec<_>>()
            .join(".")
    }

    /// Converts the qualified name to a single identifier.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Ident, QualifiedName};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let name = QualifiedName {
    ///     segments: vec![
    ///         Ident {
    ///             name: "foo".into(),
    ///             span,
    ///         },
    ///         Ident {
    ///             name: "bar".into(),
    ///             span,
    ///         },
    ///     ],
    ///     span,
    /// };
    /// let ident = name.to_ident();
    /// assert_eq!(ident.name, "foo::bar");
    /// ```
    pub fn to_ident(&self) -> Ident {
        let mut iter = self.segments.iter();
        let mut name = match iter.next() {
            Some(segment) => segment.name.clone(),
            None => String::new(),
        };
        for segment in iter {
            name.push_str("::");
            name.push_str(&segment.name);
        }
        Ident {
            name,
            span: self.span,
        }
    }
}

/// AST of a module path.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ModulePath {
    /// A path anchored at the root (`::`).
    Root {
        /// Path segments after the root.
        segments: Vec<Ident>,
    },
    /// A relative path.
    Relative {
        /// The relative path anchor.
        head: RelativeHead,
        /// Path segments after the anchor.
        segments: Vec<Ident>,
    },
}

impl ModulePath {
    /// Produces a simplified rendering of the module path.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Ident, ModulePath, RelativeHead};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let path = ModulePath::Relative {
    ///     head: RelativeHead::Self_,
    ///     segments: vec![Ident {
    ///         name: "foo".into(),
    ///         span,
    ///     }],
    /// };
    /// assert_eq!(path.render(), "self.foo");
    /// ```
    pub fn render(&self) -> String {
        match self {
            ModulePath::Root { segments } => {
                let mut parts = String::from("::");
                parts.push_str(
                    &segments
                        .iter()
                        .map(|segment| segment.name.clone())
                        .collect::<Vec<_>>()
                        .join("."),
                );
                parts
            }
            ModulePath::Relative { head, segments } => {
                let mut parts = Vec::new();
                parts.push(head.render());
                parts.extend(segments.iter().map(|segment| segment.name.clone()));
                parts.join(".")
            }
        }
    }
}

/// The first component of a relative path.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RelativeHead {
    /// A path starting with `self`.
    #[serde(rename = "self")]
    Self_,
    /// A path starting with `super`.
    #[serde(rename = "super")]
    Super(u32),
    /// A path starting with a plain identifier.
    #[serde(rename = "plain_ident")]
    PlainIdent(Ident),
}

impl RelativeHead {
    /// Produces a simplified rendering of the relative path anchor.
    fn render(&self) -> String {
        match self {
            RelativeHead::Self_ => "self".to_string(),
            RelativeHead::Super(depth) => {
                if *depth <= 1 {
                    "super".to_string()
                } else {
                    std::iter::repeat_n("super", *depth as usize)
                        .collect::<Vec<_>>()
                        .join(".")
                }
            }
            RelativeHead::PlainIdent(ident) => ident.name.clone(),
        }
    }
}

/// AST of a function definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Function {
    /// The function name.
    pub name: Ident,
    /// The qualified function name, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qualified_name: Option<QualifiedName>,
    /// The function visibility.
    pub visibility: Visibility,
    /// The generic parameter names.
    pub generics: Vec<Ident>,
    /// The parameters.
    pub params: Vec<Param>,
    /// The function body.
    pub body: Expr,
    /// The return type annotation.
    pub ret_type: Option<TypeAnnot>,
    /// The predicates in the `where` clause.
    pub where_clause: Vec<WherePredicate>,
    /// The effect annotation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effect: Option<EffectAnnotation>,
    /// Whether the function is marked `unsafe`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_unsafe: bool,
    /// 算出プロパティ `prop` として宣言したか。
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_prop: bool,
    /// Span of the entire definition.
    pub span: Span,
    /// Attributes attached to the function.
    pub attrs: Vec<Attribute>,
}

impl Function {
    /// Returns the identifier used as the binding key.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Function, Ident};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let function = Function {
    ///     name: Ident {
    ///         name: "foo".into(),
    ///         span,
    ///     },
    ///     qualified_name: None,
    ///     visibility: reml_syntax::parser::ast::Visibility::Private,
    ///     generics: Vec::new(),
    ///     params: Vec::new(),
    ///     body: reml_syntax::parser::ast::Expr::int(1, "1".into(), span),
    ///     ret_type: None,
    ///     where_clause: Vec::new(),
    ///     effect: None,
    ///     is_unsafe: false,
    ///     is_prop: false,
    ///     span,
    ///     attrs: Vec::new(),
    /// };
    /// assert_eq!(function.binding_key(), "foo");
    /// ```
    pub fn binding_key(&self) -> String {
        self.qualified_name
            .as_ref()
            .map(QualifiedName::render)
            .unwrap_or_else(|| self.name.name.clone())
    }

    /// Produces a simplified rendering of the function definition.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Expr, Function, Ident, Visibility};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let function = Function {
    ///     name: Ident {
    ///         name: "foo".into(),
    ///         span,
    ///     },
    ///     qualified_name: None,
    ///     visibility: Visibility::Private,
    ///     generics: Vec::new(),
    ///     params: Vec::new(),
    ///     body: Expr::int(1, "1".into(), span),
    ///     ret_type: None,
    ///     where_clause: Vec::new(),
    ///     effect: None,
    ///     is_unsafe: false,
    ///     is_prop: false,
    ///     span,
    ///     attrs: Vec::new(),
    /// };
    /// assert_eq!(function.render(), "fn foo() = int(1:base10)");
    /// ```
    pub fn render(&self) -> String {
        let params = self
            .params
            .iter()
            .map(Param::render)
            .collect::<Vec<_>>()
            .join(", ");
        let generics = if self.generics.is_empty() {
            String::new()
        } else {
            format!(
                "<{}>",
                self.generics
                    .iter()
                    .map(|ident| ident.name.clone())
                    .collect::<Vec<_>>()
                    .join(", "),
            )
        };
        let ret = self
            .ret_type
            .as_ref()
            .map(|ty| format!(" -> {}", ty.render()))
            .unwrap_or_default();
        let where_clause = if self.where_clause.is_empty() {
            String::new()
        } else {
            format!(
                " where {}",
                self.where_clause
                    .iter()
                    .map(WherePredicate::render)
                    .collect::<Vec<_>>()
                    .join(", "),
            )
        };
        let effect = self
            .effect
            .as_ref()
            .map(|annot| format!(" !{{{}}}", annot.render()))
            .unwrap_or_default();
        let visibility = match self.visibility {
            Visibility::Public => "pub ",
            Visibility::Private => "",
        };
        let unsafe_prefix = if self.is_unsafe { "unsafe " } else { "" };
        format!(
            "{visibility}{unsafe_prefix}fn {}{}({}){}{}{} = {}",
            self.name.name,
            generics,
            params,
            ret,
            where_clause,
            effect,
            self.body.render()
        )
    }
}

/// AST of an active pattern declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivePatternDecl {
    /// The active pattern name.
    pub name: Ident,
    /// Whether the active pattern is partial.
    pub is_partial: bool,
    /// The parameters.
    pub params: Vec<Param>,
    /// The body expression of the active pattern.
    pub body: Expr,
    /// Span of the entire declaration.
    pub span: Span,
    /// Attributes attached to the declaration.
    pub attrs: Vec<Attribute>,
    /// The declaration visibility.
    pub visibility: Visibility,
}

impl ActivePatternDecl {
    /// Produces a simplified rendering of the active pattern declaration.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{ActivePatternDecl, Expr, Ident, Visibility};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let decl = ActivePatternDecl {
    ///     name: Ident {
    ///         name: "Foo".into(),
    ///         span,
    ///     },
    ///     is_partial: false,
    ///     params: Vec::new(),
    ///     body: Expr::int(1, "1".into(), span),
    ///     span,
    ///     attrs: Vec::new(),
    ///     visibility: Visibility::Private,
    /// };
    /// assert_eq!(decl.render(), "pattern (|Foo|)() = int(1:base10)");
    /// ```
    pub fn render(&self) -> String {
        let head = if self.is_partial {
            format!("(|{}|_|)", self.name.name)
        } else {
            format!("(|{}|)", self.name.name)
        };
        let params = self
            .params
            .iter()
            .map(Param::render)
            .collect::<Vec<_>>()
            .join(", ");
        let mut text = String::new();
        if let Visibility::Public = self.visibility {
            text.push_str("pub ");
        }
        text.push_str("pattern ");
        text.push_str(&head);
        text.push('(');
        text.push_str(&params);
        text.push(')');
        text.push_str(" = ");
        text.push_str(&self.body.render());
        text
    }
}

/// AST of a function parameter.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Param {
    /// The parameter pattern.
    pub pattern: Pattern,
    /// The optional external name used in a direct call.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_label: Option<Ident>,
    /// The optional type annotation.
    pub type_annotation: Option<TypeAnnot>,
    /// The optional default value.
    pub default: Option<Expr>,
    /// Span of the entire parameter.
    pub span: Span,
}

impl Param {
    pub fn call_name(&self) -> Option<&Ident> {
        self.external_label.as_ref().or(match &self.pattern.kind {
            PatternKind::Var(name) if name.name != "_" => Some(name),
            _ => None,
        })
    }

    /// Produces a simplified rendering of the parameter.
    pub fn render(&self) -> String {
        let mut text = self.pattern.render();
        if let Some(label) = &self.external_label {
            text = format!("{} {text}", label.name);
        }
        if let Some(ty) = &self.type_annotation {
            text.push_str(&format!(": {}", ty.render()));
        }
        if let Some(default) = &self.default {
            text.push_str(&format!(" = {}", default.render()));
        }
        text
    }
}

/// AST of a type annotation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypeAnnot {
    /// The type expression kind.
    pub kind: TypeKind,
    /// The purpose of the type annotation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub annotation_kind: Option<AnnotationKind>,
    /// Span of the entire type annotation.
    pub span: Span,
}

impl TypeAnnot {
    /// Produces a simplified rendering of the type annotation.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Ident, TypeAnnot, TypeKind};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let annot = TypeAnnot {
    ///     kind: TypeKind::Ident {
    ///         name: Ident {
    ///             name: "T".into(),
    ///             span,
    ///         },
    ///     },
    ///     annotation_kind: None,
    ///     span,
    /// };
    /// assert_eq!(annot.render(), "T");
    /// ```
    pub fn render(&self) -> String {
        self.kind.render()
    }
}

/// A member of a sum or union type.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TypeUnionVariant {
    /// A type annotation as a union member.
    Type {
        /// The type annotation.
        ty: TypeAnnot,
    },
    /// A named variant in a type declaration.
    Variant {
        /// The variant name.
        name: Ident,
        /// The payload, if present.
        #[serde(skip_serializing_if = "Option::is_none")]
        payload: Option<VariantPayload>,
        /// Span of the entire variant.
        span: Span,
    },
}

impl TypeUnionVariant {
    /// Produces a simplified rendering of the union member.
    fn render(&self) -> String {
        match self {
            TypeUnionVariant::Type { ty } => {
                let mut atom = &ty.kind;
                while let TypeKind::Ref { target, .. } = atom {
                    atom = &target.kind;
                }
                let rendered = ty.render();
                if matches!(atom, TypeKind::Fn { .. } | TypeKind::Union { .. }) {
                    format!("({rendered})")
                } else {
                    rendered
                }
            }
            TypeUnionVariant::Variant {
                name,
                payload: Some(payload),
                ..
            } => match payload {
                VariantPayload::Record { .. } => format!("{} {}", name.name, payload.render()),
                VariantPayload::Tuple { .. } => format!("{}{}", name.name, payload.render()),
            },
            TypeUnionVariant::Variant { name, .. } => name.name.clone(),
        }
    }
}

/// Purpose of a type annotation.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationKind {
    /// Annotation for a function return type.
    Return,
    /// Annotation for a handler's `resume` value.
    HandlerResume,
    /// Annotation for an effect operation.
    Operation,
}

/// Kind of type expression.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TypeKind {
    /// A type named by an identifier.
    Ident {
        /// The type name.
        name: Ident,
    },
    /// A literal type.
    Literal {
        /// The literal value.
        value: TypeLiteral,
    },
    /// An array type.
    Array {
        /// The element type.
        element: Box<TypeAnnot>,
        /// The array length.
        length: TypeArrayLength,
    },
    /// A type application.
    App {
        /// Name of the type being applied.
        callee: Ident,
        /// The type arguments.
        args: Vec<TypeAnnot>,
    },
    /// A fully qualified associated type projection, such as `<T as Iterator<T>>::Item`.
    Projection {
        /// The type substituted for `Self` in the projection.
        self_type: Box<TypeAnnot>,
        /// Reference to the trait declaring the associated type.
        trait_ref: TraitRef,
        /// Name of the associated type.
        item: Ident,
    },
    /// An associated type projection with an explicit witness, such as `via(Iterator<T> for T)::Item`.
    WitnessProjection {
        /// Reference to the trait declaring the associated type.
        trait_ref: TraitRef,
        /// The type substituted for `Self` in the projection.
        self_type: Box<TypeAnnot>,
        /// Name of the associated type.
        item: Ident,
    },
    /// A tuple type.
    Tuple {
        /// The element types.
        elements: Vec<TypeTupleElement>,
    },
    /// A record type.
    Record {
        /// The record fields.
        fields: Vec<TypeRecordField>,
    },
    /// A slice type.
    Slice {
        /// The element type.
        element: Box<TypeAnnot>,
    },
    /// A reference type.
    Ref {
        /// The referenced type.
        target: Box<TypeAnnot>,
        /// Whether the reference is mutable.
        mutable: bool,
    },
    /// A function type.
    Fn {
        #[serde(default, skip_serializing_if = "is_false")]
        requires_unsafe: bool,
        /// 呼び出しごとに具体化する型引数。
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        generics: Vec<Ident>,
        /// Parameter types.
        params: Vec<TypeAnnot>,
        /// Parameter labels.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        param_labels: Vec<Option<Ident>>,
        /// The return type.
        ret: Box<TypeAnnot>,
    },
    /// A sum type.
    Union {
        /// The variants.
        variants: Vec<TypeUnionVariant>,
    },
}

/// 固定長配列の長さを指定する整数またはコンパイル時の名前。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypeArrayLength {
    #[serde(flatten)]
    pub kind: TypeArrayLengthKind,
    /// ソース上の表記。
    pub raw: String,
    pub span: Span,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TypeArrayLengthKind {
    Literal { value: i64 },
    Name { name: Ident },
    Projection { projection: Box<TypeAnnot> },
}

impl TypeKind {
    /// Produces a simplified rendering of the type expression.
    fn render(&self) -> String {
        match self {
            TypeKind::Ident { name } => name.name.clone(),
            TypeKind::Literal { value } => value.render(),
            TypeKind::Array { element, length } => {
                format!("[{}; {}]", element.render(), length.raw)
            }
            TypeKind::App { callee, args } => format!(
                "{}<{}>",
                callee.name,
                args.iter()
                    .map(|ty| ty.render())
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            TypeKind::Projection {
                self_type,
                trait_ref,
                item,
            } => format!(
                "<{} as {}>::{}",
                self_type.render(),
                trait_ref.render(),
                item.name
            ),
            TypeKind::WitnessProjection {
                trait_ref,
                self_type,
                item,
            } => format!(
                "via({} for {})::{}",
                trait_ref.render(),
                self_type.render(),
                item.name
            ),
            TypeKind::Tuple { elements } if elements.len() == 1 => {
                format!("({},)", elements[0].render())
            }
            TypeKind::Tuple { elements } => format!(
                "({})",
                elements
                    .iter()
                    .map(TypeTupleElement::render)
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            TypeKind::Record { fields } => {
                let entries = fields
                    .iter()
                    .map(TypeRecordField::render)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{{{entries}}}")
            }
            TypeKind::Slice { element } => format!("[{}]", element.render()),
            TypeKind::Ref { target, mutable } => {
                let rendered = target.render();
                let rendered = if matches!(target.kind, TypeKind::Union { .. }) {
                    format!("({rendered})")
                } else {
                    rendered
                };
                if *mutable {
                    format!("&write {rendered}")
                } else {
                    format!("&{rendered}")
                }
            }
            TypeKind::Fn {
                generics,
                params,
                param_labels,
                ret,
                requires_unsafe,
            } => {
                let mut rendered_params = Vec::with_capacity(params.len());
                for (index, param) in params.iter().enumerate() {
                    let label = param_labels
                        .get(index)
                        .and_then(|label| label.as_ref())
                        .map(|ident| ident.name.as_str());
                    if let Some(label) = label {
                        rendered_params.push(format!("{label}: {}", param.render()));
                    } else {
                        rendered_params.push(param.render());
                    }
                }
                let type_parameters = if generics.is_empty() {
                    String::new()
                } else {
                    let names = generics
                        .iter()
                        .map(|name| name.name.as_str())
                        .collect::<Vec<_>>();
                    format!("<{}>", names.join(", "))
                };
                format!(
                    "{}fn{type_parameters}({}) -> {}",
                    if *requires_unsafe { "unsafe " } else { "" },
                    rendered_params.join(", "),
                    ret.render()
                )
            }
            TypeKind::Union { variants } => variants
                .iter()
                .map(TypeUnionVariant::render)
                .collect::<Vec<_>>()
                .join(" | "),
        }
    }
}

/// A literal used as a type.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TypeLiteral {
    /// An integer type literal.
    Int {
        /// The numeric value.
        value: i64,
        /// The literal's spelling in the source.
        raw: String,
    },
    /// A string type literal.
    String {
        /// The string value.
        value: String,
    },
}

impl TypeLiteral {
    /// Produces a simplified rendering of the type literal.
    fn render(&self) -> String {
        match self {
            TypeLiteral::Int { raw, .. } => raw.clone(),
            TypeLiteral::String { value } => format!("\"{value}\""),
        }
    }
}

/// An element of a tuple type.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypeTupleElement {
    /// An optional label.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<Ident>,
    /// The element type.
    pub ty: TypeAnnot,
}

impl TypeTupleElement {
    /// Produces a simplified rendering of the tuple element.
    fn render(&self) -> String {
        match &self.label {
            Some(label) => format!("{}: {}", label.name, self.ty.render()),
            None => self.ty.render(),
        }
    }
}

/// A field in a record type.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypeRecordField {
    /// The field name.
    pub label: Ident,
    /// The field type.
    pub ty: TypeAnnot,
    /// An optional default value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_expr: Option<Expr>,
}

impl TypeRecordField {
    /// Produces a simplified rendering of the record field.
    fn render(&self) -> String {
        let mut rendered = format!("{}: {}", self.label.name, self.ty.render());
        if let Some(default_expr) = &self.default_expr {
            rendered.push_str(&format!(" = {}", default_expr.render()));
        }
        rendered
    }
}

/// AST of a statement.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Stmt {
    /// The statement kind.
    pub kind: StmtKind,
    /// Span of the entire statement.
    pub span: Span,
    /// セミコロンで明示的に終わる文は、ブロックの末尾値にならない。
    #[serde(default, skip_serializing_if = "is_false")]
    pub terminated_with_semicolon: bool,
}

impl Stmt {
    /// ブロックの最後にあるとき、その値を返す式を取得する。
    pub fn tail_expr(&self) -> Option<&Expr> {
        match &self.kind {
            StmtKind::Expr { expr } if !self.terminated_with_semicolon => Some(expr),
            _ => None,
        }
    }
}

/// 旧パーサーとの比較に使う、文末の記録を除いたAST。
#[cfg(test)]
pub(super) fn legacy_statement_shape(ast: impl Serialize) -> serde_json::Value {
    fn omit_terminators(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(fields) => {
                fields.remove("terminated_with_semicolon");
                fields.values_mut().for_each(omit_terminators);
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(omit_terminators),
            _ => {}
        }
    }

    let mut value = serde_json::to_value(ast).unwrap();
    omit_terminators(&mut value);
    value
}

/// Kind of statement.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StmtKind {
    /// A declaration statement.
    Decl { decl: Box<Decl> },
    /// An expression statement.
    Expr { expr: Box<Expr> },
    /// An assignment statement.
    Assign { target: Box<Expr>, value: Box<Expr> },
    /// A `defer` statement.
    Defer { expr: Box<Expr> },
    /// An `expect` statement that records a failure and continues the test.
    Expect { condition: Box<Expr> },
    /// A `require` statement that records a failure and stops the test.
    Require { condition: Box<Expr> },
}

impl Expr {
    /// Creates a literal expression.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Expr, ExprKind, Literal, LiteralKind};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let literal = Literal {
    ///     value: LiteralKind::Bool { value: true },
    /// };
    /// let expr = Expr::literal(literal, span);
    /// assert!(matches!(expr.kind, ExprKind::Literal(_)));
    /// ```
    pub fn literal(literal: Literal, span: Span) -> Self {
        Self {
            span,
            kind: ExprKind::Literal(literal),
        }
    }

    /// Creates a fixity literal expression.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Expr, ExprKind, FixityKind};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let expr = Expr::fixity(FixityKind::Prefix, span);
    /// assert!(matches!(expr.kind, ExprKind::FixityLiteral(FixityKind::Prefix)));
    /// ```
    pub fn fixity(kind: FixityKind, span: Span) -> Self {
        Self {
            span,
            kind: ExprKind::FixityLiteral(kind),
        }
    }

    /// Creates an integer literal expression.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::Expr;
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let expr = Expr::int(1, "1".into(), span);
    /// assert_eq!(expr.render(), "int(1:base10)");
    /// ```
    pub fn int(value: i64, raw: String, span: Span) -> Self {
        Self::literal(
            Literal {
                value: LiteralKind::Int {
                    value: i128::from(value),
                    raw,
                    base: IntBase::Base10,
                },
            },
            span,
        )
    }

    /// Creates a floating-point literal expression.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::Expr;
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let expr = Expr::float("1.5", span);
    /// assert_eq!(expr.render(), "float(1.5)");
    /// ```
    pub fn float(raw: impl Into<String>, span: Span) -> Self {
        Self::literal(
            Literal {
                value: LiteralKind::Float { raw: raw.into() },
            },
            span,
        )
    }

    /// Creates a Boolean literal expression.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::Expr;
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let expr = Expr::bool(true, span);
    /// assert_eq!(expr.render(), "bool(true)");
    /// ```
    pub fn bool(value: bool, span: Span) -> Self {
        Self::literal(
            Literal {
                value: LiteralKind::Bool { value },
            },
            span,
        )
    }

    /// Creates a string literal expression.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::Expr;
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let expr = Expr::string("hello", span);
    /// assert_eq!(expr.render(), "str(\"hello\")");
    /// ```
    pub fn string(value: impl Into<String>, span: Span) -> Self {
        Self::literal(
            Literal {
                value: LiteralKind::String {
                    value: value.into(),
                    string_kind: StringKind::Normal,
                },
            },
            span,
        )
    }

    /// Creates an interpolated string expression.
    pub fn interpolated_string(
        segments: Vec<InterpolatedStringSegment>,
        string_kind: StringKind,
        span: Span,
    ) -> Self {
        Self {
            span,
            kind: ExprKind::InterpolatedString {
                segments,
                string_kind,
            },
        }
    }

    /// Creates an identifier expression.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Expr, Ident};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let ident = Ident {
    ///     name: "x".into(),
    ///     span,
    /// };
    /// let expr = Expr::identifier(ident);
    /// assert_eq!(expr.render(), "var(x)");
    /// ```
    pub fn identifier(ident: Ident) -> Self {
        let span = ident.span;
        Self {
            span,
            kind: ExprKind::Identifier(ident),
        }
    }

    /// Creates a function call expression.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Expr, ExprKind, Ident};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let ident = Ident {
    ///     name: "f".into(),
    ///     span,
    /// };
    /// let callee = Expr::identifier(ident);
    /// let expr = Expr::call(callee, Vec::new(), span);
    /// assert!(matches!(expr.kind, ExprKind::Call { .. }));
    /// ```
    pub fn call(callee: Expr, args: Vec<Expr>, span: Span) -> Self {
        Self {
            span,
            kind: ExprKind::Call {
                callee: Box::new(callee),
                args,
            },
        }
    }

    /// Creates a `resume` expression.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Expr, ExprKind};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let value = Expr::int(1, "1".into(), span);
    /// let expr = Expr::resume(value, span);
    /// assert!(matches!(expr.kind, ExprKind::Resume { .. }));
    /// ```
    pub fn resume(value: Expr, span: Span) -> Self {
        Self {
            span,
            kind: ExprKind::Resume {
                value: Box::new(value),
            },
        }
    }

    /// Creates a binary operator expression.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Expr, ExprKind};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let left = Expr::int(1, "1".into(), span);
    /// let right = Expr::int(2, "2".into(), span);
    /// let expr = Expr::binary("+", left, right, span);
    /// assert!(matches!(expr.kind, ExprKind::Binary { .. }));
    /// ```
    pub fn binary(operator: impl Into<String>, left: Expr, right: Expr, span: Span) -> Self {
        Self {
            span,
            kind: ExprKind::Binary {
                operator: BinaryOp::from_symbol(operator.into()),
                left: Box::new(left),
                right: Box::new(right),
            },
        }
    }

    /// Creates a pipe expression.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Expr, ExprKind};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let left = Expr::int(1, "1".into(), span);
    /// let right = Expr::int(2, "2".into(), span);
    /// let expr = Expr::pipe(left, right, span);
    /// assert!(matches!(expr.kind, ExprKind::Pipe { .. }));
    /// ```
    pub fn pipe(left: Expr, right: Expr, span: Span) -> Self {
        Self {
            span,
            kind: ExprKind::Pipe {
                left: Box::new(left),
                right: Box::new(right),
                backward_operator: None,
            },
        }
    }

    pub(crate) fn backward_pipe(left: Expr, right: Expr, operator: Span, span: Span) -> Self {
        Self {
            span,
            kind: ExprKind::Pipe {
                left: Box::new(left),
                right: Box::new(right),
                backward_operator: Some(operator),
            },
        }
    }

    /// Creates an if-else expression.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Expr, ExprKind};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let condition = Expr::bool(true, span);
    /// let then_branch = Expr::int(1, "1".into(), span);
    /// let else_branch = Expr::int(0, "0".into(), span);
    /// let expr = Expr::if_else(condition, then_branch, else_branch, span);
    /// assert!(matches!(expr.kind, ExprKind::IfElse { .. }));
    /// ```
    pub fn if_else(condition: Expr, then_branch: Expr, else_branch: Expr, span: Span) -> Self {
        Self::if_else_optional(condition, then_branch, Some(else_branch), span)
    }

    /// Creates an if expression with an optional else branch.
    pub fn if_else_optional(
        condition: Expr,
        then_branch: Expr,
        else_branch: Option<Expr>,
        span: Span,
    ) -> Self {
        Self {
            span,
            kind: ExprKind::IfElse {
                condition: Box::new(condition),
                then_branch: Box::new(then_branch),
                else_branch: else_branch.map(Box::new),
            },
        }
    }

    /// Creates a `perform` expression.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Expr, ExprKind, Ident};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let effect = Ident {
    ///     name: "io".into(),
    ///     span,
    /// };
    /// let argument = Expr::int(1, "1".into(), span);
    /// let expr = Expr::perform(effect, argument, span);
    /// assert!(matches!(expr.kind, ExprKind::PerformCall { .. }));
    /// ```
    pub fn perform(effect: Ident, argument: Expr, span: Span) -> Self {
        Self {
            span,
            kind: ExprKind::PerformCall {
                call: EffectCall {
                    effect,
                    argument: Box::new(argument),
                },
            },
        }
    }

    /// Creates a block expression.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Expr, ExprKind, Stmt, StmtKind};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let stmt = Stmt {
    ///     terminated_with_semicolon: false,
    ///     kind: StmtKind::Expr {
    ///         expr: Box::new(Expr::int(1, "1".into(), span)),
    ///     },
    ///     span,
    /// };
    /// let expr = Expr::block(vec![stmt], span);
    /// assert!(matches!(expr.kind, ExprKind::Block { .. }));
    /// ```
    pub fn block(statements: Vec<Stmt>, span: Span) -> Self {
        Self::block_with_attrs(statements, Vec::new(), span)
    }

    /// Creates a block expression with attributes.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Attribute, Expr, ExprKind, Ident, Stmt, StmtKind};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let attr = Attribute {
    ///     name: Ident {
    ///         name: "test".into(),
    ///         span,
    ///     },
    ///     args: Vec::new(),
    ///     span,
    /// };
    /// let stmt = Stmt {
    ///     terminated_with_semicolon: false,
    ///     kind: StmtKind::Expr {
    ///         expr: Box::new(Expr::int(1, "1".into(), span)),
    ///     },
    ///     span,
    /// };
    /// let expr = Expr::block_with_attrs(vec![stmt], vec![attr], span);
    /// assert!(matches!(expr.kind, ExprKind::Block { .. }));
    /// ```
    pub fn block_with_attrs(statements: Vec<Stmt>, attrs: Vec<Attribute>, span: Span) -> Self {
        let defers = collect_block_defers(&statements);
        Self {
            span,
            kind: ExprKind::Block {
                comptime: false,
                attrs,
                statements,
                defers,
            },
        }
    }

    /// Creates an assignment expression.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Expr, ExprKind, Ident};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let target = Expr::identifier(Ident {
    ///     name: "x".into(),
    ///     span,
    /// });
    /// let value = Expr::int(1, "1".into(), span);
    /// let expr = Expr::assign(target, value, span);
    /// assert!(matches!(expr.kind, ExprKind::Assign { .. }));
    /// ```
    pub fn assign(target: Expr, value: Expr, span: Span) -> Self {
        Self {
            span,
            kind: ExprKind::Assign {
                target: Box::new(target),
                value: Box::new(value),
            },
        }
    }

    /// Creates a field access expression.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::{Expr, ExprKind, Ident};
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let target = Expr::identifier(Ident {
    ///     name: "record".into(),
    ///     span,
    /// });
    /// let field = Ident {
    ///     name: "value".into(),
    ///     span,
    /// };
    /// let expr = Expr::field_access(target, field, span);
    /// assert!(matches!(expr.kind, ExprKind::FieldAccess { .. }));
    /// ```
    pub fn field_access(target: Expr, field: Ident, span: Span) -> Self {
        Self::field_access_with_separator(target, field, span, false)
    }

    pub(super) fn field_access_with_separator(
        target: Expr,
        field: Ident,
        span: Span,
        static_access: bool,
    ) -> Self {
        Self {
            span,
            kind: ExprKind::FieldAccess {
                target: Box::new(target),
                field,
                static_access,
            },
        }
    }

    /// Returns the expression's span.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::Expr;
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(1, 2);
    /// let expr = Expr::bool(true, span);
    /// assert_eq!(expr.span(), span);
    /// ```
    pub fn span(&self) -> Span {
        self.span
    }

    /// Produces a simplified rendering of the expression.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_syntax::parser::ast::Expr;
    /// use reml_syntax::Span;
    ///
    /// let span = Span::new(0, 0);
    /// let expr = Expr::bool(true, span);
    /// assert_eq!(expr.render(), "bool(true)");
    /// ```
    pub fn render(&self) -> String {
        match &self.kind {
            ExprKind::Literal(literal) => literal.render(),
            ExprKind::InterpolatedString {
                segments,
                string_kind,
            } => {
                let mut rendered = String::new();
                for segment in segments {
                    match segment {
                        InterpolatedStringSegment::Text { value } => {
                            rendered.push_str(&value.replace('{', "{{").replace('}', "}}"))
                        }
                        InterpolatedStringSegment::Expr { expr } => {
                            rendered.push('{');
                            rendered.push_str(&expr.render());
                            rendered.push('}');
                        }
                    }
                }
                match string_kind {
                    StringKind::Raw => format!("r\"{rendered}\""),
                    StringKind::Multiline => format!("\"\"\"{rendered}\"\"\""),
                    StringKind::Normal => format!("\"{rendered}\""),
                    StringKind::C => format!("c\"{rendered}\""),
                }
            }
            ExprKind::Identifier(ident) => format!("var({})", ident.name),
            ExprKind::ModulePath(path) => format!("module_path({:?})", path),
            ExprKind::TypeSelection { owner, item } => {
                format!("type({}).{}", owner.render(), item.name)
            }
            ExprKind::WitnessSelection {
                trait_ref,
                self_type,
                item,
            } => format!(
                "via({} for {})::{}",
                trait_ref.render(),
                self_type.render(),
                item.name
            ),
            ExprKind::Call { callee, args } => {
                let rendered_args = args.iter().map(Expr::render).collect::<Vec<_>>();
                format!("call({})[{}]", callee.render(), rendered_args.join(", "))
            }
            ExprKind::Binary {
                operator,
                left,
                right,
            } => format!(
                "binary({} {} {})",
                left.render(),
                operator.symbol(),
                right.render()
            ),
            ExprKind::AsCast { expr, target } => {
                format!("cast({} as {})", expr.render(), target.render())
            }
            ExprKind::Rec { expr } => format!("rec {}", expr.render()),
            ExprKind::IfElse {
                condition,
                then_branch,
                else_branch,
            } => format!(
                "if {} then {} else {}",
                condition.render(),
                then_branch.render(),
                else_branch
                    .as_ref()
                    .map(|expr| expr.render())
                    .unwrap_or_else(|| "unit".to_string())
            ),
            ExprKind::PerformCall { call } => {
                format!("perform {} {}", call.effect.name, call.argument.render())
            }
            ExprKind::Resume { value } => format!("resume({})", value.render()),
            ExprKind::Return { value } => format!(
                "return {}",
                value
                    .as_ref()
                    .map(|expr| expr.render())
                    .unwrap_or_else(|| "unit".to_string())
            ),
            ExprKind::Block {
                statements,
                comptime,
                ..
            } => format!(
                "{}({})",
                if *comptime { "comptime" } else { "block" },
                statements
                    .iter()
                    .map(|stmt| stmt.to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            ExprKind::Assign { target, value } => {
                format!("assign({} = {})", target.render(), value.render())
            }
            ExprKind::RecordUpdate { target, fields } => {
                let fields = fields
                    .iter()
                    .map(|field| format!("{}: {}", field.key.name, field.value.render()))
                    .collect::<Vec<_>>();
                format!("{{ ..{}, {} }}", target.render(), fields.join(", "))
            }
            ExprKind::Break { value } => format!(
                "break {}",
                value
                    .as_ref()
                    .map(|expr| expr.render())
                    .unwrap_or_else(|| "unit".to_string())
            ),
            ExprKind::Continue => "continue".to_string(),
            ExprKind::EffectBlock { tags, body } => {
                let tags: Vec<_> = tags.iter().map(|tag| tag.name.as_str()).collect();
                format!("effect {{{}}} {}", tags.join(", "), body.render())
            }
            ExprKind::Yield { expr } => format!("yield {}", expr.render()),
            ExprKind::Spawn { expr } => format!("spawn {}", expr.render()),
            ExprKind::Join { expr } => format!("join {}", expr.render()),
            ExprKind::Scope { name, body } => match name {
                Some(name) => format!("scope {} {}", name.name, body.render()),
                None => format!("scope {}", body.render()),
            },
            other => format!("expr({:?})", other),
        }
    }
}

/// Collects the defer expressions in a block in source order.
fn collect_block_defers(statements: &[Stmt]) -> Vec<Expr> {
    let mut defers = Vec::new();
    for stmt in statements {
        if let StmtKind::Defer { expr } = &stmt.kind {
            defers.push((**expr).clone());
        }
    }
    defers
}

impl fmt::Display for Stmt {
    /// Produces a simplified rendering of the statement.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let rendered = match &self.kind {
            StmtKind::Decl { decl } => decl.render(),
            StmtKind::Expr { expr } => expr.render(),
            StmtKind::Assign { target, value } => {
                format!("assign({} = {})", target.render(), value.render())
            }
            StmtKind::Defer { expr } => format!("defer({})", expr.render()),
            StmtKind::Expect { condition } => format!("expect {}", condition.render()),
            StmtKind::Require { condition } => format!("require {}", condition.render()),
        };
        f.write_str(&rendered)
    }
}

// 生成節の展開専用。通常のソースから参照できない名前を使う。
pub const LIST_BUILDER: &str = "$list_builder";
pub const LIST_EMIT: &str = "$list_emit";
pub const LIST_FINISH: &str = "$list_finish";
