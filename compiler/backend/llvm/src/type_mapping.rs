//! Estimates LLVM layouts from a simplified representation of Reml types.
//!
//! The representation covers the subset needed by the LLVM backend's initial implementation.
//! Use [`TypeMappingContext::layout_of`] to get an approximate [`TypeLayout`].

use crate::target_machine::{DataLayoutSpec, TargetMachine};
use reml_analysis_model::fixed_integer_semantics::FixedIntegerType;
use reml_mir::c_scalar::{
    CIntegerDataModel, CIntegerType, CScalarType, C_PTRDIFF_T, C_SIZE_T,
};
use reml_contracts::target_layout::c_struct::{
    self, CStructDeclaration, CStructField, CStructFieldType, CStructLayout, CValueLayout,
};
use reml_contracts::target_layout::{MemoryLayoutQuery, PhysicalTargetLayoutError};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

/// Simplified Reml types used to estimate layouts.
///
/// Provides the basic type information the LLVM backend needs for layout estimates.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::RemlType;
///
/// let ty = RemlType::Array {
///     element: Box::new(RemlType::I64),
///     length: 4,
/// };
/// let _ = ty;
/// ```
///
/// # Notes
///
/// - This enum covers a subset of the Reml type system.
/// - [`TypeMappingContext`] computes the concrete layout estimate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemlType {
    /// Boolean.
    Bool,
    /// 32-bit Unicode scalar value.
    Char,
    /// 8-bit signed integer.
    I8,
    /// 16-bit signed integer.
    I16,
    /// 32-bit signed integer.
    I32,
    /// 64-bit signed integer.
    I64,
    /// 8-bit unsigned integer.
    U8,
    /// 16-bit unsigned integer.
    U16,
    /// 32-bit unsigned integer.
    U32,
    /// 64-bit unsigned integer.
    U64,
    /// IEEE 754 binary32.
    F32,
    /// 64-bit floating-point number.
    F64,
    /// Nominal scalar for a byte count in the target address space.
    MemorySize,
    /// Nominal scalar for a pointer difference in the target address space.
    MemoryOffset,
    /// Nominal scalar for a raw address in the target address space.
    MemoryAddress,
    /// C `size_t` ABI scalar.
    CSize,
    /// C `ptrdiff_t` ABI scalar.
    CPtrDiff,
    /// An integer whose width or signedness is selected by the C target.
    CInteger(CIntegerType),
    /// Raw pointer.
    Pointer,
    /// `CPtr` か `CMutPtr` の番地。箱に入れずに渡す。`Option` に包んだ型では、null が `None` を表す。
    CAddress { nullable: bool },
    /// String, stored as a pointer and length.
    String,
    /// Buffer containing parser results.
    ParseResult,
    /// 箱に入れずに値で渡す小さい `struct`。
    Struct(String),
    /// Fixed-length array.
    Array {
        /// Element type.
        element: Box<RemlType>,
        /// Number of elements.
        length: u64,
    },
    /// Variable-length slice.
    Slice(Box<RemlType>),
    /// 固定幅整数の読み取りスライス。長さと先頭アドレスで渡す。
    ReadOnlyIntegerSlice,
    /// Call-scoped mutable integer slice, passed as length and address.
    MutableIntegerSlice,
    /// Set type.
    Set(Box<RemlType>),
    /// Reference type.
    Ref {
        /// Whether the reference is mutable.
        mutable: bool,
        /// Type of the referent.
        to: Box<RemlType>,
    },
    /// Unit type.
    Unit,
    /// Row tuple.
    RowTuple(Vec<RemlType>),
    /// Tagged algebraic data type.
    Adt {
        /// Discriminant width in bits.
        tag_bits: u32,
        /// Candidate variant layouts.
        variants: Vec<RemlType>,
    },
}

/// 箱に入れずに値で扱う `struct` の大きさの上限（バイト）。
const MAX_INLINE_STRUCT_SIZE: u64 = 128;

/// 値で扱う `struct` の LLVM の型名。
pub(crate) fn struct_llvm_type(name: &str) -> String {
    format!("%reml.struct.{}", crate::codegen::sanitize_llvm_ident(name))
}

/// 箱に入れない C の番地。LLVM では `ptr` と同じ型で、コード生成の中でだけ箱と区別する。
pub(crate) const C_ADDRESS_LLVM_TYPE: &str = "%reml.c_address";

/// null を許す番地。`Option<CPtr<T>>` や `Option<FnPtr<...>>` の値で、null が `None` を表す。
pub(crate) const NULLABLE_C_ADDRESS_LLVM_TYPE: &str = "%reml.c_nullable_address";

pub(crate) fn c_address_llvm_type(nullable: bool) -> &'static str {
    if nullable {
        NULLABLE_C_ADDRESS_LLVM_TYPE
    } else {
        C_ADDRESS_LLVM_TYPE
    }
}

/// 番地のまま扱う型名なら、null を許すかを返す。`CPtr<T>`、`CMutPtr<T>`、`FnPtr` と、それを1度だけ
/// `Option` に包んだ型が当たる。値と共有参照は同じ扱いになる。
pub(crate) fn c_address_nullability(token: &str) -> Option<bool> {
    let token = token.trim();
    let token = token
        .strip_prefix('&')
        .filter(|target| !target.starts_with("write "))
        .unwrap_or(token);
    reml_mir::c_scalar::c_address_nullability(token)
}

pub(crate) const INTEGER_SLICE_LLVM_TYPE: &str = "{i64, ptr}";

/// Approximate LLVM-side layout.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::TypeLayout;
///
/// let layout = TypeLayout {
///     size: 8,
///     align: 8,
///     description: "i64".to_string(),
/// };
/// let _ = layout;
/// ```
#[derive(Clone, Debug)]
pub struct TypeLayout {
    /// Size in bytes.
    pub size: u64,
    /// Alignment in bytes.
    pub align: u64,
    /// Approximate LLVM type.
    pub description: String,
}

/// Context for mapping Reml types to LLVM types.
///
/// Stores a `DataLayoutSpec` for subsequent layout estimates.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::{DataLayoutSpec, TypeMappingContext};
///
/// let context = TypeMappingContext::new(DataLayoutSpec::system_v());
/// let _ = context;
/// ```
#[derive(Clone, Debug)]
pub struct TypeMappingContext {
    /// Target data layout.
    data_layout: DataLayoutSpec,
    c_integer_model: Option<CIntegerDataModel>,
    c_struct_layouts: Arc<BTreeMap<String, (CStructLayout, Vec<CStructField>)>>,
    /// プログラムと依存パッケージが宣言した直和型の名前。
    declared_sums: Arc<HashSet<String>>,
}

/// 型引数を除いた名前を返す。宣言は名前だけで登録されている。
pub(crate) fn nominal_name(token: &str) -> &str {
    token
        .strip_suffix('>')
        .and_then(|token| token.split_once('<'))
        .map_or(token, |(name, _)| name)
}

impl TypeMappingContext {
    pub fn register_c_structs(
        &mut self,
        declarations: &[CStructDeclaration],
    ) -> Result<(), PhysicalTargetLayoutError> {
        let mut layouts = c_struct::resolve_layouts(
            declarations,
            self.c_integer_model,
            self.c_struct_pointer_layout(),
            |scalar| self.c_struct_scalar_layout(scalar),
        )?;
        let bits = self.data_layout.pointer_size_bits(0);
        let max_size = 1_u64
            .checked_shl(bits.saturating_sub(1))
            .unwrap_or(u64::MAX);
        if let Some((name, _)) = layouts
            .iter()
            .find(|(_, layout)| layout.value.size >= max_size)
        {
            return Err(PhysicalTargetLayoutError::InvalidField(format!(
                "構造体 `{name}` のサイズが対象のアドレス範囲を超えました"
            )));
        }
        self.c_struct_layouts = Arc::new(
            declarations
                .iter()
                .map(|declaration| {
                    let layout = layouts
                        .remove(&declaration.name)
                        .expect("確認済みの構造体レイアウト");
                    (
                        declaration.name.clone(),
                        (layout, declaration.fields.clone()),
                    )
                })
                .collect(),
        );
        Ok(())
    }

    fn c_struct_scalar_layout(&self, scalar: CScalarType) -> Option<CValueLayout> {
        let (kind, bits) = match scalar {
            CScalarType::Integer(integer) => ('i', integer.bits),
            CScalarType::Float32 => ('f', 32),
            CScalarType::Float64 => ('f', 64),
            CScalarType::Bool => {
                self.c_integer_model?;
                ('i', 8)
            }
        };
        let layout = self.scalar_layout(kind, bits, "");
        Some(CValueLayout {
            size: layout.size,
            alignment: layout.align,
        })
    }

    pub(crate) fn c_struct(&self, name: &str) -> Option<&(CStructLayout, Vec<CStructField>)> {
        self.c_struct_layouts.get(name)
    }

    /// 値か共有参照の型名から、箱に入れずに値で扱う `struct` の名前を得る。
    ///
    /// すべてのフィールドが数値か、数値の固定長配列か、同じ条件を満たす `struct` で、上限に収まるものを
    /// 対象にする。
    /// フィールドは書き換えられないため、共有参照も値で渡せる。
    pub(crate) fn small_struct<'a>(&self, token: &'a str) -> Option<&'a str> {
        let token = token.trim();
        let name = token
            .strip_prefix('&')
            .filter(|target| !target.starts_with("write "))
            .map_or(token, str::trim);
        let (layout, _) = self.c_struct(name)?;
        (layout.value.size <= MAX_INLINE_STRUCT_SIZE && self.holds_only_scalars(name))
            .then_some(name)
    }

    fn holds_only_scalars(&self, name: &str) -> bool {
        self.c_struct(name).is_some_and(|(_, fields)| {
            !fields.is_empty()
                && fields.iter().all(|field| match &field.ty {
                    CStructFieldType::Struct { name } => self.holds_only_scalars(name),
                    CStructFieldType::Array { element, length } => {
                        *length > 0 && self.is_numeric_array_element(element)
                    }
                    ty => self.c_struct_field_scalar(ty).is_some(),
                })
        })
    }

    pub(crate) fn is_numeric_array(&self, ty: &CStructFieldType) -> bool {
        matches!(ty, CStructFieldType::Array { .. }) && self.is_numeric_array_element(ty)
    }

    /// 真偽値は C の配置と LLVM の値で幅が違うため、配列の要素には含めない。
    fn is_numeric_array_element(&self, ty: &CStructFieldType) -> bool {
        match ty {
            CStructFieldType::Array { element, length } => {
                *length > 0 && self.is_numeric_array_element(element)
            }
            ty => self
                .c_struct_field_scalar(ty)
                .is_some_and(|scalar| scalar != CScalarType::Bool),
        }
    }

    pub(crate) fn register_declared_sums(&mut self, names: impl Iterator<Item = String>) {
        self.declared_sums = Arc::new(names.collect());
    }

    pub(crate) fn declares_sum(&self, token: &str) -> bool {
        self.declared_sums.contains(nominal_name(token))
    }

    /// 関数の引数と戻り値の型を決める。小さい `struct` と C ポインタは値で渡す。
    /// 標準の型と同じ名前でも、宣言された直和型はポインタで渡す。
    pub(crate) fn value_type(&self, token: &str) -> RemlType {
        if self.declares_sum(token) {
            return RemlType::Pointer;
        }
        if let Some(nullable) = c_address_nullability(token) {
            return RemlType::CAddress { nullable };
        }
        self.small_struct(token).map_or_else(
            || crate::integration::parse_reml_value_type(token),
            |name| RemlType::Struct(name.into()),
        )
    }

    pub(crate) fn c_struct_names(&self) -> impl Iterator<Item = &str> {
        self.c_struct_layouts.keys().map(String::as_str)
    }

    pub fn c_struct_description(&self, name: &str) -> Option<c_struct::CStructDescription> {
        let (layout, fields) = self.c_struct(name)?;
        Some(c_struct::describe(name, fields, layout))
    }

    pub(crate) fn c_struct_field_layout(&self, ty: &CStructFieldType) -> Option<CValueLayout> {
        match ty {
            CStructFieldType::Scalar { .. } | CStructFieldType::CInteger { .. } => {
                self.c_struct_scalar_layout(self.c_struct_field_scalar(ty)?)
            }
            CStructFieldType::Pointer { .. } | CStructFieldType::FunctionPointer { .. } => {
                Some(self.c_struct_pointer_layout())
            }
            CStructFieldType::Struct { name } => Some(self.c_struct(name)?.0.value),
            CStructFieldType::Array { element, length } => {
                let layout = self.c_struct_field_layout(element)?;
                Some(CValueLayout {
                    size: layout.size.checked_mul(*length)?,
                    alignment: layout.alignment,
                })
            }
        }
    }

    fn c_struct_pointer_layout(&self) -> CValueLayout {
        let pointer = self.pointer_layout();
        CValueLayout { size: pointer.size, alignment: pointer.align }
    }

    pub(crate) fn c_struct_field_scalar(&self, ty: &CStructFieldType) -> Option<CScalarType> {
        ty.physical_scalar(self.c_integer_model)
    }

    pub(crate) fn c_struct_layout_query(&self, query: MemoryLayoutQuery<'_>) -> Option<u64> {
        let (layout, fields) = self.c_struct_layouts.get(query.type_token)?;
        if let Some(field) = query.field() {
            let index = fields
                .iter()
                .position(|candidate| candidate.name == field)?;
            let offset = *layout.field_offsets.get(index)?;
            let bits = self.data_layout.pointer_size_bits(0);
            return (offset < 1_u64.checked_shl(bits.checked_sub(1)?)?).then_some(offset);
        }
        let value = query.value(layout.value.size, layout.value.alignment)?;
        let bits = self.data_layout.pointer_size_bits(0);
        (bits >= 64 || value < 1_u64 << bits).then_some(value)
    }

    /// Generates proof projections for `MemoryLayout<T>` and target-sized nominal roles.
    pub fn layout_projection_artifact(
        &self,
        physical: &reml_contracts::target_layout::PhysicalTargetLayoutArtifact,
    ) -> Result<
        reml_contracts::target_layout::LayoutProjectionArtifact,
        reml_contracts::target_layout::PhysicalTargetLayoutError,
    > {
        use reml_contracts::target_layout::{
            LayoutProjectionArtifact, NominalLayoutRoleProjection, TypeLayoutProjection,
        };
        let types = [
            ("Bool", RemlType::Bool),
            ("CPtrDiff", RemlType::CPtrDiff),
            ("CSize", RemlType::CSize),
            ("Float32", RemlType::F32),
            ("Float64", RemlType::F64),
            ("Int16", RemlType::I16),
            ("Int32", RemlType::I32),
            ("Int64", RemlType::I64),
            ("Int8", RemlType::I8),
            ("MemoryAddress", RemlType::MemoryAddress),
            ("MemoryOffset", RemlType::MemoryOffset),
            ("MemorySize", RemlType::MemorySize),
            ("RawPointer", RemlType::Pointer),
            ("Str", RemlType::String),
            ("UInt16", RemlType::U16),
            ("UInt32", RemlType::U32),
            ("UInt64", RemlType::U64),
            ("UInt8", RemlType::U8),
        ];
        let layouts = types
            .into_iter()
            .map(|(type_identity, ty)| {
                let layout = self.layout_of(&ty);
                TypeLayoutProjection {
                    type_identity: type_identity.into(),
                    size: layout.size,
                    alignment: layout.align,
                    stride: layout.size.next_multiple_of(layout.align.max(1)),
                    carrier: layout.description,
                }
            })
            .collect();
        let carrier = self.target_sized_integer_type();
        let width_bits = u16::try_from(self.data_layout.pointer_size_bits(0))
            .expect("pointer width fits layout projection");
        let nominal_roles = [
            ("MemorySize", false),
            ("MemoryOffset", true),
            ("MemoryAddress", false),
            ("CSize", false),
            ("CPtrDiff", true),
        ]
        .into_iter()
        .map(|(type_identity, signed)| NominalLayoutRoleProjection {
            type_identity: type_identity.into(),
            signed,
            width_bits,
            carrier: carrier.clone(),
        })
        .collect();
        LayoutProjectionArtifact::seal(physical, layouts, nominal_roles)
    }

    /// Checks the MIR extern signature against the same physical layout projection.
    pub fn abi_layout_correspondence_artifact(
        &self,
        physical: &reml_contracts::target_layout::PhysicalTargetLayoutArtifact,
        projection: &reml_contracts::target_layout::LayoutProjectionArtifact,
        externs: &[reml_mir::MirExternBinding],
    ) -> Result<
        reml_contracts::target_layout::AbiLayoutCorrespondenceArtifact,
        reml_contracts::target_layout::PhysicalTargetLayoutError,
    > {
        use reml_mir::MirExternAbi;
        use reml_contracts::target_layout::{
            AbiLayoutCorrespondenceArtifact, AbiSignatureLayout, AbiValueLayout,
            PhysicalTargetLayoutError,
        };
        let value_layout = |name: String, token: &str| {
            let (type_identity, ty) = canonical_abi_scalar(token).ok_or_else(|| {
                PhysicalTargetLayoutError::InvalidField(format!(
                    "unsupported ABI layout type: {token}"
                ))
            })?;
            let layout = self.layout_of(&ty);
            Ok(AbiValueLayout {
                name,
                type_identity: type_identity.into(),
                size: layout.size,
                alignment: layout.align,
                carrier: layout.description,
            })
        };
        let mut signatures = Vec::new();
        for binding in externs {
            if binding.varargs {
                return Err(PhysicalTargetLayoutError::InvalidField(format!(
                    "variadic ABI layout is unsupported: {}",
                    binding.name
                )));
            }
            let abi = match binding.abi {
                MirExternAbi::C => "C",
                MirExternAbi::System => "system",
            };
            let parameters = binding
                .params
                .iter()
                .map(|parameter| value_layout(parameter.name.clone(), &parameter.ty))
                .collect::<Result<Vec<_>, _>>()?;
            let result = match binding.return_type.as_deref() {
                None | Some("Unit" | "unit" | "Void" | "void" | "()") => None,
                Some(token) => Some(value_layout("result".into(), token)?),
            };
            signatures.push(AbiSignatureLayout {
                extern_name: binding.name.clone(),
                symbol: binding.symbol.clone(),
                abi: abi.into(),
                calling_convention: binding
                    .calling_convention
                    .clone()
                    .unwrap_or_else(|| abi.to_ascii_lowercase()),
                target_constraint: binding.target.clone(),
                parameters,
                result,
            });
        }
        AbiLayoutCorrespondenceArtifact::seal(physical, projection, signatures)
    }

    fn scalar_layout(&self, prefix: char, bits: u16, description: &str) -> TypeLayout {
        let size = u64::from(bits).div_ceil(8).max(1);
        let align_bits = self
            .data_layout
            .description
            .split('-')
            .find_map(|component| {
                let rest = component.strip_prefix(prefix)?;
                let mut fields = rest.split(':');
                let width = fields.next()?.parse::<u16>().ok()?;
                (width == bits)
                    .then(|| fields.next()?.parse::<u64>().ok())
                    .flatten()
            })
            .unwrap_or_else(|| u64::from(bits).max(8));
        TypeLayout {
            size,
            align: align_bits.div_ceil(8).max(1),
            description: description.to_string(),
        }
    }

    /// Returns the pointer-width LLVM integer type used for lengths and indices.
    pub fn target_sized_integer_type(&self) -> String {
        format!("i{}", self.data_layout.pointer_size_bits(0))
    }

    fn pointer_layout(&self) -> TypeLayout {
        let size = u64::from(self.data_layout.pointer_size_bits(0).div_ceil(8));
        let align = u64::from(self.data_layout.pointer_abi_alignment_bits(0).div_ceil(8));
        TypeLayout {
            size,
            align,
            description: "ptr".into(),
        }
    }

    fn align_to(value: u64, align: u64) -> u64 {
        value.div_ceil(align) * align
    }

    /// Creates a context with the specified data layout.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{DataLayoutSpec, TypeMappingContext};
    ///
    /// let context = TypeMappingContext::new(DataLayoutSpec::new("e-m:e-p:64:64"));
    /// let _ = context;
    /// ```
    pub fn new(data_layout: DataLayoutSpec) -> Self {
        Self {
            data_layout,
            c_integer_model: None,
            c_struct_layouts: Arc::default(),
            declared_sums: Arc::default(),
        }
    }

    /// Uses the target triple for C integer representations and its data layout for alignment.
    pub fn for_target(target: &TargetMachine) -> Self {
        let mut mapping = Self::new(target.data_layout.clone());
        mapping.c_integer_model = CIntegerDataModel::for_target(target.triple.as_str()).filter(
            |model| u32::from(model.pointer_bits) == mapping.data_layout.pointer_size_bits(0),
        );
        mapping
    }

    pub(crate) fn c_integer(&self, ty: CIntegerType) -> Option<FixedIntegerType> {
        self.c_integer_model.map(|model| model.integer(ty))
    }

    /// Returns the underlying `DataLayoutSpec`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{DataLayoutSpec, TypeMappingContext};
    ///
    /// let context = TypeMappingContext::new(DataLayoutSpec::system_v());
    /// let layout = context.data_layout();
    /// assert!(!layout.description.is_empty());
    /// ```
    pub fn data_layout(&self) -> &DataLayoutSpec {
        &self.data_layout
    }

    /// Estimates the LLVM size and alignment of a Reml type.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{DataLayoutSpec, RemlType, TypeMappingContext};
    ///
    /// let context = TypeMappingContext::new(DataLayoutSpec::system_v());
    /// let layout = context.layout_of(&RemlType::I64);
    /// assert_eq!(layout.size, 8);
    /// assert_eq!(layout.align, 8);
    /// ```
    pub fn layout_of(&self, ty: &RemlType) -> TypeLayout {
        match ty {
            RemlType::Bool => TypeLayout {
                size: 1,
                align: 1,
                description: "i1".into(),
            },
            RemlType::I8 | RemlType::U8 => self.scalar_layout('i', 8, "i8"),
            RemlType::I16 | RemlType::U16 => self.scalar_layout('i', 16, "i16"),
            RemlType::I32 | RemlType::U32 | RemlType::Char => self.scalar_layout('i', 32, "i32"),
            RemlType::I64 | RemlType::U64 => self.scalar_layout('i', 64, "i64"),
            RemlType::F32 => self.scalar_layout('f', 32, "float"),
            RemlType::F64 => self.scalar_layout('f', 64, "double"),
            RemlType::MemorySize
            | RemlType::MemoryOffset
            | RemlType::MemoryAddress
            | RemlType::CSize
            | RemlType::CPtrDiff => {
                let bits = self.data_layout.pointer_size_bits(0);
                self.scalar_layout(
                    'i',
                    u16::try_from(bits).expect("pointer width fits scalar layout"),
                    &format!("i{bits}"),
                )
            }
            RemlType::CInteger(ty) => {
                if let Some(integer) = self.c_integer(*ty) {
                    self.scalar_layout('i', integer.bits, &format!("i{}", integer.bits))
                } else {
                    self.pointer_layout()
                }
            }
            RemlType::Pointer => self.pointer_layout(),
            RemlType::CAddress { nullable } => TypeLayout {
                description: c_address_llvm_type(*nullable).into(),
                ..self.pointer_layout()
            },
            RemlType::String => {
                let pointer = self.pointer_layout();
                let length_bits = self.data_layout.pointer_size_bits(0);
                let length_size = u64::from(length_bits.div_ceil(8));
                let offset = Self::align_to(pointer.size, pointer.align);
                TypeLayout {
                    size: Self::align_to(offset + length_size, pointer.align),
                    align: pointer.align,
                    description: format!("{{ptr, i{length_bits}}}"),
                }
            }
            RemlType::ParseResult => {
                let pointer = self.pointer_layout();
                TypeLayout {
                    size: pointer.size * 2,
                    align: pointer.align,
                    description: "{ptr, ptr}".into(),
                }
            }
            RemlType::Struct(name) => self.c_struct(name).map_or_else(
                || self.pointer_layout(),
                |(layout, _)| TypeLayout {
                    size: layout.value.size,
                    align: layout.value.alignment,
                    description: struct_llvm_type(name),
                },
            ),
            RemlType::Array { element, length } => {
                let element_layout = self.layout_of(element);
                let size = element_layout.size.checked_mul(*length);
                // TODO(backend.todo.fixed_array_layout): Add diagnostics for size overflow.
                if let Some(size) = size {
                    TypeLayout {
                        size,
                        // The array inherits the element alignment.
                        align: element_layout.align,
                        description: format!("[{} x {}]", length, element_layout.description),
                    }
                } else {
                    self.layout_of(&RemlType::Pointer)
                }
            }
            RemlType::Slice(_) => self.layout_of(&RemlType::Pointer),
            RemlType::ReadOnlyIntegerSlice | RemlType::MutableIntegerSlice => {
                let len = self.layout_of(&RemlType::I64);
                let pointer = self.pointer_layout();
                let align = len.align.max(pointer.align);
                let size = Self::align_to(len.size, pointer.align) + pointer.size;
                TypeLayout {
                    size: Self::align_to(size, align),
                    align,
                    description: INTEGER_SLICE_LLVM_TYPE.into(),
                }
            }
            // LLVM represents a persistent Set as an opaque runtime handle passed through the pointer ABI.
            RemlType::Set(_) => self.pointer_layout(),
            RemlType::Ref { .. } => self.pointer_layout(),
            RemlType::Unit => TypeLayout {
                size: 0,
                align: 1,
                description: "ptr".into(),
            },
            RemlType::RowTuple(fields) => {
                let mut size: u64 = 0;
                let mut align: u64 = 1;
                for field in fields {
                    let layout = self.layout_of(field);
                    align = align.max(layout.align);
                    size = Self::align_to(size, layout.align) + layout.size;
                }
                TypeLayout {
                    size: Self::align_to(size, align),
                    align,
                    description: format!("tuple[{}]", fields.len()),
                }
            }
            RemlType::Adt { tag_bits, variants } => {
                let tag_size = (*tag_bits).div_ceil(8);
                let mut max_variant = 0;
                for variant in variants {
                    let layout = self.layout_of(variant);
                    max_variant = max_variant.max(layout.size);
                }
                let payload_align = variants
                    .iter()
                    .map(|variant| self.layout_of(variant).align)
                    .max()
                    .unwrap_or(1);
                let tag_align = u64::from(tag_size).next_power_of_two().min(8);
                let align = payload_align.max(tag_align);
                let payload_offset = Self::align_to(u64::from(tag_size), payload_align);
                TypeLayout {
                    size: Self::align_to(payload_offset + max_variant, align),
                    align,
                    description: "adt".into(),
                }
            }
        }
    }
}

fn canonical_abi_scalar(token: &str) -> Option<(&'static str, RemlType)> {
    match token.trim().to_ascii_lowercase().as_str() {
        "bool" => Some(("Bool", RemlType::Bool)),
        "int8" | "i8" => Some(("Int8", RemlType::I8)),
        "int16" | "i16" => Some(("Int16", RemlType::I16)),
        "int32" | "i32" => Some(("Int32", RemlType::I32)),
        "int" | "int64" | "i64" => Some(("Int64", RemlType::I64)),
        "uint8" | "u8" => Some(("UInt8", RemlType::U8)),
        "uint16" | "u16" => Some(("UInt16", RemlType::U16)),
        "uint32" | "u32" => Some(("UInt32", RemlType::U32)),
        "uint" | "uint64" | "u64" => Some(("UInt64", RemlType::U64)),
        "float32" | "f32" => Some(("Float32", RemlType::F32)),
        "float" | "float64" | "f64" | "double" => Some(("Float64", RemlType::F64)),
        "memorysize" => Some(("MemorySize", RemlType::MemorySize)),
        "memoryoffset" => Some(("MemoryOffset", RemlType::MemoryOffset)),
        "memoryaddress" => Some(("MemoryAddress", RemlType::MemoryAddress)),
        C_SIZE_T => Some(("CSize", RemlType::CSize)),
        C_PTRDIFF_T => Some(("CPtrDiff", RemlType::CPtrDiff)),
        "rawpointer" | "pointer" | "ptr" | "i8*" => Some(("RawPointer", RemlType::Pointer)),
        "str" | "string" => Some(("Str", RemlType::String)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{RemlType, TypeMappingContext};
    use crate::target_machine::{DataLayoutSpec, TargetMachineBuilder, Triple};
    use reml_mir::{MirExternAbi, MirExternBinding, MirExternParameter, MirSpan};

    fn extern_binding(target: &str) -> MirExternBinding {
        MirExternBinding {
            name: "buffer_copy".into(),
            span: MirSpan { start: 0, end: 1 },
            abi: MirExternAbi::C,
            symbol: "buffer_copy".into(),
            params: vec![
                MirExternParameter {
                    name: "destination".into(),
                    ty: "RawPointer".into(),
                },
                MirExternParameter {
                    name: "length".into(),
                    ty: super::C_SIZE_T.into(),
                },
                MirExternParameter {
                    name: "offset".into(),
                    ty: "MemoryOffset".into(),
                },
            ],
            return_type: Some(super::C_SIZE_T.into()),
            varargs: false,
            calling_convention: None,
            target: Some(target.into()),
            ownership: None,
            ownership_contracts: Vec::new(),
            links: Vec::new(),
        }
    }

    #[test]
    fn layout_of_fixed_array_i64() {
        let context =
            TypeMappingContext::new(DataLayoutSpec::new("e-m:e-p:64:64-f64:64:64-a:0:64"));
        let layout = context.layout_of(&RemlType::Array {
            element: Box::new(RemlType::I64),
            length: 6,
        });
        assert_eq!(layout.size, 48);
        assert_eq!(layout.align, 8);
        assert_eq!(layout.description, "[6 x i64]");
    }

    #[test]
    fn wasm32_layout_uses_data_layout_pointer_width() {
        let context = TypeMappingContext::new(DataLayoutSpec::new(
            "e-m:e-p:32:32-p10:8:8-p20:8:8-i64:64-n32:64-S128-ni:1:10:20",
        ));
        let pointer = context.layout_of(&RemlType::Pointer);
        let string = context.layout_of(&RemlType::String);
        let parse_result = context.layout_of(&RemlType::ParseResult);
        let set = context.layout_of(&RemlType::Set(Box::new(RemlType::I64)));
        let reference = context.layout_of(&RemlType::Ref {
            mutable: false,
            to: Box::new(RemlType::I64),
        });
        assert_eq!((pointer.size, pointer.align), (4, 4));
        assert_eq!((string.size, string.align), (8, 4));
        assert_eq!(string.description, "{ptr, i32}");
        assert_eq!((parse_result.size, parse_result.align), (8, 4));
        assert_eq!(set.size, 4);
        assert_eq!(reference.size, 4);
    }

    #[test]
    fn native_layout_preserves_64_bit_pointer_contract() {
        let context = TypeMappingContext::new(DataLayoutSpec::system_v());
        assert_eq!(context.layout_of(&RemlType::Pointer).size, 8);
        assert_eq!(context.layout_of(&RemlType::String).size, 16);
        assert_eq!(
            context.layout_of(&RemlType::String).description,
            "{ptr, i64}"
        );
    }

    #[test]
    fn fixed_width_numeric_layouts_are_target_independent() {
        for context in [
            TypeMappingContext::new(DataLayoutSpec::system_v()),
            TypeMappingContext::new(DataLayoutSpec::new(
                "e-m:e-p:32:32-i64:64-f64:64-n32:64-S128",
            )),
        ] {
            for (ty, size, align, description) in [
                (RemlType::I8, 1, 1, "i8"),
                (RemlType::U8, 1, 1, "i8"),
                (RemlType::I16, 2, 2, "i16"),
                (RemlType::U16, 2, 2, "i16"),
                (RemlType::I32, 4, 4, "i32"),
                (RemlType::U32, 4, 4, "i32"),
                (RemlType::I64, 8, 8, "i64"),
                (RemlType::U64, 8, 8, "i64"),
                (RemlType::F32, 4, 4, "float"),
                (RemlType::F64, 8, 8, "double"),
            ] {
                let layout = context.layout_of(&ty);
                assert_eq!((layout.size, layout.align), (size, align), "{ty:?}");
                assert_eq!(layout.description, description, "{ty:?}");
            }
        }
    }

    #[test]
    fn memory_and_c_abi_nominal_scalars_follow_target_pointer_width() {
        for (context, expected) in [
            (
                TypeMappingContext::new(DataLayoutSpec::system_v()),
                (8, 8, "i64"),
            ),
            (
                TypeMappingContext::new(DataLayoutSpec::new("e-m:e-p:32:32-i64:64-n32:64-S128")),
                (4, 4, "i32"),
            ),
        ] {
            for ty in [
                RemlType::MemorySize,
                RemlType::MemoryOffset,
                RemlType::MemoryAddress,
                RemlType::CSize,
                RemlType::CPtrDiff,
            ] {
                let layout = context.layout_of(&ty);
                assert_eq!(
                    (layout.size, layout.align, layout.description.as_str()),
                    expected,
                    "{ty:?}"
                );
            }
        }
    }

    #[test]
    fn layout_projection_preserves_memory_layout_and_nominal_roles() {
        for triple in [Triple::AppleDarwinArm64, Triple::Wasm32UnknownUnknown] {
            let machine = TargetMachineBuilder::for_triple(triple).build();
            let physical = machine.physical_layout_artifact("a".repeat(64)).unwrap();
            let context = TypeMappingContext::new(machine.data_layout.clone());
            let projection = context.layout_projection_artifact(&physical).unwrap();
            projection.validate(&physical).unwrap();
            let memory_size = projection
                .layouts
                .iter()
                .find(|layout| layout.type_identity == "MemorySize")
                .unwrap();
            assert_eq!(memory_size.size * 8, u64::from(physical.pointer_width_bits));
            assert_eq!(memory_size.stride, memory_size.size);
            assert_eq!(projection.nominal_roles.len(), 5);
        }
    }

    #[test]
    fn abi_layout_correspondence_tracks_cross_target_nominal_width() {
        let mut correspondences = Vec::new();
        for triple in [Triple::AppleDarwinArm64, Triple::Wasm32UnknownUnknown] {
            let machine = TargetMachineBuilder::for_triple(triple).build();
            let physical = machine.physical_layout_artifact("a".repeat(64)).unwrap();
            let context = TypeMappingContext::new(machine.data_layout.clone());
            let projection = context.layout_projection_artifact(&physical).unwrap();
            let correspondence = context
                .abi_layout_correspondence_artifact(
                    &physical,
                    &projection,
                    &[extern_binding(&physical.target_triple)],
                )
                .unwrap();
            correspondence.validate(&physical, &projection).unwrap();
            let result = correspondence.signatures[0].result.as_ref().unwrap();
            assert_eq!(result.size * 8, u64::from(physical.pointer_width_bits));
            assert_eq!(result.carrier, format!("i{}", physical.pointer_width_bits));
            correspondences.push(correspondence.correspondence_sha256);
        }
        assert_ne!(correspondences[0], correspondences[1]);
    }

    #[test]
    fn abi_layout_correspondence_rejects_fallback_and_mutation() {
        let machine = TargetMachineBuilder::for_triple(Triple::AppleDarwinArm64).build();
        let physical = machine.physical_layout_artifact("a".repeat(64)).unwrap();
        let context = TypeMappingContext::new(machine.data_layout.clone());
        let projection = context.layout_projection_artifact(&physical).unwrap();

        let mut wrong_target = extern_binding("wasm32-unknown-unknown");
        assert!(context
            .abi_layout_correspondence_artifact(&physical, &projection, &[wrong_target.clone()])
            .is_err());
        wrong_target.target = Some(physical.target_triple.clone());
        wrong_target.varargs = true;
        assert!(context
            .abi_layout_correspondence_artifact(&physical, &projection, &[wrong_target.clone()])
            .is_err());
        wrong_target.varargs = false;
        wrong_target.params[0].ty = "UnknownAggregate".into();
        assert!(context
            .abi_layout_correspondence_artifact(&physical, &projection, &[wrong_target])
            .is_err());

        let mut correspondence = context
            .abi_layout_correspondence_artifact(
                &physical,
                &projection,
                &[extern_binding(&physical.target_triple)],
            )
            .unwrap();
        correspondence.signatures[0].result.as_mut().unwrap().size += 1;
        correspondence.reseal().unwrap();
        assert!(correspondence.validate(&physical, &projection).is_err());
    }

    #[test]
    fn row_tuple_includes_trailing_aggregate_padding() {
        let context = TypeMappingContext::new(DataLayoutSpec::system_v());
        let layout = context.layout_of(&RemlType::RowTuple(vec![RemlType::I64, RemlType::Bool]));
        assert_eq!((layout.size, layout.align), (16, 8));
    }
}
