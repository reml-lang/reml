//! Scalar types used by native `extern "C"` signatures.

use reml_analysis_model::fixed_integer_semantics::FixedIntegerType;
use serde::{Deserialize, Serialize};

pub const C_FUNCTION_POINTER: &str = "std.interop.c.function.FnPtr";
pub const C_CALLBACK_HANDLE: &str = "std.interop.c.function.CallbackHandle";
pub const C_CALLBACK_BIND: &str = "std.interop.c.function.bind_fn_ptr";
pub const C_CALLBACK_FREE: &str = "std.interop.c.function.free_callback";
pub const RETAINED_CALLBACK_LIFETIME: &str = "registration";

pub const C_TYPES_NAMESPACE: &str = "std.interop.c.types";
pub const C_SIZE_T: &str = "std.interop.c.types.size_t";
pub const C_PTRDIFF_T: &str = "std.interop.c.types.ptrdiff_t";

/// C の固定幅型名と、同一の型を表す正準 MIR トークン。
pub const C_SCALAR_ALIASES: &[(&str, &str)] = &[
    ("int8_t", "Int8"),
    ("int16_t", "Int16"),
    ("int32_t", "Int32"),
    ("int64_t", "Int64"),
    ("uint8_t", "UInt8"),
    ("uint16_t", "UInt16"),
    ("uint32_t", "UInt32"),
    ("uint64_t", "UInt64"),
    ("c_float", "Float32"),
    ("c_double", "Float64"),
];

/// The default C integer representations declared by the target toolchain.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CIntegerDataModel {
    pub pointer_bits: u16,
    long_bits: u16,
    plain_char_signed: bool,
}

impl CIntegerDataModel {
    pub fn native() -> Option<Self> {
        let target = match (std::env::consts::OS, std::env::consts::ARCH) {
            ("macos", "aarch64") => "arm64-apple-darwin",
            ("macos", "x86_64") => "x86_64-apple-darwin",
            ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
            ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
            ("windows", "x86_64") => "x86_64-pc-windows-msvc",
            _ => return None,
        };
        Self::for_target(target)
    }

    /// Selects targets whose default C integer types were checked against Clang.
    pub fn for_target(target: &str) -> Option<Self> {
        let (pointer_bits, long_bits, plain_char_signed) = match target {
            "arm64-apple-darwin" | "x86_64-apple-darwin" | "x86_64-unknown-linux-gnu" => {
                (64, 64, true)
            }
            "aarch64-unknown-linux-gnu" => (64, 64, false),
            "x86_64-pc-windows-gnu" | "x86_64-pc-windows-msvc" => (64, 32, true),
            "wasm32-unknown-unknown" | "wasm32-unknown-wasip2" => (32, 32, true),
            _ => return None,
        };
        Some(Self {
            pointer_bits,
            long_bits,
            plain_char_signed,
        })
    }

    pub fn integer(self, ty: CIntegerType) -> FixedIntegerType {
        use CIntegerType::*;

        let bits = match ty {
            Char | SignedChar | UnsignedChar => 8,
            Short | UnsignedShort => 16,
            Int | UnsignedInt => 32,
            Long | UnsignedLong => self.long_bits,
            LongLong | UnsignedLongLong => 64,
            Size | PtrDiff => self.pointer_bits,
        };
        let signed = match ty {
            Char => self.plain_char_signed,
            UnsignedChar | UnsignedShort | UnsignedInt | UnsignedLong | UnsignedLongLong | Size => {
                false
            }
            _ => true,
        };
        FixedIntegerType { signed, bits }
    }
}

macro_rules! c_integer_types {
    ($($variant:ident => ($source:literal, $token:tt, $c_name:literal)),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
        #[serde(rename_all = "snake_case")]
        pub enum CIntegerType {
            $($variant),+
        }

        impl CIntegerType {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub const fn source_name(self) -> &'static str {
                match self { $(Self::$variant => $source),+ }
            }

            pub const fn mir_token(self) -> &'static str {
                match self { $(Self::$variant => $token),+ }
            }

            pub const fn c_name(self) -> &'static str {
                match self { $(Self::$variant => $c_name),+ }
            }

            pub fn from_mir_token(token: &str) -> Option<Self> {
                match token { $($token => Some(Self::$variant),)+ _ => None }
            }
        }
    };
}

c_integer_types! {
    Char => ("c_char", "std.interop.c.types.c_char", "char"),
    SignedChar => ("c_schar", "std.interop.c.types.c_schar", "signed char"),
    UnsignedChar => ("c_uchar", "std.interop.c.types.c_uchar", "unsigned char"),
    Short => ("c_short", "std.interop.c.types.c_short", "short"),
    UnsignedShort => ("c_ushort", "std.interop.c.types.c_ushort", "unsigned short"),
    Int => ("c_int", "std.interop.c.types.c_int", "int"),
    UnsignedInt => ("c_uint", "std.interop.c.types.c_uint", "unsigned int"),
    Long => ("c_long", "std.interop.c.types.c_long", "long"),
    UnsignedLong => ("c_ulong", "std.interop.c.types.c_ulong", "unsigned long"),
    LongLong => ("c_longlong", "std.interop.c.types.c_longlong", "long long"),
    UnsignedLongLong => ("c_ulonglong", "std.interop.c.types.c_ulonglong", "unsigned long long"),
    Size => ("size_t", C_SIZE_T, "size_t"),
    PtrDiff => ("ptrdiff_t", C_PTRDIFF_T, "ptrdiff_t"),
}

pub fn c_type_mir_token(path: &str) -> Option<&'static str> {
    let (namespace, leaf) = path.rsplit_once('.')?;
    if namespace != C_TYPES_NAMESPACE {
        return None;
    }
    C_SCALAR_ALIASES
        .iter()
        .find_map(|&(name, target)| (name == leaf).then_some(target))
        .or_else(|| CIntegerType::from_mir_token(path).map(CIntegerType::mir_token))
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CScalarType {
    Integer(FixedIntegerType),
    Bool,
    Float32,
    Float64,
}

impl CScalarType {
    /// Scalar tag for an `FfiType` descriptor. Tag 0 is reserved for `void`.
    pub fn ffi_descriptor_tag(self) -> Option<u8> {
        match self {
            Self::Bool => Some(1),
            Self::Float32 => Some(10),
            Self::Float64 => Some(11),
            Self::Integer(integer) => {
                let signed_tag = match integer.bits {
                    8 => 2,
                    16 => 4,
                    32 => 6,
                    64 => 8,
                    _ => return None,
                };
                Some(signed_tag + u8::from(!integer.signed))
            }
        }
    }

    pub fn from_ffi_descriptor_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Bool),
            2..=9 => Some(Self::Integer(FixedIntegerType {
                signed: tag.is_multiple_of(2),
                bits: 8_u16 << ((tag - 2) / 2),
            })),
            10 => Some(Self::Float32),
            11 => Some(Self::Float64),
            _ => None,
        }
    }

    pub fn from_type_token(token: &str) -> Option<Self> {
        match token.trim() {
            "Bool" | "bool" => Some(Self::Bool),
            "Float32" | "f32" => Some(Self::Float32),
            "Float" | "Float64" | "f64" => Some(Self::Float64),
            _ => FixedIntegerType::from_type_token(token).map(Self::Integer),
        }
    }

    pub fn byte_size(self) -> u64 {
        match self {
            Self::Integer(integer) => u64::from(integer.bits / 8),
            Self::Bool => 1,
            Self::Float32 => 4,
            Self::Float64 => 8,
        }
    }
}

/// Source carriers selected for the initial C variadic call boundary.
pub fn c_variadic_scalar(token: &str) -> Option<CScalarType> {
    CScalarType::from_type_token(token).or_else(|| {
        let model = CIntegerDataModel::for_target("arm64-apple-darwin")?;
        CIntegerType::from_mir_token(token).map(|ty| CScalarType::Integer(model.integer(ty)))
    })
}

pub fn c_variadic_argument_supported(token: &str) -> bool {
    c_variadic_scalar(token).is_some() || token == reml_api_ids::C_STR_VIEW_TYPE
}

/// Fixed-arity C signature carried by `FnPtr`. C uses `void` when there is no return value.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CFunctionPointer {
    pub params: Vec<CScalarType>,
    pub result: Option<CScalarType>,
}

impl CFunctionPointer {
    /// Selects a fixed-width scalar signature that can be exposed to C from a Reml function type label.
    pub fn from_callable_type_token(token: &str) -> Option<Self> {
        let (params, result) = token.split_once(" -> ")?;
        let params = params.trim().strip_prefix('(')?.strip_suffix(')')?;
        if params.is_empty() {
            Self::from_signature([], result)
        } else {
            Self::from_signature(params.split(','), result)
        }
    }

    /// Matches native descriptors in parameter and return order.
    pub fn ffi_descriptor_tags(&self) -> Option<(Vec<u8>, u8)> {
        let params = self
            .params
            .iter()
            .map(|ty| ty.ffi_descriptor_tag())
            .collect::<Option<_>>()?;
        let result = match self.result {
            Some(ty) => ty.ffi_descriptor_tag()?,
            None => 0,
        };
        Some((params, result))
    }

    pub fn from_signature<'a>(
        params: impl IntoIterator<Item = &'a str>,
        result: &str,
    ) -> Option<Self> {
        let params = params
            .into_iter()
            .map(CScalarType::from_type_token)
            .collect::<Option<Vec<_>>>()?;
        let result = if is_void(result) {
            None
        } else {
            Some(CScalarType::from_type_token(result)?)
        };
        Some(Self { params, result })
    }

    /// Matches type tokens whose namespace and argument tuple were canonicalized by the frontend.
    pub fn from_type_token(token: &str) -> Option<Self> {
        Self::from_type_application(token, C_FUNCTION_POINTER)
    }

    /// Matches Reml-owned callbacks that can be borrowed for a synchronous C call.
    pub fn from_callback_type_token(token: &str) -> Option<Self> {
        Self::from_type_application(token, C_CALLBACK_HANDLE)
    }

    fn from_type_application(token: &str, constructor: &str) -> Option<Self> {
        let arguments = token
            .trim()
            .strip_prefix(constructor)?
            .strip_prefix('<')?
            .strip_suffix('>')?;
        let (params, result) = arguments.rsplit_once(',')?;
        match params.trim() {
            "Unit" | "()" => Self::from_signature([], result),
            tuple => {
                let elements = tuple.strip_prefix("Tuple<")?.strip_suffix('>')?;
                Self::from_signature(elements.split(','), result)
            }
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CParameterType {
    Scalar(CScalarType),
    Address(CObjectPointer),
    FunctionPointer(CFunctionPointer),
    BorrowedCallback(CFunctionPointer),
    RetainedCallback,
    Borrowed(CScalarType),
    BorrowedRegion {
        scalar: CScalarType,
        row_length: Option<u64>,
        buffer: super::MirFfiBufferContract,
        from_array: bool,
        from_output: bool,
        mutable: bool,
    },
    BorrowedStruct(String),
    BorrowedStructValue(String),
    BorrowedString,
    BorrowedForeign(CScalarType),
    BorrowedOpaque {
        identity: String,
        mutable: bool,
    },
    Transferred(COwnedPointer),
}

/// A non-owning address in the target C data ABI.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CObjectPointer {
    pub target: String,
    pub mutable: bool,
    pub nullable: bool,
}

impl CObjectPointer {
    pub fn from_type_token(token: &str) -> Option<Self> {
        let token = token.trim();
        let optional = token
            .strip_prefix("Option<")
            .and_then(|inner| inner.strip_suffix('>'));
        let (constructor, target) = optional.unwrap_or(token).trim().split_once('<')?;
        let mutable = match constructor {
            "CPtr" => false,
            "CMutPtr" => true,
            _ => return None,
        };
        let target = target.strip_suffix('>')?.trim();
        (!target.is_empty()).then(|| Self {
            target: target.into(),
            mutable,
            nullable: optional.is_some(),
        })
    }

    pub fn type_token(&self) -> String {
        let constructor = if self.mutable { "CMutPtr" } else { "CPtr" };
        let pointer = format!("{constructor}<{}>", self.target);
        if self.nullable {
            format!("Option<{pointer}>")
        } else {
            pointer
        }
    }

    /// MIR can carry either a scalar's declaration spelling or its canonical type label.
    pub fn matches_type_token(&self, token: &str) -> bool {
        Self::from_type_token(token).is_some_and(|other| {
            self.mutable == other.mutable
                && self.nullable == other.nullable
                && c_object_types_match(&self.target, &other.target)
        })
    }

    /// 値の受け渡しでは、最外のポインタから書き込み権限を外せる。
    pub fn accepts_type_token(&self, token: &str) -> bool {
        Self::from_type_token(token).is_some_and(|actual| {
            (!self.mutable || actual.mutable)
                && self.nullable == actual.nullable
                && c_object_types_match(&self.target, &actual.target)
        })
    }
}

pub fn c_object_types_match(left: &str, right: &str) -> bool {
    left == right
        || CScalarType::from_type_token(left)
            .is_some_and(|scalar| CScalarType::from_type_token(right) == Some(scalar))
        || CObjectPointer::from_type_token(left)
            .is_some_and(|pointer| pointer.matches_type_token(right))
}

impl CParameterType {
    /// 呼出し中にCへ借用を渡す引数か確認する。
    pub fn is_borrowed(&self) -> bool {
        matches!(
            self,
            Self::Borrowed(_)
                | Self::BorrowedRegion { .. }
                | Self::BorrowedStruct(_)
                | Self::BorrowedStructValue(_)
                | Self::BorrowedString
                | Self::BorrowedForeign(_)
                | Self::BorrowedOpaque { .. }
                | Self::BorrowedCallback(_)
                | Self::RetainedCallback
        )
    }
}

/// Public owned pointer descriptor. The parser and MIR use different namespace separators.
pub fn foreign_pointer_argument(token: &str) -> Option<&str> {
    let (name, argument) = token.trim().split_once('<')?;
    matches!(
        name,
        "std.interop.c.memory.ForeignPtr" | "std::interop::c::memory::ForeignPtr"
    )
    .then_some(argument.strip_suffix('>')?)
}

/// Decomposes a read-only pointer type to a fixed-width C scalar.
pub fn borrowed_pointee(token: &str) -> Option<(&str, CScalarType)> {
    let (name, target) = token.trim().split_once('<')?;
    if !matches!(name, "Ptr" | "ConstPtr") {
        return None;
    }
    Some((
        name,
        CScalarType::from_type_token(target.strip_suffix('>')?)?,
    ))
}

/// Decomposes a fixed array that C can address as a row.
pub fn c_array_row(token: &str) -> Option<(CScalarType, u64)> {
    let contents = token.trim().strip_prefix('[')?.strip_suffix(']')?;
    let (element, length) = contents.split_once(';')?;
    let scalar = CScalarType::from_type_token(element.trim())?;
    let length = length.trim().parse::<u64>().ok()?;
    (length != 0
        && length
            .checked_mul(scalar.byte_size())
            .is_some_and(|bytes| bytes <= i64::MAX as u64))
    .then_some((scalar, length))
}

pub fn borrowed_pointer_row(token: &str) -> Option<(CScalarType, u64)> {
    let (name, target) = token.trim().split_once('<')?;
    if !matches!(name, "Ptr" | "ConstPtr") {
        return None;
    }
    c_array_row(target.strip_suffix('>')?)
}

/// Decomposes a borrowed slice into its scalar, optional row length, and access.
pub fn borrowed_slice_pointee(token: &str) -> Option<(CScalarType, Option<u64>, bool)> {
    let reference = token.trim().strip_prefix('&')?.trim_start();
    let (slice, mutable) = reference
        .strip_prefix("write ")
        .map_or((reference, false), |slice| (slice.trim_start(), true));
    let element = slice.strip_prefix('[')?.strip_suffix(']')?;
    if let Some(scalar) = CScalarType::from_type_token(element) {
        return Some((scalar, None, mutable));
    }
    let (scalar, length) = c_array_row(element)?;
    (!mutable).then_some((scalar, Some(length), false))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct COwnedPointer {
    pub pointee: CForeignPointee,
    pub destructor: String,
    pub allocator_domain: String,
    pub mutable: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CForeignPointee {
    Scalar(CScalarType),
    Opaque(String),
}

impl CForeignPointee {
    pub fn from_type_token(token: &str) -> Option<Self> {
        let argument = foreign_pointer_argument(token)?.trim();
        if let Some(scalar) = CScalarType::from_type_token(argument) {
            return Some(Self::Scalar(scalar));
        }
        (!argument.is_empty()
            && argument.split('.').all(|component| {
                let mut chars = component.chars();
                chars
                    .next()
                    .is_some_and(|ch| ch.is_alphabetic() || ch == '_')
                    && chars.all(|ch| ch.is_alphanumeric() || ch == '_')
            }))
        .then(|| Self::Opaque(argument.into()))
    }

    pub fn alignment(&self) -> u64 {
        match self {
            Self::Scalar(scalar) => scalar.byte_size(),
            Self::Opaque(_) => 1,
        }
    }

    pub fn scalar(&self) -> Option<CScalarType> {
        match self {
            Self::Scalar(scalar) => Some(*scalar),
            Self::Opaque(_) => None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CReturnType {
    Void,
    Scalar(CScalarType),
    Address(CObjectPointer),
    FunctionPointer(CFunctionPointer),
    OwnedForeign(COwnedPointer),
}

impl CReturnType {
    pub fn from_type_token(token: &str) -> Option<Self> {
        if is_void(token) {
            return Some(Self::Void);
        }
        CScalarType::from_type_token(token)
            .map(Self::Scalar)
            .or_else(|| CObjectPointer::from_type_token(token).map(Self::Address))
            .or_else(|| CFunctionPointer::from_type_token(token).map(Self::FunctionPointer))
    }
}

fn is_void(token: &str) -> bool {
    matches!(token.trim(), "Unit" | "unit" | "()" | "void")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nullable_object_pointers_preserve_one_address_and_shallow_permissions() {
        let pointer = CObjectPointer::from_type_token("Option<CPtr<CMutPtr<i32>>>").unwrap();
        assert!(pointer.nullable);
        assert_eq!(pointer.type_token(), "Option<CPtr<CMutPtr<i32>>>");
        assert!(pointer.accepts_type_token("Option<CMutPtr<CMutPtr<Int32>>>"));
        assert!(!pointer.accepts_type_token("CMutPtr<CMutPtr<i32>>"));
        assert!(!pointer.accepts_type_token("Option<CMutPtr<CPtr<i32>>>"));
        assert!(CObjectPointer::from_type_token("Option<Option<CPtr<i32>>>").is_none());
    }

    #[test]
    fn c_integer_model_preserves_nominal_names_and_selects_the_target_long_width() {
        let lp64 = CIntegerDataModel::for_target("arm64-apple-darwin").unwrap();
        let llp64 = CIntegerDataModel::for_target("x86_64-pc-windows-msvc").unwrap();
        for &ty in CIntegerType::ALL {
            assert_eq!(CIntegerType::from_mir_token(ty.mir_token()), Some(ty));
            assert_eq!(
                lp64.integer(ty).bits != llp64.integer(ty).bits,
                matches!(ty, CIntegerType::Long | CIntegerType::UnsignedLong)
            );
        }
        assert_eq!(lp64.integer(CIntegerType::Long).bits, 64);
        assert_eq!(llp64.integer(CIntegerType::Long).bits, 32);
        assert!(lp64.integer(CIntegerType::Char).signed);
        assert!(!llp64.integer(CIntegerType::UnsignedChar).signed);
        let aarch64 = CIntegerDataModel::for_target("aarch64-unknown-linux-gnu").unwrap();
        assert!(!aarch64.integer(CIntegerType::Char).signed);
        let wasm = CIntegerDataModel::for_target("wasm32-unknown-unknown").unwrap();
        assert_eq!(wasm.integer(CIntegerType::Size).bits, 32);
        assert!(CIntegerDataModel::for_target("riscv64-unknown-linux-gnu").is_none());
        assert!(CIntegerType::from_mir_token("CSize").is_none());
    }
}
