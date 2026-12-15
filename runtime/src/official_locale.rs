//! Compiled ICU4X data provider for `reml-official-locale`.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;

use icu_collator::options::{
    AlternateHandling, CaseLevel, CollatorOptions as IcuOptions, Strength,
};
use icu_collator::preferences::CollationNumericOrdering;
use icu_collator::{CollatorBorrowed, CollatorPreferences};
use icu_decimal::DecimalFormatter;
use icu_locale::provider::{Baked, LocaleLikelySubtagsExtendedV1, LocaleLikelySubtagsLanguageV1};
use icu_locale::{Locale, LocaleCanonicalizer};
use icu_plurals::{PluralCategory as IcuPluralCategory, PluralOperands, PluralRules};
use icu_provider::{DataProvider, DataRequest};
use once_cell::sync::Lazy;

use crate::text::LocaleId;

pub const DATA_VERSION: &str =
    "reml-official-locale/0.1;icu4x/2.1.1;compiled-data/locale-collator-decimal-plurals-v1";
const MAX_PATTERN_BYTES: usize = 65_536;
const MAX_ARGUMENTS: usize = 1_024;
const MAX_OUTPUT_BYTES: usize = 1_048_576;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LocaleErrorKind {
    InvalidLocale,
    UnsupportedLocale,
    InvalidOptions,
    MissingMessage,
    MissingArgument,
    InvalidPattern,
    InvalidDecimal,
    LimitExceeded,
    ProviderUnavailable,
    CapabilityDenied,
    SystemLocaleUnavailable,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocaleError {
    pub kind: LocaleErrorKind,
    pub code: &'static str,
    pub message: String,
    pub context: BTreeMap<String, String>,
}

impl LocaleError {
    fn new(kind: LocaleErrorKind, message: impl Into<String>) -> Self {
        let code = match kind {
            LocaleErrorKind::InvalidLocale => "official.locale.invalid_locale",
            LocaleErrorKind::UnsupportedLocale => "official.locale.unsupported_locale",
            LocaleErrorKind::InvalidOptions => "official.locale.invalid_options",
            LocaleErrorKind::MissingMessage => "official.locale.missing_message",
            LocaleErrorKind::MissingArgument => "official.locale.missing_argument",
            LocaleErrorKind::InvalidPattern => "official.locale.invalid_pattern",
            LocaleErrorKind::InvalidDecimal => "official.locale.invalid_decimal",
            LocaleErrorKind::LimitExceeded => "official.locale.limit_exceeded",
            LocaleErrorKind::ProviderUnavailable => "official.locale.provider_unavailable",
            LocaleErrorKind::CapabilityDenied => "official.locale.capability_denied",
            LocaleErrorKind::SystemLocaleUnavailable => "official.locale.system_locale_unavailable",
        };
        Self {
            kind,
            code,
            message: message.into(),
            context: BTreeMap::new(),
        }
    }

    fn with_context(mut self, key: &str, value: impl Into<String>) -> Self {
        self.context.insert(key.into(), value.into());
        self
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CollationOptions {
    pub sensitivity: String,
    pub numeric: bool,
    pub case_level: bool,
    pub alternate_shifted: bool,
    pub backward_second_level: bool,
}

impl Default for CollationOptions {
    fn default() -> Self {
        Self {
            sensitivity: "tertiary".into(),
            numeric: false,
            case_level: false,
            alternate_shifted: false,
            backward_second_level: false,
        }
    }
}

#[derive(Debug)]
pub struct Collator {
    inner: CollatorBorrowed<'static>,
    locale: LocaleId,
    options: CollationOptions,
}

impl Collator {
    pub fn locale(&self) -> &LocaleId {
        &self.locale
    }

    pub fn options(&self) -> &CollationOptions {
        &self.options
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MessageCatalog {
    pub default_locale: LocaleId,
    pub messages: BTreeMap<String, BTreeMap<String, String>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FormattedMessage {
    pub requested_locale: String,
    pub resolved_locale: String,
    pub text: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MessageValue {
    Text(String),
    Integer(i64),
    Decimal(Decimal),
    Boolean(bool),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Decimal {
    pub coefficient: i64,
    pub scale: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PluralKind {
    Cardinal,
    Ordinal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PluralCategory {
    Zero,
    One,
    Two,
    Few,
    Many,
    Other,
}

pub fn parse(tag: &str) -> Result<LocaleId, LocaleError> {
    if tag.is_empty() || tag.trim() != tag {
        return Err(LocaleError::new(
            LocaleErrorKind::InvalidLocale,
            "locale tag must be non-empty and must not contain surrounding whitespace",
        ));
    }
    let locale = tag.parse::<Locale>().map_err(|_| {
        LocaleError::new(
            LocaleErrorKind::InvalidLocale,
            "locale tag is not valid BCP-47",
        )
        .with_context("tag", tag)
    })?;
    LocaleId::parse(locale.to_string()).map_err(|_| {
        LocaleError::new(
            LocaleErrorKind::InvalidLocale,
            "locale tag cannot be represented by the canonical LocaleId",
        )
        .with_context("tag", tag)
    })
}

fn icu_locale(locale: &LocaleId) -> Result<Locale, LocaleError> {
    locale.canonical().parse::<Locale>().map_err(|_| {
        LocaleError::new(
            LocaleErrorKind::InvalidLocale,
            "canonical LocaleId is not accepted by ICU4X",
        )
        .with_context("locale", locale.canonical())
    })
}

pub(crate) fn data_locale(locale: &LocaleId) -> Result<Locale, LocaleError> {
    let mut parsed = icu_locale(locale)?;
    LocaleCanonicalizer::new_extended().canonicalize(&mut parsed);
    let language = parsed.id.language;
    if language.is_unknown() {
        return Ok(parsed);
    }
    let unavailable = |error: icu_provider::DataError| {
        LocaleError::new(
            LocaleErrorKind::ProviderUnavailable,
            "compiled locale language data is unavailable",
        )
        .with_context("provider", error.to_string())
    };
    let data = <Baked as DataProvider<LocaleLikelySubtagsLanguageV1>>::load(
        &Baked,
        DataRequest::default(),
    )
    .map_err(unavailable)?;
    let key = language.to_tinystr().to_unvalidated();
    if data.payload.get().language.get(&key).is_some() {
        return Ok(parsed);
    }
    let extended = <Baked as DataProvider<LocaleLikelySubtagsExtendedV1>>::load(
        &Baked,
        DataRequest::default(),
    )
    .map_err(unavailable)?;
    if extended.payload.get().language.get(&key).is_some() {
        return Ok(parsed);
    }
    Err(LocaleError::new(
        LocaleErrorKind::UnsupportedLocale,
        "language is absent from the compiled locale data",
    )
    .with_context("locale", locale.canonical()))
}

pub fn collator(locale: &LocaleId, options: &CollationOptions) -> Result<Collator, LocaleError> {
    if options.backward_second_level {
        return Err(LocaleError::new(
            LocaleErrorKind::InvalidOptions,
            "backward_second_level is not settable by the pinned ICU4X provider",
        ));
    }
    let mut icu_options = IcuOptions::default();
    icu_options.strength = Some(match options.sensitivity.as_str() {
        "primary" => Strength::Primary,
        "secondary" => Strength::Secondary,
        "tertiary" => Strength::Tertiary,
        "quaternary" => Strength::Quaternary,
        "identical" => Strength::Identical,
        other => {
            return Err(LocaleError::new(
                LocaleErrorKind::InvalidOptions,
                "unknown collation sensitivity",
            )
            .with_context("sensitivity", other))
        }
    });
    icu_options.case_level = Some(if options.case_level {
        CaseLevel::On
    } else {
        CaseLevel::Off
    });
    icu_options.alternate_handling = Some(if options.alternate_shifted {
        AlternateHandling::Shifted
    } else {
        AlternateHandling::NonIgnorable
    });
    let icu_locale = data_locale(locale)?;
    let mut preferences = CollatorPreferences::from(&icu_locale);
    preferences.numeric_ordering = Some(if options.numeric {
        CollationNumericOrdering::True
    } else {
        CollationNumericOrdering::False
    });
    let inner = CollatorBorrowed::try_new(preferences, icu_options).map_err(|error| {
        LocaleError::new(
            LocaleErrorKind::UnsupportedLocale,
            "collation data is unavailable for the requested locale",
        )
        .with_context("locale", locale.canonical())
        .with_context("provider", error.to_string())
    })?;
    Ok(Collator {
        inner,
        locale: locale.clone(),
        options: options.clone(),
    })
}

pub fn compare(collator: &Collator, left: &str, right: &str) -> std::cmp::Ordering {
    collator.inner.compare(left, right)
}

pub const fn data_version() -> &'static str {
    DATA_VERSION
}

fn decimal_text(value: Decimal) -> Result<String, LocaleError> {
    let scale = usize::try_from(value.scale)
        .ok()
        .filter(|scale| *scale <= 18)
        .ok_or_else(|| {
            LocaleError::new(
                LocaleErrorKind::InvalidDecimal,
                "decimal scale must be in 0..=18",
            )
            .with_context("scale", value.scale.to_string())
        })?;
    let negative = value.coefficient.is_negative();
    let mut digits = value.coefficient.unsigned_abs().to_string();
    if scale > 0 {
        if digits.len() <= scale {
            digits.insert_str(0, &"0".repeat(scale + 1 - digits.len()));
        }
        digits.insert(digits.len() - scale, '.');
    }
    if negative {
        digits.insert(0, '-');
    }
    Ok(digits)
}

pub fn plural_category(
    locale: &LocaleId,
    value: Decimal,
    kind: PluralKind,
) -> Result<PluralCategory, LocaleError> {
    let locale = data_locale(locale)?;
    let rules = match kind {
        PluralKind::Cardinal => PluralRules::try_new_cardinal((&locale).into()),
        PluralKind::Ordinal => PluralRules::try_new_ordinal((&locale).into()),
    }
    .map_err(|error| {
        LocaleError::new(
            LocaleErrorKind::UnsupportedLocale,
            "plural data is unavailable for the requested locale",
        )
        .with_context("provider", error.to_string())
    })?;
    let text = decimal_text(value)?;
    let decimal = text.parse::<fixed_decimal::Decimal>().map_err(|_| {
        LocaleError::new(
            LocaleErrorKind::InvalidDecimal,
            "invalid plural decimal operand",
        )
        .with_context("value", &text)
    })?;
    let operands = PluralOperands::from(&decimal);
    Ok(match rules.category_for(operands) {
        IcuPluralCategory::Zero => PluralCategory::Zero,
        IcuPluralCategory::One => PluralCategory::One,
        IcuPluralCategory::Two => PluralCategory::Two,
        IcuPluralCategory::Few => PluralCategory::Few,
        IcuPluralCategory::Many => PluralCategory::Many,
        IcuPluralCategory::Other => PluralCategory::Other,
    })
}

fn format_value(locale: &LocaleId, value: &MessageValue) -> Result<String, LocaleError> {
    match value {
        MessageValue::Text(value) => Ok(value.clone()),
        MessageValue::Boolean(value) => Ok(value.to_string()),
        MessageValue::Integer(value) => format_decimal(
            locale,
            Decimal {
                coefficient: *value,
                scale: 0,
            },
        ),
        MessageValue::Decimal(value) => format_decimal(locale, *value),
    }
}

fn format_decimal(locale: &LocaleId, value: Decimal) -> Result<String, LocaleError> {
    let locale = data_locale(locale)?;
    let formatter =
        DecimalFormatter::try_new((&locale).into(), Default::default()).map_err(|error| {
            LocaleError::new(
                LocaleErrorKind::UnsupportedLocale,
                "decimal data is unavailable for the requested locale",
            )
            .with_context("provider", error.to_string())
        })?;
    let text = decimal_text(value)?;
    let decimal = text.parse::<fixed_decimal::Decimal>().map_err(|_| {
        LocaleError::new(LocaleErrorKind::InvalidDecimal, "invalid decimal value")
            .with_context("value", text)
    })?;
    Ok(formatter.format_to_string(&decimal))
}

fn catalog_pattern<'a>(
    catalog: &'a MessageCatalog,
    locale: &LocaleId,
    key: &str,
) -> Result<(&'a str, &'a str), LocaleError> {
    let exact = locale.canonical();
    let language = exact.split('-').next().unwrap_or(exact);
    let fallback = catalog.default_locale.canonical();
    let candidates = [exact, language, fallback];
    for (index, candidate) in candidates.iter().copied().enumerate() {
        if candidates[..index].contains(&candidate) {
            continue;
        }
        if let Some((tag, messages)) = catalog.messages.get_key_value(candidate) {
            if let Some(pattern) = messages.get(key) {
                return Ok((tag, pattern));
            }
        }
    }
    Err(LocaleError::new(
        LocaleErrorKind::MissingMessage,
        "message key is absent from the deterministic fallback chain",
    )
    .with_context("locale", exact)
    .with_context("key", key))
}

pub fn format_message(
    catalog: &MessageCatalog,
    locale: &LocaleId,
    key: &str,
    arguments: &BTreeMap<String, MessageValue>,
) -> Result<String, LocaleError> {
    format_selected_message(catalog, locale, key, arguments).map(|(_, text)| text)
}

pub fn format_message_with_resolution(
    catalog: &MessageCatalog,
    locale: &LocaleId,
    key: &str,
    arguments: &BTreeMap<String, MessageValue>,
) -> Result<FormattedMessage, LocaleError> {
    let (resolved_locale, text) = format_selected_message(catalog, locale, key, arguments)?;
    Ok(FormattedMessage {
        requested_locale: locale.canonical().into(),
        resolved_locale: resolved_locale.into(),
        text,
    })
}

fn format_selected_message<'a>(
    catalog: &'a MessageCatalog,
    locale: &LocaleId,
    key: &str,
    arguments: &BTreeMap<String, MessageValue>,
) -> Result<(&'a str, String), LocaleError> {
    if arguments.len() > MAX_ARGUMENTS {
        return Err(LocaleError::new(
            LocaleErrorKind::LimitExceeded,
            "message argument count exceeds 1024",
        ));
    }
    let (resolved_locale, pattern) = catalog_pattern(catalog, locale, key)?;
    if pattern.len() > MAX_PATTERN_BYTES {
        return Err(LocaleError::new(
            LocaleErrorKind::LimitExceeded,
            "message pattern exceeds 64 KiB",
        ));
    }
    let mut output = String::with_capacity(pattern.len());
    let mut chars = pattern.char_indices().peekable();
    while let Some((_, ch)) = chars.next() {
        match ch {
            '{' if chars.peek().is_some_and(|(_, next)| *next == '{') => {
                chars.next();
                output.push('{');
            }
            '}' if chars.peek().is_some_and(|(_, next)| *next == '}') => {
                chars.next();
                output.push('}');
            }
            '{' => {
                let mut name = String::new();
                let mut closed = false;
                for (_, next) in chars.by_ref() {
                    if next == '}' {
                        closed = true;
                        break;
                    }
                    if next == '{' {
                        return Err(LocaleError::new(
                            LocaleErrorKind::InvalidPattern,
                            "nested opening brace is not allowed",
                        ));
                    }
                    name.push(next);
                }
                if !closed
                    || name.is_empty()
                    || !name
                        .chars()
                        .all(|ch| ch == '_' || ch.is_ascii_alphanumeric())
                {
                    return Err(LocaleError::new(
                        LocaleErrorKind::InvalidPattern,
                        "placeholder must be a closed non-empty ASCII identifier",
                    ));
                }
                let value = arguments.get(&name).ok_or_else(|| {
                    LocaleError::new(
                        LocaleErrorKind::MissingArgument,
                        "message placeholder has no corresponding argument",
                    )
                    .with_context("argument", &name)
                })?;
                output.push_str(&format_value(locale, value)?);
            }
            '}' => {
                return Err(LocaleError::new(
                    LocaleErrorKind::InvalidPattern,
                    "unescaped closing brace is not allowed",
                ))
            }
            other => output.push(other),
        }
        if output.len() > MAX_OUTPUT_BYTES {
            return Err(LocaleError::new(
                LocaleErrorKind::LimitExceeded,
                "formatted message exceeds 1 MiB",
            ));
        }
    }
    Ok((resolved_locale, output))
}

fn posix_locale(value: &str) -> &str {
    let without_encoding = value.split_once('.').map_or(value, |(head, _)| head);
    without_encoding
        .split_once('@')
        .map_or(without_encoding, |(head, _)| head)
}

pub fn system_from_lookup<F>(allowed: bool, mut lookup: F) -> Result<LocaleId, LocaleError>
where
    F: FnMut(&str) -> Option<String>,
{
    if !allowed {
        return Err(LocaleError::new(
            LocaleErrorKind::CapabilityDenied,
            "runtime localization capability is not granted",
        ));
    }
    for name in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Some(value) = lookup(name).filter(|value| !value.is_empty()) {
            let tag = posix_locale(&value).replace('_', "-");
            if matches!(tag.as_str(), "C" | "POSIX") {
                return Ok(LocaleId::und());
            }
            return parse(&tag).map_err(|error| error.with_context("source", name));
        }
    }
    Err(LocaleError::new(
        LocaleErrorKind::SystemLocaleUnavailable,
        "no system locale source is available",
    ))
}

pub fn system() -> Result<LocaleId, LocaleError> {
    system_from_lookup(true, |name| std::env::var(name).ok())
}

static COLLATOR_OWNERS: Lazy<Mutex<BTreeMap<usize, usize>>> =
    Lazy::new(|| Mutex::new(BTreeMap::new()));

extern "C" fn release_collator(payload: *mut c_void) {
    if payload.is_null() {
        return;
    }
    let payload_id = payload as usize;
    let removed = COLLATOR_OWNERS
        .lock()
        .unwrap()
        .iter()
        .find_map(|(owner, registered)| (*registered == payload_id).then_some(*owner));
    if let Some(owner) = removed {
        COLLATOR_OWNERS.lock().unwrap().remove(&owner);
        drop(unsafe { Box::from_raw(payload.cast::<Collator>()) });
    }
}

fn collator_owner(value: Collator) -> *mut c_void {
    let payload = Box::into_raw(Box::new(value)).cast::<c_void>();
    let owner = unsafe { crate::reml_foreign_owner_new(payload, release_collator as *mut c_void) };
    if owner.is_null() {
        drop(unsafe { Box::from_raw(payload.cast::<Collator>()) });
        return std::ptr::null_mut();
    }
    COLLATOR_OWNERS
        .lock()
        .unwrap()
        .insert(owner as usize, payload as usize);
    owner
}

unsafe fn collator_from_owner(owner: *mut c_void) -> Option<&'static Collator> {
    let payload = *COLLATOR_OWNERS.lock().unwrap().get(&(owner as usize))?;
    unsafe { (payload as *const Collator).as_ref() }
}

unsafe fn text_from_abi(value: crate::parse::ffi::reml_string_t) -> Result<String, LocaleError> {
    if value.length < 0 || (value.length > 0 && value.data.is_null()) {
        return Err(LocaleError::new(
            LocaleErrorKind::ProviderUnavailable,
            "invalid Text carrier",
        ));
    }
    let bytes = if value.length == 0 {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(value.data, value.length as usize) }
    };
    std::str::from_utf8(bytes).map(str::to_owned).map_err(|_| {
        LocaleError::new(
            LocaleErrorKind::InvalidLocale,
            "Text carrier must contain valid UTF-8",
        )
    })
}

unsafe fn string_from_value(value: *mut c_void) -> Option<String> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_STRING {
        return None;
    }
    Some(unsafe { crate::runtime_string_from_abi(crate::reml_unbox_string(value)) })
}

unsafe fn locale_from_value(value: *mut c_void) -> Option<LocaleId> {
    unsafe { crate::text_carrier_abi::clone_locale(value) }
}

unsafe fn bool_from_value(value: *mut c_void) -> Option<bool> {
    (!value.is_null() && unsafe { crate::reml_get_type_tag(value) } == crate::REML_TAG_BOOL)
        .then(|| unsafe { crate::reml_unbox_bool(value) })
}

unsafe fn int_from_value(value: *mut c_void) -> Option<i64> {
    (!value.is_null() && unsafe { crate::reml_get_type_tag(value) } == crate::REML_TAG_INT)
        .then(|| unsafe { crate::reml_unbox_i64(value) })
}

unsafe fn options_from_value(value: *mut c_void) -> Option<CollationOptions> {
    Some(CollationOptions {
        sensitivity: unsafe {
            string_from_value(crate::reml_field_access(value, c"sensitivity".as_ptr()))
        }?,
        numeric: unsafe { bool_from_value(crate::reml_field_access(value, c"numeric".as_ptr())) }?,
        case_level: unsafe {
            bool_from_value(crate::reml_field_access(value, c"case_level".as_ptr()))
        }?,
        alternate_shifted: unsafe {
            bool_from_value(crate::reml_field_access(
                value,
                c"alternate_shifted".as_ptr(),
            ))
        }?,
        backward_second_level: unsafe {
            bool_from_value(crate::reml_field_access(
                value,
                c"backward_second_level".as_ptr(),
            ))
        }?,
    })
}

unsafe fn decimal_from_value(value: *mut c_void) -> Option<Decimal> {
    Some(Decimal {
        coefficient: unsafe {
            int_from_value(crate::reml_field_access(value, c"coefficient".as_ptr()))
        }?,
        scale: unsafe { int_from_value(crate::reml_field_access(value, c"scale".as_ptr())) }?,
    })
}

unsafe fn adt_tag(value: *mut c_void, count: i32) -> Option<i32> {
    (0..count).find(|tag| unsafe { crate::reml_is_ctor_tag(value, *tag) })
}

unsafe fn plural_kind_from_value(value: *mut c_void) -> Option<PluralKind> {
    match unsafe { adt_tag(value, 2) }? {
        0 => Some(PluralKind::Cardinal),
        1 => Some(PluralKind::Ordinal),
        _ => None,
    }
}

unsafe fn message_value_from_value(value: *mut c_void) -> Option<MessageValue> {
    let tag = unsafe { adt_tag(value, 4) }?;
    let payload = unsafe { crate::reml_adt_payload(value) };
    match tag {
        0 => unsafe { string_from_value(payload) }.map(MessageValue::Text),
        1 => unsafe { int_from_value(payload) }.map(MessageValue::Integer),
        2 => unsafe { decimal_from_value(payload) }.map(MessageValue::Decimal),
        3 => unsafe { bool_from_value(payload) }.map(MessageValue::Boolean),
        _ => None,
    }
}

unsafe fn messages_from_value(
    value: *mut c_void,
) -> Option<BTreeMap<String, BTreeMap<String, String>>> {
    let mut messages = BTreeMap::new();
    for (locale, entries) in unsafe { crate::runtime_map_entries(value) }? {
        let locale = unsafe { string_from_value(locale) }?;
        let mut localized = BTreeMap::new();
        for (key, pattern) in unsafe { crate::runtime_map_entries(entries) }? {
            localized.insert(unsafe { string_from_value(key) }?, unsafe {
                string_from_value(pattern)
            }?);
        }
        messages.insert(locale, localized);
    }
    Some(messages)
}

unsafe fn catalog_from_value(value: *mut c_void) -> Option<MessageCatalog> {
    Some(MessageCatalog {
        default_locale: unsafe {
            locale_from_value(crate::reml_field_access(value, c"default_locale".as_ptr()))
        }?,
        messages: unsafe {
            messages_from_value(crate::reml_field_access(value, c"messages".as_ptr()))
        }?,
    })
}

unsafe fn arguments_from_value(value: *mut c_void) -> Option<BTreeMap<String, MessageValue>> {
    let mut arguments = BTreeMap::new();
    for (key, argument) in unsafe { crate::runtime_map_entries(value) }? {
        arguments.insert(unsafe { string_from_value(key) }?, unsafe {
            message_value_from_value(argument)
        }?);
    }
    Some(arguments)
}

fn error_kind_tag(kind: LocaleErrorKind) -> i32 {
    match kind {
        LocaleErrorKind::InvalidLocale => 0,
        LocaleErrorKind::UnsupportedLocale => 1,
        LocaleErrorKind::InvalidOptions => 2,
        LocaleErrorKind::MissingMessage => 3,
        LocaleErrorKind::MissingArgument => 4,
        LocaleErrorKind::InvalidPattern => 5,
        LocaleErrorKind::InvalidDecimal => 6,
        LocaleErrorKind::LimitExceeded => 7,
        LocaleErrorKind::ProviderUnavailable => 8,
        LocaleErrorKind::CapabilityDenied => 9,
        LocaleErrorKind::SystemLocaleUnavailable => 10,
    }
}

unsafe fn context_value(context: BTreeMap<String, String>) -> *mut c_void {
    let mut map = unsafe { crate::Map_u002Eempty_map() };
    for (key, value) in context {
        map = unsafe {
            crate::runtime_map_insert_owned_local(
                map,
                crate::runtime_box_string(&key),
                crate::runtime_box_string(&value),
            )
        };
    }
    map
}

unsafe fn error_value(error: LocaleError) -> *mut c_void {
    let kind = unsafe { crate::reml_adt_new(error_kind_tag(error.kind), std::ptr::null_mut()) };
    let code = unsafe { crate::runtime_box_string(error.code) };
    let message = unsafe { crate::runtime_box_string(&error.message) };
    let context = unsafe { context_value(error.context) };
    unsafe { crate::runtime_owned_record(vec![kind, code, message, context]) }
}

unsafe fn result_value<T>(
    result: Result<T, LocaleError>,
    ok: impl FnOnce(T) -> *mut c_void,
) -> *mut c_void {
    match result {
        Ok(value) => unsafe { crate::reml_result_ok_payload(ok(value)) },
        Err(error) => unsafe { crate::reml_result_err_payload(error_value(error)) },
    }
}

fn boundary_error() -> *mut c_void {
    unsafe {
        crate::reml_result_err_payload(error_value(LocaleError::new(
            LocaleErrorKind::ProviderUnavailable,
            "invalid official.locale ABI value",
        )))
    }
}

#[export_name = "reml_official_locale_parse_v1"]
pub extern "C" fn locale_parse_v1(tag: crate::parse::ffi::reml_string_t) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let result = text_from_abi(tag).and_then(|tag| parse(&tag));
        result_value(result, crate::runtime_text_locale_owner)
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_official_locale_collator_v1"]
pub extern "C" fn locale_collator_v1(locale: *mut c_void, options: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(locale) = locale_from_value(locale) else {
            return boundary_error();
        };
        let Some(options) = options_from_value(options) else {
            return boundary_error();
        };
        result_value(collator(&locale, &options), collator_owner)
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_official_locale_compare_v1"]
pub extern "C" fn locale_compare_v1(
    collator: *mut c_void,
    left: crate::parse::ffi::reml_string_t,
    right: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(collator) = collator_from_owner(collator) else {
            return crate::reml_adt_new(1, std::ptr::null_mut());
        };
        let (Ok(left), Ok(right)) = (text_from_abi(left), text_from_abi(right)) else {
            return crate::reml_adt_new(1, std::ptr::null_mut());
        };
        let tag = match compare(collator, &left, &right) {
            std::cmp::Ordering::Less => 0,
            std::cmp::Ordering::Equal => 1,
            std::cmp::Ordering::Greater => 2,
        };
        crate::reml_adt_new(tag, std::ptr::null_mut())
    }))
    .unwrap_or_else(|_| unsafe { crate::reml_adt_new(1, std::ptr::null_mut()) })
}

#[export_name = "reml_official_locale_data_version_v1"]
pub extern "C" fn locale_data_version_v1() -> crate::parse::ffi::reml_string_t {
    unsafe { crate::runtime_string_to_abi(data_version()) }
}

#[export_name = "reml_official_locale_format_message_v1"]
pub extern "C" fn locale_format_message_v1(
    catalog: *mut c_void,
    locale: *mut c_void,
    key: crate::parse::ffi::reml_string_t,
    arguments: *mut c_void,
) -> *mut c_void {
    format_message_from_abi(
        catalog,
        locale,
        key,
        arguments,
        |catalog, locale, key, arguments| unsafe {
            result_value(format_message(catalog, locale, key, arguments), |text| {
                crate::runtime_box_string(&text)
            })
        },
    )
}

#[export_name = "reml_official_locale_format_message_with_resolution_v1"]
pub extern "C" fn locale_format_message_with_resolution_v1(
    catalog: *mut c_void,
    locale: *mut c_void,
    key: crate::parse::ffi::reml_string_t,
    arguments: *mut c_void,
) -> *mut c_void {
    format_message_from_abi(
        catalog,
        locale,
        key,
        arguments,
        |catalog, locale, key, arguments| unsafe {
            result_value(
                format_message_with_resolution(catalog, locale, key, arguments),
                |message| {
                    crate::runtime_owned_record(vec![
                        crate::runtime_box_string(&message.requested_locale),
                        crate::runtime_box_string(&message.resolved_locale),
                        crate::runtime_box_string(&message.text),
                    ])
                },
            )
        },
    )
}

fn format_message_from_abi(
    catalog: *mut c_void,
    locale: *mut c_void,
    key: crate::parse::ffi::reml_string_t,
    arguments: *mut c_void,
    format: impl FnOnce(
        &MessageCatalog,
        &LocaleId,
        &str,
        &BTreeMap<String, MessageValue>,
    ) -> *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(catalog) = catalog_from_value(catalog) else {
            return boundary_error();
        };
        let Some(locale) = locale_from_value(locale) else {
            return boundary_error();
        };
        let Ok(key) = text_from_abi(key) else {
            return boundary_error();
        };
        let Some(arguments) = arguments_from_value(arguments) else {
            return boundary_error();
        };
        format(&catalog, &locale, &key, &arguments)
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_official_locale_plural_category_v1"]
pub extern "C" fn locale_plural_category_v1(
    locale: *mut c_void,
    value: *mut c_void,
    kind: *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Some(locale) = locale_from_value(locale) else {
            return boundary_error();
        };
        let Some(value) = decimal_from_value(value) else {
            return boundary_error();
        };
        let Some(kind) = plural_kind_from_value(kind) else {
            return boundary_error();
        };
        result_value(plural_category(&locale, value, kind), |category| {
            let tag = match category {
                PluralCategory::Zero => 0,
                PluralCategory::One => 1,
                PluralCategory::Two => 2,
                PluralCategory::Few => 3,
                PluralCategory::Many => 4,
                PluralCategory::Other => 5,
            };
            crate::reml_adt_new(tag, std::ptr::null_mut())
        })
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_official_locale_system_v1"]
pub extern "C" fn locale_system_v1() -> *mut c_void {
    unsafe { result_value(system(), crate::runtime_text_locale_owner) }
}

#[export_name = "reml_official_locale_value_release_v1"]
pub extern "C" fn locale_value_release_v1(value: *mut c_void) -> bool {
    if !COLLATOR_OWNERS
        .lock()
        .unwrap()
        .contains_key(&(value as usize))
    {
        return false;
    }
    unsafe { crate::dec_ref(value) };
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn locale(tag: &str) -> LocaleId {
        parse(tag).expect("locale")
    }

    unsafe fn labeled_record(fields: Vec<*mut c_void>, labels: &[&str]) -> *mut c_void {
        let record = unsafe { crate::runtime_owned_record(fields) };
        let schema = labels.join("\u{1f}");
        unsafe {
            crate::reml_source_metadata_register_record(
                record,
                schema.as_ptr(),
                schema.len() as i64,
            )
        };
        record
    }

    #[test]
    fn locale_parsing_canonicalizes_identity_and_rejects_whitespace() {
        assert_eq!(locale("ja-jp").canonical(), "ja-JP");
        assert_eq!(
            parse(" ja-JP").unwrap_err().kind,
            LocaleErrorKind::InvalidLocale
        );
        assert_eq!(parse("x").unwrap_err().kind, LocaleErrorKind::InvalidLocale);
    }

    #[test]
    fn icu_collation_respects_locale_and_numeric_comparison() {
        let sv = collator(&locale("sv"), &CollationOptions::default()).unwrap();
        assert_eq!(compare(&sv, "z", "ä"), std::cmp::Ordering::Less);
        let numeric = collator(
            &locale("en"),
            &CollationOptions {
                numeric: true,
                ..CollationOptions::default()
            },
        )
        .unwrap();
        assert_eq!(compare(&numeric, "a2", "a10"), std::cmp::Ordering::Less);
    }

    #[test]
    fn plural_rules_distinguish_cardinal_ordinal_and_visible_fraction_digits() {
        let en = locale("en");
        assert_eq!(
            plural_category(
                &en,
                Decimal {
                    coefficient: 1,
                    scale: 0
                },
                PluralKind::Cardinal
            )
            .unwrap(),
            PluralCategory::One
        );
        assert_eq!(
            plural_category(
                &en,
                Decimal {
                    coefficient: 1,
                    scale: 1
                },
                PluralKind::Cardinal
            )
            .unwrap(),
            PluralCategory::Other
        );
        assert_eq!(
            plural_category(
                &en,
                Decimal {
                    coefficient: 2,
                    scale: 0
                },
                PluralKind::Ordinal
            )
            .unwrap(),
            PluralCategory::Two
        );
    }

    #[test]
    fn locale_data_operations_reject_a_language_absent_from_compiled_data() {
        let private_use = locale("qaa");
        let value = Decimal {
            coefficient: 1,
            scale: 0,
        };
        assert_eq!(
            collator(&private_use, &CollationOptions::default())
                .unwrap_err()
                .kind,
            LocaleErrorKind::UnsupportedLocale
        );
        assert_eq!(
            plural_category(&private_use, value, PluralKind::Cardinal)
                .unwrap_err()
                .kind,
            LocaleErrorKind::UnsupportedLocale
        );
        assert_eq!(
            format_decimal(&private_use, value).unwrap_err().kind,
            LocaleErrorKind::UnsupportedLocale
        );
    }

    #[test]
    fn message_formatting_checks_locale_fallback_typed_values_and_errors() {
        let mut messages = BTreeMap::new();
        messages.insert(
            "ja".into(),
            BTreeMap::from([("items".into(), "{name}: {count} 件 {{確定}}".into())]),
        );
        let catalog = MessageCatalog {
            default_locale: locale("en"),
            messages,
        };
        let args = BTreeMap::from([
            ("name".into(), MessageValue::Text("林檎".into())),
            ("count".into(), MessageValue::Integer(1234)),
        ]);
        assert_eq!(
            format_message(&catalog, &locale("ja-JP"), "items", &args).unwrap(),
            "林檎: 1,234 件 {確定}"
        );
        assert_eq!(
            format_message(&catalog, &locale("ja"), "missing", &args)
                .unwrap_err()
                .kind,
            LocaleErrorKind::MissingMessage
        );
    }

    #[test]
    fn message_resolution_reports_the_source_tag_and_keeps_requested_number_format() {
        let catalog = MessageCatalog {
            default_locale: locale("en"),
            messages: BTreeMap::from([
                (
                    "fr-CA".into(),
                    BTreeMap::from([("title".into(), "Exact".into())]),
                ),
                (
                    "fr".into(),
                    BTreeMap::from([
                        ("title".into(), "Language".into()),
                        ("label".into(), "Libellé".into()),
                    ]),
                ),
                (
                    "en".into(),
                    BTreeMap::from([
                        ("label".into(), "Label".into()),
                        ("count".into(), "Count: {value}".into()),
                    ]),
                ),
            ]),
        };
        let requested = locale("fr-CA");
        let args = BTreeMap::from([(
            "value".into(),
            MessageValue::Decimal(Decimal {
                coefficient: 10,
                scale: 1,
            }),
        )]);
        for (key, expected_tag, expected_text) in [
            ("title", "fr-CA", "Exact"),
            ("label", "fr", "Libellé"),
            ("count", "en", "Count: 1,0"),
        ] {
            let result = format_message_with_resolution(&catalog, &requested, key, &args).unwrap();
            assert_eq!(result.requested_locale, "fr-CA");
            assert_eq!(result.resolved_locale, expected_tag);
            assert_eq!(result.text, expected_text);
            assert_eq!(
                format_message(&catalog, &requested, key, &args),
                Ok(result.text)
            );
        }
        let error =
            format_message_with_resolution(&catalog, &requested, "absent", &args).unwrap_err();
        assert_eq!(error.kind, LocaleErrorKind::MissingMessage);
        assert_eq!(error.context["locale"], "fr-CA");
    }

    #[test]
    fn system_locale_checks_precedence_capabilities_and_missing_configuration() {
        let values = BTreeMap::from([("LANG", "en_US.UTF-8"), ("LC_MESSAGES", "ja_JP.UTF-8")]);
        let result = system_from_lookup(true, |name| values.get(name).map(ToString::to_string));
        assert_eq!(result.unwrap().canonical(), "ja-JP");
        assert_eq!(
            system_from_lookup(false, |_| None).unwrap_err().kind,
            LocaleErrorKind::CapabilityDenied
        );
        assert_eq!(
            system_from_lookup(true, |_| None).unwrap_err().kind,
            LocaleErrorKind::SystemLocaleUnavailable
        );
    }

    #[test]
    fn reml_carriers_connect_locale_parsing_collation_and_final_drop() {
        let parsed = locale_parse_v1(crate::parse::ffi::reml_string_t {
            data: "sv".as_ptr(),
            length: 2,
        });
        assert!(unsafe { crate::reml_is_ctor_tag(parsed, 0) });
        let locale = unsafe { crate::reml_adt_payload(parsed) };
        unsafe { crate::inc_ref(locale) };
        unsafe { crate::dec_ref(parsed) };

        let options = unsafe {
            labeled_record(
                vec![
                    crate::runtime_box_string("tertiary"),
                    crate::reml_box_bool(0),
                    crate::reml_box_bool(0),
                    crate::reml_box_bool(0),
                    crate::reml_box_bool(0),
                ],
                &[
                    "sensitivity",
                    "numeric",
                    "case_level",
                    "alternate_shifted",
                    "backward_second_level",
                ],
            )
        };
        let built = locale_collator_v1(locale, options);
        assert!(unsafe { crate::reml_is_ctor_tag(built, 0) });
        let collator = unsafe { crate::reml_adt_payload(built) };
        unsafe { crate::inc_ref(collator) };
        unsafe {
            crate::dec_ref(built);
            crate::dec_ref(options);
            crate::dec_ref(locale);
        }
        assert_eq!(COLLATOR_OWNERS.lock().unwrap().len(), 1);

        let ordering = locale_compare_v1(
            collator,
            crate::parse::ffi::reml_string_t {
                data: "z".as_ptr(),
                length: 1,
            },
            crate::parse::ffi::reml_string_t {
                data: "ä".as_ptr(),
                length: "ä".len() as i64,
            },
        );
        assert!(unsafe { crate::reml_is_ctor_tag(ordering, 0) });
        unsafe { crate::dec_ref(ordering) };
        assert!(locale_value_release_v1(collator));
        assert!(!locale_value_release_v1(collator));
        assert!(COLLATOR_OWNERS.lock().unwrap().is_empty());
    }

    #[test]
    fn reml_carriers_return_typed_errors_and_plural_categories() {
        let invalid = locale_parse_v1(crate::parse::ffi::reml_string_t {
            data: " bad".as_ptr(),
            length: 4,
        });
        assert!(unsafe { crate::reml_is_ctor_tag(invalid, 1) });
        let error = unsafe { crate::reml_adt_payload(invalid) };
        let kind = crate::net_field_ptr(error, 0);
        assert!(unsafe { crate::reml_is_ctor_tag(kind, 0) });
        unsafe { crate::dec_ref(invalid) };

        let locale = crate::runtime_text_locale_owner(locale("en"));
        let decimal = unsafe {
            labeled_record(
                vec![crate::reml_box_i64(2), crate::reml_box_i64(0)],
                &["coefficient", "scale"],
            )
        };
        let ordinal = unsafe { crate::reml_adt_new(1, std::ptr::null_mut()) };
        let category = locale_plural_category_v1(locale, decimal, ordinal);
        assert!(unsafe { crate::reml_is_ctor_tag(category, 0) });
        assert!(unsafe { crate::reml_is_ctor_tag(crate::reml_adt_payload(category), 2) });
        unsafe {
            crate::dec_ref(category);
            crate::dec_ref(ordinal);
            crate::dec_ref(decimal);
            crate::dec_ref(locale);
        }
    }
}
