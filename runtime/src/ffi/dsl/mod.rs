//! Minimal runtime implementation of `std.interop.c.dsl`.
//!
//! Supports Reml FFI types and call contracts at runtime and delegates execution to
//! [`FfiCallExecutor`] or [`FfiRawFn::with_call_handler`].
//! See `libraries/std/interop/reference.md` for the specification.
//!
//! # Examples
//!
//! ```
//! use reml_runtime::ffi::dsl::{bind_library, fn_sig, wrap, FfiType, FfiWrapSpec};
//!
//! let lib = bind_library("demo").expect("library");
//! let raw = lib
//!     .bind_fn("add", fn_sig(vec![FfiType::I32, FfiType::I32], FfiType::I32, false))
//!     .expect("bind");
//! let wrapped = wrap(
//!     raw,
//!     FfiWrapSpec {
//!         name: "add".into(),
//!         null_check: false,
//!         ownership: None,
//!         error_map: None,
//!     },
//! )
//! .expect("wrap");
//! let _ = wrapped;
//! ```

use once_cell::sync::OnceCell;
use serde::{Deserialize, Serialize};
use serde_json::{Map as JsonMap, Value};
use std::{
    fmt,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use crate::{
    audit::AuditEnvelope,
    prelude::ensure::{DiagnosticSeverity, GuardDiagnostic},
};

/// Domain for FFI diagnostics.
const FFI_DIAGNOSTIC_DOMAIN: &str = "ffi";
/// Diagnostic code for argument validation failures.
const FFI_WRAP_INVALID_ARGUMENT_CODE: &str = "ffi.wrap.invalid_argument";
/// Diagnostic code for a null return value.
const FFI_WRAP_NULL_RETURN_CODE: &str = "ffi.wrap.null_return";
/// Diagnostic code for ownership violations.
const FFI_WRAP_OWNERSHIP_VIOLATION_CODE: &str = "ffi.wrap.ownership_violation";
/// Diagnostic code for a missing call executor.
const FFI_CALL_EXECUTOR_MISSING_CODE: &str = "ffi.call.executor_missing";
/// Diagnostic code for repeated executor registration.
const FFI_CALL_EXECUTOR_ALREADY_SET_CODE: &str = "ffi.call.executor_already_set";
/// Diagnostic code for invalid type labels.
const FFI_SIGNATURE_INVALID_CODE: &str = "ffi.signature.invalid";

/// Registered FFI call executor.
static FFI_CALL_EXECUTOR: OnceCell<Arc<dyn FfiCallExecutor>> = OnceCell::new();

/// FFI type representation.
///
/// Exposes low-level ABI types to the Reml DSL.
///
/// # Examples
///
/// ```
/// use reml_runtime::ffi::dsl::{ptr, FfiType};
///
/// let ty = ptr(FfiType::I32);
/// let _ = ty;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FfiType {
    /// Void return type.
    Void,
    /// Boolean.
    Bool,
    /// Signed 8-bit integer.
    I8,
    /// Unsigned 8-bit integer.
    U8,
    /// Signed 16-bit integer.
    I16,
    /// Unsigned 16-bit integer.
    U16,
    /// Signed 32-bit integer.
    I32,
    /// Unsigned 32-bit integer.
    U32,
    /// Signed 64-bit integer.
    I64,
    /// Unsigned 64-bit integer.
    U64,
    /// 32-bit floating-point number.
    F32,
    /// 64-bit floating-point number.
    F64,
    /// Mutable pointer.
    Ptr(Box<FfiType>),
    /// Pointer to a const value.
    ConstPtr(Box<FfiType>),
    /// Struct definition.
    Struct(FfiStruct),
    /// Enum definition.
    Enum(FfiEnum),
    /// Function pointer definition.
    Fn(Box<FfiFnSig>),
}

/// Primitive integer type alias.
///
/// # Notes
///
/// - Alias for `I32`.
pub const INT: FfiType = FfiType::I32;
/// Double-precision floating-point type alias.
///
/// # Notes
///
/// - Alias for `F64`.
pub const DOUBLE: FfiType = FfiType::F64;

/// Builds a mutable pointer type.
///
/// # Examples
///
/// ```
/// use reml_runtime::ffi::dsl::{ptr, FfiType};
///
/// let ty = ptr(FfiType::U8);
/// let _ = ty;
/// ```
pub fn ptr(inner: FfiType) -> FfiType {
    FfiType::Ptr(Box::new(inner))
}

/// Builds a const pointer type.
///
/// # Examples
///
/// ```
/// use reml_runtime::ffi::dsl::{const_ptr, FfiType};
///
/// let ty = const_ptr(FfiType::U8);
/// let _ = ty;
/// ```
pub fn const_ptr(inner: FfiType) -> FfiType {
    FfiType::ConstPtr(Box::new(inner))
}

/// FFI function signature.
///
/// Contains the input and output types and whether arguments can be variadic.
///
/// # Examples
///
/// ```
/// use reml_runtime::ffi::dsl::{fn_sig, FfiType};
///
/// let sig = fn_sig(vec![FfiType::I32], FfiType::I32, false);
/// let _ = sig;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfiFnSig {
    /// Parameter types.
    pub params: Vec<FfiType>,
    /// Return type.
    pub returns: Box<FfiType>,
    /// Whether variadic arguments are allowed.
    pub variadic: bool,
}

/// Builds an FFI function signature.
///
/// # Examples
///
/// ```
/// use reml_runtime::ffi::dsl::{fn_sig, FfiType};
///
/// let sig = fn_sig(vec![FfiType::Bool], FfiType::Void, false);
/// let _ = sig;
/// ```
pub fn fn_sig(params: Vec<FfiType>, returns: FfiType, variadic: bool) -> FfiFnSig {
    FfiFnSig {
        params,
        returns: Box::new(returns),
        variadic,
    }
}

/// FFI function declaration from MIR.
///
/// Serialized form used to construct an `FfiFnSig` from type labels.
///
/// # Examples
///
/// ```
/// use reml_runtime::ffi::dsl::{FfiCallSpec, FfiType};
///
/// let spec = FfiCallSpec {
///     name: "printf".into(),
///     calling_conv: "ccc".into(),
///     args: vec!["i32".into()],
///     ret: Some("i32".into()),
///     variadic: false,
/// };
/// let sig = spec.to_signature().expect("signature");
/// assert_eq!(*sig.returns, FfiType::I32);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfiCallSpec {
    /// Function name.
    pub name: String,
    /// Calling convention.
    pub calling_conv: String,
    #[serde(default)]
    /// Argument type labels.
    pub args: Vec<String>,
    #[serde(alias = "return")]
    /// Return type label.
    pub ret: Option<String>,
    #[serde(default)]
    /// Whether the function is variadic.
    pub variadic: bool,
}

impl FfiCallSpec {
    /// Converts a MIR declaration to an FFI function signature.
    ///
    /// # Errors
    ///
    /// Returns `Err` if a type label is empty or unsupported.
    pub fn to_signature(&self) -> Result<FfiFnSig, FfiError> {
        let mut params = Vec::with_capacity(self.args.len());
        for label in &self.args {
            params.push(parse_mir_ffi_type(label)?);
        }
        let returns = match &self.ret {
            Some(label) => parse_mir_ffi_type(label)?,
            None => FfiType::Void,
        };
        Ok(FfiFnSig {
            params,
            returns: Box::new(returns),
            variadic: self.variadic,
        })
    }
}

/// Converts a MIR type label to an `FfiType`.
fn parse_mir_ffi_type(label: &str) -> Result<FfiType, FfiError> {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return Err(FfiError::new(
            FfiErrorKind::InvalidSignature,
            "FFI 型が空のため解析できません",
        )
        .with_code(FFI_SIGNATURE_INVALID_CODE));
    }
    if trimmed.eq_ignore_ascii_case("&str") {
        return Ok(FfiType::ConstPtr(Box::new(FfiType::U8)));
    }
    if let Some(rest) = trimmed.strip_prefix('&') {
        let rest = rest.trim_start();
        let (mutable, inner) = match rest
            .strip_prefix("write")
            .filter(|after| after.is_empty() || after.starts_with(char::is_whitespace))
        {
            Some(after_mut) => (true, after_mut.trim_start()),
            None => (false, rest),
        };
        let inner = if inner.is_empty() {
            FfiType::Void
        } else {
            parse_mir_ffi_type(inner)?
        };
        return Ok(if mutable {
            FfiType::Ptr(Box::new(inner))
        } else {
            FfiType::ConstPtr(Box::new(inner))
        });
    }
    if trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.len() >= 2 {
        let inner = trimmed[1..trimmed.len() - 1].trim();
        let inner = if inner.is_empty() {
            FfiType::Void
        } else {
            parse_mir_ffi_type(inner)?
        };
        // Slices have no direct FFI type, so represent them as pointers to their element types.
        return Ok(FfiType::Ptr(Box::new(inner)));
    }
    let normalized = trimmed.to_ascii_lowercase();
    match normalized.as_str() {
        "unit" | "void" | "()" => Ok(FfiType::Void),
        "bool" => Ok(FfiType::Bool),
        "i8" | "int8" => Ok(FfiType::I8),
        "u8" | "uint8" => Ok(FfiType::U8),
        "i16" | "int16" => Ok(FfiType::I16),
        "u16" | "uint16" => Ok(FfiType::U16),
        "i32" | "int32" => Ok(FfiType::I32),
        "u32" | "uint32" => Ok(FfiType::U32),
        "i64" | "int64" | "int" => Ok(FfiType::I64),
        "u64" | "uint64" => Ok(FfiType::U64),
        "f32" | "float" => Ok(FfiType::F32),
        "f64" | "double" => Ok(FfiType::F64),
        "pointer" | "ptr" | "i8*" => Ok(FfiType::Ptr(Box::new(FfiType::Void))),
        "string" | "str" => Ok(FfiType::ConstPtr(Box::new(FfiType::U8))),
        _ => Err(FfiError::new(
            FfiErrorKind::InvalidSignature,
            format!("未対応の FFI 型です: {}", label),
        )
        .with_code(FFI_SIGNATURE_INVALID_CODE)),
    }
}

/// FFI struct representation.
///
/// Defines fields and their layout via `repr`.
///
/// # Examples
///
/// ```
/// use reml_runtime::ffi::dsl::{FfiField, FfiRepr, FfiStruct, FfiType};
///
/// let def = FfiStruct {
///     name: "Point".into(),
///     fields: vec![
///         FfiField {
///             name: "x".into(),
///             ty: FfiType::F32,
///         },
///         FfiField {
///             name: "y".into(),
///             ty: FfiType::F32,
///         },
///     ],
///     repr: FfiRepr::C,
/// };
/// let _ = def;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfiStruct {
    /// The type name.
    pub name: String,
    /// Field definitions.
    pub fields: Vec<FfiField>,
    /// Layout representation.
    pub repr: FfiRepr,
}

/// FFI struct field definition.
///
/// Describes a named field of an `FfiStruct` and its type.
///
/// # Examples
///
/// ```
/// use reml_runtime::ffi::dsl::{FfiField, FfiType};
///
/// let field = FfiField {
///     name: "count".into(),
///     ty: FfiType::I32,
/// };
/// let _ = field;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfiField {
    /// Field name.
    pub name: String,
    /// The field type.
    pub ty: FfiType,
}

/// Layout representation.
///
/// Specifies the layout at the ABI boundary.
///
/// # Examples
///
/// ```
/// use reml_runtime::ffi::dsl::FfiRepr;
///
/// let repr = FfiRepr::C;
/// let _ = repr;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FfiRepr {
    /// C layout.
    C,
    /// Transparent layout.
    Transparent,
    /// Packed layout.
    Packed,
}

/// FFI enum representation.
///
/// Holds the integer representation and the variants.
///
/// # Examples
///
/// ```
/// use reml_runtime::ffi::dsl::{FfiEnum, FfiIntRepr, FfiVariant};
///
/// let def = FfiEnum {
///     name: "Flag".into(),
///     repr: FfiIntRepr::U8,
///     variants: vec![FfiVariant {
///         name: "On".into(),
///         value: Some(1),
///     }],
/// };
/// let _ = def;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfiEnum {
    /// The type name.
    pub name: String,
    /// Integer representation.
    pub repr: FfiIntRepr,
    /// The variants.
    pub variants: Vec<FfiVariant>,
}

/// Enum variant.
///
/// Set `value` when the variant has an explicit discriminant.
///
/// # Examples
///
/// ```
/// use reml_runtime::ffi::dsl::FfiVariant;
///
/// let variant = FfiVariant {
///     name: "Ready".into(),
///     value: None,
/// };
/// let _ = variant;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfiVariant {
    /// The variant name.
    pub name: String,
    /// Explicit discriminant.
    pub value: Option<i64>,
}

/// Integer representation.
///
/// Specifies the bit width of the enum's underlying integer.
///
/// # Examples
///
/// ```
/// use reml_runtime::ffi::dsl::FfiIntRepr;
///
/// let repr = FfiIntRepr::I32;
/// let _ = repr;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FfiIntRepr {
    /// Signed 8-bit integer.
    I8,
    /// Unsigned 8-bit integer.
    U8,
    /// Signed 16-bit integer.
    I16,
    /// Unsigned 16-bit integer.
    U16,
    /// Signed 32-bit integer.
    I32,
    /// Unsigned 32-bit integer.
    U32,
    /// Signed 64-bit integer.
    I64,
    /// Unsigned 64-bit integer.
    U64,
}

/// Library identifier.
///
/// Internal handle that associates an `FfiLibrary` with an `FfiRawFn`.
///
/// # Notes
///
/// - The identifier is used in audit logs.
#[derive(Debug, PartialEq, Eq)]
struct FfiLibraryOwner {
    identifier: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfiLibraryHandle {
    owner: Arc<FfiLibraryOwner>,
}

impl FfiLibraryHandle {
    /// Builds a handle from a string identifier.
    fn new(identifier: impl Into<String>) -> Self {
        Self {
            owner: Arc::new(FfiLibraryOwner {
                identifier: identifier.into(),
            }),
        }
    }

    /// Library identifier used in audit logs.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::ffi::dsl::bind_library;
    ///
    /// let lib = bind_library("demo").expect("library");
    /// let label = lib.handle().audit_label();
    /// assert_eq!(label, "demo");
    /// ```
    pub fn audit_label(&self) -> &str {
        &self.owner.identifier
    }

    #[cfg(test)]
    pub(crate) fn owner_count(&self) -> usize {
        Arc::strong_count(&self.owner)
    }
}

/// Library information.
///
/// Created by `bind_library` and used to bind symbols as `FfiRawFn` values.
///
/// # Examples
///
/// ```
/// use reml_runtime::ffi::dsl::bind_library;
///
/// let lib = bind_library("demo").expect("library");
/// let _ = lib;
/// ```
#[derive(Debug, Clone)]
pub struct FfiLibrary {
    name: String,
    handle: FfiLibraryHandle,
}

impl FfiLibrary {
    /// Returns the library name.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::ffi::dsl::bind_library;
    ///
    /// let lib = bind_library("demo").expect("library");
    /// assert_eq!(lib.name(), "demo");
    /// ```
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the library handle.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::ffi::dsl::bind_library;
    ///
    /// let lib = bind_library("demo").expect("library");
    /// let handle = lib.handle();
    /// let _ = handle.audit_label();
    /// ```
    pub fn handle(&self) -> &FfiLibraryHandle {
        &self.handle
    }

    /// Binds a symbol to a signature.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::ffi::dsl::{bind_library, fn_sig, FfiType};
    ///
    /// let lib = bind_library("demo").expect("library");
    /// let raw = lib
    ///     .bind_fn("noop", fn_sig(vec![], FfiType::Void, false))
    ///     .expect("bind");
    /// let _ = raw;
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` when the symbol name is empty.
    pub fn bind_fn(&self, name: impl AsRef<str>, sig: FfiFnSig) -> Result<FfiRawFn, FfiError> {
        let symbol = name.as_ref().trim();
        if symbol.is_empty() {
            return Err(FfiError::new(
                FfiErrorKind::SymbolNotFound,
                "空のシンボル名はバインドできません",
            )
            .with_library_path(self.name.clone())
            .with_symbol_name(symbol));
        }
        Ok(FfiRawFn {
            symbol: symbol.to_string(),
            signature: sig,
            library: self.handle.clone(),
            call_handler: None,
        })
    }

    /// Binds a function defined in MIR.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::ffi::dsl::{bind_library, FfiCallSpec, FfiType};
    ///
    /// let lib = bind_library("demo").expect("library");
    /// let spec = FfiCallSpec {
    ///     name: "noop".into(),
    ///     calling_conv: "ccc".into(),
    ///     args: vec![],
    ///     ret: Some("i32".into()),
    ///     variadic: false,
    /// };
    /// let raw = lib.bind_fn_from_mir_spec(&spec).expect("bind");
    /// assert_eq!(*raw.signature().returns, FfiType::I32);
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` if an `FfiCallSpec` type label is invalid.
    pub fn bind_fn_from_mir_spec(&self, spec: &FfiCallSpec) -> Result<FfiRawFn, FfiError> {
        let signature = spec.to_signature()?;
        self.bind_fn(&spec.name, signature)
    }
}

/// Resolves a library.
///
/// # Examples
///
/// ```
/// use reml_runtime::ffi::dsl::bind_library;
///
/// let lib = bind_library("demo").expect("library");
/// let _ = lib;
/// ```
///
/// # Errors
///
/// Returns `Err` when the library name is empty.
pub fn bind_library(name: impl AsRef<str>) -> Result<FfiLibrary, FfiError> {
    let label = name.as_ref().trim();
    if label.is_empty() {
        return Err(FfiError::new(
            FfiErrorKind::LibraryNotFound,
            "ライブラリ名が空のため解決できません",
        ));
    }
    Ok(FfiLibrary {
        name: label.to_string(),
        handle: FfiLibraryHandle::new(label),
    })
}

/// Low-level FFI function.
///
/// Holds a symbol name and an `FfiFnSig`. The actual call is provided by
/// `FfiCallExecutor` or `with_call_handler`.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
/// use reml_runtime::ffi::dsl::{bind_library, fn_sig, FfiType, FfiValue};
///
/// let lib = bind_library("demo").expect("library");
/// let raw = lib
///     .bind_fn("noop", fn_sig(vec![], FfiType::I32, false))
///     .expect("bind")
///     .with_call_handler(Arc::new(|_| Ok(FfiValue::I32(1))));
/// let value = raw.call(&[]).expect("call");
/// if let FfiValue::I32(v) = value {
///     assert_eq!(v, 1);
/// }
/// ```
#[derive(Clone)]
pub struct FfiRawFn {
    symbol: String,
    signature: FfiFnSig,
    library: FfiLibraryHandle,
    call_handler: Option<FfiCallHandler>,
}

pub type FfiCallHandler = Arc<dyn Fn(&[FfiValue]) -> Result<FfiValue, FfiError> + Send + Sync>;

impl fmt::Debug for FfiRawFn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FfiRawFn")
            .field("symbol", &self.symbol)
            .field("signature", &self.signature)
            .field("library", &self.library.audit_label())
            .finish()
    }
}

impl FfiRawFn {
    #[cfg(test)]
    pub(crate) fn library_owner_count(&self) -> usize {
        self.library.owner_count()
    }

    /// Returns the symbol name.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::ffi::dsl::{bind_library, fn_sig, FfiType};
    ///
    /// let lib = bind_library("demo").expect("library");
    /// let raw = lib
    ///     .bind_fn("noop", fn_sig(vec![], FfiType::Void, false))
    ///     .expect("bind");
    /// assert_eq!(raw.symbol(), "noop");
    /// ```
    pub fn symbol(&self) -> &str {
        &self.symbol
    }

    /// Returns the library identifier.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::ffi::dsl::{bind_library, fn_sig, FfiType};
    ///
    /// let lib = bind_library("demo").expect("library");
    /// let raw = lib
    ///     .bind_fn("noop", fn_sig(vec![], FfiType::Void, false))
    ///     .expect("bind");
    /// assert_eq!(raw.library_label(), "demo");
    /// ```
    pub fn library_label(&self) -> &str {
        self.library.audit_label()
    }

    /// Returns the signature.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::ffi::dsl::{bind_library, fn_sig, FfiType};
    ///
    /// let lib = bind_library("demo").expect("library");
    /// let raw = lib
    ///     .bind_fn("noop", fn_sig(vec![], FfiType::I32, false))
    ///     .expect("bind");
    /// assert_eq!(*raw.signature().returns, FfiType::I32);
    /// ```
    pub fn signature(&self) -> &FfiFnSig {
        &self.signature
    }

    /// Performs a low-level call.
    ///
    /// # Errors
    ///
    /// Returns `Err` if the call executor is unregistered or if the call fails.
    pub fn call(&self, args: &[FfiValue]) -> Result<FfiValue, FfiError> {
        if let Some(handler) = &self.call_handler {
            return handler(args);
        }
        if let Some(executor) = FFI_CALL_EXECUTOR.get() {
            return executor.call(self, args);
        }
        Err(
            FfiError::new(FfiErrorKind::CallFailed, "FFI 呼び出しエンジンが未登録です")
                .with_code(FFI_CALL_EXECUTOR_MISSING_CODE),
        )
    }

    /// Makes the call and attaches audit metadata.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::sync::Arc;
    /// use reml_runtime::audit::AuditEnvelope;
    /// use reml_runtime::ffi::dsl::{bind_library, fn_sig, FfiType, FfiValue};
    ///
    /// let lib = bind_library("demo").expect("library");
    /// let raw = lib
    ///     .bind_fn("noop", fn_sig(vec![], FfiType::I32, false))
    ///     .expect("bind")
    ///     .with_call_handler(Arc::new(|_| Ok(FfiValue::I32(1))));
    /// let mut envelope = AuditEnvelope::new();
    /// let _ = raw.call_with_audit(vec![], &mut envelope, &[]);
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` under the same conditions as `call`.
    pub fn call_with_audit(
        &self,
        args: Vec<FfiValue>,
        envelope: &mut AuditEnvelope,
        effect_flags: &[&str],
    ) -> Result<FfiValue, FfiError> {
        let result = self.call(&args);
        let status = if result.is_ok() { "success" } else { "failed" };
        insert_call_audit_metadata(
            envelope,
            &FfiCallAuditInfo {
                library: self.library.audit_label(),
                symbol: &self.symbol,
                effect_flags,
                status,
                wrapper: None,
                call_site: None,
                capability: None,
                capability_stage: None,
                latency_ns: None,
            },
        );
        result
    }

    /// Replaces the call handler.
    ///
    /// # Notes
    ///
    /// - Use this to customize a specific call without registering an `FfiCallExecutor`.
    pub fn with_call_handler(mut self, handler: FfiCallHandler) -> Self {
        self.call_handler = Some(handler);
        self
    }
}

/// Wrapper specification.
///
/// Settings used by `wrap` to construct a safe wrapper.
///
/// # Examples
///
/// ```
/// use reml_runtime::ffi::dsl::{
///     CallbackTransfer, FailureTransfer, FfiAllocationContract, FfiNullability,
///     FfiOwnershipContract, FfiWrapSpec, Ownership,
/// };
///
/// let spec = FfiWrapSpec {
///     name: "ffi.wrap".into(),
///     null_check: true,
///     ownership: Some(FfiOwnershipContract {
///         success: Ownership::Owned,
///         allocation: Some(FfiAllocationContract {
///             domain: "demo".into(),
///             destructor: "demo_release".into(),
///         }),
///         nullability: FfiNullability::NonNull,
///         error: FailureTransfer::NoValue,
///         callback: CallbackTransfer::NotApplicable,
///     }),
///     error_map: None,
/// };
/// let _ = spec;
/// ```
#[derive(Debug, Clone)]
pub struct FfiWrapSpec {
    /// Wrapper name.
    pub name: String,
    /// Whether to check for null pointers.
    pub null_check: bool,
    /// Complete result ownership contract, required for pointer returns.
    pub ownership: Option<FfiOwnershipContract>,
    /// Error map name.
    pub error_map: Option<String>,
}

/// Public four-field record passed from the safe facade to the DSL.
///
/// Matches the public Reml `FfiWrapSpec`. Allocator and destructor details remain private.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicFfiWrapSpec {
    pub name: String,
    pub null_check: bool,
    pub ownership_mode: Option<Ownership>,
    pub error_map: Option<String>,
}

impl PublicFfiWrapSpec {
    /// Checks the public mode against the full contract from the provider or MIR and builds the DSL record.
    pub fn strengthen(
        self,
        ownership: Option<FfiOwnershipContract>,
    ) -> Result<FfiWrapSpec, FfiError> {
        match (self.ownership_mode, ownership.as_ref()) {
            (None, None) => {}
            (Some(Ownership::Borrowed), None) => {}
            (Some(expected), Some(contract)) if expected == contract.success => {}
            (Some(Ownership::Owned | Ownership::Transferred), None) => {
                return Err(invalid_ownership_contract(
                    "owned/transferred公開modeにはprovider由来の完全ownership contractが必要です",
                ));
            }
            (None, Some(_)) => {
                return Err(invalid_ownership_contract(
                    "公開ownership_modeがないのに内部ownership contractが指定されています",
                ));
            }
            (Some(_), Some(_)) => {
                return Err(invalid_ownership_contract(
                    "公開ownership_modeと内部ownership contractが一致しません",
                ));
            }
        }
        let ownership = ownership.or_else(|| {
            (self.ownership_mode == Some(Ownership::Borrowed)).then_some(FfiOwnershipContract {
                success: Ownership::Borrowed,
                allocation: None,
                nullability: if self.null_check {
                    FfiNullability::NonNull
                } else {
                    FfiNullability::Nullable
                },
                error: FailureTransfer::NoValue,
                callback: CallbackTransfer::NotApplicable,
            })
        });
        Ok(FfiWrapSpec {
            name: self.name,
            null_check: self.null_check,
            ownership,
            error_map: self.error_map,
        })
    }
}

/// Pointer ownership mode.
///
/// Describes the ownership contract for a pointer received from FFI.
///
/// # Examples
///
/// ```
/// use reml_runtime::ffi::dsl::Ownership;
///
/// let mode = Ownership::Owned;
/// let _ = mode;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ownership {
    /// Only borrowing is permitted.
    Borrowed,
    /// The caller owns the pointer.
    Owned,
    /// Ownership transfers to the caller.
    Transferred,
}

/// Contract pairing an allocator with a matching destructor in one domain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfiAllocationContract {
    /// Stable domain that identifies the allocation owner.
    pub domain: String,
    /// Destructor symbol provided by the same domain.
    pub destructor: String,
}

/// Validated handler for releasing a foreign pointer.
pub type FfiDestructor = Arc<dyn Fn(usize) + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FfiManagedPointerState {
    Owned,
    Transferred,
    Released,
}

struct FfiManagedPointerInner {
    address: usize,
    allocation: FfiAllocationContract,
    destructor: FfiDestructor,
    state: Mutex<FfiManagedPointerState>,
}

impl fmt::Debug for FfiManagedPointerInner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FfiManagedPointerInner")
            .field("address", &self.address)
            .field("allocation", &self.allocation)
            .field("state", &self.state.lock().ok())
            .finish_non_exhaustive()
    }
}

impl Drop for FfiManagedPointerInner {
    fn drop(&mut self) {
        let should_release = self.state.get_mut().is_ok_and(|state| {
            if *state == FfiManagedPointerState::Owned {
                *state = FfiManagedPointerState::Released;
                true
            } else {
                false
            }
        });
        if should_release {
            (self.destructor)(self.address);
        }
    }
}

/// Shared lifecycle handle for an owned foreign pointer. Clones share lifecycle state.
#[derive(Debug, Clone)]
pub struct FfiManagedPointer {
    inner: Arc<FfiManagedPointerInner>,
}

impl FfiManagedPointer {
    fn new(address: usize, allocation: FfiAllocationContract, destructor: FfiDestructor) -> Self {
        Self {
            inner: Arc::new(FfiManagedPointerInner {
                address,
                allocation,
                destructor,
                state: Mutex::new(FfiManagedPointerState::Owned),
            }),
        }
    }

    /// Borrows the pointer for a call argument. Fails closed after transfer or release.
    pub fn borrow_value(&self) -> Result<FfiValue, FfiError> {
        let state = self.inner.state.lock().map_err(|_| {
            invalid_ownership_contract("foreign pointer lifecycle lock is poisoned")
        })?;
        if *state != FfiManagedPointerState::Owned {
            return Err(invalid_ownership_contract(
                "移譲または解放済みforeign pointerは使用できません",
            ));
        }
        Ok(FfiValue::Ptr(Some(self.inner.address)))
    }

    /// Transfers ownership to the callee exactly once.
    pub fn transfer_value(&self) -> Result<FfiValue, FfiError> {
        let mut state = self.inner.state.lock().map_err(|_| {
            invalid_ownership_contract("foreign pointer lifecycle lock is poisoned")
        })?;
        if *state != FfiManagedPointerState::Owned {
            return Err(invalid_ownership_contract(
                "foreign pointerは既に移譲または解放されています",
            ));
        }
        *state = FfiManagedPointerState::Transferred;
        Ok(FfiValue::Ptr(Some(self.inner.address)))
    }

    /// Explicitly releases the pointer using the allocator and destructor contract.
    pub fn release(&self, domain: &str, destructor: &str) -> Result<(), FfiError> {
        if domain != self.inner.allocation.domain || destructor != self.inner.allocation.destructor
        {
            return Err(invalid_ownership_contract(
                "allocator domainまたはdestructor symbolがownership契約と一致しません",
            ));
        }
        let mut state = self.inner.state.lock().map_err(|_| {
            invalid_ownership_contract("foreign pointer lifecycle lock is poisoned")
        })?;
        if *state != FfiManagedPointerState::Owned {
            return Err(invalid_ownership_contract(
                "foreign pointerの二重解放または移譲後解放はできません",
            ));
        }
        *state = FfiManagedPointerState::Released;
        drop(state);
        (self.inner.destructor)(self.inner.address);
        Ok(())
    }
}

/// Input to a call that enforces ownership.
#[derive(Debug, Clone)]
pub enum FfiManagedArg {
    Value(FfiValue),
    Pointer(FfiManagedPointer),
}

/// Result of a call that enforces ownership.
#[derive(Debug, Clone)]
pub enum FfiManagedResult {
    Value(FfiValue),
    OwnedPointer(FfiManagedPointer),
}

/// Nullability of a pointer result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FfiNullability {
    /// Accepts null as an absent value.
    Nullable,
    /// Rejects null as a contract violation.
    NonNull,
}

/// Ownership on raw call failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureTransfer {
    /// The error path carries no result and transfers no ownership.
    NoValue,
    /// The producer releases the temporary owner before returning an error.
    ReleasedByProducer,
}

/// Ownership of values passed to a callback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallbackTransfer {
    /// No callback is used.
    NotApplicable,
    /// The callback borrows the value for the duration of the call.
    Borrowed,
    /// Ownership transfers to the callback.
    Transferred,
}

/// Required ownership contract for pointer results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfiOwnershipContract {
    /// Ownership received by the caller on success.
    pub success: Ownership,
    /// Allocator and destructor pair for owned or transferred results.
    pub allocation: Option<FfiAllocationContract>,
    /// Nullability of the success result.
    pub nullability: FfiNullability,
    /// Transfer rules for the error path.
    pub error: FailureTransfer,
    /// Transfer rules for callbacks.
    pub callback: CallbackTransfer,
}

impl Ownership {
    /// Returns the string representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            Ownership::Borrowed => "borrowed",
            Ownership::Owned => "owned",
            Ownership::Transferred => "transferred",
        }
    }
}

/// Wrapper call mode.
///
/// Distinguishes `wrapped` and `raw` calls in audit logs.
///
/// # Examples
///
/// ```
/// use reml_runtime::ffi::dsl::FfiWrapCallMode;
///
/// let mode = FfiWrapCallMode::Raw;
/// let _ = mode;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FfiWrapCallMode {
    /// Wrapped call with validation before execution.
    Wrapped,
    /// Raw low-level call.
    Raw,
}

impl FfiWrapCallMode {
    /// Returns the label used in audit metadata.
    fn as_str(&self) -> &'static str {
        match self {
            FfiWrapCallMode::Wrapped => "wrapped",
            FfiWrapCallMode::Raw => "raw",
        }
    }
}

/// Safe wrapper.
///
/// Call entry point with signature, null, and ownership checks.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
/// use reml_runtime::ffi::dsl::{
///     bind_library, fn_sig, wrap, FfiType, FfiValue, FfiWrapSpec,
/// };
///
/// let lib = bind_library("demo").expect("library");
/// let raw = lib
///     .bind_fn("noop", fn_sig(vec![], FfiType::I32, false))
///     .expect("bind")
///     .with_call_handler(Arc::new(|_| Ok(FfiValue::I32(7))));
/// let wrapped = wrap(
///     raw,
///     FfiWrapSpec {
///         name: "noop".into(),
///         null_check: false,
///         ownership: None,
///         error_map: None,
///     },
/// )
/// .expect("wrap");
/// let value = wrapped.call(vec![]).expect("call");
/// if let FfiValue::I32(v) = value {
///     assert_eq!(v, 7);
/// }
/// ```
#[derive(Debug, Clone)]
pub struct FfiWrappedFn {
    raw: FfiRawFn,
    spec: FfiWrapSpec,
    ownership_contracts: Vec<reml_mir::MirFfiOwnershipContract>,
}

impl FfiWrappedFn {
    /// Inserts wrapper audit metadata into the `AuditEnvelope`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::audit::AuditEnvelope;
    /// use reml_runtime::ffi::dsl::{bind_library, fn_sig, wrap, FfiType, FfiWrapSpec};
    ///
    /// let lib = bind_library("demo").expect("library");
    /// let raw = lib
    ///     .bind_fn("noop", fn_sig(vec![], FfiType::Void, false))
    ///     .expect("bind");
    /// let wrapped = wrap(
    ///     raw,
    ///     FfiWrapSpec {
    ///         name: "noop".into(),
    ///         null_check: false,
    ///         ownership: None,
    ///         error_map: None,
    ///     },
    /// )
    /// .expect("wrap");
    /// let mut envelope = AuditEnvelope::new();
    /// wrapped.apply_audit_metadata(&mut envelope);
    /// ```
    pub fn apply_audit_metadata(&self, envelope: &mut AuditEnvelope) {
        insert_wrapper_audit_metadata(envelope, &self.spec, FfiWrapCallMode::Wrapped);
        mark_call_wrapper(envelope);
    }

    /// Invokes the wrapper.
    ///
    /// # Errors
    ///
    /// Returns `Err` for mismatched argument types, failed null checks, or unmet ownership requirements.
    pub fn call(&self, args: Vec<FfiValue>) -> Result<FfiValue, FfiError> {
        self.validate_arguments(&args)?;
        let result = self.raw.call(&args)?;
        self.validate_return_value(&result)?;
        Ok(result)
    }

    /// Connects the canonical MIR ownership contract to the runtime state machine.
    pub fn with_mir_ownership_contracts(
        mut self,
        contracts: Vec<reml_mir::MirFfiOwnershipContract>,
    ) -> Result<Self, FfiError> {
        validate_mir_ownership_contracts(&self.raw, &contracts)?;
        if let Some(contract) = contracts.iter().find(|contract| {
            matches!(
                contract.subject,
                reml_mir::MirFfiOwnershipSubject::Return
            )
        }) {
            self.spec.ownership = Some(FfiOwnershipContract {
                success: Ownership::Owned,
                allocation: Some(FfiAllocationContract {
                    domain: contract.allocator_domain.clone().unwrap_or_default(),
                    destructor: contract.destructor_symbol.clone().unwrap_or_default(),
                }),
                nullability: if contract.nullable {
                    FfiNullability::Nullable
                } else {
                    FfiNullability::NonNull
                },
                error: FailureTransfer::NoValue,
                callback: CallbackTransfer::NotApplicable,
            });
        }
        validate_ownership_contract(&self.raw, &self.spec)?;
        self.ownership_contracts = contracts;
        Ok(self)
    }

    /// Enforces transferred parameters and owned returns through the lifecycle state machine.
    pub fn call_managed(
        &self,
        args: Vec<FfiManagedArg>,
        resolve_destructor: impl Fn(&str, &str) -> Option<FfiDestructor>,
    ) -> Result<FfiManagedResult, FfiError> {
        let return_contract = self.ownership_contracts.iter().find(|contract| {
            matches!(
                contract.subject,
                reml_mir::MirFfiOwnershipSubject::Return
            )
        });
        let resolved_return = return_contract
            .map(|contract| {
                let domain = contract.allocator_domain.as_deref().unwrap_or_default();
                let destructor = contract.destructor_symbol.as_deref().unwrap_or_default();
                resolve_destructor(domain, destructor)
                    .map(|handler| (domain.to_string(), destructor.to_string(), handler))
                    .ok_or_else(|| {
                        invalid_ownership_contract(
                            "owned returnのdestructor handlerを解決できません",
                        )
                    })
            })
            .transpose()?;
        let mut raw_args = Vec::with_capacity(args.len());
        for (index, arg) in args.into_iter().enumerate() {
            let contract = self.ownership_contracts.iter().find(|contract| {
                matches!(
                    contract.subject,
                    reml_mir::MirFfiOwnershipSubject::Parameter {
                        index: contract_index,
                        ..
                    } if contract_index == index
                )
            });
            raw_args.push(
                match (arg, contract.map(|contract| contract.mode.as_str())) {
                    (FfiManagedArg::Pointer(pointer), Some("borrowed")) => {
                        pointer.borrow_value()?
                    }
                    (FfiManagedArg::Pointer(pointer), Some("transferred")) => {
                        pointer.transfer_value()?
                    }
                    (FfiManagedArg::Pointer(_), _) => {
                        return Err(invalid_ownership_contract(
                            "managed pointer parameterにownership契約がありません",
                        ));
                    }
                    (
                        FfiManagedArg::Value(FfiValue::Ptr(_) | FfiValue::ConstPtr(_)),
                        Some("transferred"),
                    ) => {
                        return Err(invalid_ownership_contract(
                            "transferred parameterには追跡可能なmanaged pointerが必要です",
                        ));
                    }
                    (FfiManagedArg::Value(value), _) => value,
                },
            );
        }
        self.validate_arguments(&raw_args)?;
        let result = self.raw.call(&raw_args)?;
        self.validate_return_value(&result)?;
        match (result, resolved_return) {
            (
                FfiValue::Ptr(Some(address)) | FfiValue::ConstPtr(Some(address)),
                Some((domain, destructor, handler)),
            ) => Ok(FfiManagedResult::OwnedPointer(FfiManagedPointer::new(
                address,
                FfiAllocationContract { domain, destructor },
                handler,
            ))),
            (value, Some(_)) if value.is_null_ptr() => Ok(FfiManagedResult::Value(value)),
            (value, Some(_)) => Err(invalid_ownership_contract(&format!(
                "owned returnがpointerではありません: {value:?}"
            ))),
            (value, None) => Ok(FfiManagedResult::Value(value)),
        }
    }

    /// Makes the call and attaches audit metadata.
    ///
    /// # Errors
    ///
    /// Returns `Err` under the same conditions as `call`.
    pub fn call_with_audit(
        &self,
        args: Vec<FfiValue>,
        envelope: &mut AuditEnvelope,
        effect_flags: &[&str],
    ) -> Result<FfiValue, FfiError> {
        self.apply_audit_metadata(envelope);
        let result = self.call(args);
        let status = if result.is_ok() { "success" } else { "failed" };
        insert_call_audit_metadata(
            envelope,
            &FfiCallAuditInfo {
                library: self.raw.library.audit_label(),
                symbol: &self.raw.symbol,
                effect_flags,
                status,
                wrapper: Some("ffi.wrap"),
                call_site: None,
                capability: None,
                capability_stage: None,
                latency_ns: None,
            },
        );
        result
    }

    /// Checks that the arguments match the signature.
    fn validate_arguments(&self, args: &[FfiValue]) -> Result<(), FfiError> {
        let sig = &self.raw.signature;
        if !sig.variadic && args.len() != sig.params.len() {
            return Err(self.invalid_argument_error());
        }
        if sig.params.len() > args.len() {
            return Err(self.invalid_argument_error());
        }
        for (value, expected) in args.iter().zip(sig.params.iter()) {
            if !value.matches_type(expected) {
                return Err(self.invalid_argument_error());
            }
        }
        Ok(())
    }

    /// Checks that the return value meets the wrapper specification.
    fn validate_return_value(&self, value: &FfiValue) -> Result<(), FfiError> {
        if !value.matches_type(&self.raw.signature.returns) {
            return Err(self.invalid_argument_error());
        }
        if self.spec.null_check && value.is_null_ptr() {
            return Err(self.null_return_error());
        }
        if let Some(contract) = self.spec.ownership.as_ref() {
            if value.is_null_ptr() && contract.nullability == FfiNullability::NonNull {
                return Err(self.ownership_violation_error(contract.success));
            }
        }
        Ok(())
    }

    /// Creates a diagnostic error for invalid arguments.
    fn invalid_argument_error(&self) -> FfiError {
        let mut extensions = JsonMap::new();
        let mut wrap_info = JsonMap::new();
        let expected_signature = serde_json::to_value(&self.raw.signature).unwrap_or(Value::Null);
        wrap_info.insert("expected_signature".into(), expected_signature);
        extensions.insert("ffi.wrap".into(), Value::Object(wrap_info));
        FfiError::new(
            FfiErrorKind::InvalidArgument,
            "FFI ラッパーの引数が期待値と一致しません",
        )
        .with_code(FFI_WRAP_INVALID_ARGUMENT_CODE)
        .with_extensions(extensions)
    }

    /// Creates a diagnostic error for a null return value.
    fn null_return_error(&self) -> FfiError {
        let mut extensions = JsonMap::new();
        let mut wrap_info = JsonMap::new();
        wrap_info.insert("symbol".into(), Value::String(self.raw.symbol.clone()));
        if let Some(contract) = self.spec.ownership.as_ref() {
            wrap_info.insert(
                "ownership".into(),
                Value::String(contract.success.as_str().into()),
            );
        }
        extensions.insert("ffi.wrap".into(), Value::Object(wrap_info));
        FfiError::new(FfiErrorKind::NullReturn, "FFI 呼び出しが NULL を返しました")
            .with_code(FFI_WRAP_NULL_RETURN_CODE)
            .with_extensions(extensions)
    }

    /// Creates a diagnostic error for violated ownership requirements.
    fn ownership_violation_error(&self, ownership: Ownership) -> FfiError {
        let mut audit_metadata = JsonMap::new();
        audit_metadata.insert(
            "ffi.wrapper.ownership".into(),
            Value::String(ownership.as_str().into()),
        );
        audit_metadata.insert(
            "ffi.wrapper.call_mode".into(),
            Value::String(FfiWrapCallMode::Wrapped.as_str().into()),
        );
        FfiError::new(
            FfiErrorKind::OwnershipViolation,
            "FFI 所有権前提が満たされていません",
        )
        .with_code(FFI_WRAP_OWNERSHIP_VIOLATION_CODE)
        .with_audit_metadata(audit_metadata)
    }
}

/// Builds an FFI wrapper.
///
/// # Examples
///
/// ```
/// use reml_runtime::ffi::dsl::{bind_library, fn_sig, wrap, FfiType, FfiWrapSpec};
///
/// let lib = bind_library("demo").expect("library");
/// let raw = lib
///     .bind_fn("noop", fn_sig(vec![], FfiType::Void, false))
///     .expect("bind");
/// let wrapped = wrap(
///     raw,
///     FfiWrapSpec {
///         name: "noop".into(),
///         null_check: false,
///         ownership: None,
///         error_map: None,
///     },
/// )
/// .expect("wrap");
/// let _ = wrapped;
/// ```
///
/// # Errors
///
/// Returns `Err` when `spec.name` is empty.
pub fn wrap(raw: FfiRawFn, spec: FfiWrapSpec) -> Result<FfiWrappedFn, FfiError> {
    if spec.name.trim().is_empty() {
        return Err(FfiError::new(
            FfiErrorKind::InvalidArgument,
            "ラッパー名が空のため生成できません",
        )
        .with_code(FFI_WRAP_INVALID_ARGUMENT_CODE));
    }
    validate_ownership_contract(&raw, &spec)?;
    Ok(FfiWrappedFn {
        raw,
        spec,
        ownership_contracts: Vec::new(),
    })
}

/// Builds a safe wrapper directly from the canonical MIR ownership contract.
pub fn wrap_with_mir_ownership(
    raw: FfiRawFn,
    spec: FfiWrapSpec,
    contracts: Vec<reml_mir::MirFfiOwnershipContract>,
) -> Result<FfiWrappedFn, FfiError> {
    if spec.name.trim().is_empty() {
        return Err(FfiError::new(
            FfiErrorKind::InvalidArgument,
            "ラッパー名が空のため生成できません",
        )
        .with_code(FFI_WRAP_INVALID_ARGUMENT_CODE));
    }
    validate_mir_ownership_contracts(&raw, &contracts)?;
    FfiWrappedFn {
        raw,
        spec,
        ownership_contracts: Vec::new(),
    }
    .with_mir_ownership_contracts(contracts)
}

fn validate_mir_ownership_contracts(
    raw: &FfiRawFn,
    contracts: &[reml_mir::MirFfiOwnershipContract],
) -> Result<(), FfiError> {
    let mut subjects = std::collections::BTreeSet::new();
    for contract in contracts {
        if contract.schema_version != "reml.ffi-ownership/1" {
            return Err(invalid_ownership_contract(
                "unsupported FFI ownership schema version",
            ));
        }
        if contract.buffer.is_some() {
            return Err(invalid_ownership_contract(
                "buffer length contracts require a static C call",
            ));
        }
        let key = match &contract.subject {
            reml_mir::MirFfiOwnershipSubject::Parameter { index, .. } => {
                if !raw
                    .signature
                    .params
                    .get(*index)
                    .is_some_and(FfiType::is_pointer)
                {
                    return Err(invalid_ownership_contract(
                        "ownership parameter subject is not a pointer",
                    ));
                }
                if !matches!(contract.mode.as_str(), "borrowed" | "transferred") {
                    return Err(invalid_ownership_contract(
                        "parameter ownership mode is unsupported",
                    ));
                }
                format!("parameter:{index}")
            }
            reml_mir::MirFfiOwnershipSubject::Return => {
                if !raw.signature.returns.is_pointer() || contract.mode != "owned" {
                    return Err(invalid_ownership_contract(
                        "return ownership requires an owned pointer",
                    ));
                }
                "return".to_string()
            }
        };
        if !subjects.insert(key) {
            return Err(invalid_ownership_contract("duplicate ownership subject"));
        }
        if matches!(contract.mode.as_str(), "owned" | "transferred")
            && (contract
                .allocator_domain
                .as_deref()
                .unwrap_or("")
                .is_empty()
                || contract
                    .destructor_symbol
                    .as_deref()
                    .unwrap_or("")
                    .is_empty())
        {
            return Err(invalid_ownership_contract(
                "owned/transferred contract requires allocator and destructor",
            ));
        }
    }
    Ok(())
}

fn validate_ownership_contract(raw: &FfiRawFn, spec: &FfiWrapSpec) -> Result<(), FfiError> {
    let returns_pointer = raw.signature.returns.is_pointer();
    let Some(contract) = spec.ownership.as_ref() else {
        if returns_pointer {
            return Err(invalid_ownership_contract(
                "pointer戻り値にはownership contractが必要です",
            ));
        }
        return Ok(());
    };
    if !returns_pointer {
        return Err(invalid_ownership_contract(
            "非pointer戻り値にownership contractは指定できません",
        ));
    }
    if spec.null_check && contract.nullability == FfiNullability::Nullable {
        return Err(invalid_ownership_contract(
            "null_checkとnullable ownership contractが矛盾しています",
        ));
    }
    match contract.success {
        Ownership::Borrowed => {
            if contract.allocation.is_some() {
                return Err(invalid_ownership_contract(
                    "borrowed結果にallocator/destructorは指定できません",
                ));
            }
        }
        Ownership::Owned | Ownership::Transferred => {
            let allocation = contract.allocation.as_ref().ok_or_else(|| {
                invalid_ownership_contract(
                    "owned/transferred結果にはallocator/destructorが必要です",
                )
            })?;
            if allocation.domain.trim().is_empty() || allocation.destructor.trim().is_empty() {
                return Err(invalid_ownership_contract(
                    "allocator domainとdestructor symbolは空にできません",
                ));
            }
        }
    }
    Ok(())
}

fn invalid_ownership_contract(message: &str) -> FfiError {
    FfiError::new(FfiErrorKind::OwnershipViolation, message)
        .with_code(FFI_WRAP_OWNERSHIP_VIOLATION_CODE)
}

/// Value passed to FFI.
///
/// Lists the value representations the runtime can validate.
///
/// # Examples
///
/// ```
/// use reml_runtime::ffi::dsl::FfiValue;
///
/// let value = FfiValue::I32(42);
/// let _ = value;
/// ```
#[derive(Debug, Clone)]
pub enum FfiValue {
    /// No value.
    Void,
    /// Boolean.
    Bool(bool),
    /// Signed 8-bit integer.
    I8(i8),
    /// Unsigned 8-bit integer.
    U8(u8),
    /// Signed 16-bit integer.
    I16(i16),
    /// Unsigned 16-bit integer.
    U16(u16),
    /// Signed 32-bit integer.
    I32(i32),
    /// Unsigned 32-bit integer.
    U32(u32),
    /// Signed 64-bit integer.
    I64(i64),
    /// Unsigned 64-bit integer.
    U64(u64),
    /// 32-bit floating-point number.
    F32(f32),
    /// 64-bit floating-point number.
    F64(f64),
    /// Mutable pointer value.
    Ptr(Option<usize>),
    /// Pointer value to const data.
    ConstPtr(Option<usize>),
    /// Reference to a struct value.
    Struct { name: String },
    /// Enum value.
    Enum { name: String, value: i64 },
    /// Function pointer value.
    FnPtr(usize),
}

impl FfiValue {
    /// Checks whether the value matches the specified FFI type.
    fn matches_type(&self, ty: &FfiType) -> bool {
        match (self, ty) {
            (FfiValue::Void, FfiType::Void) => true,
            (FfiValue::Bool(_), FfiType::Bool) => true,
            (FfiValue::I8(_), FfiType::I8) => true,
            (FfiValue::U8(_), FfiType::U8) => true,
            (FfiValue::I16(_), FfiType::I16) => true,
            (FfiValue::U16(_), FfiType::U16) => true,
            (FfiValue::I32(_), FfiType::I32) => true,
            (FfiValue::U32(_), FfiType::U32) => true,
            (FfiValue::I64(_), FfiType::I64) => true,
            (FfiValue::U64(_), FfiType::U64) => true,
            (FfiValue::F32(_), FfiType::F32) => true,
            (FfiValue::F64(_), FfiType::F64) => true,
            // This minimal implementation checks the pointer type without validating its pointee type.
            (FfiValue::Ptr(_), FfiType::Ptr(_)) => true,
            (FfiValue::ConstPtr(_), FfiType::ConstPtr(_)) => true,
            (FfiValue::Struct { name }, FfiType::Struct(def)) => {
                name.is_empty() || name == &def.name
            }
            (FfiValue::Enum { name, .. }, FfiType::Enum(def)) => {
                name.is_empty() || name == &def.name
            }
            (FfiValue::FnPtr(_), FfiType::Fn(_)) => true,
            _ => false,
        }
    }

    /// Checks whether the value represents a null pointer.
    fn is_null_ptr(&self) -> bool {
        match self {
            FfiValue::Ptr(Some(addr)) | FfiValue::ConstPtr(Some(addr)) => *addr == 0,
            FfiValue::Ptr(None) | FfiValue::ConstPtr(None) => true,
            _ => false,
        }
    }
}

impl FfiType {
    /// Checks whether the type is a pointer.
    fn is_pointer(&self) -> bool {
        matches!(self, FfiType::Ptr(_) | FfiType::ConstPtr(_))
    }
}

/// Executor for FFI calls.
///
/// Trait for supplying the FFI implementation for the execution environment.
///
/// # Examples
///
/// ```
/// use reml_runtime::ffi::dsl::{FfiCallExecutor, FfiError, FfiRawFn, FfiValue};
///
/// struct Noop;
///
/// impl FfiCallExecutor for Noop {
///     fn call(&self, _raw: &FfiRawFn, _args: &[FfiValue]) -> Result<FfiValue, FfiError> {
///         Ok(FfiValue::Void)
///     }
/// }
/// ```
pub trait FfiCallExecutor: Send + Sync {
    /// Invokes the low-level function.
    fn call(&self, raw: &FfiRawFn, args: &[FfiValue]) -> Result<FfiValue, FfiError>;
}

/// Registers the FFI call executor.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
/// use reml_runtime::ffi::dsl::{set_ffi_call_executor, FfiCallExecutor, FfiError, FfiRawFn, FfiValue};
///
/// struct Noop;
///
/// impl FfiCallExecutor for Noop {
///     fn call(&self, _raw: &FfiRawFn, _args: &[FfiValue]) -> Result<FfiValue, FfiError> {
///         Ok(FfiValue::Void)
///     }
/// }
///
/// let _ = set_ffi_call_executor(Arc::new(Noop));
/// ```
///
/// # Errors
///
/// Returns `Err` if an executor is already registered.
pub fn set_ffi_call_executor(executor: Arc<dyn FfiCallExecutor>) -> Result<(), FfiError> {
    FFI_CALL_EXECUTOR.set(executor).map_err(|_| {
        FfiError::new(
            FfiErrorKind::CallFailed,
            "FFI 呼び出しエンジンは既に登録されています",
        )
        .with_code(FFI_CALL_EXECUTOR_ALREADY_SET_CODE)
    })
}

/// FFI error kind.
///
/// Classifies possible failures in a low-level call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FfiErrorKind {
    LibraryNotFound,
    SymbolNotFound,
    InvalidSignature,
    InvalidArgument,
    NullReturn,
    OwnershipViolation,
    UnsupportedPlatform,
    CallFailed,
}

/// FFI error.
///
/// Reports an FFI failure with a diagnostic code and audit metadata.
///
/// # Examples
///
/// ```
/// use reml_runtime::ffi::dsl::{FfiError, FfiErrorKind};
///
/// let err = FfiError::new(FfiErrorKind::CallFailed, "FFI failed");
/// assert_eq!(err.diagnostic_code(), None);
/// ```
#[derive(Debug, Clone)]
pub struct FfiError {
    /// Error kind.
    pub kind: FfiErrorKind,
    /// Error message.
    pub message: String,
    /// Library path being resolved.
    pub library_path: Option<Box<PathBuf>>,
    /// Symbol name being resolved.
    pub symbol_name: Option<Box<str>>,
    /// Diagnostic code.
    pub diagnostic_code: Option<&'static str>,
    /// Severity.
    pub severity: DiagnosticSeverity,
    /// Diagnostic extensions.
    pub extensions: JsonMap<String, Value>,
    /// Audit metadata.
    pub audit_metadata: JsonMap<String, Value>,
}

impl FfiError {
    /// Builds an error from its kind and message.
    pub fn new(kind: FfiErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            library_path: None,
            symbol_name: None,
            diagnostic_code: None,
            severity: DiagnosticSeverity::Error,
            extensions: JsonMap::new(),
            audit_metadata: JsonMap::new(),
        }
    }

    /// Associates a library path with the error.
    pub fn with_library_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.library_path = Some(Box::new(path.into()));
        self
    }

    /// Associates a symbol name with the error.
    pub fn with_symbol_name(mut self, symbol: impl Into<String>) -> Self {
        self.symbol_name = Some(symbol.into().into_boxed_str());
        self
    }

    /// Sets the diagnostic code.
    ///
    /// # Notes
    ///
    /// - The code must be a static string.
    pub fn with_code(mut self, code: &'static str) -> Self {
        self.diagnostic_code = Some(code);
        self
    }

    /// Sets diagnostic extensions.
    ///
    /// # Notes
    ///
    /// - Stores machine-readable details in `extensions`.
    pub fn with_extensions(mut self, extensions: JsonMap<String, Value>) -> Self {
        self.extensions = extensions;
        self
    }

    /// Sets audit metadata.
    ///
    /// # Notes
    ///
    /// - Supplies additional context for the `AuditEnvelope`.
    pub fn with_audit_metadata(mut self, audit_metadata: JsonMap<String, Value>) -> Self {
        self.audit_metadata = audit_metadata;
        self
    }

    /// Returns the diagnostic code.
    pub fn diagnostic_code(&self) -> Option<&'static str> {
        self.diagnostic_code
    }

    /// Converts the error to a guard diagnostic.
    ///
    /// # Notes
    ///
    /// - Uses the `ffi` domain.
    pub fn into_guard_diagnostic(self) -> GuardDiagnostic {
        GuardDiagnostic {
            code: self.diagnostic_code.unwrap_or("ffi.error"),
            domain: FFI_DIAGNOSTIC_DOMAIN,
            severity: self.severity,
            message: self.message,
            notes: Vec::new(),
            extensions: self.extensions,
            audit_metadata: self.audit_metadata,
        }
    }
}

impl fmt::Display for FfiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for FfiError {}

/// Inserts `ffi.wrapper` audit metadata.
///
/// # Examples
///
/// ```
/// use reml_runtime::audit::AuditEnvelope;
/// use reml_runtime::ffi::dsl::{insert_wrapper_audit_metadata, FfiWrapCallMode, FfiWrapSpec};
///
/// let mut envelope = AuditEnvelope::new();
/// let spec = FfiWrapSpec {
///     name: "ffi.wrap".into(),
///     null_check: false,
///     ownership: None,
///     error_map: None,
/// };
/// insert_wrapper_audit_metadata(&mut envelope, &spec, FfiWrapCallMode::Wrapped);
/// ```
pub fn insert_wrapper_audit_metadata(
    envelope: &mut AuditEnvelope,
    spec: &FfiWrapSpec,
    call_mode: FfiWrapCallMode,
) {
    let mut wrapper = JsonMap::new();
    wrapper.insert("name".into(), Value::String(spec.name.clone()));
    wrapper.insert("null_check".into(), Value::Bool(spec.null_check));
    if let Some(contract) = spec.ownership.as_ref() {
        wrapper.insert(
            "ownership".into(),
            Value::String(contract.success.as_str().into()),
        );
        wrapper.insert(
            "nullability".into(),
            Value::String(
                match contract.nullability {
                    FfiNullability::Nullable => "nullable",
                    FfiNullability::NonNull => "non-null",
                }
                .into(),
            ),
        );
        if let Some(allocation) = contract.allocation.as_ref() {
            wrapper.insert(
                "allocator_domain".into(),
                Value::String(allocation.domain.clone()),
            );
            wrapper.insert(
                "destructor".into(),
                Value::String(allocation.destructor.clone()),
            );
        }
    }
    if let Some(error_map) = &spec.error_map {
        wrapper.insert("error_map".into(), Value::String(error_map.clone()));
    }
    wrapper.insert("call_mode".into(), Value::String(call_mode.as_str().into()));
    envelope
        .metadata
        .insert("ffi.wrapper".into(), Value::Object(wrapper));
}

/// Sets the `wrapper` field of `ffi.call`.
///
/// # Examples
///
/// ```
/// use reml_runtime::audit::AuditEnvelope;
/// use reml_runtime::ffi::dsl::mark_call_wrapper;
///
/// let mut envelope = AuditEnvelope::new();
/// mark_call_wrapper(&mut envelope);
/// ```
pub fn mark_call_wrapper(envelope: &mut AuditEnvelope) {
    let wrapper = Value::String("ffi.wrap".into());
    match envelope.metadata.get_mut("ffi") {
        Some(Value::Object(obj)) => {
            obj.insert("wrapper".into(), wrapper);
        }
        _ => {
            let mut obj = JsonMap::new();
            obj.insert("wrapper".into(), wrapper);
            envelope.metadata.insert("ffi".into(), Value::Object(obj));
        }
    }
}

/// Audit metadata for `ffi.call`.
///
/// Collects the data passed to `insert_call_audit_metadata`.
pub struct FfiCallAuditInfo<'a> {
    /// Library name.
    pub library: &'a str,
    /// Symbol name.
    pub symbol: &'a str,
    /// Effect flags.
    pub effect_flags: &'a [&'a str],
    /// Call result status.
    pub status: &'a str,
    /// Wrapper name.
    pub wrapper: Option<&'a str>,
    /// Caller information.
    pub call_site: Option<&'a str>,
    /// Capability ID.
    pub capability: Option<&'a str>,
    /// Capability Stage.
    pub capability_stage: Option<&'a str>,
    /// Latency.
    pub latency_ns: Option<u64>,
}

/// Inserts `ffi.call` audit metadata.
///
/// # Examples
///
/// ```
/// use reml_runtime::audit::AuditEnvelope;
/// use reml_runtime::ffi::dsl::{insert_call_audit_metadata, FfiCallAuditInfo};
///
/// let mut envelope = AuditEnvelope::new();
/// let info = FfiCallAuditInfo {
///     library: "demo",
///     symbol: "noop",
///     effect_flags: &[],
///     status: "success",
///     wrapper: None,
///     call_site: None,
///     capability: None,
///     capability_stage: None,
///     latency_ns: None,
/// };
/// insert_call_audit_metadata(&mut envelope, &info);
/// ```
pub fn insert_call_audit_metadata(envelope: &mut AuditEnvelope, info: &FfiCallAuditInfo<'_>) {
    let mut effect_flags = info
        .effect_flags
        .iter()
        .map(|flag| Value::String((*flag).to_string()))
        .collect::<Vec<_>>();
    effect_flags.sort_by(|a, b| a.as_str().cmp(&b.as_str()));
    let mut obj = JsonMap::new();
    obj.insert("event".into(), Value::String("ffi.call".into()));
    obj.insert("library".into(), Value::String(info.library.to_string()));
    obj.insert("symbol".into(), Value::String(info.symbol.to_string()));
    if let Some(call_site) = info.call_site {
        obj.insert("call_site".into(), Value::String(call_site.to_string()));
    }
    obj.insert("effect_flags".into(), Value::Array(effect_flags));
    if let Some(latency) = info.latency_ns {
        obj.insert(
            "latency_ns".into(),
            Value::Number(serde_json::Number::from(latency)),
        );
    }
    obj.insert("status".into(), Value::String(info.status.to_string()));
    if let Some(capability) = info.capability {
        obj.insert("capability".into(), Value::String(capability.to_string()));
    }
    if let Some(stage) = info.capability_stage {
        obj.insert("capability_stage".into(), Value::String(stage.to_string()));
    }
    if let Some(wrapper) = info.wrapper {
        obj.insert("wrapper".into(), Value::String(wrapper.to_string()));
    }
    envelope.metadata.insert("ffi".into(), Value::Object(obj));
}

#[cfg(test)]
mod tests {
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    use crate::audit::AuditEnvelope;

    use super::{
        bind_library, fn_sig, insert_wrapper_audit_metadata, set_ffi_call_executor, wrap,
        wrap_with_mir_ownership, CallbackTransfer, FailureTransfer, FfiAllocationContract,
        FfiCallExecutor, FfiCallSpec, FfiError, FfiErrorKind, FfiManagedArg, FfiManagedResult,
        FfiNullability, FfiOwnershipContract, FfiRawFn, FfiType, FfiValue, FfiWrapCallMode,
        FfiWrapSpec, Ownership, PublicFfiWrapSpec, FFI_WRAP_OWNERSHIP_VIOLATION_CODE,
    };
    use serde_json::Value;

    struct NoopExecutor;

    impl FfiCallExecutor for NoopExecutor {
        fn call(&self, _raw: &FfiRawFn, _args: &[FfiValue]) -> Result<FfiValue, FfiError> {
            Ok(FfiValue::Void)
        }
    }

    #[test]
    fn ffi_call_spec_from_mir_json_variadic_and_types() {
        let payload = r#"
{
  "functions": [
    {
      "name": "@main",
      "ffi_calls": [
        {
          "name": "printf",
          "calling_conv": "ccc",
          "args": ["i32", "&write i64", "[u8]", "string", "()"],
          "return": "i32",
          "variadic": true
        }
      ]
    }
  ]
}
"#;
        let json: Value = serde_json::from_str(payload).expect("MIR JSON を parse できること");
        let call = json["functions"][0]["ffi_calls"][0].clone();
        let spec: FfiCallSpec = serde_json::from_value(call).expect("FfiCallSpec に変換できること");
        let sig = spec.to_signature().expect("FfiFnSig へ変換できること");
        assert!(sig.variadic, "variadic が維持されること");
        assert_eq!(
            sig.params,
            vec![
                FfiType::I32,
                FfiType::Ptr(Box::new(FfiType::I64)),
                FfiType::Ptr(Box::new(FfiType::U8)),
                FfiType::ConstPtr(Box::new(FfiType::U8)),
                FfiType::Void,
            ]
        );
        assert_eq!(*sig.returns, FfiType::I32);
    }

    #[test]
    fn dsl_bind_wrap_and_call_succeeds() {
        let lib = bind_library("demo").expect("library should bind");
        let raw = lib
            .bind_fn(
                "sum",
                fn_sig(vec![FfiType::I32, FfiType::I32], FfiType::I32, false),
            )
            .expect("symbol should bind")
            .with_call_handler(Arc::new(|args| match args {
                [FfiValue::I32(a), FfiValue::I32(b)] => Ok(FfiValue::I32(a + b)),
                _ => Ok(FfiValue::I32(0)),
            }));
        let wrapped = wrap(
            raw,
            FfiWrapSpec {
                name: "sum".to_string(),
                null_check: false,
                ownership: None,
                error_map: None,
            },
        )
        .expect("wrap should succeed");
        let value = wrapped
            .call(vec![FfiValue::I32(40), FfiValue::I32(2)])
            .expect("wrapped call should succeed");
        match value {
            FfiValue::I32(v) => assert_eq!(v, 42),
            _ => panic!("unexpected value"),
        }
    }

    #[test]
    fn ffi_descriptor_graph_and_library_owner_are_shared() {
        let callback = fn_sig(
            vec![FfiType::ConstPtr(Box::new(FfiType::U8))],
            FfiType::I32,
            false,
        );
        let signature = fn_sig(
            vec![
                FfiType::Ptr(Box::new(FfiType::I64)),
                FfiType::Fn(Box::new(callback.clone())),
            ],
            FfiType::ConstPtr(Box::new(FfiType::U8)),
            false,
        );
        let library = bind_library("descriptor-owner").expect("library should bind");
        assert_eq!(library.handle.owner_count(), 1);
        let raw = library
            .bind_fn("nested", signature.clone())
            .expect("symbol should bind");
        assert_eq!(library.handle.owner_count(), 2);
        drop(library);
        assert_eq!(raw.library.owner_count(), 1);
        assert_eq!(raw.signature(), &signature);
        assert_eq!(
            raw.signature().params[1],
            FfiType::Fn(Box::new(callback)),
            "FfiFnSig clone must preserve its recursive FfiType graph"
        );
    }

    #[test]
    fn public_wrap_spec_projects_ownership_mode_to_the_full_contract() {
        let public = PublicFfiWrapSpec {
            name: "borrowed".into(),
            null_check: true,
            ownership_mode: Some(Ownership::Borrowed),
            error_map: Some("ffi.error".into()),
        };
        let strengthened = public.strengthen(None).expect("borrowed default contract");
        assert_eq!(strengthened.name, "borrowed");
        assert_eq!(strengthened.error_map.as_deref(), Some("ffi.error"));
        let contract = strengthened.ownership.expect("strengthened contract");
        assert_eq!(contract.success, Ownership::Borrowed);
        assert_eq!(contract.nullability, FfiNullability::NonNull);

        let owned = PublicFfiWrapSpec {
            name: "owned".into(),
            null_check: true,
            ownership_mode: Some(Ownership::Owned),
            error_map: None,
        };
        assert!(owned.clone().strengthen(None).is_err());
        let mut mismatch = owned_result_contract();
        mismatch.success = Ownership::Transferred;
        assert!(owned.strengthen(Some(mismatch)).is_err());
    }

    #[test]
    fn wrapped_function_clone_retains_library_owner_and_failure_releases_it() {
        let library = bind_library("wrapped-owner").expect("library");
        assert_eq!(library.handle.owner_count(), 1);
        let raw = library
            .bind_fn("noop", fn_sig(vec![], FfiType::Void, false))
            .expect("bind");
        assert_eq!(raw.library_owner_count(), 2);
        let wrapped = wrap(
            raw,
            FfiWrapSpec {
                name: "noop".into(),
                null_check: false,
                ownership: None,
                error_map: None,
            },
        )
        .expect("wrap");
        let cloned = wrapped.clone();
        assert_eq!(wrapped.raw.library_owner_count(), 3);
        drop(library);
        assert_eq!(wrapped.raw.library_owner_count(), 2);
        drop(cloned);
        assert_eq!(wrapped.raw.library_owner_count(), 1);

        let library = bind_library("failed-owner").expect("library");
        let raw = library
            .bind_fn(
                "pointer",
                fn_sig(vec![], FfiType::Ptr(Box::new(FfiType::U8)), false),
            )
            .expect("bind");
        assert_eq!(library.handle.owner_count(), 2);
        let failed = wrap(
            raw,
            FfiWrapSpec {
                name: "pointer".into(),
                null_check: true,
                ownership: None,
                error_map: None,
            },
        );
        assert!(failed.is_err());
        assert_eq!(library.handle.owner_count(), 1);
    }

    #[test]
    fn ffi_error_preserves_public_context_and_private_diagnostic_projection() {
        let error = FfiError::new(FfiErrorKind::SymbolNotFound, "missing")
            .with_library_path("/tmp/libmissing.dylib")
            .with_symbol_name("missing_symbol")
            .with_code("ffi.symbol.not_found");
        assert_eq!(
            error
                .library_path
                .as_deref()
                .map(std::path::PathBuf::as_path),
            Some(std::path::Path::new("/tmp/libmissing.dylib"))
        );
        assert_eq!(error.symbol_name.as_deref(), Some("missing_symbol"));
        assert_eq!(error.diagnostic_code(), Some("ffi.symbol.not_found"));
    }

    fn owned_result_contract() -> FfiOwnershipContract {
        FfiOwnershipContract {
            success: Ownership::Owned,
            allocation: Some(FfiAllocationContract {
                domain: "demo".into(),
                destructor: "demo_release".into(),
            }),
            nullability: FfiNullability::NonNull,
            error: FailureTransfer::NoValue,
            callback: CallbackTransfer::NotApplicable,
        }
    }

    #[test]
    fn pointer_wrapper_requires_complete_ownership_contract() {
        let lib = bind_library("ownership").expect("library should bind");
        let pointer_type = FfiType::Ptr(Box::new(FfiType::U8));
        let raw = lib
            .bind_fn("allocate", fn_sig(vec![], pointer_type.clone(), false))
            .expect("symbol should bind");
        let missing = wrap(
            raw.clone(),
            FfiWrapSpec {
                name: "allocate".into(),
                null_check: true,
                ownership: None,
                error_map: None,
            },
        )
        .expect_err("pointer result without ownership contract must fail");
        assert_eq!(
            missing.diagnostic_code(),
            Some(FFI_WRAP_OWNERSHIP_VIOLATION_CODE)
        );

        let mut incomplete = owned_result_contract();
        incomplete.allocation = None;
        let missing_release = wrap(
            raw,
            FfiWrapSpec {
                name: "allocate".into(),
                null_check: true,
                ownership: Some(incomplete),
                error_map: None,
            },
        )
        .expect_err("owned result without allocator/destructor must fail");
        assert_eq!(
            missing_release.diagnostic_code(),
            Some(FFI_WRAP_OWNERSHIP_VIOLATION_CODE)
        );
    }

    #[test]
    fn pointer_wrapper_distinguishes_nullable_borrow_from_owned_result() {
        let lib = bind_library("ownership-success").expect("library should bind");
        let pointer_type = FfiType::Ptr(Box::new(FfiType::U8));
        let owned = lib
            .bind_fn("allocate", fn_sig(vec![], pointer_type.clone(), false))
            .expect("symbol should bind")
            .with_call_handler(Arc::new(|_| Ok(FfiValue::Ptr(Some(0x1000)))));
        let owned = wrap(
            owned,
            FfiWrapSpec {
                name: "allocate".into(),
                null_check: true,
                ownership: Some(owned_result_contract()),
                error_map: None,
            },
        )
        .expect("complete owned contract should register");
        assert!(matches!(
            owned.call(vec![]),
            Ok(FfiValue::Ptr(Some(0x1000)))
        ));

        let borrowed = lib
            .bind_fn("optional", fn_sig(vec![], pointer_type, false))
            .expect("symbol should bind")
            .with_call_handler(Arc::new(|_| Ok(FfiValue::Ptr(None))));
        let borrowed = wrap(
            borrowed,
            FfiWrapSpec {
                name: "optional".into(),
                null_check: false,
                ownership: Some(FfiOwnershipContract {
                    success: Ownership::Borrowed,
                    allocation: None,
                    nullability: FfiNullability::Nullable,
                    error: FailureTransfer::NoValue,
                    callback: CallbackTransfer::NotApplicable,
                }),
                error_map: None,
            },
        )
        .expect("nullable borrowed contract should register");
        assert!(matches!(borrowed.call(vec![]), Ok(FfiValue::Ptr(None))));
    }

    #[test]
    fn failure_transfer_fixture_balances_producer_allocation() {
        let allocations = Arc::new(AtomicUsize::new(0));
        let releases = Arc::new(AtomicUsize::new(0));
        let handler_allocations = Arc::clone(&allocations);
        let handler_releases = Arc::clone(&releases);
        let raw = bind_library("ownership-error")
            .expect("library should bind")
            .bind_fn(
                "allocate_then_fail",
                fn_sig(vec![], FfiType::Ptr(Box::new(FfiType::U8)), false),
            )
            .expect("symbol should bind")
            .with_call_handler(Arc::new(move |_| {
                handler_allocations.fetch_add(1, Ordering::SeqCst);
                handler_releases.fetch_add(1, Ordering::SeqCst);
                Err(FfiError::new(
                    super::FfiErrorKind::CallFailed,
                    "producer released temporary allocation",
                ))
            }));
        let mut contract = owned_result_contract();
        contract.error = FailureTransfer::ReleasedByProducer;
        let wrapped = wrap(
            raw,
            FfiWrapSpec {
                name: "allocate_then_fail".into(),
                null_check: true,
                ownership: Some(contract),
                error_map: None,
            },
        )
        .expect("explicit failure transfer should register");

        assert!(wrapped.call(vec![]).is_err());
        assert_eq!(allocations.load(Ordering::SeqCst), 1);
        assert_eq!(releases.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn wrapper_and_call_audit_metadata_are_recorded() {
        let lib = bind_library("demo").expect("library should bind");
        let raw = lib
            .bind_fn("answer", fn_sig(vec![], FfiType::I32, false))
            .expect("symbol should bind")
            .with_call_handler(Arc::new(|_| Ok(FfiValue::I32(42))));
        let wrapped = wrap(
            raw,
            FfiWrapSpec {
                name: "ffi.wrap.answer".to_string(),
                null_check: false,
                ownership: None,
                error_map: None,
            },
        )
        .expect("wrap should succeed");
        let mut envelope = AuditEnvelope::new();
        insert_wrapper_audit_metadata(
            &mut envelope,
            &FfiWrapSpec {
                name: "ffi.wrap.answer".to_string(),
                null_check: false,
                ownership: None,
                error_map: None,
            },
            FfiWrapCallMode::Wrapped,
        );
        let _ = wrapped
            .call_with_audit(vec![], &mut envelope, &["ffi", "unsafe"])
            .expect("call should succeed");
        let ffi = envelope
            .metadata
            .get("ffi")
            .and_then(|v| v.as_object())
            .expect("ffi metadata should exist");
        assert_eq!(ffi.get("event").and_then(|v| v.as_str()), Some("ffi.call"));
        assert_eq!(
            ffi.get("wrapper").and_then(|v| v.as_str()),
            Some("ffi.wrap")
        );
        let wrapper = envelope
            .metadata
            .get("ffi.wrapper")
            .and_then(|v| v.as_object())
            .expect("ffi.wrapper metadata should exist");
        assert_eq!(
            wrapper.get("call_mode").and_then(|v| v.as_str()),
            Some("wrapped")
        );
    }

    #[test]
    fn set_executor_twice_returns_already_set() {
        let _ = set_ffi_call_executor(Arc::new(NoopExecutor));
        let err = set_ffi_call_executor(Arc::new(NoopExecutor))
            .expect_err("second registration should fail");
        assert_eq!(err.diagnostic_code(), Some("ffi.call.executor_already_set"));
    }

    fn mir_ownership_contract(
        subject: reml_mir::MirFfiOwnershipSubject,
        mode: &str,
    ) -> reml_mir::MirFfiOwnershipContract {
        let releases = matches!(mode, "owned" | "transferred");
        reml_mir::MirFfiOwnershipContract {
            schema_version: "reml.ffi-ownership/1".into(),
            extern_name: "fixture".into(),
            subject,
            mode: mode.into(),
            lifetime: (mode == "borrowed").then(|| "call".into()),
            mutability: Some("mut".into()),
            nullable: false,
            buffer: None,
            allocator_domain: releases.then(|| "fixture".into()),
            destructor_symbol: releases.then(|| "fixture_free".into()),
        }
    }

    fn pointer_wrapper(
        name: &str,
        params: Vec<FfiType>,
        returns: FfiType,
        handler: super::FfiCallHandler,
        contracts: Vec<reml_mir::MirFfiOwnershipContract>,
    ) -> super::FfiWrappedFn {
        let raw = bind_library("fixture")
            .expect("library")
            .bind_fn(name, fn_sig(params, returns, false))
            .expect("bind")
            .with_call_handler(handler);
        wrap_with_mir_ownership(
            raw,
            FfiWrapSpec {
                name: name.into(),
                null_check: true,
                ownership: None,
                error_map: None,
            },
            contracts,
        )
        .expect("canonical ownership wrapper")
    }

    #[test]
    fn canonical_ownership_enforces_borrow_transfer_release_and_raii() {
        let frees = Arc::new(AtomicUsize::new(0));
        let producer = pointer_wrapper(
            "fixture_alloc",
            Vec::new(),
            FfiType::Ptr(Box::new(FfiType::I32)),
            Arc::new(|_| Ok(FfiValue::Ptr(Some(0x1000)))),
            vec![mir_ownership_contract(
                reml_mir::MirFfiOwnershipSubject::Return,
                "owned",
            )],
        );
        let free_counter = Arc::clone(&frees);
        let resolver = move |domain: &str, destructor: &str| {
            (domain == "fixture" && destructor == "fixture_free").then(|| {
                let free_counter = Arc::clone(&free_counter);
                Arc::new(move |_| {
                    free_counter.fetch_add(1, Ordering::SeqCst);
                }) as super::FfiDestructor
            })
        };
        let FfiManagedResult::OwnedPointer(pointer) = producer
            .call_managed(Vec::new(), resolver)
            .expect("owned return")
        else {
            panic!("managed pointer expected");
        };

        let borrowed = pointer_wrapper(
            "fixture_borrow",
            vec![FfiType::Ptr(Box::new(FfiType::I32))],
            FfiType::Void,
            Arc::new(|_| Ok(FfiValue::Void)),
            vec![mir_ownership_contract(
                reml_mir::MirFfiOwnershipSubject::Parameter {
                    index: 0,
                    name: "value".into(),
                },
                "borrowed",
            )],
        );
        borrowed
            .call_managed(vec![FfiManagedArg::Pointer(pointer.clone())], |_, _| None)
            .expect("borrowed call");
        pointer.borrow_value().expect("borrow preserves owner");
        assert!(pointer.release("wrong", "fixture_free").is_err());
        pointer
            .release("fixture", "fixture_free")
            .expect("matching release");
        assert!(pointer.release("fixture", "fixture_free").is_err());
        assert_eq!(frees.load(Ordering::SeqCst), 1);

        let free_counter = Arc::clone(&frees);
        let FfiManagedResult::OwnedPointer(transferred_pointer) = producer
            .call_managed(Vec::new(), move |_, _| {
                let free_counter = Arc::clone(&free_counter);
                Some(Arc::new(move |_| {
                    free_counter.fetch_add(1, Ordering::SeqCst);
                }))
            })
            .expect("second owned return")
        else {
            panic!("managed pointer expected");
        };
        let foreign_frees = Arc::new(AtomicUsize::new(0));
        let foreign_counter = Arc::clone(&foreign_frees);
        let transferred = pointer_wrapper(
            "fixture_take",
            vec![FfiType::Ptr(Box::new(FfiType::I32))],
            FfiType::Void,
            Arc::new(move |_| {
                foreign_counter.fetch_add(1, Ordering::SeqCst);
                Ok(FfiValue::Void)
            }),
            vec![mir_ownership_contract(
                reml_mir::MirFfiOwnershipSubject::Parameter {
                    index: 0,
                    name: "value".into(),
                },
                "transferred",
            )],
        );
        transferred
            .call_managed(
                vec![FfiManagedArg::Pointer(transferred_pointer.clone())],
                |_, _| None,
            )
            .expect("transfer call");
        assert!(transferred_pointer.borrow_value().is_err());
        assert!(transferred_pointer
            .release("fixture", "fixture_free")
            .is_err());
        drop(transferred_pointer);
        assert_eq!(foreign_frees.load(Ordering::SeqCst), 1);
        assert_eq!(frees.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn managed_pointer_concurrent_release_runs_destructor_once() {
        let frees = Arc::new(AtomicUsize::new(0));
        let pointer = super::FfiManagedPointer::new(
            0x2000,
            FfiAllocationContract {
                domain: "fixture".into(),
                destructor: "fixture_free".into(),
            },
            {
                let frees = Arc::clone(&frees);
                Arc::new(move |_| {
                    frees.fetch_add(1, Ordering::SeqCst);
                })
            },
        );
        let threads = (0..32)
            .map(|_| {
                let pointer = pointer.clone();
                std::thread::spawn(move || pointer.release("fixture", "fixture_free").is_ok())
            })
            .collect::<Vec<_>>();
        let successes = threads
            .into_iter()
            .map(|thread| thread.join().expect("release thread"))
            .filter(|success| *success)
            .count();
        assert_eq!(successes, 1);
        assert_eq!(frees.load(Ordering::SeqCst), 1);
    }
}
