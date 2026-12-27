//! 構造化ログの値の変換と、ゲスト内での永続的な更新。

extern crate alloc;

use self::alloc::alloc::{GlobalAlloc, Layout};
use self::alloc::collections::BTreeMap;
use self::alloc::string::String;
use self::alloc::vec::Vec;
use super::logging_value::{self, LogEvent, LogLevel};
use super::{
    dec_ref, mem_alloc, reml_adt_new, reml_array_from, reml_is_ctor_tag, reml_record_from,
    reml_set_type_tag, result, GuestString, LogError, Value, TAG_MAP, TAG_STRING,
};
use core::{mem, ptr, slice};
use serde_json::{Number, Value as Json};

#[path = "portable_observe_diagnostic.rs"]
mod diagnostic;

const TAG_INT: u32 = 1;
const TAG_FLOAT: u32 = 2;
const TAG_BOOL: u32 = 3;
const TAG_TUPLE: u32 = 5;
const TAG_RECORD: u32 = 6;
const TAG_UINT: u32 = 23;
const TAG_JSON: u32 = 0x524a;

unsafe extern "C" {
    fn inc_ref(value: Value);
    fn mem_free(value: Value);
    fn reml_get_type_tag(value: Value) -> u32;
    fn reml_tuple_from(count: i32, items: *const Value) -> Value;
    fn reml_box_i64(value: i64) -> Value;
    fn reml_list_from_values_v1(count: i64, items: *const Value) -> Value;
}

struct GuestAllocator;

unsafe impl GlobalAlloc for GuestAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let header = mem::size_of::<Value>();
        let alignment = layout.align().max(mem::align_of::<Value>());
        let Some(size) = layout.size().checked_add(header + alignment - 1) else {
            return ptr::null_mut();
        };
        let raw = mem_alloc(size);
        let address = (raw as usize + header + alignment - 1) & !(alignment - 1);
        let aligned = address as *mut u8;
        aligned.sub(header).cast::<Value>().write(raw);
        aligned
    }

    unsafe fn dealloc(&self, value: *mut u8, _: Layout) {
        let raw = value.sub(mem::size_of::<Value>()).cast::<Value>().read();
        mem_free(raw);
    }
}

#[global_allocator]
static ALLOCATOR: GuestAllocator = GuestAllocator;

struct Owned(Value);

impl Owned {
    fn raw(self) -> Value {
        let value = self.0;
        mem::forget(self);
        value
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { dec_ref(self.0) }
    }
}

#[repr(C)]
struct Sequence {
    len: i32,
    items: *const Value,
}

unsafe fn items<'a>(value: Value, tag: u32) -> Option<&'a [Value]> {
    if value.is_null() || reml_get_type_tag(value) != tag {
        return None;
    }
    let sequence = &*value.cast::<Sequence>();
    let len = usize::try_from(sequence.len).ok()?;
    if len == 0 {
        return Some(&[]);
    }
    if sequence.items.is_null() {
        return None;
    }
    Some(slice::from_raw_parts(sequence.items, len))
}

unsafe fn boxed_string<'a>(value: Value) -> Option<&'a GuestString> {
    if value.is_null() || reml_get_type_tag(value) != TAG_STRING {
        return None;
    }
    value.cast::<GuestString>().as_ref()
}

unsafe fn map(values: &[Value]) -> Owned {
    let value = reml_array_from(values.len() as i32, values.as_ptr());
    reml_set_type_tag(value, TAG_MAP);
    Owned(value)
}

/// `List` は配列より欄が1つ多いので、配列の種類を書き換えて作ることはできない。
unsafe fn list(values: &[Value]) -> Owned {
    Owned(reml_list_from_values_v1(
        values.len() as i64,
        values.as_ptr(),
    ))
}

unsafe fn record(values: &[Value]) -> Owned {
    Owned(reml_record_from(values.len() as i32, values.as_ptr()))
}

unsafe fn owned_record<const N: usize>(values: [Owned; N]) -> Owned {
    record(&core::array::from_fn::<_, N, _>(|index| values[index].0))
}

unsafe fn json_owner(json: &Json) -> Option<Owned> {
    let bytes = serde_json::to_vec(json).ok()?;
    let value = mem_alloc(mem::size_of::<usize>() + bytes.len());
    value.cast::<usize>().write(bytes.len());
    ptr::copy_nonoverlapping(
        bytes.as_ptr(),
        value.cast::<usize>().add(1).cast(),
        bytes.len(),
    );
    reml_set_type_tag(value, TAG_JSON);
    Some(Owned(value))
}

unsafe fn decode_json(value: Value) -> Option<Json> {
    if value.is_null() || reml_get_type_tag(value) != TAG_JSON {
        return None;
    }
    let address = value.cast::<usize>();
    serde_json::from_slice(slice::from_raw_parts(address.add(1).cast(), address.read())).ok()
}

#[no_mangle]
pub unsafe extern "C" fn reml_wasm_log_json_string_v1(value: Value) -> Value {
    boxed_string(value)
        .and_then(|value| value.text())
        .and_then(|value| json_owner(&Json::String(value.into())))
        .map_or(ptr::null_mut(), Owned::raw)
}

#[no_mangle]
pub unsafe extern "C" fn reml_wasm_log_json_bool_v1(value: Value) -> Value {
    if value.is_null() || reml_get_type_tag(value) != TAG_BOOL {
        return ptr::null_mut();
    }
    json_owner(&Json::Bool(value.cast::<u8>().read() != 0)).map_or(ptr::null_mut(), Owned::raw)
}

#[no_mangle]
pub unsafe extern "C" fn reml_wasm_log_json_number_v1(value: Value) -> Value {
    if value.is_null() {
        return ptr::null_mut();
    }
    let number = match reml_get_type_tag(value) {
        TAG_INT => Some(Number::from(value.cast::<i64>().read())),
        TAG_UINT => Some(Number::from(value.cast::<u64>().read())),
        TAG_FLOAT => Number::from_f64(value.cast::<f64>().read()),
        _ => None,
    };
    number
        .and_then(|number| json_owner(&Json::Number(number)))
        .map_or(ptr::null_mut(), Owned::raw)
}

struct LogEntries<'a>(&'a [Value]);

impl LogEntries<'_> {
    unsafe fn get<'a>(entry: Value) -> Option<(&'a GuestString, Value)> {
        let [key, value] = items(entry, TAG_TUPLE)? else {
            return None;
        };
        Some((boxed_string(*key)?, *value))
    }

    unsafe fn decode(&self) -> Option<BTreeMap<String, Json>> {
        self.0
            .iter()
            .map(|&entry| {
                let (key, value) = Self::get(entry)?;
                Some((key.text()?.into(), decode_json(value)?))
            })
            .collect()
    }

    unsafe fn replace(&self, key: &str, value: &Json) -> Option<Owned> {
        let mut entries = Vec::with_capacity(self.0.len() + 1);
        for &entry in self.0.iter() {
            if Self::get(entry)?.0.text()? != key {
                entries.push(entry);
            }
        }
        let value = json_owner(value)?;
        let owner = mem_alloc(mem::size_of::<GuestString>() + key.len());
        let bytes = owner.cast::<GuestString>().add(1).cast::<u8>();
        ptr::copy_nonoverlapping(key.as_ptr(), bytes, key.len());
        owner.cast::<GuestString>().write(GuestString {
            bytes,
            len: key.len() as i32,
        });
        reml_set_type_tag(owner, TAG_STRING);
        let key = Owned(owner);
        let entry = Owned(reml_tuple_from(2, [key.0, value.0].as_ptr()));
        entries.push(entry.0);
        Some(map(&entries))
    }

    unsafe fn sanitized(&self) -> Option<Owned> {
        let mut entries = Vec::with_capacity(self.0.len());
        for &entry in self.0.iter() {
            let [key_pointer, _] = items(entry, TAG_TUPLE)? else {
                return None;
            };
            let (key, original) = Self::get(entry)?;
            let json = logging_value::redact_field(key.text()?, decode_json(original)?);
            let json = json_owner(&json)?;
            entries.push(Owned(reml_tuple_from(2, [*key_pointer, json.0].as_ptr())));
        }
        let pointers = entries.iter().map(|entry| entry.0).collect::<Vec<_>>();
        Some(map(&pointers))
    }
}

unsafe fn log_level(value: Value) -> Option<LogLevel> {
    [
        LogLevel::Debug,
        LogLevel::Info,
        LogLevel::Warn,
        LogLevel::Error,
    ]
    .into_iter()
    .find(|level| reml_is_ctor_tag(value, *level as i32) != 0)
}

struct Event<'a> {
    level: Value,
    message: Value,
    diagnostic: Value,
    fields: Value,
    entries: LogEntries<'a>,
    value: LogEvent,
}

impl Event<'_> {
    unsafe fn decode(value: Value) -> Option<Self> {
        let [diagnostic, fields, level, message] = items(value, TAG_RECORD)? else {
            return None;
        };
        let entries = LogEntries(items(*fields, TAG_MAP)?);
        let diagnostic_marker = if diagnostic.is_null() {
            None
        } else {
            diagnostic::fields(*diagnostic)?;
            Some(serde_json::json!({"diagnostic": "attached"}))
        };
        let value = LogEvent {
            level: log_level(*level)?,
            message: boxed_string(*message)?.text()?.into(),
            fields: entries.decode()?,
            diagnostic: diagnostic_marker,
        };
        Some(Self {
            level: *level,
            message: *message,
            diagnostic: *diagnostic,
            fields: *fields,
            entries,
            value,
        })
    }
}

fn builder_error(error: logging_value::LogError) -> LogError {
    use logging_value::LogError as Shared;
    match error {
        Shared::InvalidField(_) => LogError::InvalidField("observe.field.empty"),
        Shared::LimitExceeded(code) => LogError::LimitExceeded(match code.as_str() {
            "observe.field.key.bytes" => "observe.field.key.bytes",
            "observe.field.value.depth" => "observe.field.value.depth",
            "observe.field.value.bytes" => "observe.field.value.bytes",
            "observe.fields.count" => "observe.fields.count",
            "observe.message.bytes" => "observe.message.bytes",
            _ => "observe.event.bytes",
        }),
        Shared::SerializationFailed(code) if code == "observe.field.value.encode" => {
            LogError::SerializationFailed("observe.field.value.encode")
        }
        Shared::SerializationFailed(_) => LogError::SerializationFailed("observe.event.encode"),
        _ => LogError::Internal("observe.builder.invalid_failure"),
    }
}

#[no_mangle]
pub unsafe extern "C" fn reml_wasm_log_field_v1(
    source: Value,
    key: *const GuestString,
    value: Value,
) -> Value {
    result((|| {
        let event = Event::decode(source).ok_or(LogError::InvalidEvent("observe.event.type"))?;
        let invalid_key = LogError::InvalidField("observe.field.key.type");
        let key = key.as_ref().ok_or(invalid_key)?;
        let key_text = key.text().ok_or(invalid_key)?;
        let invalid_value = LogError::SerializationFailed("observe.field.value.type");
        let value = decode_json(value).ok_or(invalid_value)?;
        let next = logging_value::field(&event.value, key_text, value).map_err(builder_error)?;
        let key = key_text.to_ascii_lowercase();
        let value = next.fields.get(&key).ok_or(invalid_value)?;
        let fields = event.entries.replace(&key, value).ok_or(invalid_value)?;
        Ok(record(&[event.diagnostic, fields.0, event.level, event.message]).raw())
    })())
}

#[no_mangle]
pub unsafe extern "C" fn reml_wasm_log_error_v1(source: Value, diagnostic: Value) -> Value {
    result((|| {
        let event = Event::decode(source).ok_or(LogError::InvalidEvent("observe.event.type"))?;
        let _ = logging_value::error(&event.value, serde_json::json!({"diagnostic": "attached"}))
            .map_err(builder_error)?;
        let diagnostic = diagnostic::sanitized(diagnostic)
            .ok_or(LogError::InvalidEvent("observe.diagnostic.type"))?;
        Ok(record(&[diagnostic.0, event.fields, event.level, event.message]).raw())
    })())
}
