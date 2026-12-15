//! Deterministic MIME fixture provider for `reml-official-encode`.

use std::collections::{BTreeMap, VecDeque};
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::abi::{
    into_abi_handle, release_abi_handle, take_abi_handle, with_abi_handle_mut, with_abi_handle_ref,
    AbiHandleKind,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Boundary(String);

impl Boundary {
    pub fn fixture(value: impl Into<String>) -> Result<Self, MimeError> {
        let value = value.into();
        let valid = (1..=70).contains(&value.len())
            && value.is_ascii()
            && value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"'()+_,-./:=?".contains(&byte));
        valid.then_some(Self(value)).ok_or(MimeError {
            code: "official.encode.mime.invalid_boundary",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaType {
    essence: String,
    parameters: BTreeMap<String, String>,
}

impl MediaType {
    pub fn essence(&self) -> &str {
        &self.essence
    }

    pub fn parameter(&self, name: &str) -> Option<&str> {
        self.parameters
            .get(&name.to_ascii_lowercase())
            .map(String::as_str)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MultipartLimits {
    pub max_header_bytes: usize,
    pub max_part_bytes: usize,
    pub max_total_bytes: usize,
    pub max_parts: usize,
}

impl MultipartLimits {
    pub fn fixture() -> Self {
        Self {
            max_header_bytes: 8 * 1024,
            max_part_bytes: 1024 * 1024,
            max_total_bytes: 4 * 1024 * 1024,
            max_parts: 128,
        }
    }

    fn validate(self) -> Result<Self, MimeError> {
        (self.max_header_bytes > 0
            && self.max_part_bytes > 0
            && self.max_total_bytes > 0
            && self.max_parts > 0)
            .then_some(self)
            .ok_or(MimeError {
                code: "official.encode.mime.invalid_limits",
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MimePart {
    media_type: MediaType,
    body: Vec<u8>,
}

impl MimePart {
    pub fn fixture(media_type: MediaType, body: impl Into<Vec<u8>>) -> Self {
        Self {
            media_type,
            body: body.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MimePartReader {
    media_type: MediaType,
    body: Vec<u8>,
}

impl MimePartReader {
    pub fn media_type(&self) -> &MediaType {
        &self.media_type
    }

    pub fn body(&self) -> &[u8] {
        &self.body
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultipartReader {
    parts: VecDeque<MimePartReader>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultipartWriter {
    boundary: String,
    written_parts: usize,
}

impl MultipartWriter {
    pub fn fixture(boundary: impl Into<String>) -> Result<Self, MimeError> {
        Ok(multipart(&Boundary::fixture(boundary)?))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MimeError {
    pub code: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TomlOptions {
    pub max_input_bytes: usize,
    pub max_output_bytes: usize,
    pub max_depth: usize,
    pub reject_duplicate_keys: bool,
}

impl Default for TomlOptions {
    fn default() -> Self {
        Self {
            max_input_bytes: 16 * 1024 * 1024,
            max_output_bytes: 16 * 1024 * 1024,
            max_depth: 128,
            reject_duplicate_keys: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TomlCodecError {
    pub code: &'static str,
    pub message: String,
}

impl TomlCodecError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        let mut message = message.into();
        if message.len() > 256 {
            let mut boundary = 256;
            while !message.is_char_boundary(boundary) {
                boundary -= 1;
            }
            message.truncate(boundary);
        }
        Self { code, message }
    }
}

pub trait TomlDecode: Sized {
    fn decode_toml(value: serde_json::Value) -> Result<Self, TomlCodecError>;
}

pub trait TomlEncode {
    fn encode_toml(&self) -> Result<serde_json::Value, TomlCodecError>;
}

impl TomlDecode for crate::data::json::Json {
    fn decode_toml(value: serde_json::Value) -> Result<Self, TomlCodecError> {
        Ok(Self::from_serde(value))
    }
}

impl TomlEncode for crate::data::json::Json {
    fn encode_toml(&self) -> Result<serde_json::Value, TomlCodecError> {
        Ok(self.as_serde().clone())
    }
}

fn validate_toml_options(options: TomlOptions) -> Result<TomlOptions, TomlCodecError> {
    (options.max_input_bytes > 0
        && options.max_output_bytes > 0
        && options.max_depth > 0
        && options.reject_duplicate_keys)
        .then_some(options)
        .ok_or_else(|| {
            TomlCodecError::new(
                "official.encode.toml.invalid_options",
                "TOML limits must be positive and duplicate-key rejection must remain enabled",
            )
        })
}

fn toml_to_json(
    value: toml::Value,
    depth: usize,
    max_depth: usize,
) -> Result<serde_json::Value, TomlCodecError> {
    if depth > max_depth {
        return Err(TomlCodecError::new(
            "official.encode.toml.depth_limit_exceeded",
            "TOML nesting depth limit exceeded",
        ));
    }
    match value {
        toml::Value::String(value) => Ok(serde_json::Value::String(value)),
        toml::Value::Integer(value) => Ok(serde_json::Value::Number(value.into())),
        toml::Value::Float(value) => serde_json::Number::from_f64(value)
            .map(serde_json::Value::Number)
            .ok_or_else(|| {
                TomlCodecError::new(
                    "official.encode.toml.non_finite_number",
                    "TOML contains a non-finite number",
                )
            }),
        toml::Value::Boolean(value) => Ok(serde_json::Value::Bool(value)),
        toml::Value::Datetime(_) => Err(TomlCodecError::new(
            "official.encode.toml.unsupported_datetime",
            "the Json typed pilot does not coerce TOML datetime values",
        )),
        toml::Value::Array(values) => values
            .into_iter()
            .map(|value| toml_to_json(value, depth + 1, max_depth))
            .collect::<Result<Vec<_>, _>>()
            .map(serde_json::Value::Array),
        toml::Value::Table(values) => values
            .into_iter()
            .map(|(key, value)| toml_to_json(value, depth + 1, max_depth).map(|value| (key, value)))
            .collect::<Result<serde_json::Map<_, _>, _>>()
            .map(serde_json::Value::Object),
    }
}

fn json_to_toml(
    value: serde_json::Value,
    depth: usize,
    max_depth: usize,
) -> Result<toml::Value, TomlCodecError> {
    if depth > max_depth {
        return Err(TomlCodecError::new(
            "official.encode.toml.depth_limit_exceeded",
            "TOML nesting depth limit exceeded",
        ));
    }
    match value {
        serde_json::Value::Null => Err(TomlCodecError::new(
            "official.encode.toml.unsupported_null",
            "TOML has no null value",
        )),
        serde_json::Value::Bool(value) => Ok(toml::Value::Boolean(value)),
        serde_json::Value::Number(value) => {
            if let Some(value) = value.as_i64() {
                Ok(toml::Value::Integer(value))
            } else if let Some(value) = value.as_u64() {
                i64::try_from(value).map(toml::Value::Integer).map_err(|_| {
                    TomlCodecError::new(
                        "official.encode.toml.integer_out_of_range",
                        "integer is outside the TOML signed 64-bit range",
                    )
                })
            } else {
                value.as_f64().map(toml::Value::Float).ok_or_else(|| {
                    TomlCodecError::new(
                        "official.encode.toml.non_finite_number",
                        "number cannot be represented by TOML",
                    )
                })
            }
        }
        serde_json::Value::String(value) => Ok(toml::Value::String(value)),
        serde_json::Value::Array(values) => values
            .into_iter()
            .map(|value| json_to_toml(value, depth + 1, max_depth))
            .collect::<Result<Vec<_>, _>>()
            .map(toml::Value::Array),
        serde_json::Value::Object(values) => values
            .into_iter()
            .map(|(key, value)| json_to_toml(value, depth + 1, max_depth).map(|value| (key, value)))
            .collect::<Result<toml::map::Map<_, _>, _>>()
            .map(toml::Value::Table),
    }
}

pub fn toml_decode<T: TomlDecode>(text: &str, options: TomlOptions) -> Result<T, TomlCodecError> {
    let options = validate_toml_options(options)?;
    if text.len() > options.max_input_bytes {
        return Err(TomlCodecError::new(
            "official.encode.toml.input_limit_exceeded",
            "TOML input byte limit exceeded",
        ));
    }
    let value = text.parse::<toml::Value>().map_err(|error| {
        TomlCodecError::new("official.encode.toml.invalid_input", error.to_string())
    })?;
    T::decode_toml(toml_to_json(value, 1, options.max_depth)?)
}

pub fn toml_encode<T: TomlEncode>(value: &T) -> Result<String, TomlCodecError> {
    toml_encode_with_options(value, TomlOptions::default())
}

fn toml_encode_with_options<T: TomlEncode>(
    value: &T,
    options: TomlOptions,
) -> Result<String, TomlCodecError> {
    let options = validate_toml_options(options)?;
    let value = json_to_toml(value.encode_toml()?, 1, options.max_depth)?;
    if !matches!(value, toml::Value::Table(_)) {
        return Err(TomlCodecError::new(
            "official.encode.toml.root_must_be_table",
            "the Json typed pilot requires an object at the TOML document root",
        ));
    }
    let encoded = toml::to_string(&value).map_err(|error| {
        TomlCodecError::new("official.encode.toml.invalid_value", error.to_string())
    })?;
    if encoded.len() > options.max_output_bytes {
        return Err(TomlCodecError::new(
            "official.encode.toml.output_limit_exceeded",
            "TOML output byte limit exceeded",
        ));
    }
    Ok(encoded)
}

fn is_token(value: &str) -> bool {
    !value.is_empty()
        && value.is_ascii()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte))
}

fn parse_parameter_value(value: &str) -> Result<String, MimeError> {
    if let Some(quoted) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
        let mut output = String::new();
        let mut escaped = false;
        for character in quoted.chars() {
            if escaped {
                if !matches!(character, '"' | '\\') {
                    return Err(MimeError {
                        code: "official.encode.mime.invalid_escape",
                    });
                }
                output.push(character);
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '\r' || character == '\n' || character.is_control() {
                return Err(MimeError {
                    code: "official.encode.mime.header_injection",
                });
            } else {
                output.push(character);
            }
        }
        if escaped {
            return Err(MimeError {
                code: "official.encode.mime.invalid_escape",
            });
        }
        Ok(output)
    } else if is_token(value) {
        Ok(value.into())
    } else {
        Err(MimeError {
            code: "official.encode.mime.invalid_parameter",
        })
    }
}

pub fn parse_media_type(text: &str) -> Result<MediaType, MimeError> {
    if text.len() > 8 * 1024 || text.contains(['\r', '\n']) {
        return Err(MimeError {
            code: "official.encode.mime.header_injection",
        });
    }
    let mut segments = text.split(';');
    let essence = segments.next().unwrap_or_default().trim();
    let Some((major, minor)) = essence.split_once('/') else {
        return Err(MimeError {
            code: "official.encode.mime.invalid_media_type",
        });
    };
    if !is_token(major) || !is_token(minor) {
        return Err(MimeError {
            code: "official.encode.mime.invalid_media_type",
        });
    }
    let mut parameters = BTreeMap::new();
    for segment in segments {
        let Some((name, value)) = segment.trim().split_once('=') else {
            return Err(MimeError {
                code: "official.encode.mime.invalid_parameter",
            });
        };
        let name = name.trim().to_ascii_lowercase();
        if !is_token(&name) || parameters.contains_key(&name) {
            return Err(MimeError {
                code: "official.encode.mime.duplicate_parameter",
            });
        }
        parameters.insert(name, parse_parameter_value(value.trim())?);
    }
    Ok(MediaType {
        essence: format!(
            "{}/{}",
            major.to_ascii_lowercase(),
            minor.to_ascii_lowercase()
        ),
        parameters,
    })
}

pub fn format_media_type(value: &MediaType) -> String {
    let mut output = value.essence.clone();
    for (name, value) in &value.parameters {
        output.push_str("; ");
        output.push_str(name);
        output.push('=');
        if is_token(value) {
            output.push_str(value);
        } else {
            output.push('"');
            for character in value.chars() {
                if matches!(character, '"' | '\\') {
                    output.push('\\');
                }
                output.push(character);
            }
            output.push('"');
        }
    }
    output
}

pub fn multipart(boundary: &Boundary) -> MultipartWriter {
    MultipartWriter {
        boundary: boundary.0.clone(),
        written_parts: 0,
    }
}

fn render_part(
    writer: &MultipartWriter,
    part: &MimePart,
    limits: MultipartLimits,
) -> Result<Vec<u8>, MimeError> {
    let limits = limits.validate()?;
    if writer.written_parts >= limits.max_parts || part.body.len() > limits.max_part_bytes {
        return Err(MimeError {
            code: "official.encode.mime.limit_exceeded",
        });
    }
    let media_type = format_media_type(&part.media_type);
    let header = format!("Content-Type: {media_type}\r\n\r\n");
    if header.len() > limits.max_header_bytes {
        return Err(MimeError {
            code: "official.encode.mime.limit_exceeded",
        });
    }
    let mut rendered = format!("--{}\r\n", writer.boundary).into_bytes();
    rendered.extend_from_slice(header.as_bytes());
    rendered.extend_from_slice(&part.body);
    rendered.extend_from_slice(b"\r\n");
    if rendered.len() > limits.max_total_bytes {
        return Err(MimeError {
            code: "official.encode.mime.limit_exceeded",
        });
    }
    Ok(rendered)
}

pub fn write_part(
    writer: &mut MultipartWriter,
    output: &mut Vec<u8>,
    part: MimePart,
    limits: MultipartLimits,
) -> Result<(), MimeError> {
    let rendered = render_part(writer, &part, limits)?;
    let Some(total) = output.len().checked_add(rendered.len()) else {
        return Err(MimeError {
            code: "official.encode.mime.limit_exceeded",
        });
    };
    if total > limits.max_total_bytes {
        return Err(MimeError {
            code: "official.encode.mime.limit_exceeded",
        });
    }
    output.extend_from_slice(&rendered);
    writer.written_parts += 1;
    Ok(())
}

pub fn finish(writer: MultipartWriter, output: &mut Vec<u8>) -> Result<(), MimeError> {
    output.extend_from_slice(format!("--{}--\r\n", writer.boundary).as_bytes());
    Ok(())
}

pub fn reader(
    input: Vec<u8>,
    boundary: &Boundary,
    limits: MultipartLimits,
) -> Result<MultipartReader, MimeError> {
    let limits = limits.validate()?;
    if input.len() > limits.max_total_bytes {
        return Err(MimeError {
            code: "official.encode.mime.limit_exceeded",
        });
    }
    let delimiter = format!("--{}", boundary.0).into_bytes();
    let mut cursor = 0usize;
    let mut parts = VecDeque::new();
    loop {
        if input.get(cursor..cursor + delimiter.len()) != Some(delimiter.as_slice()) {
            return Err(MimeError {
                code: "official.encode.mime.invalid_multipart",
            });
        }
        cursor += delimiter.len();
        if input.get(cursor..cursor + 4) == Some(b"--\r\n") {
            cursor += 4;
            break;
        }
        if input.get(cursor..cursor + 2) != Some(b"\r\n") {
            return Err(MimeError {
                code: "official.encode.mime.invalid_multipart",
            });
        }
        cursor += 2;
        let remaining = &input[cursor..];
        let Some(header_end) = remaining
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
        else {
            return Err(MimeError {
                code: "official.encode.mime.truncated",
            });
        };
        if header_end > limits.max_header_bytes {
            return Err(MimeError {
                code: "official.encode.mime.limit_exceeded",
            });
        }
        let header = std::str::from_utf8(&remaining[..header_end]).map_err(|_| MimeError {
            code: "official.encode.mime.invalid_header",
        })?;
        let Some(value) = header.strip_prefix("Content-Type: ") else {
            return Err(MimeError {
                code: "official.encode.mime.invalid_header",
            });
        };
        if value.contains("\r\n") {
            return Err(MimeError {
                code: "official.encode.mime.duplicate_header",
            });
        }
        let media_type = parse_media_type(value)?;
        cursor += header_end + 4;
        let marker = [b"\r\n".as_slice(), delimiter.as_slice()].concat();
        let Some(body_end) = input[cursor..]
            .windows(marker.len())
            .position(|window| window == marker)
        else {
            return Err(MimeError {
                code: "official.encode.mime.truncated",
            });
        };
        if body_end > limits.max_part_bytes || parts.len() >= limits.max_parts {
            return Err(MimeError {
                code: "official.encode.mime.limit_exceeded",
            });
        }
        parts.push_back(MimePartReader {
            media_type,
            body: input[cursor..cursor + body_end].to_vec(),
        });
        cursor += body_end + 2;
    }
    if cursor != input.len() {
        return Err(MimeError {
            code: "official.encode.mime.trailing_data",
        });
    }
    Ok(MultipartReader { parts })
}

pub fn next_part(reader: &mut MultipartReader) -> Result<Option<MimePartReader>, MimeError> {
    Ok(reader.parts.pop_front())
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
enum AbiValue {
    Boundary(Boundary),
    Error(MimeError),
    Input(Vec<u8>),
    Limits(MultipartLimits),
    MediaType(MediaType),
    MediaTypeResult(Result<MediaType, MimeError>),
    NextPartResult(Result<Option<MimePartReader>, MimeError>),
    Writer(MultipartWriter),
    Reader(MultipartReader),
    Part(MimePart),
    Output(Vec<u8>),
    Text(String),
    Result(Result<(), MimeError>),
}

fn abi_value(value: AbiValue) -> *mut c_void {
    into_abi_handle(AbiHandleKind::OfficialEncodeValue, value)
}

fn boundary_error() -> *mut c_void {
    abi_value(AbiValue::Error(MimeError {
        code: "official.encode.mime.invalid_value",
    }))
}

unsafe fn cloned(pointer: *mut c_void) -> Result<AbiValue, ()> {
    unsafe {
        with_abi_handle_ref(pointer, AbiHandleKind::OfficialEncodeValue, Clone::clone)
            .map_err(|_| ())
    }
}

unsafe fn toml_options_from_value(value: *mut c_void) -> Result<TomlOptions, TomlCodecError> {
    if value.is_null() {
        return Ok(TomlOptions::default());
    }
    let positive = |value: *mut c_void, name: &'static str| unsafe {
        usize::try_from(crate::config_i64_from_value(value).map_err(|_| {
            TomlCodecError::new(
                "official.encode.toml.invalid_options",
                format!("{name} must be Int"),
            )
        })?)
        .ok()
        .filter(|value| *value > 0)
        .ok_or_else(|| {
            TomlCodecError::new(
                "official.encode.toml.invalid_options",
                format!("{name} must be positive"),
            )
        })
    };
    validate_toml_options(TomlOptions {
        max_depth: positive(crate::net_field_ptr(value, 0), "max_depth")?,
        max_input_bytes: positive(crate::net_field_ptr(value, 1), "max_input_bytes")?,
        max_output_bytes: positive(crate::net_field_ptr(value, 2), "max_output_bytes")?,
        reject_duplicate_keys: crate::config_bool_from_value(crate::net_field_ptr(value, 3))
            .map_err(|_| {
                TomlCodecError::new(
                    "official.encode.toml.invalid_options",
                    "reject_duplicate_keys must be Bool",
                )
            })?,
    })
}

unsafe fn toml_text(value: crate::parse::ffi::reml_string_t) -> Result<String, TomlCodecError> {
    if value.length < 0 || (value.length > 0 && value.data.is_null()) {
        return Err(TomlCodecError::new(
            "official.encode.toml.invalid_input",
            "invalid Text carrier",
        ));
    }
    let bytes = if value.length == 0 {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(value.data, value.length as usize) }
    };
    std::str::from_utf8(bytes).map(str::to_owned).map_err(|_| {
        TomlCodecError::new(
            "official.encode.toml.invalid_input",
            "TOML input must be UTF-8 Text",
        )
    })
}

unsafe fn toml_error_payload(error: &TomlCodecError) -> *mut c_void {
    let code = unsafe { crate::runtime_box_string(error.code) };
    let message = unsafe { crate::runtime_box_string(&error.message) };
    unsafe { crate::runtime_owned_record(vec![code, message]) }
}

unsafe fn toml_result_payload<T>(
    result: Result<T, TomlCodecError>,
    ok: impl FnOnce(T) -> *mut c_void,
) -> *mut c_void {
    match result {
        Ok(value) => unsafe { crate::reml_result_ok_payload(ok(value)) },
        Err(error) => unsafe { crate::reml_result_err_payload(toml_error_payload(&error)) },
    }
}

fn toml_panic_result() -> *mut c_void {
    unsafe {
        crate::reml_result_err_payload(toml_error_payload(&TomlCodecError::new(
            "official.encode.toml.panic",
            "TOML codec boundary panic",
        )))
    }
}

#[export_name = "reml_official_encode_toml_decode_v1"]
pub extern "C" fn toml_decode_v1(
    text: crate::parse::ffi::reml_string_t,
    options: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let result = toml_options_from_value(options).and_then(|options| {
            let text = toml_text(text)?;
            toml_decode::<crate::data::json::Json>(&text, options)
        });
        toml_result_payload(result, crate::runtime_json_value)
    }))
    .unwrap_or_else(|_| toml_panic_result())
}

#[export_name = "reml_official_encode_toml_encode_v1"]
pub extern "C" fn toml_encode_v1(value: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let result = crate::runtime_json_from_value(value)
            .ok_or_else(|| {
                TomlCodecError::new(
                    "official.encode.toml.invalid_value",
                    "typed TOML pilot requires a Json value",
                )
            })
            .and_then(toml_encode);
        toml_result_payload(result, |text| crate::runtime_box_string(&text))
    }))
    .unwrap_or_else(|_| toml_panic_result())
}

#[export_name = "reml_official_encode_mime_format_media_type_v1"]
pub extern "C" fn mime_format_media_type_v1(value: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        match cloned(value) {
            Ok(AbiValue::MediaType(value)) => abi_value(AbiValue::Text(format_media_type(&value))),
            _ => boundary_error(),
        }
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_official_encode_mime_multipart_v1"]
pub extern "C" fn mime_multipart_v1(boundary: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        match cloned(boundary) {
            Ok(AbiValue::Boundary(boundary)) => abi_value(AbiValue::Writer(multipart(&boundary))),
            _ => boundary_error(),
        }
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_official_encode_mime_parse_media_type_v1"]
pub extern "C" fn mime_parse_media_type_v1(text: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        match take_abi_handle(text, AbiHandleKind::OfficialEncodeValue) {
            Ok(AbiValue::Text(text)) => {
                abi_value(AbiValue::MediaTypeResult(parse_media_type(&text)))
            }
            _ => boundary_error(),
        }
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_official_encode_mime_reader_v1"]
pub extern "C" fn mime_reader_v1(
    input: *mut c_void,
    boundary: *mut c_void,
    limits: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let (Ok(AbiValue::Boundary(boundary)), Ok(AbiValue::Limits(limits))) =
            (cloned(boundary), cloned(limits))
        else {
            return boundary_error();
        };
        match take_abi_handle(input, AbiHandleKind::OfficialEncodeValue) {
            Ok(AbiValue::Input(input)) => match reader(input, &boundary, limits) {
                Ok(reader) => abi_value(AbiValue::Reader(reader)),
                Err(error) => abi_value(AbiValue::Error(error)),
            },
            _ => boundary_error(),
        }
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_official_encode_mime_next_part_v1"]
pub extern "C" fn mime_next_part_v1(reader: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        match with_abi_handle_mut(
            reader,
            AbiHandleKind::OfficialEncodeValue,
            |value| match value {
                AbiValue::Reader(reader) => Some(next_part(reader)),
                _ => None,
            },
        ) {
            Ok(Some(result)) => abi_value(AbiValue::NextPartResult(result)),
            _ => boundary_error(),
        }
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_official_encode_mime_write_part_v1"]
pub extern "C" fn mime_write_part_v1(
    writer: *mut c_void,
    output: *mut c_void,
    part: *mut c_void,
    limits: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let (Ok(AbiValue::Writer(writer_snapshot)), Ok(AbiValue::Limits(limits))) =
            (cloned(writer), cloned(limits))
        else {
            return boundary_error();
        };
        if !matches!(cloned(output), Ok(AbiValue::Output(_))) {
            return boundary_error();
        }
        let Ok(AbiValue::Part(part)) = take_abi_handle(part, AbiHandleKind::OfficialEncodeValue)
        else {
            return boundary_error();
        };
        let rendered = match render_part(&writer_snapshot, &part, limits) {
            Ok(rendered) => rendered,
            Err(error) => return abi_value(AbiValue::Result(Err(error))),
        };
        let output_result = with_abi_handle_mut(
            output,
            AbiHandleKind::OfficialEncodeValue,
            |value| match value {
                AbiValue::Output(output)
                    if output
                        .len()
                        .checked_add(rendered.len())
                        .is_some_and(|total| total <= limits.max_total_bytes) =>
                {
                    output.extend_from_slice(&rendered);
                    true
                }
                _ => false,
            },
        );
        if !matches!(output_result, Ok(true)) {
            return abi_value(AbiValue::Result(Err(MimeError {
                code: "official.encode.mime.limit_exceeded",
            })));
        }
        let writer_result = with_abi_handle_mut(
            writer,
            AbiHandleKind::OfficialEncodeValue,
            |value| match value {
                AbiValue::Writer(writer) => {
                    writer.written_parts += 1;
                    true
                }
                _ => false,
            },
        );
        if matches!(writer_result, Ok(true)) {
            abi_value(AbiValue::Result(Ok(())))
        } else {
            boundary_error()
        }
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_official_encode_mime_finish_v1"]
pub extern "C" fn mime_finish_v1(writer: *mut c_void, output: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Ok(AbiValue::Writer(writer)) =
            take_abi_handle(writer, AbiHandleKind::OfficialEncodeValue)
        else {
            return boundary_error();
        };
        let Ok(result) =
            with_abi_handle_mut(
                output,
                AbiHandleKind::OfficialEncodeValue,
                |value| match value {
                    AbiValue::Output(output) => Some(finish(writer, output)),
                    _ => None,
                },
            )
        else {
            return boundary_error();
        };
        match result {
            Some(result) => abi_value(AbiValue::Result(result)),
            None => boundary_error(),
        }
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_official_encode_value_release_v1"]
pub extern "C" fn encode_value_release_v1(value: *mut c_void) -> bool {
    unsafe { release_abi_handle::<AbiValue>(value, AbiHandleKind::OfficialEncodeValue).is_ok() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finish_is_terminal_and_writes_one_closing_boundary() {
        let writer = abi_value(AbiValue::Writer(
            MultipartWriter::fixture("fixture").unwrap(),
        ));
        let output = abi_value(AbiValue::Output(Vec::new()));
        let first = mime_finish_v1(writer, output);
        assert!(!first.is_null());
        let second = mime_finish_v1(writer, output);
        assert!(!second.is_null());
        let bytes = unsafe {
            with_abi_handle_mut(
                output,
                AbiHandleKind::OfficialEncodeValue,
                |value| match value {
                    AbiValue::Output(value) => value.clone(),
                    _ => Vec::new(),
                },
            )
            .unwrap()
        };
        assert_eq!(bytes, b"--fixture--\r\n");
        let second_error = unsafe {
            with_abi_handle_mut(
                second,
                AbiHandleKind::OfficialEncodeValue,
                |value| match value {
                    AbiValue::Error(error) => Some(error.code),
                    _ => None,
                },
            )
            .unwrap()
        };
        assert_eq!(second_error, Some("official.encode.mime.invalid_value"));
        assert!(encode_value_release_v1(first));
        assert!(encode_value_release_v1(second));
        assert!(encode_value_release_v1(output));
    }

    #[test]
    fn archive_handle_kind_cannot_cross_into_encode_package() {
        let foreign = into_abi_handle(AbiHandleKind::OfficialArchiveValue, ());
        let output = abi_value(AbiValue::Output(Vec::new()));
        let result = mime_finish_v1(foreign, output);
        let code = unsafe {
            with_abi_handle_mut(
                result,
                AbiHandleKind::OfficialEncodeValue,
                |value| match value {
                    AbiValue::Error(error) => Some(error.code),
                    _ => None,
                },
            )
            .unwrap()
        };
        assert_eq!(code, Some("official.encode.mime.invalid_value"));
        assert!(unsafe {
            release_abi_handle::<()>(foreign, AbiHandleKind::OfficialArchiveValue).is_ok()
        });
        assert!(encode_value_release_v1(result));
        assert!(encode_value_release_v1(output));
    }

    #[test]
    fn media_type_round_trip_is_canonical_and_rejects_injection() {
        let parsed = parse_media_type("Text/Plain; Charset=\"utf-8\"; format=flowed").unwrap();
        assert_eq!(parsed.essence(), "text/plain");
        assert_eq!(parsed.parameter("CHARSET"), Some("utf-8"));
        assert_eq!(
            format_media_type(&parsed),
            "text/plain; charset=utf-8; format=flowed"
        );
        assert_eq!(
            parse_media_type(&format_media_type(&parsed)).unwrap(),
            parsed
        );
        assert_eq!(
            parse_media_type("text/plain; charset=utf-8; CHARSET=latin1")
                .unwrap_err()
                .code,
            "official.encode.mime.duplicate_parameter"
        );
        assert_eq!(
            parse_media_type("text/plain\r\nX-Injected: yes")
                .unwrap_err()
                .code,
            "official.encode.mime.header_injection"
        );
    }

    #[test]
    fn multipart_write_read_and_early_part_drop_preserve_owner_boundaries() {
        let boundary = Boundary::fixture("fixture-boundary").unwrap();
        let media_type = parse_media_type("text/plain; charset=utf-8").unwrap();
        let limits = MultipartLimits::fixture();
        let mut writer = multipart(&boundary);
        let mut output = Vec::new();
        write_part(
            &mut writer,
            &mut output,
            MimePart::fixture(media_type.clone(), b"first".to_vec()),
            limits,
        )
        .unwrap();
        write_part(
            &mut writer,
            &mut output,
            MimePart::fixture(media_type.clone(), b"second".to_vec()),
            limits,
        )
        .unwrap();
        finish(writer, &mut output).unwrap();

        let mut reader = reader(output, &boundary, limits).unwrap();
        let first = next_part(&mut reader).unwrap().unwrap();
        assert_eq!(first.body(), b"first");
        assert_eq!(first.media_type(), &media_type);
        drop(first);
        assert_eq!(next_part(&mut reader).unwrap().unwrap().body(), b"second");
        assert!(next_part(&mut reader).unwrap().is_none());
    }

    #[test]
    fn multipart_limits_fail_before_output_mutation() {
        let boundary = Boundary::fixture("fixture").unwrap();
        let media_type = parse_media_type("application/octet-stream").unwrap();
        let mut writer = multipart(&boundary);
        let mut output = b"prefix".to_vec();
        let limits = MultipartLimits {
            max_part_bytes: 2,
            ..MultipartLimits::fixture()
        };
        let error = write_part(
            &mut writer,
            &mut output,
            MimePart::fixture(media_type, b"too-large".to_vec()),
            limits,
        )
        .unwrap_err();
        assert_eq!(error.code, "official.encode.mime.limit_exceeded");
        assert_eq!(output, b"prefix");
        assert_eq!(writer.written_parts, 0);
    }

    #[test]
    fn typed_toml_json_pilot_is_canonical_and_bounded() {
        let options = TomlOptions::default();
        let decoded = toml_decode::<crate::data::json::Json>(
            "name = \"reml\"\nenabled = true\nports = [1, 2]\n",
            options,
        )
        .unwrap();
        assert_eq!(decoded.as_serde()["name"], "reml");
        assert_eq!(decoded.as_serde()["enabled"], true);
        assert_eq!(decoded.as_serde()["ports"], serde_json::json!([1, 2]));

        let encoded = toml_encode(&decoded).unwrap();
        let reparsed = toml_decode::<crate::data::json::Json>(&encoded, options).unwrap();
        assert_eq!(reparsed, decoded);

        let input_error = toml_decode::<crate::data::json::Json>(
            "name = \"too large\"",
            TomlOptions {
                max_input_bytes: 4,
                ..options
            },
        )
        .unwrap_err();
        assert_eq!(
            input_error.code,
            "official.encode.toml.input_limit_exceeded"
        );

        let output_error = toml_encode_with_options(
            &decoded,
            TomlOptions {
                max_output_bytes: 4,
                ..options
            },
        )
        .unwrap_err();
        assert_eq!(
            output_error.code,
            "official.encode.toml.output_limit_exceeded"
        );
    }

    #[test]
    fn typed_toml_rejects_duplicate_datetime_depth_and_lossy_values() {
        let options = TomlOptions::default();
        assert_eq!(
            toml_decode::<crate::data::json::Json>("a = 1\na = 2\n", options)
                .unwrap_err()
                .code,
            "official.encode.toml.invalid_input"
        );
        assert_eq!(
            toml_decode::<crate::data::json::Json>("created = 1979-05-27T07:32:00Z\n", options,)
                .unwrap_err()
                .code,
            "official.encode.toml.unsupported_datetime"
        );
        assert_eq!(
            toml_decode::<crate::data::json::Json>(
                "[a.b]\nvalue = 1\n",
                TomlOptions {
                    max_depth: 2,
                    ..options
                },
            )
            .unwrap_err()
            .code,
            "official.encode.toml.depth_limit_exceeded"
        );
        assert_eq!(
            toml_encode(&crate::data::json::Json::null())
                .unwrap_err()
                .code,
            "official.encode.toml.unsupported_null"
        );
        assert_eq!(
            toml_decode::<crate::data::json::Json>(
                "value = 1\n",
                TomlOptions {
                    reject_duplicate_keys: false,
                    ..options
                },
            )
            .unwrap_err()
            .code,
            "official.encode.toml.invalid_options"
        );
    }
}
