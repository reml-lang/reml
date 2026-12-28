//! Declares and validates LLVM intrinsic calls.
//!
//! Extracts the name from an `intrinsic:` attribute and checks it against an
//! `IntrinsicSignature` to determine whether the intrinsic can be used.
//! The entry points are [`parse_intrinsic_attribute`](crate::intrinsics::parse_intrinsic_attribute)
//! and [`resolve_intrinsic_use`](crate::intrinsics::resolve_intrinsic_use).

use crate::target_machine::TargetMachine;
use crate::type_mapping::RemlType;

/// Type signature of an intrinsic call.
///
/// Represents parameter and return types as `RemlType` for validation and diagnostics.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::{IntrinsicSignature, RemlType};
///
/// let sig = IntrinsicSignature::new(vec![RemlType::F64], Some(RemlType::F64));
/// assert_eq!(sig.args.len(), 1);
/// ```
///
/// # Notes
///
/// - `IntrinsicSignature` owns `args` and `ret`.
/// - It holds no references and has no borrowed lifetime constraints.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Debug)]
pub struct IntrinsicSignature {
    /// Argument types in order.
    pub args: Vec<RemlType>,
    /// Return type, or `None` for `void`.
    pub ret: Option<RemlType>,
}

impl IntrinsicSignature {
    /// Creates a signature from the parameter and return types.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{IntrinsicSignature, RemlType};
    ///
    /// let sig = IntrinsicSignature::new(vec![RemlType::I64], Some(RemlType::I64));
    /// assert_eq!(sig.args.len(), 1);
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the returned signature.
    /// - The returned signature holds no references and has no borrowed lifetime constraints.
    /// - The returned signature is immutable through shared references and can be shared safely between threads.
    pub fn new(args: Vec<RemlType>, ret: Option<RemlType>) -> Self {
        Self { args, ret }
    }

    /// Checks whether the signature matches the expected one.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{IntrinsicSignature, RemlType};
    ///
    /// let sig = IntrinsicSignature::new(vec![RemlType::I32], Some(RemlType::I32));
    /// let expected = IntrinsicSignature::new(vec![RemlType::I32], Some(RemlType::I32));
    /// assert!(sig.matches(&expected));
    /// ```
    ///
    /// # Notes
    ///
    /// - Borrows the arguments without taking ownership.
    /// - The borrows are limited to the call.
    /// - The check only reads data and is safe through shared references.
    pub fn matches(&self, expected: &IntrinsicSignature) -> bool {
        self.args == expected.args && self.ret == expected.ret
    }

    /// Formats the signature in Reml syntax.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{IntrinsicSignature, RemlType};
    ///
    /// let sig = IntrinsicSignature::new(vec![RemlType::Pointer], None);
    /// assert_eq!(sig.render(), "(ptr) -> void");
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the returned string.
    /// - The returned string holds no references and has no borrowed lifetime constraints.
    /// - The string is immutable through shared references and can be shared safely between threads.
    pub fn render(&self) -> String {
        let args = self
            .args
            .iter()
            .map(format_reml_type)
            .collect::<Vec<_>>()
            .join(", ");
        let ret = self
            .ret
            .as_ref()
            .map(format_reml_type)
            .unwrap_or_else(|| "void".to_string());
        format!("({}) -> {}", args, ret)
    }
}

/// Result of resolving an intrinsic.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::IntrinsicStatus;
///
/// let status = IntrinsicStatus::Supported;
/// let _ = status;
/// ```
///
/// # Notes
///
/// - `IntrinsicStatus` is a copyable enum.
/// - It stores its value independently of any borrowed lifetime.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IntrinsicStatus {
    /// The target supports direct calls to the intrinsic.
    Supported,
    /// The target does not support the intrinsic, so a polyfill is used.
    Polyfill,
    /// The signature does not match and is reported as a diagnostic.
    SignatureMismatch,
}

/// Record of a resolved intrinsic call.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::{IntrinsicSignature, IntrinsicStatus, IntrinsicUse, RemlType};
///
/// let sig = IntrinsicSignature::new(vec![RemlType::F64], Some(RemlType::F64));
/// let use_record = IntrinsicUse {
///     function: "math.sqrt".to_string(),
///     name: "llvm.sqrt.f64".to_string(),
///     signature: sig,
///     status: IntrinsicStatus::Supported,
///     expected: None,
/// };
/// assert_eq!(use_record.name, "llvm.sqrt.f64");
/// ```
///
/// # Notes
///
/// - `IntrinsicUse` owns its strings and signature.
/// - It holds no references and has no borrowed lifetime constraints.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Debug)]
pub struct IntrinsicUse {
    /// Name of the calling function.
    pub function: String,
    /// Intrinsic name.
    pub name: String,
    /// Actual signature used by the call.
    pub signature: IntrinsicSignature,
    /// Resolution status.
    pub status: IntrinsicStatus,
    /// Expected signature, populated only on a mismatch.
    pub expected: Option<IntrinsicSignature>,
}

/// Internal definition of an intrinsic.
struct IntrinsicSpec {
    /// Intrinsic name.
    #[allow(dead_code)]
    name: &'static str,
    /// Expected signature.
    signature: IntrinsicSignature,
    /// Required CPU feature.
    required_feature: Option<&'static str>,
}

/// Extracts the intrinsic name from an `intrinsic:` attribute.
///
/// Accepts the `intrinsic:` and `intrinsic=` forms. Returns `None` if the name is empty.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::intrinsics::parse_intrinsic_attribute;
///
/// assert_eq!(
///     parse_intrinsic_attribute("intrinsic: llvm.sqrt.f64"),
///     Some("llvm.sqrt.f64".to_string())
/// );
/// assert_eq!(parse_intrinsic_attribute("intrinsic:"), None);
/// ```
///
/// # Notes
///
/// - The caller owns the returned string.
/// - The returned string holds no references and has no borrowed lifetime constraints.
/// - The string is immutable through shared references and can be shared safely between threads.
pub fn parse_intrinsic_attribute(attr: &str) -> Option<String> {
    let trimmed = attr.trim();
    if let Some(value) = trimmed.strip_prefix("intrinsic:") {
        let name = value.trim();
        return if name.is_empty() {
            None
        } else {
            Some(name.to_string())
        };
    }
    if let Some(value) = trimmed.strip_prefix("intrinsic=") {
        let name = value.trim();
        return if name.is_empty() {
            None
        } else {
            Some(name.to_string())
        };
    }
    None
}

/// Validates the intrinsic name and signature and returns usage information.
///
/// An unknown intrinsic or nonmatching signature produces
/// `IntrinsicStatus::SignatureMismatch`.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::intrinsics::resolve_intrinsic_use;
/// use reml_llvm_backend::{IntrinsicSignature, IntrinsicStatus, RemlType, TargetMachineBuilder};
///
/// let signature = IntrinsicSignature::new(vec![RemlType::F64], Some(RemlType::F64));
/// let target = TargetMachineBuilder::new().build();
/// let usage = resolve_intrinsic_use("math.sqrt", "llvm.sqrt.f64", signature, &target);
/// assert_eq!(usage.status, IntrinsicStatus::Supported);
/// ```
///
/// # Notes
///
/// - Copies `function` and `name` into strings owned by the returned value.
/// - The returned value holds no references and has no borrowed lifetime constraints.
/// - It is immutable through shared references and can be shared safely between threads.
pub fn resolve_intrinsic_use(
    function: &str,
    name: &str,
    signature: IntrinsicSignature,
    target: &TargetMachine,
) -> IntrinsicUse {
    let spec = lookup_spec(name);
    let mut expected = None;
    let status = if let Some(spec) = spec {
        if signature.matches(&spec.signature) {
            if target_supports(target, spec.required_feature) {
                IntrinsicStatus::Supported
            } else {
                IntrinsicStatus::Polyfill
            }
        } else {
            expected = Some(spec.signature);
            IntrinsicStatus::SignatureMismatch
        }
    } else {
        IntrinsicStatus::SignatureMismatch
    };
    IntrinsicUse {
        function: function.to_string(),
        name: name.to_string(),
        signature,
        status,
        expected,
    }
}

/// Looks up a known intrinsic.
fn lookup_spec(name: &str) -> Option<IntrinsicSpec> {
    match name {
        "llvm.sqrt.f64" => Some(IntrinsicSpec {
            name: "llvm.sqrt.f64",
            signature: IntrinsicSignature::new(vec![RemlType::F64], Some(RemlType::F64)),
            required_feature: None,
        }),
        "llvm.ctpop.i64" => Some(IntrinsicSpec {
            name: "llvm.ctpop.i64",
            signature: IntrinsicSignature::new(vec![RemlType::I64], Some(RemlType::I64)),
            required_feature: Some("popcnt"),
        }),
        "llvm.ctpop.i32" => Some(IntrinsicSpec {
            name: "llvm.ctpop.i32",
            signature: IntrinsicSignature::new(vec![RemlType::I32], Some(RemlType::I32)),
            required_feature: Some("popcnt"),
        }),
        "llvm.memcpy.p0.p0.i64" => Some(IntrinsicSpec {
            name: "llvm.memcpy.p0.p0.i64",
            signature: IntrinsicSignature::new(
                vec![RemlType::Pointer, RemlType::Pointer, RemlType::I64],
                None,
            ),
            required_feature: None,
        }),
        _ => None,
    }
}

/// Checks whether the target machine provides the specified feature.
fn target_supports(target: &TargetMachine, required_feature: Option<&str>) -> bool {
    match required_feature {
        Some(feature) => target
            .features
            .split(',')
            .any(|flag| flag.contains(feature)),
        None => true,
    }
}

/// Formats a `RemlType` in Reml syntax.
fn format_reml_type(ty: &RemlType) -> String {
    match ty {
        RemlType::Bool => "bool".to_string(),
        RemlType::Char => "Char".to_string(),
        RemlType::I8 => "i8".to_string(),
        RemlType::I16 => "i16".to_string(),
        RemlType::I32 => "i32".to_string(),
        RemlType::I64 => "i64".to_string(),
        RemlType::U8 => "u8".to_string(),
        RemlType::U16 => "u16".to_string(),
        RemlType::U32 => "u32".to_string(),
        RemlType::U64 => "u64".to_string(),
        RemlType::F32 => "f32".to_string(),
        RemlType::F64 => "f64".to_string(),
        RemlType::MemorySize => "MemorySize".to_string(),
        RemlType::MemoryOffset => "MemoryOffset".to_string(),
        RemlType::MemoryAddress => "MemoryAddress".to_string(),
        RemlType::CSize => reml_mir::c_scalar::C_SIZE_T.to_string(),
        RemlType::CPtrDiff => reml_mir::c_scalar::C_PTRDIFF_T.to_string(),
        RemlType::CInteger(ty) => ty.mir_token().to_string(),
        RemlType::Pointer | RemlType::CAddress { .. } => "ptr".to_string(),
        RemlType::String => "string".to_string(),
        RemlType::ParseResult => "ParseResult".to_string(),
        RemlType::Struct(name) => name.clone(),
        RemlType::Array { element, length } => {
            format!("[{}; {}]", format_reml_type(element), length)
        }
        RemlType::Slice(inner) => format!("[{}]", format_reml_type(inner)),
        RemlType::ReadOnlyIntegerSlice => "&[integer]".into(),
        RemlType::MutableIntegerSlice => "&write [integer]".into(),
        RemlType::Set(inner) => format!("Set<{}>", format_reml_type(inner)),
        RemlType::Ref { mutable, to } => {
            if *mutable {
                format!("&write {}", format_reml_type(to))
            } else {
                format!("&{}", format_reml_type(to))
            }
        }
        RemlType::Unit => "unit".to_string(),
        RemlType::RowTuple(items) => {
            let inner = items
                .iter()
                .map(format_reml_type)
                .collect::<Vec<_>>()
                .join(", ");
            format!("tuple({})", inner)
        }
        RemlType::Adt { .. } => "adt".to_string(),
    }
}
