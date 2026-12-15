//! RFC 3339 and IANA civil time provider for `reml-official-time`.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::c_void;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use icu_calendar::Gregorian;
use icu_datetime::{
    fieldsets::YMDE,
    input::{Date as IcuDate, DateTime as IcuDateTime, Time as IcuTime},
    FixedCalendarDateTimeFormatter,
};
use once_cell::sync::Lazy;
use time::format_description::well_known::Rfc3339;
use time::{Date, Month, OffsetDateTime as TimeOffsetDateTime, PrimitiveDateTime, Time, UtcOffset};

use crate::text::LocaleId;
use crate::time::{carrier, ClockDomain, Timestamp};

pub const EMBEDDED_DATABASE_VERSION: &str =
    "reml-official-time/0.1;embedded-tzdb/minimal-fixed-zone-v1";
pub const LOCALE_DATA_VERSION: &str =
    "reml-official-time/0.1;icu4x/2.1.1;icu_datetime_data/2.1.1;gregorian-ymde-hms-v1";
const ZONEINFO_ROOTS: &[&str] = &["/usr/share/zoneinfo", "/usr/share/lib/zoneinfo"];
const MAX_OFFSET_SECONDS: i32 = 18 * 60 * 60;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TimeZoneDatabase {
    Embedded,
    System,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TimePrecision {
    Auto,
    Seconds,
    Milliseconds,
    Microseconds,
    Nanoseconds,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LocalTimePolicy {
    Reject,
    Earlier,
    Later,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OffsetDateTime {
    pub timestamp: Timestamp,
    pub offset_seconds: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LocalDateTime {
    pub year: i64,
    pub month: i64,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
    pub nanosecond: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TimeZoneError {
    pub code: &'static str,
    pub message: String,
    pub zone: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DateTimeParseError {
    pub code: &'static str,
    pub message: String,
    pub byte_offset: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocalTimeError {
    pub code: &'static str,
    pub message: String,
    pub candidate_count: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocalizedDateTimeError {
    pub code: &'static str,
    pub message: String,
    pub locale: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Transition {
    unix_seconds: i64,
    offset_seconds: i32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TimeZone {
    name: String,
    database_version: String,
    initial_offset_seconds: i32,
    transitions: Vec<Transition>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ZonedDateTime {
    timestamp: Timestamp,
    zone: TimeZone,
    offset_seconds: i32,
    local: LocalDateTime,
}

impl TimeZone {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn database_version(&self) -> &str {
        &self.database_version
    }

    fn offset_at(&self, unix_seconds: i64) -> i32 {
        self.transitions
            .partition_point(|transition| transition.unix_seconds <= unix_seconds)
            .checked_sub(1)
            .map(|index| self.transitions[index].offset_seconds)
            .unwrap_or(self.initial_offset_seconds)
    }

    fn offsets(&self) -> BTreeSet<i32> {
        std::iter::once(self.initial_offset_seconds)
            .chain(
                self.transitions
                    .iter()
                    .map(|transition| transition.offset_seconds),
            )
            .collect()
    }
}

impl ZonedDateTime {
    pub fn timestamp(&self) -> Timestamp {
        self.timestamp
    }

    pub fn zone(&self) -> &TimeZone {
        &self.zone
    }

    pub fn offset_seconds(&self) -> i32 {
        self.offset_seconds
    }

    pub fn local(&self) -> LocalDateTime {
        self.local
    }
}

pub fn database_version(database: TimeZoneDatabase) -> String {
    match database {
        TimeZoneDatabase::Embedded => EMBEDDED_DATABASE_VERSION.into(),
        TimeZoneDatabase::System => system_database_version(),
    }
}

fn system_database_version() -> String {
    for root in ZONEINFO_ROOTS {
        let path = Path::new(root).join("tzdata.zi");
        if let Ok(text) = std::fs::read_to_string(path) {
            if let Some(version) = text
                .lines()
                .find_map(|line| line.strip_prefix("# version "))
            {
                return format!("system-tzdb/{version}");
            }
        }
    }
    "system-tzdb/version-unavailable".into()
}

pub fn load_zone(name: &str, database: TimeZoneDatabase) -> Result<TimeZone, TimeZoneError> {
    validate_zone_name(name)?;
    if matches!(name, "UTC" | "Etc/UTC" | "Etc/GMT" | "GMT" | "Z") {
        return Ok(fixed_zone("UTC", database_version(database), 0));
    }
    if database == TimeZoneDatabase::Embedded {
        return match name {
            "Asia/Tokyo" => Ok(fixed_zone(name, database_version(database), 9 * 3600)),
            _ => Err(zone_error(
                "official.time.zone_not_found",
                "zone is not present in the embedded database",
                name,
            )),
        };
    }
    let (path, bytes) = read_system_zone(name)?;
    parse_tzif(name, &database_version(database), &bytes).map_err(|message| {
        zone_error(
            "official.time.invalid_tzif",
            format!("{}: {message}", path.display()),
            name,
        )
    })
}

fn fixed_zone(name: &str, database_version: String, offset_seconds: i32) -> TimeZone {
    TimeZone {
        name: name.into(),
        database_version,
        initial_offset_seconds: offset_seconds,
        transitions: Vec::new(),
    }
}

fn validate_zone_name(name: &str) -> Result<(), TimeZoneError> {
    if name.is_empty()
        || name.len() > 255
        || name.as_bytes().contains(&0)
        || name.contains('\\')
        || Path::new(name).is_absolute()
        || Path::new(name).components().any(|component| {
            !matches!(component, Component::Normal(_))
                || matches!(component, Component::ParentDir | Component::CurDir)
        })
    {
        return Err(zone_error(
            "official.time.invalid_zone_name",
            "zone name must be a safe relative IANA name",
            name,
        ));
    }
    Ok(())
}

fn read_system_zone(name: &str) -> Result<(PathBuf, Vec<u8>), TimeZoneError> {
    for root in ZONEINFO_ROOTS {
        let root = Path::new(root);
        let path = root.join(name);
        if let Ok(bytes) = std::fs::read(&path) {
            return Ok((path, bytes));
        }
    }
    Err(zone_error(
        "official.time.zone_not_found",
        "zone is not present in the system database",
        name,
    ))
}

fn zone_error(code: &'static str, message: impl Into<String>, zone: &str) -> TimeZoneError {
    TimeZoneError {
        code,
        message: message.into(),
        zone: zone.into(),
    }
}

#[derive(Clone, Copy)]
struct TzifCounts {
    ttisgmt: usize,
    ttisstd: usize,
    leap: usize,
    time: usize,
    ty: usize,
    chars: usize,
}

fn be_u32(bytes: &[u8], offset: usize) -> Result<u32, String> {
    let raw: [u8; 4] = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| "truncated TZif integer".to_string())?
        .try_into()
        .map_err(|_| "invalid TZif integer".to_string())?;
    Ok(u32::from_be_bytes(raw))
}

fn header(bytes: &[u8], offset: usize) -> Result<(u8, TzifCounts), String> {
    if bytes.get(offset..offset + 4) != Some(b"TZif") {
        return Err("missing TZif magic".into());
    }
    let count = |slot| {
        be_u32(bytes, offset + slot).and_then(|value| {
            usize::try_from(value).map_err(|_| "TZif count does not fit usize".into())
        })
    };
    Ok((
        *bytes.get(offset + 4).ok_or("truncated TZif header")?,
        TzifCounts {
            ttisgmt: count(20)?,
            ttisstd: count(24)?,
            leap: count(28)?,
            time: count(32)?,
            ty: count(36)?,
            chars: count(40)?,
        },
    ))
}

fn block_len(counts: TzifCounts, width: usize) -> Result<usize, String> {
    counts
        .time
        .checked_mul(width + 1)
        .and_then(|value| value.checked_add(counts.ty.checked_mul(6)?))
        .and_then(|value| value.checked_add(counts.chars))
        .and_then(|value| value.checked_add(counts.leap.checked_mul(width + 4)?))
        .and_then(|value| value.checked_add(counts.ttisstd))
        .and_then(|value| value.checked_add(counts.ttisgmt))
        .ok_or_else(|| "TZif block length overflow".into())
}

fn parse_tzif(name: &str, version: &str, bytes: &[u8]) -> Result<TimeZone, String> {
    let (format, first) = header(bytes, 0)?;
    let (base, counts, width) = if matches!(format, b'2' | b'3' | b'4') {
        let second = 44usize
            .checked_add(block_len(first, 4)?)
            .ok_or("TZif second header overflow")?;
        let (_, counts) = header(bytes, second)?;
        (second + 44, counts, 8)
    } else {
        (44, first, 4)
    };
    if counts.ty == 0 || counts.ty > 256 || counts.time > 1_000_000 {
        return Err("invalid TZif type/transition count".into());
    }
    let times_end = base
        .checked_add(
            counts
                .time
                .checked_mul(width)
                .ok_or("TZif transition overflow")?,
        )
        .ok_or("TZif transition overflow")?;
    let indexes_end = times_end
        .checked_add(counts.time)
        .ok_or("TZif index overflow")?;
    let type_end = indexes_end
        .checked_add(counts.ty.checked_mul(6).ok_or("TZif type overflow")?)
        .ok_or("TZif type overflow")?;
    if type_end > bytes.len() {
        return Err("truncated TZif data block".into());
    }
    let mut types = Vec::with_capacity(counts.ty);
    for index in 0..counts.ty {
        let at = indexes_end + index * 6;
        let raw: [u8; 4] = bytes[at..at + 4]
            .try_into()
            .map_err(|_| "invalid TZif offset")?;
        let offset = i32::from_be_bytes(raw);
        if !(-MAX_OFFSET_SECONDS..=MAX_OFFSET_SECONDS).contains(&offset) {
            return Err("TZif offset is outside the supported ±18:00 range".into());
        }
        types.push((offset, bytes[at + 4] != 0));
    }
    let initial_type = types.iter().position(|(_, is_dst)| !*is_dst).unwrap_or(0);
    let mut transitions = Vec::with_capacity(counts.time);
    for index in 0..counts.time {
        let at = base + index * width;
        let unix_seconds = if width == 8 {
            i64::from_be_bytes(
                bytes[at..at + 8]
                    .try_into()
                    .map_err(|_| "invalid TZif time")?,
            )
        } else {
            i64::from(i32::from_be_bytes(
                bytes[at..at + 4]
                    .try_into()
                    .map_err(|_| "invalid TZif time")?,
            ))
        };
        let type_index = usize::from(bytes[times_end + index]);
        let (offset_seconds, _) = *types
            .get(type_index)
            .ok_or_else(|| "TZif transition references an unknown type".to_string())?;
        transitions.push(Transition {
            unix_seconds,
            offset_seconds,
        });
    }
    Ok(TimeZone {
        name: name.into(),
        database_version: version.into(),
        initial_offset_seconds: types[initial_type].0,
        transitions,
    })
}

pub fn parse_rfc3339(text: &str) -> Result<OffsetDateTime, DateTimeParseError> {
    if text.len() > 128 {
        return Err(parse_error(
            "official.time.input_too_long",
            "RFC 3339 input exceeds 128 bytes",
            128,
        ));
    }
    let Some((date, clock)) = text
        .split_once('T')
        .filter(|_| text.ends_with('Z') || text.rfind(['+', '-']).is_some_and(|index| index > 9))
    else {
        return Err(parse_error(
            "official.time.offset_required",
            "RFC 3339 input requires an explicit offset",
            0,
        ));
    };
    if text
        .split_once('.')
        .is_some_and(|(_, tail)| tail.bytes().take_while(u8::is_ascii_digit).count() > 9)
    {
        return Err(parse_error(
            "official.time.precision",
            "fractional precision exceeds 9 digits",
            0,
        ));
    }
    // The generic RFC 3339 parser normalizes leap seconds to the end of second 59.
    const SECOND_OFFSET_IN_CLOCK: usize = 6;
    if clock.get(SECOND_OFFSET_IN_CLOCK..SECOND_OFFSET_IN_CLOCK + 2) == Some("60") {
        return Err(parse_error(
            "official.time.invalid_rfc3339",
            "RFC 3339 leap seconds are unsupported",
            (date.len() + 1 + SECOND_OFFSET_IN_CLOCK) as i64,
        ));
    }
    let parsed = TimeOffsetDateTime::parse(text, &Rfc3339)
        .map_err(|error| parse_error("official.time.invalid_rfc3339", error.to_string(), 0))?;
    let offset_seconds = i64::from(parsed.offset().whole_seconds());
    if !(-i64::from(MAX_OFFSET_SECONDS)..=i64::from(MAX_OFFSET_SECONDS)).contains(&offset_seconds) {
        return Err(parse_error(
            "official.time.offset_range",
            "offset exceeds ±18:00",
            0,
        ));
    }
    let timestamp = timestamp_from_time(parsed.to_offset(UtcOffset::UTC))
        .map_err(|message| parse_error("official.time.timestamp_range", message, 0))?;
    Ok(OffsetDateTime {
        timestamp,
        offset_seconds,
    })
}

fn parse_error(
    code: &'static str,
    message: impl Into<String>,
    byte_offset: i64,
) -> DateTimeParseError {
    DateTimeParseError {
        code,
        message: message.into(),
        byte_offset,
    }
}

pub fn format_iso8601(
    value: OffsetDateTime,
    precision: TimePrecision,
) -> Result<String, DateTimeParseError> {
    let offset = i32::try_from(value.offset_seconds)
        .ok()
        .filter(|offset| (-MAX_OFFSET_SECONDS..=MAX_OFFSET_SECONDS).contains(offset))
        .and_then(|offset| UtcOffset::from_whole_seconds(offset).ok())
        .ok_or_else(|| parse_error("official.time.offset_range", "offset exceeds ±18:00", 0))?;
    let date = time_from_timestamp(value.timestamp)?.to_offset(offset);
    let fraction = match precision {
        TimePrecision::Seconds => String::new(),
        TimePrecision::Milliseconds => format!(".{:03}", date.nanosecond() / 1_000_000),
        TimePrecision::Microseconds => format!(".{:06}", date.nanosecond() / 1_000),
        TimePrecision::Nanoseconds => format!(".{:09}", date.nanosecond()),
        TimePrecision::Auto => {
            let digits = format!("{:09}", date.nanosecond());
            let trimmed = digits.trim_end_matches('0');
            if trimmed.is_empty() {
                String::new()
            } else {
                format!(".{trimmed}")
            }
        }
    };
    let offset_text = if value.offset_seconds == 0 {
        "Z".into()
    } else {
        let total = value.offset_seconds.unsigned_abs();
        format!(
            "{}{:02}:{:02}",
            if value.offset_seconds < 0 { '-' } else { '+' },
            total / 3600,
            total % 3600 / 60
        )
    };
    Ok(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{fraction}{offset_text}",
        date.year(),
        u8::from(date.month()),
        date.day(),
        date.hour(),
        date.minute(),
        date.second()
    ))
}

pub fn in_zone(timestamp: Timestamp, zone: &TimeZone) -> Result<ZonedDateTime, LocalTimeError> {
    if timestamp.clock_domain() != ClockDomain::Wall {
        return Err(local_error(
            "official.time.clock_domain",
            "in_zone requires a wall-clock Timestamp",
            0,
        ));
    }
    let offset = zone.offset_at(timestamp.seconds());
    let local_time = time_from_timestamp(timestamp)
        .map_err(|error| local_error("official.time.timestamp_range", error.message, 0))?
        .to_offset(
            UtcOffset::from_whole_seconds(offset)
                .map_err(|error| local_error("official.time.offset_range", error.to_string(), 0))?,
        );
    Ok(ZonedDateTime {
        timestamp,
        zone: zone.clone(),
        offset_seconds: offset,
        local: local_from_time(local_time),
    })
}

pub fn resolve_local(
    value: LocalDateTime,
    zone: &TimeZone,
    policy: LocalTimePolicy,
) -> Result<ZonedDateTime, LocalTimeError> {
    let primitive = primitive_from_local(value)?;
    let local_epoch = primitive.assume_utc().unix_timestamp();
    let nanos = i32::try_from(value.nanosecond).map_err(|_| {
        local_error(
            "official.time.invalid_local",
            "nanosecond is out of range",
            0,
        )
    })?;
    let mut candidates = zone
        .offsets()
        .into_iter()
        .filter_map(|offset| {
            let epoch = local_epoch.checked_sub(i64::from(offset))?;
            (zone.offset_at(epoch) == offset).then_some((epoch, offset))
        })
        .collect::<Vec<_>>();
    candidates.sort_unstable();
    candidates.dedup();
    let selected = match candidates.as_slice() {
        [] => {
            return Err(local_error(
                "official.time.local_gap",
                "local time does not exist in this zone",
                0,
            ))
        }
        [only] => *only,
        many if policy == LocalTimePolicy::Reject => {
            return Err(local_error(
                "official.time.local_fold",
                "local time is ambiguous in this zone",
                many.len() as i64,
            ))
        }
        many if policy == LocalTimePolicy::Earlier => many[0],
        many => *many.last().expect("non-empty candidates"),
    };
    let timestamp = Timestamp::try_from_parts(selected.0, nanos).map_err(|error| {
        local_error(
            "official.time.timestamp_range",
            error.to_string(),
            candidates.len() as i64,
        )
    })?;
    in_zone(timestamp, zone)
}

pub fn to_timestamp(value: &ZonedDateTime) -> Timestamp {
    value.timestamp
}

pub fn local_datetime(value: LocalDateTime) -> Result<LocalDateTime, LocalTimeError> {
    primitive_from_local(value)?;
    Ok(value)
}

pub fn format_localized(
    value: &ZonedDateTime,
    locale: &LocaleId,
) -> Result<String, LocalizedDateTimeError> {
    let error = |code, message: String| LocalizedDateTimeError {
        code,
        message,
        locale: locale.canonical().to_owned(),
    };
    let locale = crate::official_locale::data_locale(locale)
        .map_err(|cause| error("official.time.locale_unavailable", cause.message))?;
    let local =
        primitive_from_local(value.local()).map_err(|cause| error(cause.code, cause.message))?;
    let date = IcuDate::try_new_gregorian(local.year(), local.month() as u8, local.day())
        .map_err(|cause| error("official.time.invalid_local", cause.to_string()))?;
    let time = IcuTime::try_new(local.hour(), local.minute(), local.second(), 0)
        .map_err(|cause| error("official.time.invalid_local", cause.to_string()))?;
    let formatter = FixedCalendarDateTimeFormatter::<Gregorian, _>::try_new(
        locale.into(),
        YMDE::long().with_time_hms(),
    )
    .map_err(|cause| error("official.time.locale_unavailable", cause.to_string()))?;
    Ok(formatter.format(&IcuDateTime { date, time }).to_string())
}

fn local_error(
    code: &'static str,
    message: impl Into<String>,
    candidate_count: i64,
) -> LocalTimeError {
    LocalTimeError {
        code,
        message: message.into(),
        candidate_count,
    }
}

fn primitive_from_local(value: LocalDateTime) -> Result<PrimitiveDateTime, LocalTimeError> {
    let year = i32::try_from(value.year)
        .map_err(|_| local_error("official.time.invalid_local", "year is out of range", 0))?;
    if !(0..=9999).contains(&year) {
        return Err(local_error(
            "official.time.invalid_local",
            "year must be in 0000..=9999",
            0,
        ));
    }
    let month = u8::try_from(value.month)
        .ok()
        .and_then(|month| Month::try_from(month).ok())
        .ok_or_else(|| local_error("official.time.invalid_local", "month is out of range", 0))?;
    let day = u8::try_from(value.day)
        .map_err(|_| local_error("official.time.invalid_local", "day is out of range", 0))?;
    let date = Date::from_calendar_date(year, month, day)
        .map_err(|error| local_error("official.time.invalid_local", error.to_string(), 0))?;
    let time = Time::from_hms_nano(
        u8::try_from(value.hour).unwrap_or(u8::MAX),
        u8::try_from(value.minute).unwrap_or(u8::MAX),
        u8::try_from(value.second).unwrap_or(u8::MAX),
        u32::try_from(value.nanosecond).unwrap_or(u32::MAX),
    )
    .map_err(|error| local_error("official.time.invalid_local", error.to_string(), 0))?;
    Ok(PrimitiveDateTime::new(date, time))
}

fn timestamp_from_time(value: TimeOffsetDateTime) -> Result<Timestamp, String> {
    Timestamp::try_from_parts(value.unix_timestamp(), value.nanosecond() as i32)
        .map_err(|error| error.to_string())
}

fn time_from_timestamp(value: Timestamp) -> Result<TimeOffsetDateTime, DateTimeParseError> {
    let nanos = i128::from(value.seconds()) * 1_000_000_000 + i128::from(value.nanos());
    TimeOffsetDateTime::from_unix_timestamp_nanos(nanos)
        .map_err(|error| parse_error("official.time.timestamp_range", error.to_string(), 0))
}

fn local_from_time(value: TimeOffsetDateTime) -> LocalDateTime {
    LocalDateTime {
        year: i64::from(value.year()),
        month: i64::from(u8::from(value.month())),
        day: i64::from(value.day()),
        hour: i64::from(value.hour()),
        minute: i64::from(value.minute()),
        second: i64::from(value.second()),
        nanosecond: i64::from(value.nanosecond()),
    }
}

enum OfficialTimeOwner {
    Zone(TimeZone),
    Zoned(ZonedDateTime),
}

static OWNERS: Lazy<Mutex<BTreeMap<usize, usize>>> = Lazy::new(|| Mutex::new(BTreeMap::new()));

extern "C" fn release_owner(payload: *mut c_void) {
    if payload.is_null() {
        return;
    }
    let payload_id = payload as usize;
    let owner = OWNERS
        .lock()
        .unwrap()
        .iter()
        .find_map(|(owner, registered)| (*registered == payload_id).then_some(*owner));
    if let Some(owner) = owner {
        OWNERS.lock().unwrap().remove(&owner);
        drop(unsafe { Box::from_raw(payload.cast::<OfficialTimeOwner>()) });
    }
}

fn owner(value: OfficialTimeOwner) -> *mut c_void {
    let payload = Box::into_raw(Box::new(value)).cast::<c_void>();
    let handle = unsafe { crate::reml_foreign_owner_new(payload, release_owner as *mut c_void) };
    if handle.is_null() {
        drop(unsafe { Box::from_raw(payload.cast::<OfficialTimeOwner>()) });
        return std::ptr::null_mut();
    }
    OWNERS
        .lock()
        .unwrap()
        .insert(handle as usize, payload as usize);
    handle
}

unsafe fn owner_value(handle: *mut c_void) -> Option<&'static OfficialTimeOwner> {
    let payload = *OWNERS.lock().unwrap().get(&(handle as usize))?;
    unsafe { (payload as *const OfficialTimeOwner).as_ref() }
}

unsafe fn adt_tag(value: *mut c_void, count: i32) -> Option<i32> {
    (0..count).find(|tag| unsafe { crate::reml_is_ctor_tag(value, *tag) })
}

unsafe fn int_field(value: *mut c_void, name: &std::ffi::CStr) -> Option<i64> {
    let field = unsafe { crate::reml_field_access(value, name.as_ptr()) };
    (!field.is_null() && unsafe { crate::reml_get_type_tag(field) } == crate::REML_TAG_INT)
        .then(|| unsafe { crate::reml_unbox_i64(field) })
}

unsafe fn timestamp_value(value: *mut c_void) -> Option<Timestamp> {
    // Reml supplies the core record including its clock domain. The independent provider ABI
    // also has a two-field wall-clock carrier used by fixtures and by OffsetDateTime v1.
    if crate::p50_record_field(value, 0, 2).is_none() {
        return unsafe { carrier::timestamp_from_record(value) }.ok();
    }
    Timestamp::try_from_parts(
        unsafe { int_field(value, c"seconds") }?,
        i32::try_from(unsafe { int_field(value, c"nanos") }?).ok()?,
    )
    .ok()
}

unsafe fn offset_value(value: *mut c_void) -> Option<OffsetDateTime> {
    Some(OffsetDateTime {
        timestamp: unsafe {
            timestamp_value(crate::reml_field_access(value, c"timestamp".as_ptr()))
        }?,
        offset_seconds: unsafe { int_field(value, c"offset_seconds") }?,
    })
}

unsafe fn local_value(value: *mut c_void) -> Option<LocalDateTime> {
    Some(LocalDateTime {
        year: unsafe { int_field(value, c"year") }?,
        month: unsafe { int_field(value, c"month") }?,
        day: unsafe { int_field(value, c"day") }?,
        hour: unsafe { int_field(value, c"hour") }?,
        minute: unsafe { int_field(value, c"minute") }?,
        second: unsafe { int_field(value, c"second") }?,
        nanosecond: unsafe { int_field(value, c"nanosecond") }?,
    })
}

unsafe fn text_from_abi(value: crate::parse::ffi::reml_string_t) -> Option<String> {
    if value.length < 0 || (value.length > 0 && value.data.is_null()) {
        return None;
    }
    let bytes = if value.length == 0 {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(value.data, value.length as usize) }
    };
    std::str::from_utf8(bytes).ok().map(str::to_owned)
}

unsafe fn timestamp_record(value: Timestamp) -> *mut c_void {
    unsafe {
        owned_record_with_schema(
            vec![
                crate::reml_box_i64(value.seconds()),
                crate::reml_box_i64(i64::from(value.nanos())),
            ],
            b"seconds\x1fnanos",
        )
    }
}

unsafe fn offset_record(value: OffsetDateTime) -> *mut c_void {
    unsafe {
        owned_record_with_schema(
            vec![
                timestamp_record(value.timestamp),
                crate::reml_box_i64(value.offset_seconds),
            ],
            b"timestamp\x1foffset_seconds",
        )
    }
}

unsafe fn local_record(value: LocalDateTime) -> *mut c_void {
    let fields = [
        value.year,
        value.month,
        value.day,
        value.hour,
        value.minute,
        value.second,
        value.nanosecond,
    ];
    unsafe {
        owned_record_with_schema(
            fields
                .into_iter()
                .map(|field| crate::reml_box_i64(field))
                .collect(),
            b"year\x1fmonth\x1fday\x1fhour\x1fminute\x1fsecond\x1fnanosecond",
        )
    }
}

unsafe fn owned_record_with_schema(fields: Vec<*mut c_void>, schema: &'static [u8]) -> *mut c_void {
    let record = unsafe { crate::runtime_owned_record(fields) };
    if !record.is_null() {
        unsafe {
            crate::reml_source_metadata_register_record(
                record,
                schema.as_ptr().cast(),
                schema.len() as i64,
            )
        };
    }
    record
}

unsafe fn error_record(
    code: &str,
    message: &str,
    detail: *mut c_void,
    schema: &'static [u8],
) -> *mut c_void {
    unsafe {
        owned_record_with_schema(
            vec![
                crate::runtime_box_string(code),
                crate::runtime_box_string(message),
                detail,
            ],
            schema,
        )
    }
}

unsafe fn local_time_error_result(error: LocalTimeError) -> *mut c_void {
    unsafe {
        crate::reml_result_err_payload(error_record(
            error.code,
            &error.message,
            crate::reml_box_i64(error.candidate_count),
            b"code\x1fmessage\x1fcandidate_count",
        ))
    }
}

#[export_name = "reml_official_time_database_version_v1"]
pub extern "C" fn database_version_v1(database: *mut c_void) -> crate::parse::ffi::reml_string_t {
    let database = match unsafe { adt_tag(database, 2) } {
        Some(0) => TimeZoneDatabase::Embedded,
        Some(1) => TimeZoneDatabase::System,
        _ => TimeZoneDatabase::Embedded,
    };
    unsafe { crate::runtime_string_to_abi(&database_version(database)) }
}

#[export_name = "reml_official_time_locale_data_version_v1"]
pub extern "C" fn locale_data_version_v1() -> crate::parse::ffi::reml_string_t {
    unsafe { crate::runtime_string_to_abi(LOCALE_DATA_VERSION) }
}

#[export_name = "reml_official_time_format_localized_v1"]
pub extern "C" fn format_localized_v1(value: *mut c_void, locale: *mut c_void) -> *mut c_void {
    let locale = unsafe { crate::text_carrier_abi::clone_locale(locale) };
    let value = unsafe { owner_value(value) };
    let result = match (value, locale.as_ref()) {
        (Some(OfficialTimeOwner::Zoned(value)), Some(locale)) => format_localized(value, locale),
        _ => Err(LocalizedDateTimeError {
            code: "official.time.invalid_abi",
            message: "invalid ZonedDateTime or LocaleId carrier".into(),
            locale: String::new(),
        }),
    };
    unsafe {
        match result {
            Ok(text) => crate::reml_result_ok_payload(crate::runtime_box_string(&text)),
            Err(error) => crate::reml_result_err_payload(error_record(
                error.code,
                &error.message,
                crate::runtime_box_string(&error.locale),
                b"code\x1fmessage\x1flocale",
            )),
        }
    }
}

#[export_name = "reml_official_time_local_datetime_v1"]
pub extern "C" fn local_datetime_v1(
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
    nanosecond: i64,
) -> *mut c_void {
    let value = LocalDateTime {
        year,
        month,
        day,
        hour,
        minute,
        second,
        nanosecond,
    };
    unsafe {
        match local_datetime(value) {
            Ok(value) => crate::reml_result_ok_payload(local_record(value)),
            Err(error) => local_time_error_result(error),
        }
    }
}

#[export_name = "reml_official_time_parse_rfc3339_v1"]
pub extern "C" fn parse_rfc3339_v1(text: crate::parse::ffi::reml_string_t) -> *mut c_void {
    let result = unsafe { text_from_abi(text) }
        .ok_or_else(|| parse_error("official.time.invalid_utf8", "invalid UTF-8 carrier", 0))
        .and_then(|text| parse_rfc3339(&text));
    unsafe {
        match result {
            Ok(value) => crate::reml_result_ok_payload(offset_record(value)),
            Err(error) => crate::reml_result_err_payload(error_record(
                error.code,
                &error.message,
                crate::reml_box_i64(error.byte_offset),
                b"code\x1fmessage\x1fbyte_offset",
            )),
        }
    }
}

#[export_name = "reml_official_time_format_iso8601_v1"]
pub extern "C" fn format_iso8601_v1(
    value: *mut c_void,
    precision: *mut c_void,
) -> crate::parse::ffi::reml_string_t {
    let precision = match unsafe { adt_tag(precision, 5) } {
        Some(0) => TimePrecision::Auto,
        Some(1) => TimePrecision::Seconds,
        Some(2) => TimePrecision::Milliseconds,
        Some(3) => TimePrecision::Microseconds,
        Some(4) => TimePrecision::Nanoseconds,
        _ => TimePrecision::Auto,
    };
    let text = unsafe { offset_value(value) }
        .and_then(|value| format_iso8601(value, precision).ok())
        .unwrap_or_default();
    unsafe { crate::runtime_string_to_abi(&text) }
}

#[export_name = "reml_official_time_load_zone_v1"]
pub extern "C" fn load_zone_v1(
    name: crate::parse::ffi::reml_string_t,
    database: *mut c_void,
) -> *mut c_void {
    let database = match unsafe { adt_tag(database, 2) } {
        Some(0) => TimeZoneDatabase::Embedded,
        Some(1) => TimeZoneDatabase::System,
        _ => TimeZoneDatabase::Embedded,
    };
    let result = unsafe { text_from_abi(name) }
        .ok_or_else(|| zone_error("official.time.invalid_utf8", "invalid UTF-8 carrier", ""))
        .and_then(|name| load_zone(&name, database));
    unsafe {
        match result {
            Ok(zone) => crate::reml_result_ok_payload(owner(OfficialTimeOwner::Zone(zone))),
            Err(error) => crate::reml_result_err_payload(error_record(
                error.code,
                &error.message,
                crate::runtime_box_string(&error.zone),
                b"code\x1fmessage\x1fzone",
            )),
        }
    }
}

#[export_name = "reml_official_time_in_zone_v1"]
pub extern "C" fn in_zone_v1(timestamp: *mut c_void, zone: *mut c_void) -> *mut c_void {
    let result = unsafe { timestamp_value(timestamp) }.and_then(|timestamp| {
        match unsafe { owner_value(zone) } {
            Some(OfficialTimeOwner::Zone(zone)) => in_zone(timestamp, zone).ok(),
            _ => None,
        }
    });
    result
        .map(|value| owner(OfficialTimeOwner::Zoned(value)))
        .unwrap_or(std::ptr::null_mut())
}

#[export_name = "reml_official_time_resolve_local_v1"]
pub extern "C" fn resolve_local_v1(
    value: *mut c_void,
    zone: *mut c_void,
    policy: *mut c_void,
) -> *mut c_void {
    let policy = match unsafe { adt_tag(policy, 3) } {
        Some(0) => LocalTimePolicy::Reject,
        Some(1) => LocalTimePolicy::Earlier,
        Some(2) => LocalTimePolicy::Later,
        _ => LocalTimePolicy::Reject,
    };
    let result = unsafe { local_value(value) }
        .ok_or_else(|| {
            local_error(
                "official.time.invalid_abi",
                "invalid LocalDateTime carrier",
                0,
            )
        })
        .and_then(|value| match unsafe { owner_value(zone) } {
            Some(OfficialTimeOwner::Zone(zone)) => resolve_local(value, zone, policy),
            _ => Err(local_error(
                "official.time.invalid_abi",
                "invalid TimeZone owner",
                0,
            )),
        });
    unsafe {
        match result {
            Ok(value) => crate::reml_result_ok_payload(owner(OfficialTimeOwner::Zoned(value))),
            Err(error) => local_time_error_result(error),
        }
    }
}

#[export_name = "reml_official_time_to_timestamp_v1"]
pub extern "C" fn to_timestamp_v1(value: *mut c_void) -> *mut c_void {
    match unsafe { owner_value(value) } {
        Some(OfficialTimeOwner::Zoned(value)) => unsafe { timestamp_record(to_timestamp(value)) },
        _ => std::ptr::null_mut(),
    }
}

#[export_name = "reml_official_time_value_release_v1"]
pub extern "C" fn value_release_v1(value: *mut c_void) -> bool {
    if !OWNERS.lock().unwrap().contains_key(&(value as usize)) {
        return false;
    }
    unsafe { crate::dec_ref(value) };
    true
}

#[export_name = "reml_official_time_value_retain_v1"]
pub extern "C" fn value_retain_v1(value: *mut c_void) -> bool {
    if value.is_null() || !OWNERS.lock().unwrap().contains_key(&(value as usize)) {
        return false;
    }
    unsafe { crate::inc_ref(value) };
    true
}

/// Bounded fixture helpers to build and observe the public ABI from an independent artifact consumer.
#[export_name = "reml_official_time_enum_fixture_v1"]
pub extern "C" fn enum_fixture_v1(tag: i32, count: i32) -> *mut c_void {
    if tag < 0 || tag >= count || count <= 0 || count > 8 {
        return std::ptr::null_mut();
    }
    unsafe { crate::reml_adt_new(tag, std::ptr::null_mut()) }
}

#[export_name = "reml_official_time_timestamp_fixture_v1"]
pub extern "C" fn timestamp_fixture_v1(seconds: i64, nanos: i32) -> *mut c_void {
    let Ok(value) = Timestamp::try_from_parts(seconds, nanos) else {
        return std::ptr::null_mut();
    };
    unsafe { timestamp_record(value) }
}

#[export_name = "reml_official_time_local_fixture_v1"]
pub extern "C" fn local_fixture_v1(
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
    nanosecond: i64,
) -> *mut c_void {
    let value = LocalDateTime {
        year,
        month,
        day,
        hour,
        minute,
        second,
        nanosecond,
    };
    if primitive_from_local(value).is_err() {
        return std::ptr::null_mut();
    }
    unsafe { local_record(value) }
}

#[export_name = "reml_official_time_result_is_ok_v1"]
pub extern "C" fn result_is_ok_v1(value: *mut c_void) -> bool {
    !value.is_null() && unsafe { crate::reml_is_ctor_tag(value, crate::RESULT_TAG_OK) }
}

#[export_name = "reml_official_time_result_payload_v1"]
pub extern "C" fn result_payload_v1(value: *mut c_void) -> *mut c_void {
    if value.is_null() {
        return std::ptr::null_mut();
    }
    unsafe { crate::reml_adt_payload(value) }
}

#[export_name = "reml_official_time_record_int_v1"]
pub extern "C" fn record_int_v1(value: *mut c_void, index: usize, fields: usize) -> i64 {
    crate::p50_record_field(value, index, fields)
        .filter(|field| unsafe { crate::reml_get_type_tag(*field) } == crate::REML_TAG_INT)
        .map(|field| unsafe { crate::reml_unbox_i64(field) })
        .unwrap_or(i64::MIN)
}

#[export_name = "reml_official_time_live_owner_count_v1"]
pub extern "C" fn live_owner_count_v1() -> usize {
    OWNERS.lock().unwrap().len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339_round_trip_preserves_offset_and_nanoseconds() {
        let value = parse_rfc3339("2024-03-10T01:59:59.123456789-05:00").expect("parse");
        assert_eq!(value.offset_seconds, -18_000);
        assert_eq!(
            format_iso8601(value, TimePrecision::Nanoseconds).expect("format"),
            "2024-03-10T01:59:59.123456789-05:00"
        );
        assert!(parse_rfc3339("2024-03-10T01:59:59").is_err());
        assert!(parse_rfc3339("2024-03-10T01:59:59.1234567890Z").is_err());
        assert!(parse_rfc3339("2016-12-31T23:59:59.999999999Z").is_ok());
        for leap in ["2016-12-31T23:59:60Z", "2016-12-31T18:59:60.25-05:00"] {
            let error = parse_rfc3339(leap).expect_err("leap seconds must be rejected");
            assert_eq!(error.code, "official.time.invalid_rfc3339");
            assert_eq!(error.byte_offset, 17);
        }
    }

    #[test]
    fn embedded_database_preserves_identity_and_safe_lookup() {
        assert_eq!(
            database_version(TimeZoneDatabase::Embedded),
            EMBEDDED_DATABASE_VERSION
        );
        assert_eq!(
            load_zone("UTC", TimeZoneDatabase::Embedded)
                .expect("UTC")
                .offset_at(0),
            0
        );
        assert!(load_zone("../etc/passwd", TimeZoneDatabase::System).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn system_tzif_resolves_new_york_daylight_saving_gaps_and_folds() {
        let Ok(zone) = load_zone("America/New_York", TimeZoneDatabase::System) else {
            return;
        };
        let gap = LocalDateTime {
            year: 2024,
            month: 3,
            day: 10,
            hour: 2,
            minute: 30,
            second: 0,
            nanosecond: 0,
        };
        assert_eq!(
            resolve_local(gap, &zone, LocalTimePolicy::Earlier)
                .unwrap_err()
                .code,
            "official.time.local_gap"
        );
        let fold = LocalDateTime {
            year: 2024,
            month: 11,
            day: 3,
            hour: 1,
            minute: 30,
            second: 0,
            nanosecond: 0,
        };
        assert_eq!(
            resolve_local(fold, &zone, LocalTimePolicy::Reject)
                .unwrap_err()
                .candidate_count,
            2
        );
        let earlier = resolve_local(fold, &zone, LocalTimePolicy::Earlier).expect("earlier");
        let later = resolve_local(fold, &zone, LocalTimePolicy::Later).expect("later");
        assert_eq!(
            later.timestamp.seconds() - earlier.timestamp.seconds(),
            3600
        );
    }

    #[test]
    fn ffi_parse_and_format_preserve_record_schema_and_balance_owners() {
        unsafe {
            let source = b"2024-03-10T01:59:59.123456789-05:00";
            let parsed = parse_rfc3339_v1(crate::parse::ffi::reml_string_t {
                data: source.as_ptr(),
                length: source.len() as i64,
            });
            assert!(result_is_ok_v1(parsed));
            let precision = enum_fixture_v1(4, 5);
            let rendered = format_iso8601_v1(result_payload_v1(parsed), precision);
            assert_eq!(
                std::slice::from_raw_parts(rendered.data, rendered.length as usize),
                source
            );
            crate::runtime_release_string_abi(rendered);
            crate::dec_ref(precision);
            crate::dec_ref(parsed);

            let database = enum_fixture_v1(0, 2);
            let zone_name = b"UTC";
            let loaded = load_zone_v1(
                crate::parse::ffi::reml_string_t {
                    data: zone_name.as_ptr(),
                    length: zone_name.len() as i64,
                },
                database,
            );
            assert!(result_is_ok_v1(loaded));
            let zone = result_payload_v1(loaded);
            assert!(value_retain_v1(zone));
            let wall = carrier::timestamp_into_record(Timestamp::from_parts(0, 1));
            let wall_zoned = in_zone_v1(wall, zone);
            assert!(value_release_v1(wall_zoned));
            crate::dec_ref(wall);
            let monotonic = carrier::timestamp_into_record(
                Timestamp::try_from_monotonic_parts(0, 1).expect("monotonic timestamp"),
            );
            assert!(in_zone_v1(monotonic, zone).is_null());
            crate::dec_ref(monotonic);
            let timestamp = timestamp_fixture_v1(0, 0);
            let zoned = in_zone_v1(timestamp, zone);
            assert!(!zoned.is_null());
            let round_trip = to_timestamp_v1(zoned);
            assert_eq!(record_int_v1(round_trip, 0, 2), 0);
            assert_eq!(record_int_v1(round_trip, 1, 2), 0);
            crate::dec_ref(round_trip);
            assert!(value_release_v1(zoned));
            crate::dec_ref(timestamp);
            crate::dec_ref(loaded);
            assert!(value_release_v1(zone));
            crate::dec_ref(database);
            assert_eq!(live_owner_count_v1(), 0);
        }
    }
}
