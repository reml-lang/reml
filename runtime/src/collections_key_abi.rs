//! Typed key comparison and formatting. Reads value pointers in their stored representation.
use super::{
    dec_ref, reml_adt_payload, reml_collection_key_equals, reml_collection_key_order,
    reml_foreign_owner_new, reml_foreign_owner_payload, reml_get_type_tag, reml_is_ctor_tag,
    RemlAdt, RemlRecord, RemlTuple, REML_TAG_ADT, REML_TAG_RECORD, REML_TAG_TUPLE, RESULT_TAG_ERR,
    RESULT_TAG_OK,
};
use reml_mir::collection_key::{display_bytes_key, CollectionKeyLayout, KeyNode};
use std::{cell::RefCell, cmp::Ordering, ffi::c_void, rc::Rc};

#[repr(C)]
#[derive(Clone, Copy)]
struct RemlNamedRecordField {
    name: crate::parse::ffi::reml_string_t,
    value: *mut c_void,
}

#[repr(C)]
struct RemlSourceVariant {
    owner: crate::parse::ffi::reml_string_t,
    name: crate::parse::ffi::reml_string_t,
    arity: i64,
}

unsafe extern "C" {
    #[link_name = "panic"]
    fn compare_panic(message: *const std::ffi::c_char);

    fn reml_record_named_fields(
        record: *mut c_void,
        count: i64,
        fields: *mut RemlNamedRecordField,
    ) -> bool;
    fn reml_source_metadata_variant(record: *mut c_void, variant: *mut RemlSourceVariant) -> bool;
    fn reml_option_payload(option: *mut c_void) -> *mut c_void;
    fn reml_structural_value_equals(left: usize, right: usize) -> bool;

    pub(super) fn reml_collection_key_layout_attach(collection: *mut c_void, owner: *mut c_void);
    pub(super) fn reml_collection_key_layout_owner(collection: *const c_void) -> *mut c_void;
    pub(super) fn reml_collection_key_layout_inherit(target: *mut c_void, source: *const c_void);
    pub(super) fn reml_collection_key_equals_in(
        collection: *const c_void,
        left: usize,
        right: usize,
    ) -> bool;
    pub(super) fn reml_collection_key_order_in(
        collection: *const c_void,
        left: usize,
        right: usize,
    ) -> i32;
}

#[repr(C)]
struct RuntimeKeyLayout {
    compare: unsafe extern "C" fn(*const Self, usize, usize, bool) -> i32,
    layout: CollectionKeyLayout,
}

pub(super) struct KeyLayoutOwner(*mut c_void);

impl KeyLayoutOwner {
    pub(super) unsafe fn new(data: *const u8, length: i64) -> Option<Self> {
        let length = usize::try_from(length).ok()?;
        if data.is_null() || length == 0 || length > isize::MAX as usize {
            return None;
        }
        let bytes = unsafe { std::slice::from_raw_parts(data, length) };
        let layout: CollectionKeyLayout = serde_json::from_slice(bytes).ok()?;
        if !layout.valid() {
            return None;
        }
        let raw = Box::into_raw(Box::new(RuntimeKeyLayout {
            compare: compare_keys,
            layout,
        }));
        let owner =
            unsafe { reml_foreign_owner_new(raw.cast(), drop_layout as *const () as *mut c_void) };
        if owner.is_null() {
            unsafe { drop_layout(raw.cast()) };
            return None;
        }
        Some(Self(owner))
    }

    pub(super) fn get(&self) -> *mut c_void {
        self.0
    }

    pub(super) unsafe fn order(&self, left: *mut c_void, right: *mut c_void) -> i32 {
        let layout = unsafe { reml_foreign_owner_payload(self.0) };
        unsafe { compare_keys(layout.cast(), left as usize, right as usize, false) }
    }
}

impl Drop for KeyLayoutOwner {
    fn drop(&mut self) {
        unsafe { dec_ref(self.0) };
    }
}

pub(super) unsafe fn key_layout_source(left: *const c_void, right: *const c_void) -> *const c_void {
    if unsafe { reml_collection_key_layout_owner(left) }.is_null() {
        right
    } else {
        left
    }
}

unsafe extern "C" fn drop_layout(payload: *mut c_void) {
    drop(unsafe { Box::from_raw(payload.cast::<RuntimeKeyLayout>()) });
}

unsafe extern "C" fn compare_keys(
    layout: *const RuntimeKeyLayout,
    left: usize,
    right: usize,
    equality: bool,
) -> i32 {
    let layout = unsafe { &(*layout).layout };
    let mode = if equality {
        Comparison::KeyEquality
    } else {
        Comparison::KeyOrder
    };
    unsafe { layout_compare(layout, 0, left as *mut c_void, right as *mut c_void, mode) }
        .unwrap_or_else(|| unsafe { plain_compare(left, right, mode) }) as i32
}

#[derive(Clone, Copy)]
enum Comparison {
    KeyOrder,
    KeyEquality,
    ValueEquality,
}

unsafe fn plain_compare(left: usize, right: usize, mode: Comparison) -> Ordering {
    let equal = match mode {
        Comparison::KeyOrder => return unsafe { reml_collection_key_order(left, right) }.cmp(&0),
        Comparison::KeyEquality => unsafe { reml_collection_key_equals(left, right) },
        Comparison::ValueEquality => unsafe { reml_structural_value_equals(left, right) },
    };
    if equal {
        Ordering::Equal
    } else {
        Ordering::Greater
    }
}

/// Compares two ADT values using the compiler's static type layout.
///
/// # Safety
/// The operands must be live Reml values and `data` must address `length` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn reml_adt_value_eq(
    left: *mut c_void,
    right: *mut c_void,
    data: *const u8,
    length: i64,
) -> i32 {
    let Ok(length) = usize::try_from(length) else {
        return 0;
    };
    if data.is_null() || length > isize::MAX as usize {
        return 0;
    }
    let bytes = unsafe { std::slice::from_raw_parts(data, length) };
    let Some(layout) = cached_layout(bytes) else {
        return 0;
    };
    let mode = Comparison::ValueEquality;
    // Records and variants built by the runtime have no source names to match with the layout.
    let order = unsafe { layout_compare(&layout, 0, left, right, mode) }
        .unwrap_or_else(|| unsafe { plain_compare(left as usize, right as usize, mode) });
    i32::from(order == Ordering::Equal)
}

/// Reml の CollectionKey 順序を Ordering のコンストラクタへ変換する。
///
/// # Safety
/// 左右は有効な Reml 値で、data は length バイト読み取れる必要がある。
#[no_mangle]
pub unsafe extern "C" fn reml_compare_key_order_v1(
    left: *mut c_void,
    right: *mut c_void,
    data: *const u8,
    length: i64,
) -> *mut c_void {
    if data.is_null() && length == 0 {
        unsafe { compare_panic(c"compare に具体的なキーレイアウトが必要です".as_ptr()) };
        return std::ptr::null_mut();
    }
    let Ok(length) = usize::try_from(length) else {
        return std::ptr::null_mut();
    };
    if data.is_null() || length > isize::MAX as usize {
        return std::ptr::null_mut();
    }
    let bytes = unsafe { std::slice::from_raw_parts(data, length) };
    let Some(layout) = cached_layout(bytes) else {
        return std::ptr::null_mut();
    };
    let mode = Comparison::KeyOrder;
    let order = unsafe { layout_compare(&layout, 0, left, right, mode) }
        .unwrap_or_else(|| unsafe { plain_compare(left as usize, right as usize, mode) });
    unsafe { super::reml_adt_nullary_shared(order as i32 + 1) }
}

const LAYOUT_CACHE_SLOTS: usize = 256;
/// Layouts kept per thread before the cache is cleared. Programs use few distinct key types.
const LAYOUT_CACHE_LIMIT: usize = 128;

struct LayoutCacheEntry {
    hash: u64,
    bytes: Box<[u8]>,
    layout: Rc<CollectionKeyLayout>,
}

struct LayoutCache {
    slots: Vec<Option<LayoutCacheEntry>>,
    count: usize,
}

impl LayoutCache {
    fn new() -> Self {
        let mut slots = Vec::with_capacity(LAYOUT_CACHE_SLOTS);
        slots.resize_with(LAYOUT_CACHE_SLOTS, || None);
        Self { slots, count: 0 }
    }

    fn get(&self, hash: u64, bytes: &[u8]) -> Option<Rc<CollectionKeyLayout>> {
        let mask = LAYOUT_CACHE_SLOTS - 1;
        let mut idx = (hash as usize) & mask;
        while let Some(entry) = &self.slots[idx] {
            if entry.hash == hash && entry.bytes.as_ref() == bytes {
                return Some(Rc::clone(&entry.layout));
            }
            idx = (idx + 1) & mask;
        }
        None
    }

    fn insert(&mut self, hash: u64, bytes: &[u8], layout: Rc<CollectionKeyLayout>) {
        if self.count >= LAYOUT_CACHE_LIMIT {
            for slot in &mut self.slots {
                *slot = None;
            }
            self.count = 0;
        }
        let mask = LAYOUT_CACHE_SLOTS - 1;
        let mut idx = (hash as usize) & mask;
        while let Some(entry) = &self.slots[idx] {
            if entry.hash == hash && entry.bytes.as_ref() == bytes {
                return;
            }
            idx = (idx + 1) & mask;
        }
        self.slots[idx] = Some(LayoutCacheEntry {
            hash,
            bytes: bytes.into(),
            layout,
        });
        self.count += 1;
    }
}

#[inline]
fn hash_layout_bytes(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

thread_local! {
    /// Parsed key layouts by their JSON text. Compiled code passes the same few layouts to every
    /// comparison, and parsing the JSON each time dominated the cost of `compare`.
    static LAYOUT_CACHE: RefCell<LayoutCache> = RefCell::new(LayoutCache::new());
}

/// Parses a key layout, reusing the result for identical JSON text. Only valid layouts are kept.
fn cached_layout(bytes: &[u8]) -> Option<Rc<CollectionKeyLayout>> {
    let hash = hash_layout_bytes(bytes);
    LAYOUT_CACHE.with(|cache| {
        if let Some(layout) = cache.borrow().get(hash, bytes) {
            return Some(layout);
        }
        let layout = serde_json::from_slice::<CollectionKeyLayout>(bytes).ok()?;
        if !layout.valid() {
            return None;
        }
        let layout = Rc::new(layout);
        cache.borrow_mut().insert(hash, bytes, Rc::clone(&layout));
        Some(layout)
    })
}

unsafe fn layout_compare(
    layout: &CollectionKeyLayout,
    index: usize,
    left: *mut c_void,
    right: *mut c_void,
    mode: Comparison,
) -> Option<Ordering> {
    match &layout.nodes[index] {
        KeyNode::Plain => Some(unsafe { plain_compare(left as usize, right as usize, mode) }),
        KeyNode::Bytes => unsafe { crate::native_value_codec::compare_bytes_values(left, right) },
        KeyNode::NullaryAdt => {
            let tag = |value: *mut c_void| {
                if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_ADT {
                    return None;
                }
                let value = unsafe { &*value.cast::<RemlAdt>() };
                value.payload.is_null().then_some(value.tag)
            };
            Some(tag(left)?.cmp(&tag(right)?))
        }
        KeyNode::Option(child) if !left.is_null() && !right.is_null() => unsafe {
            layout_compare(
                layout,
                *child,
                reml_option_payload(left),
                reml_option_payload(right),
                mode,
            )
        },
        KeyNode::Option(_) => Some(right.is_null().cmp(&left.is_null())),
        KeyNode::Result { ok, err } => {
            let left_ok = unsafe { result_is_ok(left) }?;
            let right_ok = unsafe { result_is_ok(right) }?;
            if left_ok != right_ok {
                return Some(left_ok.cmp(&right_ok));
            }
            let child = if left_ok { *ok } else { *err };
            unsafe {
                layout_compare(
                    layout,
                    child,
                    reml_adt_payload(left),
                    reml_adt_payload(right),
                    mode,
                )
            }
        }
        KeyNode::Tuple(fields) => unsafe {
            compare_items(
                layout,
                fields,
                tuple_items(left, fields.len())?,
                tuple_items(right, fields.len())?,
                mode,
            )
        },
        KeyNode::Record(fields) => {
            let left = unsafe { record_fields(left) }?;
            let right = unsafe { record_fields(right) }?;
            if left.len() != fields.len() || right.len() != fields.len() {
                return None;
            }
            for (((name, index), left), right) in fields.iter().zip(left).zip(right) {
                if unsafe { name_bytes(left.name) }? != name.as_bytes()
                    || unsafe { name_bytes(right.name) }? != name.as_bytes()
                {
                    return None;
                }
                let order =
                    unsafe { layout_compare(layout, *index, left.value, right.value, mode) }?;
                if order != Ordering::Equal {
                    return Some(order);
                }
            }
            Some(Ordering::Equal)
        }
        KeyNode::Sum(variants) => {
            let left_variant = unsafe { source_variant(left) }?;
            let right_variant = unsafe { source_variant(right) }?;
            let owner = unsafe { name_bytes(left_variant.owner) }?
                .cmp(unsafe { name_bytes(right_variant.owner) }?);
            let left_name = unsafe { variant_name(&left_variant) }?;
            let right_name = unsafe { variant_name(&right_variant) }?;
            let order = owner.then_with(|| left_name.cmp(right_name));
            if order != Ordering::Equal {
                return Some(order);
            }
            let fields = variants.get(left_name)?;
            let left_items = unsafe { variant_items(left, &left_variant, fields.len()) }?;
            let right_items = unsafe { variant_items(right, &right_variant, fields.len()) }?;
            unsafe {
                compare_items(
                    layout,
                    fields,
                    left_items.as_slice(),
                    right_items.as_slice(),
                    mode,
                )
            }
        }
    }
}

unsafe fn compare_items(
    layout: &CollectionKeyLayout,
    fields: &[usize],
    left: &[*mut c_void],
    right: &[*mut c_void],
    mode: Comparison,
) -> Option<Ordering> {
    for (&field, (&left, &right)) in fields.iter().zip(left.iter().zip(right)) {
        let order = unsafe { layout_compare(layout, field, left, right, mode) }?;
        if order != Ordering::Equal {
            return Some(order);
        }
    }
    Some(Ordering::Equal)
}

unsafe fn result_is_ok(value: *mut c_void) -> Option<bool> {
    if unsafe { reml_is_ctor_tag(value, RESULT_TAG_OK) } {
        Some(true)
    } else if unsafe { reml_is_ctor_tag(value, RESULT_TAG_ERR) } {
        Some(false)
    } else {
        None
    }
}

unsafe fn tuple_items<'a>(value: *mut c_void, length: usize) -> Option<&'a [*mut c_void]> {
    if unsafe { reml_get_type_tag(value) } != REML_TAG_TUPLE {
        return None;
    }
    let tuple = unsafe { &*value.cast::<RemlTuple>() };
    if usize::try_from(tuple.len).ok()? != length {
        return None;
    }
    if length == 0 {
        return Some(&[]);
    }
    (!tuple.items.is_null()).then(|| unsafe { std::slice::from_raw_parts(tuple.items, length) })
}

unsafe fn record_fields(value: *mut c_void) -> Option<Vec<RemlNamedRecordField>> {
    if unsafe { reml_get_type_tag(value) } != REML_TAG_RECORD {
        return None;
    }
    let record = unsafe { &*value.cast::<RemlRecord>() };
    let count = usize::try_from(record.field_count).ok()?;
    let mut fields = vec![
        RemlNamedRecordField {
            name: crate::parse::ffi::reml_string_t {
                data: std::ptr::null(),
                length: 0
            },
            value: std::ptr::null_mut()
        };
        count
    ];
    unsafe { reml_record_named_fields(value, record.field_count, fields.as_mut_ptr()) }
        .then_some(fields)
}

/// メタデータに記録されたフィールド名と、レコードが所有するフィールド値を読む。
pub(super) unsafe fn named_record_values(value: *mut c_void) -> Option<Vec<(String, *mut c_void)>> {
    unsafe { record_fields(value) }?
        .into_iter()
        .map(|field| {
            let name = std::str::from_utf8(unsafe { name_bytes(field.name) }?).ok()?;
            Some((name.to_owned(), field.value))
        })
        .collect()
}

unsafe fn source_variant(value: *mut c_void) -> Option<RemlSourceVariant> {
    if unsafe { reml_get_type_tag(value) } != REML_TAG_ADT {
        return None;
    }
    let mut variant = std::mem::MaybeUninit::uninit();
    unsafe { reml_source_metadata_variant(value, variant.as_mut_ptr()) }
        .then(|| unsafe { variant.assume_init() })
}

unsafe fn name_bytes<'a>(name: crate::parse::ffi::reml_string_t) -> Option<&'a [u8]> {
    let length = usize::try_from(name.length).ok()?;
    if length == 0 {
        return Some(&[]);
    }
    (!name.data.is_null()).then(|| unsafe { std::slice::from_raw_parts(name.data, length) })
}

unsafe fn variant_name(variant: &RemlSourceVariant) -> Option<&str> {
    std::str::from_utf8(unsafe { name_bytes(variant.name) }?).ok()
}

enum VariantItems<'a> {
    Empty,
    Single([*mut c_void; 1]),
    Tuple(&'a [*mut c_void]),
}

impl VariantItems<'_> {
    fn as_slice(&self) -> &[*mut c_void] {
        match self {
            Self::Empty => &[],
            Self::Single(item) => item,
            Self::Tuple(items) => items,
        }
    }
}

unsafe fn variant_items<'a>(
    value: *mut c_void,
    variant: &RemlSourceVariant,
    length: usize,
) -> Option<VariantItems<'a>> {
    if usize::try_from(variant.arity).ok()? != length {
        return None;
    }
    let payload = unsafe { reml_adt_payload(value) };
    match length {
        0 => Some(VariantItems::Empty),
        1 => Some(VariantItems::Single([payload])),
        _ => Some(VariantItems::Tuple(unsafe {
            tuple_items(payload, length)
        }?)),
    }
}

pub(super) unsafe fn display_collection_key(
    collection: *const c_void,
    key: *mut c_void,
) -> Option<String> {
    let owner = unsafe { reml_collection_key_layout_owner(collection) };
    let payload = unsafe { reml_foreign_owner_payload(owner) };
    if payload.is_null() {
        return unsafe { runtime_collect_key_display(key) };
    }
    let layout = unsafe { &(*payload.cast::<RuntimeKeyLayout>()).layout };
    unsafe { layout_display(layout, 0, key) }
}

unsafe fn layout_display(
    layout: &CollectionKeyLayout,
    index: usize,
    key: *mut c_void,
) -> Option<String> {
    match &layout.nodes[index] {
        KeyNode::Plain | KeyNode::NullaryAdt => unsafe { runtime_collect_key_display(key) },
        KeyNode::Bytes => {
            let bytes = unsafe { crate::net_bytes_from_value(key) }.ok()?;
            Some(display_bytes_key(&bytes))
        }
        KeyNode::Option(_) if key.is_null() => Some("None".into()),
        KeyNode::Option(child) => Some(format!("Some({})", unsafe {
            layout_display(layout, *child, reml_option_payload(key))
        }?)),
        KeyNode::Result { ok, err } => {
            let (name, child) = if unsafe { result_is_ok(key) }? {
                ("Ok", *ok)
            } else {
                ("Err", *err)
            };
            Some(format!("{name}({})", unsafe {
                layout_display(layout, child, reml_adt_payload(key))
            }?))
        }
        KeyNode::Tuple(fields) => {
            let items = unsafe { tuple_items(key, fields.len()) }?;
            let members = unsafe { display_items(layout, fields, items) }?;
            Some(format!("({members})"))
        }
        KeyNode::Record(fields) => {
            let items = unsafe { record_fields(key) }?;
            let members = items
                .into_iter()
                .map(|field| {
                    let name = std::str::from_utf8(unsafe { name_bytes(field.name) }?).ok()?;
                    let index = fields.get(name)?;
                    let value = unsafe { layout_display(layout, *index, field.value) }?;
                    Some(format!("{name}: {value}"))
                })
                .collect::<Option<Vec<_>>>()?;
            Some(format!("{{{}}}", members.join(", ")))
        }
        KeyNode::Sum(variants) => {
            let variant = unsafe { source_variant(key) }?;
            let name = unsafe { variant_name(&variant) }?;
            let fields = variants.get(name)?;
            let items = unsafe { variant_items(key, &variant, fields.len()) }?;
            if fields.is_empty() {
                Some(name.into())
            } else {
                let members = unsafe { display_items(layout, fields, items.as_slice()) }?;
                Some(format!("{name}({members})"))
            }
        }
    }
}

unsafe fn display_items(
    layout: &CollectionKeyLayout,
    fields: &[usize],
    items: &[*mut c_void],
) -> Option<String> {
    Some(
        fields
            .iter()
            .zip(items)
            .map(|(index, &item)| unsafe { layout_display(layout, *index, item) })
            .collect::<Option<Vec<_>>>()?
            .join(", "),
    )
}

pub(super) unsafe fn runtime_collect_key_display(key: *mut c_void) -> Option<String> {
    use super::{
        reml_boxed_int_is_unsigned, reml_unbox_bool, reml_unbox_char, reml_unbox_float,
        reml_unbox_i64, reml_unbox_string, runtime_string_from_abi, REML_TAG_BOOL, REML_TAG_CHAR,
        REML_TAG_FLOAT, REML_TAG_INT, REML_TAG_STRING,
    };

    if key.is_null() {
        return Some("()".into());
    }
    Some(match unsafe { reml_get_type_tag(key) } {
        REML_TAG_RECORD => {
            let fields = (unsafe { record_fields(key) }?)
                .into_iter()
                .map(|field| {
                    let name = unsafe { runtime_string_from_abi(field.name) };
                    let value = unsafe { runtime_collect_key_display(field.value) }?;
                    Some(format!("{name}: {value}"))
                })
                .collect::<Option<Vec<_>>>()?;
            format!("{{{}}}", fields.join(", "))
        }
        REML_TAG_TUPLE => {
            let tuple = unsafe { &*key.cast::<RemlTuple>() };
            let items = unsafe { tuple_items(key, usize::try_from(tuple.len).ok()?) }?;
            let members = items
                .iter()
                .map(|&item| unsafe { runtime_collect_key_display(item) })
                .collect::<Option<Vec<_>>>()?;
            format!("({})", members.join(", "))
        }
        REML_TAG_ADT => {
            let variant = unsafe { source_variant(key) }?;
            let name = unsafe { variant_name(&variant) }?;
            let items =
                unsafe { variant_items(key, &variant, usize::try_from(variant.arity).ok()?) }?;
            if items.as_slice().is_empty() {
                name.into()
            } else {
                let values = items
                    .as_slice()
                    .iter()
                    .map(|&item| unsafe { runtime_collect_key_display(item) })
                    .collect::<Option<Vec<_>>>()?;
                format!("{name}({})", values.join(", "))
            }
        }
        REML_TAG_STRING => unsafe { runtime_string_from_abi(reml_unbox_string(key)) },
        REML_TAG_INT => {
            let bits = unsafe { reml_unbox_i64(key) };
            if unsafe { reml_boxed_int_is_unsigned(key) } {
                (bits as u64).to_string()
            } else {
                bits.to_string()
            }
        }
        REML_TAG_BOOL => unsafe { reml_unbox_bool(key) }.to_string(),
        REML_TAG_CHAR => char::from_u32(unsafe { reml_unbox_char(key) })?.to_string(),
        REML_TAG_FLOAT => unsafe { reml_unbox_float(key) }.to_string(),
        _ => return None,
    })
}
