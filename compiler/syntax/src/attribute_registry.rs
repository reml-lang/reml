//! Canonical registry of built-in Reml attributes.
//!
//! Records attribute names, targets, argument schemas, evaluation phases, carriers, semantic owners, and stability.
//! The parser uses this registry to reject unknown attributes and check their basic schemas.

use serde::Serialize;

/// AST node kind to which an attribute can be attached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AttributeTarget {
    Module,
    Test,
    Function,
    ActivePattern,
    FunctionSignature,
    Type,
    Struct,
    Enum,
    Trait,
    TraitItem,
    TraitMethod,
    Impl,
    ImplFunction,
    Let,
    Var,
    Const,
    ExternBlock,
    ExternFunction,
    Effect,
    EffectOperation,
    Handler,
    HandlerOperation,
    ModuleDeclaration,
    Block,
}

impl AttributeTarget {
    /// Target name used in diagnostics.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Module => "module",
            Self::Test => "test",
            Self::Function => "function",
            Self::ActivePattern => "active pattern",
            Self::FunctionSignature => "function signature",
            Self::Type => "type",
            Self::Struct => "struct",
            Self::Enum => "enum",
            Self::Trait => "trait",
            Self::TraitItem => "trait item",
            Self::TraitMethod => "trait method",
            Self::Impl => "impl",
            Self::ImplFunction => "impl function",
            Self::Let => "let",
            Self::Var => "var",
            Self::Const => "const",
            Self::ExternBlock => "extern block",
            Self::ExternFunction => "extern function",
            Self::Effect => "effect",
            Self::EffectOperation => "effect operation",
            Self::Handler => "handler",
            Self::HandlerOperation => "handler operation",
            Self::ModuleDeclaration => "module declaration",
            Self::Block => "block",
        }
    }
}

/// Value kind for one attribute argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AttributeValueKind {
    /// Untyped Reml expression checked later by the responsible semantic pass, as with contract expressions.
    Expression,
    /// Any string literal.
    String,
    /// Nonempty string literal.
    NonEmptyString,
    /// String literal drawn from a fixed set of allowed values.
    StringEnum(&'static [&'static str]),
    /// Array of string literals.
    StringList,
    /// Qualified name written as an identifier or a module path.
    QualifiedName,
    /// Predicate specific to `@cfg`.
    CfgPredicate,
    /// Stage boundary record for a DSL export.
    StageBounds,
    /// Lowercase dot-separated capability identity.
    CapabilityId,
    /// Boolean literal.
    Bool,
}

impl AttributeValueKind {
    /// Schema name used by LSP and diagnostics.
    pub fn label(self) -> String {
        match self {
            Self::Expression => "expression".to_string(),
            Self::String => "string".to_string(),
            Self::NonEmptyString => "non_empty_string".to_string(),
            Self::StringEnum(values) => format!("string_enum({})", values.join("|")),
            Self::StringList => "string_list".to_string(),
            Self::QualifiedName => "qualified_name".to_string(),
            Self::CfgPredicate => "cfg_predicate".to_string(),
            Self::StageBounds => "stage_bounds".to_string(),
            Self::CapabilityId => "capability_id".to_string(),
            Self::Bool => "bool".to_string(),
        }
    }
}

/// Structural contract for one named attribute argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct AttributeNamedArgumentSpec {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub value: AttributeValueKind,
    pub required: bool,
}

/// Field-level argument schema checked by the parser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AttributeArgumentSchema {
    None,
    Positional {
        min: usize,
        max: Option<usize>,
        value: AttributeValueKind,
    },
    Named(&'static [AttributeNamedArgumentSpec]),
}

/// Rules for repeated attributes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AttributeMultiplicity {
    Single,
    Repeatable,
}

/// Earliest phase in which the attribute has semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AttributePhase {
    Parse,
    CfgExpansion,
    Discovery,
    TypeEffect,
    Mir,
    Backend,
    Runtime,
}

/// Attribute visibility status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AttributeStability {
    Stable,
    Experimental,
    Deprecated,
    Internal,
    Unsupported,
}

/// Contract for one built-in attribute.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct AttributeSpec {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub targets: &'static [AttributeTarget],
    pub arguments: AttributeArgumentSchema,
    pub multiplicity: AttributeMultiplicity,
    pub phase: AttributePhase,
    pub carrier: &'static str,
    pub owner: &'static str,
    pub stability: AttributeStability,
}

impl AttributeSpec {
    /// Returns whether the attribute can be attached to the specified node.
    pub fn allows(self, target: AttributeTarget) -> bool {
        self.targets.contains(&target)
    }
}

const FUNCTION_TARGETS: &[AttributeTarget] =
    &[AttributeTarget::Function, AttributeTarget::ImplFunction];
const MUST_AWAIT_TARGETS: &[AttributeTarget] = &[AttributeTarget::Function];
const CFG_TARGETS: &[AttributeTarget] = &[
    AttributeTarget::Module,
    AttributeTarget::Test,
    AttributeTarget::Function,
    AttributeTarget::ActivePattern,
    AttributeTarget::FunctionSignature,
    AttributeTarget::Type,
    AttributeTarget::Struct,
    AttributeTarget::Enum,
    AttributeTarget::Trait,
    AttributeTarget::Impl,
    AttributeTarget::Let,
    AttributeTarget::Var,
    AttributeTarget::Const,
    AttributeTarget::ExternBlock,
    AttributeTarget::Effect,
    AttributeTarget::Handler,
    AttributeTarget::ModuleDeclaration,
    AttributeTarget::Block,
];
const TYPE_AND_FUNCTION_TARGETS: &[AttributeTarget] = &[
    AttributeTarget::Function,
    AttributeTarget::FunctionSignature,
    AttributeTarget::ImplFunction,
    AttributeTarget::Type,
    AttributeTarget::Struct,
    AttributeTarget::Enum,
];
const DATA_TYPE_TARGETS: &[AttributeTarget] = &[
    AttributeTarget::Type,
    AttributeTarget::Struct,
    AttributeTarget::Enum,
];
const EXTERN_FUNCTION_TARGETS: &[AttributeTarget] = &[AttributeTarget::ExternFunction];
const EXTERN_BLOCK_TARGETS: &[AttributeTarget] = &[AttributeTarget::ExternBlock];
const EFFECT_TARGETS: &[AttributeTarget] = &[AttributeTarget::Effect];
const HANDLER_TARGETS: &[AttributeTarget] = &[AttributeTarget::Handler];
const HANDLES_TARGETS: &[AttributeTarget] = &[
    AttributeTarget::Function,
    AttributeTarget::ImplFunction,
    AttributeTarget::Handler,
];
const CAPABILITY_TARGETS: &[AttributeTarget] = &[AttributeTarget::Function, AttributeTarget::Test];
const TEST_TARGETS: &[AttributeTarget] = &[AttributeTarget::Test];
const DSL_EXPORT_TARGETS: &[AttributeTarget] = &[AttributeTarget::Function, AttributeTarget::Const];

const INLINE_MODES: &[&str] = &["always", "never"];
const CALLING_CONVENTIONS: &[&str] = &["c", "system", "aapcs64", "win64"];
const UNSTABLE_KINDS: &[&str] = &["asm", "llvm_ir"];
const OWNERSHIP_MODES: &[&str] = &["borrowed", "transferred", "owned"];
const OWNERSHIP_LIFETIMES: &[&str] = &["call", "static", reml_mir::c_scalar::RETAINED_CALLBACK_LIFETIME];
const OWNERSHIP_MUTABILITY: &[&str] = &["const", "mut"];
const OWNERSHIP_ARGUMENTS: &[AttributeNamedArgumentSpec] = &[
    AttributeNamedArgumentSpec {
        name: "parameter",
        aliases: &[],
        value: AttributeValueKind::NonEmptyString,
        required: false,
    },
    AttributeNamedArgumentSpec {
        name: "result",
        aliases: &["return"],
        value: AttributeValueKind::Bool,
        required: false,
    },
    AttributeNamedArgumentSpec {
        name: "mode",
        aliases: &[],
        value: AttributeValueKind::StringEnum(OWNERSHIP_MODES),
        required: true,
    },
    AttributeNamedArgumentSpec {
        name: "lifetime",
        aliases: &[],
        value: AttributeValueKind::StringEnum(OWNERSHIP_LIFETIMES),
        required: false,
    },
    AttributeNamedArgumentSpec {
        name: "mutability",
        aliases: &[],
        value: AttributeValueKind::StringEnum(OWNERSHIP_MUTABILITY),
        required: false,
    },
    AttributeNamedArgumentSpec {
        name: "nullable",
        aliases: &[],
        value: AttributeValueKind::Bool,
        required: false,
    },
    AttributeNamedArgumentSpec {
        name: "length",
        aliases: &[],
        value: AttributeValueKind::NonEmptyString,
        required: false,
    },
    AttributeNamedArgumentSpec {
        name: "unit",
        aliases: &[],
        value: AttributeValueKind::StringEnum(&["elements", "bytes"]),
        required: false,
    },
    AttributeNamedArgumentSpec {
        name: "empty",
        aliases: &[],
        value: AttributeValueKind::StringEnum(&["null", "non_null", "reject"]),
        required: false,
    },
    AttributeNamedArgumentSpec {
        name: "allocator",
        aliases: &[],
        value: AttributeValueKind::NonEmptyString,
        required: false,
    },
    AttributeNamedArgumentSpec {
        name: "destructor",
        aliases: &[],
        value: AttributeValueKind::NonEmptyString,
        required: false,
    },
];
const LINK_ARGUMENTS: &[AttributeNamedArgumentSpec] = &[
    AttributeNamedArgumentSpec {
        name: "framework",
        aliases: &[],
        value: AttributeValueKind::NonEmptyString,
        required: false,
    },
    AttributeNamedArgumentSpec {
        name: "library",
        aliases: &[],
        value: AttributeValueKind::NonEmptyString,
        required: false,
    },
];
const EFFECT_STAGES: &[&str] = &["experimental", "beta", "stable"];
const DSL_EXPORT_ARGUMENTS: &[AttributeNamedArgumentSpec] = &[
    AttributeNamedArgumentSpec {
        name: "name",
        aliases: &[],
        value: AttributeValueKind::NonEmptyString,
        required: false,
    },
    AttributeNamedArgumentSpec {
        name: "category",
        aliases: &[],
        value: AttributeValueKind::NonEmptyString,
        required: false,
    },
    AttributeNamedArgumentSpec {
        name: "version",
        aliases: &[],
        value: AttributeValueKind::NonEmptyString,
        required: false,
    },
    AttributeNamedArgumentSpec {
        name: "allows_effects",
        aliases: &[],
        value: AttributeValueKind::StringList,
        required: false,
    },
    AttributeNamedArgumentSpec {
        name: "requires_capabilities",
        aliases: &[],
        value: AttributeValueKind::StringList,
        required: false,
    },
    AttributeNamedArgumentSpec {
        name: "stage_bounds",
        aliases: &[],
        value: AttributeValueKind::StageBounds,
        required: false,
    },
];
const CAPABILITY_ARGUMENTS: &[AttributeNamedArgumentSpec] = &[
    AttributeNamedArgumentSpec {
        name: "id",
        aliases: &[],
        value: AttributeValueKind::CapabilityId,
        required: true,
    },
    AttributeNamedArgumentSpec {
        name: "stage",
        aliases: &[],
        value: AttributeValueKind::StringEnum(EFFECT_STAGES),
        required: true,
    },
];
const TEST_REASON_ARGUMENTS: &[AttributeNamedArgumentSpec] = &[AttributeNamedArgumentSpec {
    name: "reason",
    aliases: &[],
    value: AttributeValueKind::NonEmptyString,
    required: true,
}];

/// Canonical list of compiler-owned attributes.
pub static ATTRIBUTE_SPECS: &[AttributeSpec] = &[
    AttributeSpec {
        name: "cfg",
        aliases: &[],
        targets: CFG_TARGETS,
        arguments: AttributeArgumentSchema::Positional {
            min: 1,
            max: Some(1),
            value: AttributeValueKind::CfgPredicate,
        },
        multiplicity: AttributeMultiplicity::Repeatable,
        phase: AttributePhase::CfgExpansion,
        carrier: "CfgPredicate",
        owner: "frontend.cfg",
        stability: AttributeStability::Stable,
    },
    AttributeSpec {
        name: "tag",
        aliases: &[],
        targets: TEST_TARGETS,
        arguments: AttributeArgumentSchema::Positional {
            min: 1,
            max: None,
            value: AttributeValueKind::NonEmptyString,
        },
        multiplicity: AttributeMultiplicity::Repeatable,
        phase: AttributePhase::Discovery,
        carrier: "TestDescriptor.tags",
        owner: "frontend.testing",
        stability: AttributeStability::Experimental,
    },
    AttributeSpec {
        name: "timeout",
        aliases: &[],
        targets: TEST_TARGETS,
        arguments: AttributeArgumentSchema::Positional {
            min: 1,
            max: Some(1),
            value: AttributeValueKind::NonEmptyString,
        },
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::Discovery,
        carrier: "TestDescriptor.timeout",
        owner: "frontend.testing",
        stability: AttributeStability::Experimental,
    },
    AttributeSpec {
        name: "ignore",
        aliases: &[],
        targets: TEST_TARGETS,
        arguments: AttributeArgumentSchema::Named(TEST_REASON_ARGUMENTS),
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::Discovery,
        carrier: "TestDescriptor.ignore",
        owner: "frontend.testing",
        stability: AttributeStability::Experimental,
    },
    AttributeSpec {
        name: "serial",
        aliases: &[],
        targets: TEST_TARGETS,
        arguments: AttributeArgumentSchema::Named(TEST_REASON_ARGUMENTS),
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::Discovery,
        carrier: "TestDescriptor.serial",
        owner: "frontend.testing",
        stability: AttributeStability::Experimental,
    },
    AttributeSpec {
        name: "intrinsic",
        aliases: &[],
        targets: FUNCTION_TARGETS,
        arguments: AttributeArgumentSchema::Positional {
            min: 1,
            max: Some(1),
            value: AttributeValueKind::NonEmptyString,
        },
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::TypeEffect,
        carrier: "TypedFunction.attributes/MirFunction.attributes",
        owner: "frontend.native",
        stability: AttributeStability::Experimental,
    },
    AttributeSpec {
        name: "unstable",
        aliases: &[],
        targets: FUNCTION_TARGETS,
        arguments: AttributeArgumentSchema::Positional {
            min: 1,
            max: Some(1),
            value: AttributeValueKind::StringEnum(UNSTABLE_KINDS),
        },
        multiplicity: AttributeMultiplicity::Repeatable,
        phase: AttributePhase::TypeEffect,
        carrier: "TypedFunction.attributes/MirFunction.attributes",
        owner: "frontend.native",
        stability: AttributeStability::Experimental,
    },
    AttributeSpec {
        name: "dsl_export",
        aliases: &[],
        targets: DSL_EXPORT_TARGETS,
        arguments: AttributeArgumentSchema::Named(DSL_EXPORT_ARGUMENTS),
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::TypeEffect,
        carrier: "DslExportDescriptor",
        owner: "frontend.dsl_export",
        stability: AttributeStability::Stable,
    },
    AttributeSpec {
        name: "pure",
        aliases: &[],
        targets: &[
            AttributeTarget::Function,
            AttributeTarget::ImplFunction,
            AttributeTarget::ActivePattern,
        ],
        arguments: AttributeArgumentSchema::None,
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::TypeEffect,
        carrier: "TypedFunction.attributes/MirFunction.attributes",
        owner: "frontend.effects",
        stability: AttributeStability::Stable,
    },
    AttributeSpec {
        name: "derive",
        aliases: &[],
        targets: DATA_TYPE_TARGETS,
        arguments: AttributeArgumentSchema::Positional {
            min: 1,
            max: None,
            value: AttributeValueKind::QualifiedName,
        },
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::TypeEffect,
        carrier: "MirModule.impls",
        owner: "frontend.typeck",
        stability: AttributeStability::Stable,
    },
    AttributeSpec {
        name: "must_use",
        aliases: &[],
        targets: TYPE_AND_FUNCTION_TARGETS,
        arguments: AttributeArgumentSchema::None,
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::TypeEffect,
        carrier: "MustUseContracts",
        owner: "frontend.typeck",
        stability: AttributeStability::Stable,
    },
    AttributeSpec {
        name: "must_await",
        aliases: &[],
        targets: MUST_AWAIT_TARGETS,
        arguments: AttributeArgumentSchema::None,
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::TypeEffect,
        carrier: "TypedFunction.attributes/MirFunction.attributes",
        owner: "frontend.typeck",
        stability: AttributeStability::Stable,
    },
    AttributeSpec {
        name: "no_panic",
        aliases: &[],
        targets: FUNCTION_TARGETS,
        arguments: AttributeArgumentSchema::None,
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::TypeEffect,
        carrier: "TypedFunction.attributes/MirFunction.attributes",
        owner: "frontend.effects",
        stability: AttributeStability::Stable,
    },
    AttributeSpec {
        name: "no_alloc",
        aliases: &[],
        targets: FUNCTION_TARGETS,
        arguments: AttributeArgumentSchema::None,
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::Mir,
        carrier: "TypedFunction.allocation_summary/MirFunction.allocation_evidence/reml.allocation-summary/1",
        owner: "frontend.effects",
        stability: AttributeStability::Experimental,
    },
    AttributeSpec {
        name: "async_free",
        aliases: &[],
        targets: FUNCTION_TARGETS,
        arguments: AttributeArgumentSchema::None,
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::TypeEffect,
        carrier: "TypedFunction.attributes/MirFunction.attributes",
        owner: "frontend.effects",
        stability: AttributeStability::Stable,
    },
    AttributeSpec {
        name: "no_blocking",
        aliases: &[],
        targets: FUNCTION_TARGETS,
        arguments: AttributeArgumentSchema::None,
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::TypeEffect,
        carrier: "TypedFunction.attributes/MirFunction.attributes",
        owner: "frontend.effects",
        stability: AttributeStability::Stable,
    },
    AttributeSpec {
        name: "no_timer",
        aliases: &[],
        targets: FUNCTION_TARGETS,
        arguments: AttributeArgumentSchema::None,
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::TypeEffect,
        carrier: "TypedFunction.attributes/MirFunction.attributes",
        owner: "frontend.effects",
        stability: AttributeStability::Stable,
    },
    AttributeSpec {
        name: "handles",
        aliases: &[],
        targets: HANDLES_TARGETS,
        arguments: AttributeArgumentSchema::Positional {
            min: 1,
            max: None,
            value: AttributeValueKind::QualifiedName,
        },
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::TypeEffect,
        carrier: "EffectContract",
        owner: "frontend.effects",
        stability: AttributeStability::Experimental,
    },
    AttributeSpec {
        name: "effect_stage",
        aliases: &[],
        targets: EFFECT_TARGETS,
        arguments: AttributeArgumentSchema::Positional {
            min: 1,
            max: Some(1),
            value: AttributeValueKind::StringEnum(EFFECT_STAGES),
        },
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::TypeEffect,
        carrier: "TypedEffectDeclaration/MirEffectDeclaration",
        owner: "frontend.effects",
        stability: AttributeStability::Experimental,
    },
    AttributeSpec {
        name: "effect_realm",
        aliases: &[],
        targets: EFFECT_TARGETS,
        arguments: AttributeArgumentSchema::Positional {
            min: 1,
            max: Some(1),
            value: AttributeValueKind::NonEmptyString,
        },
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::TypeEffect,
        carrier: "TypedEffectDeclaration/MirEffectDeclaration",
        owner: "frontend.effects",
        stability: AttributeStability::Experimental,
    },
    AttributeSpec {
        name: "requires_capability",
        aliases: &[],
        targets: CAPABILITY_TARGETS,
        arguments: AttributeArgumentSchema::Named(CAPABILITY_ARGUMENTS),
        multiplicity: AttributeMultiplicity::Repeatable,
        phase: AttributePhase::TypeEffect,
        carrier: "CapabilityRequirement",
        owner: "frontend.capability",
        stability: AttributeStability::Experimental,
    },
    AttributeSpec {
        name: "reentrant",
        aliases: &[],
        targets: HANDLER_TARGETS,
        arguments: AttributeArgumentSchema::None,
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::Runtime,
        carrier: "none (unsupported; RDAA-REENTRANT-R1)",
        owner: "runtime.effects",
        stability: AttributeStability::Unsupported,
    },
    AttributeSpec {
        name: "no_audit",
        aliases: &[],
        targets: &[
            AttributeTarget::Function,
            AttributeTarget::ImplFunction,
            AttributeTarget::Handler,
        ],
        arguments: AttributeArgumentSchema::None,
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::TypeEffect,
        carrier: "none (withdrawn unsupported name)",
        owner: "frontend.audit",
        stability: AttributeStability::Unsupported,
    },
    AttributeSpec {
        name: "inline",
        aliases: &[],
        targets: FUNCTION_TARGETS,
        arguments: AttributeArgumentSchema::Positional {
            min: 0,
            max: Some(1),
            value: AttributeValueKind::StringEnum(INLINE_MODES),
        },
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::Backend,
        carrier: "MirFunction.attributes",
        owner: "backend.optimizer",
        stability: AttributeStability::Experimental,
    },
    AttributeSpec {
        name: "link",
        aliases: &[],
        targets: EXTERN_BLOCK_TARGETS,
        arguments: AttributeArgumentSchema::Named(LINK_ARGUMENTS),
        multiplicity: AttributeMultiplicity::Repeatable,
        phase: AttributePhase::TypeEffect,
        carrier: "MirExternBinding.links",
        owner: "frontend.ffi",
        stability: AttributeStability::Experimental,
    },
    AttributeSpec {
        name: "link_name",
        aliases: &[],
        targets: EXTERN_FUNCTION_TARGETS,
        arguments: AttributeArgumentSchema::Positional {
            min: 1,
            max: Some(1),
            value: AttributeValueKind::NonEmptyString,
        },
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::TypeEffect,
        carrier: "ExternContract.symbol",
        owner: "frontend.ffi",
        stability: AttributeStability::Stable,
    },
    AttributeSpec {
        name: "target",
        aliases: &[],
        targets: EXTERN_FUNCTION_TARGETS,
        arguments: AttributeArgumentSchema::Positional {
            min: 1,
            max: Some(1),
            value: AttributeValueKind::NonEmptyString,
        },
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::TypeEffect,
        carrier: "ExternContract.target",
        owner: "frontend.ffi",
        stability: AttributeStability::Experimental,
    },
    AttributeSpec {
        name: "callconv",
        aliases: &[],
        targets: EXTERN_FUNCTION_TARGETS,
        arguments: AttributeArgumentSchema::Positional {
            min: 1,
            max: Some(1),
            value: AttributeValueKind::StringEnum(CALLING_CONVENTIONS),
        },
        multiplicity: AttributeMultiplicity::Single,
        phase: AttributePhase::TypeEffect,
        carrier: "ExternContract.calling_convention",
        owner: "frontend.ffi",
        stability: AttributeStability::Experimental,
    },
    AttributeSpec {
        name: "ownership",
        aliases: &[],
        targets: EXTERN_FUNCTION_TARGETS,
        arguments: AttributeArgumentSchema::Named(OWNERSHIP_ARGUMENTS),
        multiplicity: AttributeMultiplicity::Repeatable,
        phase: AttributePhase::TypeEffect,
        carrier: "MirExternBinding.ownership_contracts/reml.ffi-ownership/1",
        owner: "frontend.ffi",
        stability: AttributeStability::Experimental,
    },
];

/// Resolves an attribute name to its canonical specification.
pub fn lookup_attribute(name: &str) -> Option<&'static AttributeSpec> {
    ATTRIBUTE_SPECS
        .iter()
        .find(|spec| spec.name == name || spec.aliases.contains(&name))
}

/// Returns the canonical attribute name.
pub fn canonical_attribute_name(name: &str) -> Option<&'static str> {
    lookup_attribute(name).map(|spec| spec.name)
}

/// Returns the canonical name closest to an unknown name.
pub fn suggest_attribute(name: &str) -> Option<&'static str> {
    ATTRIBUTE_SPECS
        .iter()
        .map(|spec| (edit_distance(name, spec.name), spec.name))
        .filter(|(distance, candidate)| {
            *distance <= 2 || (*distance <= 3 && candidate.len().max(name.len()) >= 8)
        })
        .min_by_key(|(distance, candidate)| (*distance, *candidate))
        .map(|(_, candidate)| candidate)
}

fn edit_distance(left: &str, right: &str) -> usize {
    let mut previous = (0..=right.chars().count()).collect::<Vec<_>>();
    for (left_index, left_char) in left.chars().enumerate() {
        let mut current = vec![left_index + 1];
        for (right_index, right_char) in right.chars().enumerate() {
            current.push(
                (current[right_index] + 1)
                    .min(previous[right_index + 1] + 1)
                    .min(previous[right_index] + usize::from(left_char != right_char)),
            );
        }
        previous = current;
    }
    previous.last().copied().unwrap_or(left.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn names_and_aliases_are_unique_and_owned() {
        let mut names = HashSet::new();
        for spec in ATTRIBUTE_SPECS {
            assert!(
                names.insert(spec.name),
                "duplicate attribute: {}",
                spec.name
            );
            assert!(!spec.owner.is_empty(), "owner missing: {}", spec.name);
            assert!(!spec.carrier.is_empty(), "carrier missing: {}", spec.name);
            assert!(!spec.targets.is_empty(), "target missing: {}", spec.name);
            for alias in spec.aliases {
                assert!(names.insert(alias), "duplicate attribute alias: {alias}");
            }
        }
    }

    #[test]
    fn lookup_returns_canonical_names_and_suggests_typos() {
        assert_eq!(canonical_attribute_name("link_name"), Some("link_name"));
        assert_eq!(canonical_attribute_name("callconv"), Some("callconv"));
        assert!(canonical_attribute_name("ffi_link_name").is_none());
        assert!(canonical_attribute_name("calling_convention").is_none());
        assert_eq!(suggest_attribute("must_ues"), Some("must_use"));
        assert!(lookup_attribute("unknown_attribute").is_none());
    }

    #[test]
    fn named_argument_names_and_aliases_are_unique() {
        for spec in ATTRIBUTE_SPECS {
            let AttributeArgumentSchema::Named(fields) = spec.arguments else {
                continue;
            };
            let mut names = HashSet::new();
            for field in fields {
                assert!(
                    names.insert(field.name),
                    "duplicate field on @{}: {}",
                    spec.name,
                    field.name
                );
                for alias in field.aliases {
                    assert!(
                        names.insert(alias),
                        "duplicate field alias on @{}: {}",
                        spec.name,
                        alias
                    );
                }
            }
        }
    }

    #[test]
    fn retired_proof_attributes_are_absent_from_the_registry() {
        for name in [
            "invariant",
            "requires",
            "ensures",
            "ghost",
            "lemma",
            "law",
            "decreases",
        ] {
            assert!(lookup_attribute(name).is_none(), "@{name}");
        }
    }
}
