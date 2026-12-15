//! Resolves iterator constraints.
//!
//! Builds iterator dictionaries for common collection types.

use serde::Serialize;
use smol_str::SmolStr;

use super::super::{
    env::{StageId, StageRequirement},
    types::Type,
};

/// Dictionary returned when an `Iterator` constraint is resolved.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::{BuiltinType, IteratorDictInfo, IteratorKind, Type};
///
/// let info = IteratorDictInfo::new(
///     Type::slice(Type::builtin(BuiltinType::Int)),
///     Type::builtin(BuiltinType::Int),
///     IteratorKind::ArrayLike,
/// );
/// assert_eq!(info.kind, IteratorKind::ArrayLike);
/// ```
#[derive(Debug, Clone, Serialize)]
pub struct IteratorDictInfo {
    /// The source type.
    pub source_type: Type,
    /// The element type.
    pub element_type: Type,
    /// The iterator kind.
    pub kind: IteratorKind,
    /// Stage information.
    pub stage_profile: IteratorStageProfile,
}

impl IteratorDictInfo {
    /// Creates an iterator dictionary.
    pub fn new(source_type: Type, element_type: Type, kind: IteratorKind) -> Self {
        let stage_profile = IteratorStageProfile::for_kind(kind.clone());
        Self {
            source_type,
            element_type,
            kind,
            stage_profile,
        }
    }

    /// Creates a snapshot for diagnostics and audit output.
    pub fn stage_snapshot(&self) -> IteratorStageSnapshot {
        self.stage_profile.snapshot(self.source_type.label())
    }
}

/// Kind of iterator.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::IteratorKind;
///
/// let kind = IteratorKind::ArrayLike;
/// assert_eq!(kind, IteratorKind::ArrayLike);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum IteratorKind {
    /// An iterator over an array or slice.
    ArrayLike,
    /// An iterator over an Iter value.
    BuiltinIter,
    /// An Option-compatible iterator.
    OptionLike,
    /// A Result-compatible iterator.
    ResultLike,
    /// A custom iterator kind.
    Custom(SmolStr),
}

impl IteratorKind {
    /// Returns the corresponding capability label.
    fn capability_label(&self) -> Option<&'static str> {
        match self {
            IteratorKind::ArrayLike => Some("iter.array"),
            IteratorKind::BuiltinIter => Some("iter.builtin"),
            IteratorKind::OptionLike => Some("iter.option"),
            IteratorKind::ResultLike => Some("iter.result"),
            IteratorKind::Custom(_) => None,
        }
    }

    /// Returns the default required stage for this kind.
    fn default_requirement(&self) -> StageRequirement {
        match self {
            IteratorKind::ArrayLike => StageRequirement::Exact(StageId::stable()),
            _ => StageRequirement::AtLeast(StageId::beta()),
        }
    }

    /// Returns the default execution stage for this kind.
    fn default_actual(&self) -> StageId {
        match self {
            IteratorKind::ArrayLike => StageId::stable(),
            IteratorKind::BuiltinIter | IteratorKind::OptionLike | IteratorKind::ResultLike => {
                StageId::beta()
            }
            IteratorKind::Custom(label) => StageId::new(label.clone()),
        }
    }

    /// Returns the label for this iterator kind.
    fn label(&self) -> SmolStr {
        match self {
            IteratorKind::ArrayLike => SmolStr::new("array_like"),
            IteratorKind::BuiltinIter => SmolStr::new("builtin_iter"),
            IteratorKind::OptionLike => SmolStr::new("option_like"),
            IteratorKind::ResultLike => SmolStr::new("result_like"),
            IteratorKind::Custom(label) => SmolStr::new(format!("custom:{label}")),
        }
    }
}

/// Stage and capability information.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::{IteratorKind, IteratorStageProfile};
///
/// let profile = IteratorStageProfile::for_kind(IteratorKind::BuiltinIter);
/// assert_eq!(profile.kind, IteratorKind::BuiltinIter);
/// ```
#[derive(Debug, Clone, Serialize)]
pub struct IteratorStageProfile {
    /// The required stage.
    pub required: StageRequirement,
    /// The execution stage.
    pub actual: StageId,
    /// The corresponding capability.
    pub capability: Option<SmolStr>,
    /// The iterator kind.
    pub kind: IteratorKind,
}

impl IteratorStageProfile {
    /// Builds the default stage information for an iterator kind.
    pub fn for_kind(kind: IteratorKind) -> Self {
        let required = kind.default_requirement();
        let actual = kind.default_actual();
        let capability = kind.capability_label().map(SmolStr::new);
        Self {
            required,
            actual,
            capability,
            kind,
        }
    }

    /// Creates a snapshot for diagnostics.
    pub fn snapshot(&self, source: String) -> IteratorStageSnapshot {
        IteratorStageSnapshot {
            required: self.required.clone(),
            actual: self.actual.clone(),
            capability: self.capability.clone(),
            kind: self.kind.label(),
            source,
        }
    }
}

/// Data written to `effect.stage.iterator.*`.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::{IteratorStageSnapshot, StageId, StageRequirement};
/// use smol_str::SmolStr;
///
/// let snapshot = IteratorStageSnapshot {
///     required: StageRequirement::AtLeast(StageId::beta()),
///     actual: StageId::beta(),
///     capability: Some(SmolStr::new("iter.builtin")),
///     kind: SmolStr::new("builtin_iter"),
///     source: "Iter<T>".to_string(),
/// };
/// assert_eq!(snapshot.source, "Iter<T>");
/// ```
#[derive(Debug, Clone, Serialize)]
pub struct IteratorStageSnapshot {
    /// The required stage.
    pub required: StageRequirement,
    /// The execution stage.
    pub actual: StageId,
    /// The corresponding capability.
    pub capability: Option<SmolStr>,
    /// The iterator kind label.
    pub kind: SmolStr,
    /// The source type label.
    pub source: String,
}

/// Resolves an `Iterator` constraint.
///
/// # Examples
///
/// ```
/// use reml_frontend::typeck::{solve_iterator, BuiltinType, Type};
///
/// let ty = Type::slice(Type::builtin(BuiltinType::Int));
/// let info = solve_iterator(&ty).expect("iterator");
/// assert_eq!(info.element_type.to_string(), "Int");
/// ```
pub fn solve_iterator(source_ty: &Type) -> Option<IteratorDictInfo> {
    match source_ty {
        Type::Slice { element } | Type::FixedArray { element, .. } => Some(new_dict(
            source_ty,
            element.as_ref(),
            IteratorKind::ArrayLike,
        )),
        Type::App {
            constructor,
            arguments,
        } if constructor == "Array" && arguments.len() == 1 => {
            Some(new_dict(source_ty, &arguments[0], IteratorKind::ArrayLike))
        }
        Type::App {
            constructor,
            arguments,
        } if constructor == "Slice" && arguments.len() == 1 => {
            Some(new_dict(source_ty, &arguments[0], IteratorKind::ArrayLike))
        }
        Type::App {
            constructor,
            arguments,
        } if constructor == "Iter" && arguments.len() == 1 => Some(new_dict(
            source_ty,
            &arguments[0],
            IteratorKind::BuiltinIter,
        )),
        Type::App {
            constructor,
            arguments,
        } if constructor == "IteratorState" && arguments.len() == 1 => Some(new_dict(
            source_ty,
            &arguments[0],
            IteratorKind::BuiltinIter,
        )),
        Type::App {
            constructor,
            arguments,
        } if constructor == "Option" && arguments.len() == 1 => {
            Some(new_dict(source_ty, &arguments[0], IteratorKind::OptionLike))
        }
        Type::App {
            constructor,
            arguments,
        } if constructor == "Result" && !arguments.is_empty() => {
            Some(new_dict(source_ty, &arguments[0], IteratorKind::ResultLike))
        }
        _ => None,
    }
}

/// Builds an iterator dictionary.
fn new_dict(source: &Type, element: &Type, kind: IteratorKind) -> IteratorDictInfo {
    IteratorDictInfo::new(source.clone(), element.clone(), kind)
}
