//! `reml-profile-media` のデコーダーと成果物 ABI。

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod image_io;

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use once_cell::sync::Lazy;
use reml_contracts::stdlib::v3::{
    GraphicsProfileProvider, MEDIA_CONFORMANCE_MASK, MEDIA_SYSTEM_MASK,
};

use crate::profile_graphics::{selected_provider, AvailabilityFailure};

const DECODER_ID: &str = "reml-conformance-media-echo";
const DECODER_NAME: &str = "Reml deterministic echo decoder";
const MIME_TYPE: &str = "application/octet-stream";
const CODEC: &str = "reml.media.echo/1";
const MAX_INPUT_BYTES: usize = 1_048_576;
const MAX_FRAMES_PER_CALL: usize = 16;
const MAX_FRAME_BYTES: usize = 16_777_216;

static LIVE_VALUES: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MediaFormat {
    pub mime_type: String,
    pub codec: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MediaDecoderInfo {
    pub id: String,
    pub name: String,
    pub format: MediaFormat,
    pub codec: String,
    pub max_input_bytes: usize,
    pub max_frames_per_call: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DecoderOptions {
    pub max_input_bytes: usize,
    pub max_frames_per_call: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MediaFrame {
    pub format: MediaFormat,
    pub data: Vec<u8>,
    pub timestamp_micros: i64,
    pub key_frame: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum MediaErrorKind {
    ProviderMissing = 0,
    Unsupported = 1,
    Unavailable = 2,
    Denied = 3,
    InvalidFormat = 4,
    InvalidOptions = 5,
    InvalidInput = 6,
    LimitExceeded = 7,
    Closed = 8,
    ProviderFailure = 9,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MediaError {
    pub kind: MediaErrorKind,
    pub code: &'static str,
    pub message: &'static str,
    pub context: BTreeMap<String, String>,
}

impl MediaError {
    fn new(kind: MediaErrorKind, code: &'static str, message: &'static str) -> Self {
        Self {
            kind,
            code,
            message,
            context: BTreeMap::new(),
        }
    }
}

#[derive(Debug)]
pub struct MediaDecoder {
    format: MediaFormat,
    options: DecoderOptions,
    backend: Box<dyn DecodeBackend>,
}

trait DecodeBackend: std::fmt::Debug + Send {
    fn decode(&mut self, format: &MediaFormat, input: &[u8])
        -> Result<Vec<MediaFrame>, MediaError>;
    fn drain(&mut self, emit: &mut dyn FnMut(MediaFrame)) -> Result<(), MediaError>;
}

#[derive(Debug)]
struct EchoDecoder;

impl DecodeBackend for EchoDecoder {
    fn decode(
        &mut self,
        format: &MediaFormat,
        input: &[u8],
    ) -> Result<Vec<MediaFrame>, MediaError> {
        if input.is_empty() {
            return Ok(Vec::new());
        }
        Ok(vec![MediaFrame {
            format: format.clone(),
            data: input.to_vec(),
            timestamp_micros: 0,
            key_frame: true,
        }])
    }

    fn drain(&mut self, _emit: &mut dyn FnMut(MediaFrame)) -> Result<(), MediaError> {
        Ok(())
    }
}

enum BackendChoice {
    Echo,
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    ImageIo(image_io::Codec),
}

fn find_decoder(
    provider: GraphicsProfileProvider,
    format: &MediaFormat,
) -> Result<Option<(MediaDecoderInfo, BackendChoice)>, MediaError> {
    match provider {
        GraphicsProfileProvider::Conformance => Ok((format.mime_type == MIME_TYPE
            && format.codec == CODEC)
            .then(|| {
                (
                    MediaDecoderInfo {
                        id: DECODER_ID.into(),
                        name: DECODER_NAME.into(),
                        format: format.clone(),
                        codec: CODEC.into(),
                        max_input_bytes: MAX_INPUT_BYTES,
                        max_frames_per_call: MAX_FRAMES_PER_CALL,
                    },
                    BackendChoice::Echo,
                )
            })),
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        GraphicsProfileProvider::System => Ok(image_io::find_decoder(format)?
            .map(|(info, codec)| (info, BackendChoice::ImageIo(codec)))),
        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        GraphicsProfileProvider::System => {
            Err(availability_error(AvailabilityFailure::Unsupported))
        }
    }
}

pub fn decoders(format: &MediaFormat) -> Result<Vec<MediaDecoderInfo>, MediaError> {
    decoders_for(GraphicsProfileProvider::Conformance, format)
}

fn decoders_for(
    provider: GraphicsProfileProvider,
    format: &MediaFormat,
) -> Result<Vec<MediaDecoderInfo>, MediaError> {
    Ok(find_decoder(provider, format)?
        .into_iter()
        .map(|(info, _)| info)
        .collect())
}

pub fn decoder(format: &MediaFormat, options: DecoderOptions) -> Result<MediaDecoder, MediaError> {
    decoder_for(GraphicsProfileProvider::Conformance, format, options)
}

fn decoder_for(
    provider: GraphicsProfileProvider,
    format: &MediaFormat,
    options: DecoderOptions,
) -> Result<MediaDecoder, MediaError> {
    let (info, choice) = find_decoder(provider, format)?.ok_or_else(|| {
        MediaError::new(
            MediaErrorKind::Unsupported,
            "profile.media.unsupported",
            "media format is not supported by this provider",
        )
    })?;
    if options.max_input_bytes == 0
        || options.max_input_bytes > info.max_input_bytes
        || options.max_frames_per_call == 0
        || options.max_frames_per_call > info.max_frames_per_call
    {
        return Err(MediaError::new(
            MediaErrorKind::InvalidOptions,
            "profile.media.invalid_options",
            "decoder options exceed the provider bounds",
        ));
    }
    Ok(MediaDecoder {
        format: format.clone(),
        options,
        backend: match choice {
            BackendChoice::Echo => Box::new(EchoDecoder),
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            BackendChoice::ImageIo(codec) => {
                Box::new(image_io::Decoder::new(codec, options.max_input_bytes))
            }
        },
    })
}

fn input_limit() -> MediaError {
    MediaError::new(
        MediaErrorKind::LimitExceeded,
        "profile.media.input_limit",
        "input exceeds the configured decoder limit",
    )
}

pub fn decode(decoder: &mut MediaDecoder, input: &[u8]) -> Result<Vec<MediaFrame>, MediaError> {
    if input.len() > decoder.options.max_input_bytes || input.len() > MAX_FRAME_BYTES {
        return Err(input_limit());
    }
    decoder.backend.decode(&decoder.format, input)
}

pub fn finish(mut decoder: MediaDecoder) -> Result<Vec<MediaFrame>, MediaError> {
    let mut frames = Vec::new();
    decoder.backend.drain(&mut |frame| frames.push(frame))?;
    Ok(frames)
}

#[derive(Debug)]
enum MediaAbiValue {
    Decoder(MediaDecoder),
}

static ABI_OWNERS: Lazy<Mutex<BTreeMap<usize, usize>>> = Lazy::new(|| Mutex::new(BTreeMap::new()));

extern "C" fn release_abi_value(payload: *mut c_void) {
    if payload.is_null() {
        return;
    }
    let payload_id = payload as usize;
    let mut owners = ABI_OWNERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let owner = owners
        .iter()
        .find_map(|(owner, registered)| (*registered == payload_id).then_some(*owner));
    if let Some(owner) = owner {
        owners.remove(&owner);
        drop(unsafe { Box::from_raw(payload.cast::<MediaAbiValue>()) });
        LIVE_VALUES.fetch_sub(1, Ordering::Relaxed);
    }
}

fn abi_value(value: MediaAbiValue) -> *mut c_void {
    let payload = Box::into_raw(Box::new(value)).cast::<c_void>();
    let owner = unsafe { crate::reml_foreign_owner_new(payload, release_abi_value as *mut c_void) };
    if owner.is_null() {
        drop(unsafe { Box::from_raw(payload.cast::<MediaAbiValue>()) });
        return std::ptr::null_mut();
    }
    ABI_OWNERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(owner as usize, payload as usize);
    LIVE_VALUES.fetch_add(1, Ordering::Relaxed);
    owner
}

unsafe fn take_value(pointer: *mut c_void) -> Option<MediaAbiValue> {
    let payload = ABI_OWNERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&(pointer as usize))?;
    unsafe { crate::dec_ref(pointer) };
    LIVE_VALUES.fetch_sub(1, Ordering::Relaxed);
    Some(*unsafe { Box::from_raw(payload as *mut MediaAbiValue) })
}

unsafe fn with_value_mut<R>(
    pointer: *mut c_void,
    operation: impl FnOnce(&mut MediaAbiValue) -> R,
) -> Option<R> {
    let owners = ABI_OWNERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let payload = *owners.get(&(pointer as usize))?;
    Some(operation(unsafe { &mut *(payload as *mut MediaAbiValue) }))
}

unsafe fn string(value: *mut c_void) -> Option<String> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_STRING {
        return None;
    }
    Some(unsafe { crate::runtime_string_from_abi(crate::reml_unbox_string(value)) })
}

unsafe fn int(value: *mut c_void) -> Option<usize> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_INT {
        return None;
    }
    usize::try_from(unsafe { crate::reml_unbox_i64(value) }).ok()
}

unsafe fn media_format(value: *mut c_void) -> Option<MediaFormat> {
    Some(MediaFormat {
        mime_type: unsafe { string(crate::reml_field_access(value, c"mime_type".as_ptr())) }?,
        codec: unsafe { string(crate::reml_field_access(value, c"codec".as_ptr())) }?,
    })
}

unsafe fn decoder_options(value: *mut c_void) -> Option<DecoderOptions> {
    Some(DecoderOptions {
        max_input_bytes: unsafe {
            int(crate::reml_field_access(value, c"max_input_bytes".as_ptr()))
        }?,
        max_frames_per_call: unsafe {
            int(crate::reml_field_access(
                value,
                c"max_frames_per_call".as_ptr(),
            ))
        }?,
    })
}

unsafe fn format_value(format: &MediaFormat) -> *mut c_void {
    unsafe {
        crate::profile_graphics::named_record(
            vec![
                crate::runtime_box_string(&format.mime_type),
                crate::runtime_box_string(&format.codec),
            ],
            b"mime_type\x1fcodec",
        )
    }
}

unsafe fn frame_list(frames: Vec<MediaFrame>) -> *mut c_void {
    unsafe {
        crate::runtime_owned_list(
            frames
                .into_iter()
                .map(|frame| {
                    crate::profile_graphics::named_record(
                        vec![
                            format_value(&frame.format),
                            crate::bytes_array_abi::runtime_box_bytes_array(&frame.data),
                            crate::reml_box_i64(frame.timestamp_micros),
                            crate::reml_box_bool(u8::from(frame.key_frame)),
                        ],
                        b"format\x1fdata\x1ftimestamp_micros\x1fkey_frame",
                    )
                })
                .collect(),
        )
    }
}

unsafe fn error_value(error: MediaError) -> *mut c_void {
    unsafe {
        crate::profile_graphics::error_record(
            error.kind as i32,
            error.code,
            error.message,
            error.context,
        )
    }
}

unsafe fn result<T>(
    value: Result<T, MediaError>,
    ok: impl FnOnce(T) -> *mut c_void,
) -> *mut c_void {
    match value {
        Ok(value) => unsafe { crate::reml_result_ok_payload(ok(value)) },
        Err(error) => unsafe { crate::reml_result_err_payload(error_value(error)) },
    }
}

fn boundary_error() -> *mut c_void {
    unsafe {
        result::<()>(
            Err(MediaError::new(
                MediaErrorKind::ProviderFailure,
                "profile.media.provider_failure",
                "invalid profile.media ABI value",
            )),
            |_| std::ptr::null_mut(),
        )
    }
}

fn availability_error(failure: AvailabilityFailure) -> MediaError {
    let (kind, code) = match failure {
        AvailabilityFailure::ProviderMissing => (
            MediaErrorKind::ProviderMissing,
            "profile.media.provider_missing",
        ),
        AvailabilityFailure::Unsupported => {
            (MediaErrorKind::Unsupported, "profile.media.unsupported")
        }
        AvailabilityFailure::Unavailable => {
            (MediaErrorKind::Unavailable, "profile.media.unavailable")
        }
        AvailabilityFailure::Denied => (MediaErrorKind::Denied, "profile.media.denied"),
    };
    let mut error = MediaError::new(kind, code, failure.message());
    if kind == MediaErrorKind::Denied {
        error.context.insert("capability".into(), "media".into());
    }
    error
}

fn guarded(
    launch: u64,
    operation: impl FnOnce(GraphicsProfileProvider) -> *mut c_void,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        let failure =
            match selected_provider(launch, reml_contracts::stdlib::v3::PROFILE_MEDIA_ID, "media") {
                Ok(MEDIA_CONFORMANCE_MASK) => {
                    return operation(GraphicsProfileProvider::Conformance)
                }
                Ok(MEDIA_SYSTEM_MASK) => return operation(GraphicsProfileProvider::System),
                Ok(_) => AvailabilityFailure::Unavailable,
                Err(failure) => failure,
            };
        unsafe { result::<()>(Err(availability_error(failure)), |_| std::ptr::null_mut()) }
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_profile_media_decoders_v2"]
pub extern "C" fn decoders_v2(format: *mut c_void, launch: u64) -> *mut c_void {
    guarded(launch, |provider| decoders_for_abi(provider, format))
}

#[export_name = "reml_profile_media_decoder_v2"]
pub extern "C" fn decoder_v2(
    format: *mut c_void,
    options: *mut c_void,
    launch: u64,
) -> *mut c_void {
    guarded(launch, |provider| {
        decoder_for_abi(provider, format, options)
    })
}

#[export_name = "reml_profile_media_decoders_v1"]
pub extern "C" fn decoders_v1(format: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        decoders_for_abi(GraphicsProfileProvider::Conformance, format)
    }))
    .unwrap_or_else(|_| boundary_error())
}

fn decoders_for_abi(provider: GraphicsProfileProvider, format: *mut c_void) -> *mut c_void {
    unsafe {
        let Some(format) = media_format(format) else {
            return boundary_error();
        };
        result(decoders_for(provider, &format), |items| {
            crate::runtime_owned_list(
                items
                    .into_iter()
                    .map(|item| {
                        crate::profile_graphics::named_record(vec![
                            crate::runtime_box_string(&item.id),
                            crate::runtime_box_string(&item.name),
                            format_value(&item.format),
                            crate::runtime_box_string(&item.codec),
                            crate::reml_box_i64(item.max_input_bytes as i64),
                            crate::reml_box_i64(item.max_frames_per_call as i64),
                        ], b"id\x1fname\x1fformat\x1fcodec\x1fmax_input_bytes\x1fmax_frames_per_call")
                    })
                    .collect(),
            )
        })
    }
}

#[export_name = "reml_profile_media_decoder_v1"]
pub extern "C" fn decoder_v1(format: *mut c_void, options: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| {
        decoder_for_abi(GraphicsProfileProvider::Conformance, format, options)
    }))
    .unwrap_or_else(|_| boundary_error())
}

fn decoder_for_abi(
    provider: GraphicsProfileProvider,
    format: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    unsafe {
        let (Some(format), Some(options)) = (media_format(format), decoder_options(options)) else {
            return boundary_error();
        };
        result(decoder_for(provider, &format, options), |decoder| {
            abi_value(MediaAbiValue::Decoder(decoder))
        })
    }
}

#[export_name = "reml_profile_media_decode_v1"]
pub extern "C" fn decode_v1(decoder: *mut c_void, input: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let Ok(input) = crate::net_bytes_from_value(input) else {
            return boundary_error();
        };
        let outcome = with_value_mut(decoder, |value| match value {
            MediaAbiValue::Decoder(decoder) => decode(decoder, &input),
        })
        .unwrap_or_else(|| {
            Err(MediaError::new(
                MediaErrorKind::Closed,
                "profile.media.closed",
                "decoder handle is invalid",
            ))
        });
        result(outcome, |frames| frame_list(frames))
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_profile_media_finish_v1"]
pub extern "C" fn finish_v1(decoder: *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let outcome = match take_value(decoder) {
            Some(MediaAbiValue::Decoder(decoder)) => finish(decoder),
            None => Err(MediaError::new(
                MediaErrorKind::Closed,
                "profile.media.closed",
                "decoder handle is invalid",
            )),
        };
        result(outcome, |frames| frame_list(frames))
    }))
    .unwrap_or_else(|_| boundary_error())
}

#[export_name = "reml_profile_media_value_release_v1"]
pub extern "C" fn value_release_v1(value: *mut c_void) -> bool {
    if !ABI_OWNERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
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

    fn format() -> MediaFormat {
        MediaFormat {
            mime_type: MIME_TYPE.into(),
            codec: CODEC.into(),
        }
    }

    #[test]
    fn echo_decoder_produces_one_frame_from_input() {
        let infos = decoders(&format()).unwrap();
        assert_eq!(infos.len(), 1);
        let mut decoder = decoder(
            &format(),
            DecoderOptions {
                max_input_bytes: 64,
                max_frames_per_call: 1,
            },
        )
        .unwrap();
        let frames = decode(&mut decoder, b"reml").unwrap();
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].data, b"reml");
        assert!(frames[0].key_frame);
    }

    #[test]
    fn preflight_rejection_keeps_the_decoder_available_for_corrected_input() {
        let mut decoder = decoder(
            &format(),
            DecoderOptions {
                max_input_bytes: 4,
                max_frames_per_call: 1,
            },
        )
        .unwrap();
        assert_eq!(
            decode(&mut decoder, b"too long").unwrap_err().kind,
            MediaErrorKind::LimitExceeded
        );
        let frames = decode(&mut decoder, b"reml").unwrap();
        assert_eq!(frames[0].data, b"reml");
        assert!(finish(decoder).unwrap().is_empty());
    }

    #[derive(Debug)]
    struct BufferedFixture {
        drops: std::sync::Arc<AtomicUsize>,
        fail: bool,
    }

    impl Drop for BufferedFixture {
        fn drop(&mut self) {
            self.drops.fetch_add(1, Ordering::Relaxed);
        }
    }

    impl DecodeBackend for BufferedFixture {
        fn decode(&mut self, _: &MediaFormat, _: &[u8]) -> Result<Vec<MediaFrame>, MediaError> {
            Ok(Vec::new())
        }

        fn drain(&mut self, emit: &mut dyn FnMut(MediaFrame)) -> Result<(), MediaError> {
            for timestamp_micros in [3, 9] {
                emit(MediaFrame {
                    format: format(),
                    data: vec![timestamp_micros as u8],
                    timestamp_micros,
                    key_frame: true,
                });
                if self.fail {
                    return Err(MediaError::new(
                        MediaErrorKind::ProviderFailure,
                        "profile.media.provider_failure",
                        "decoder drain failed after producing a frame",
                    ));
                }
            }
            Ok(())
        }
    }

    #[test]
    fn finish_orders_frames_and_does_not_publish_partial_drain_on_failure() {
        let drops = std::sync::Arc::new(AtomicUsize::new(0));
        let mut cursor = decoder(
            &format(),
            DecoderOptions {
                max_input_bytes: 4,
                max_frames_per_call: 2,
            },
        )
        .unwrap();
        cursor.backend = Box::new(BufferedFixture {
            drops: drops.clone(),
            fail: false,
        });
        let owner = abi_value(MediaAbiValue::Decoder(cursor));
        let result = finish_v1(owner);
        unsafe {
            assert!(crate::reml_is_ctor_tag(result, 0));
            let frames = crate::collections_list_abi::runtime_collect_ptr_list(
                crate::reml_adt_payload(result),
            );
            let timestamps: Vec<_> = frames
                .into_iter()
                .map(|frame| {
                    crate::reml_unbox_i64(crate::reml_field_access(
                        frame,
                        c"timestamp_micros".as_ptr(),
                    ))
                })
                .collect();
            assert_eq!(timestamps, [3, 9]);
            crate::dec_ref(result);
        }
        assert!(!value_release_v1(owner));
        assert_eq!(drops.load(Ordering::Relaxed), 1);

        let mut cursor = decoder(
            &format(),
            DecoderOptions {
                max_input_bytes: 4,
                max_frames_per_call: 2,
            },
        )
        .unwrap();
        cursor.backend = Box::new(BufferedFixture {
            drops: drops.clone(),
            fail: true,
        });
        let owner = abi_value(MediaAbiValue::Decoder(cursor));
        let result = finish_v1(owner);
        unsafe {
            assert!(crate::reml_is_ctor_tag(result, 1));
            let error = crate::reml_adt_payload(result);
            let kind = crate::reml_field_access(error, c"kind".as_ptr());
            assert!(crate::reml_is_ctor_tag(
                kind,
                MediaErrorKind::ProviderFailure as i32
            ));
            crate::dec_ref(result);
        }
        assert!(!value_release_v1(owner));
        assert_eq!(drops.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn media_distinguishes_unsupported_formats_from_limit_errors() {
        let unsupported = MediaFormat {
            mime_type: "video/unknown".into(),
            codec: "unknown".into(),
        };
        assert!(decoders(&unsupported).unwrap().is_empty());
        assert_eq!(
            decoder(
                &unsupported,
                DecoderOptions {
                    max_input_bytes: 1,
                    max_frames_per_call: 1,
                },
            )
            .unwrap_err()
            .kind,
            MediaErrorKind::Unsupported
        );
    }

    #[test]
    fn opaque_media_abi_owner_is_released_once() {
        let baseline = LIVE_VALUES.load(Ordering::Relaxed);
        let owner = abi_value(MediaAbiValue::Decoder(
            decoder(
                &format(),
                DecoderOptions {
                    max_input_bytes: 64,
                    max_frames_per_call: 1,
                },
            )
            .unwrap(),
        ));
        assert_eq!(LIVE_VALUES.load(Ordering::Relaxed), baseline + 1);
        assert!(value_release_v1(owner));
        assert!(!value_release_v1(owner));
        assert_eq!(LIVE_VALUES.load(Ordering::Relaxed), baseline);
    }

    #[test]
    fn media_finish_returns_empty_drain_and_consumes_the_owner_once() {
        let direct_decoder = decoder(
            &format(),
            DecoderOptions {
                max_input_bytes: 64,
                max_frames_per_call: 1,
            },
        )
        .unwrap();
        assert!(finish(direct_decoder).unwrap().is_empty());

        let baseline = LIVE_VALUES.load(Ordering::Relaxed);
        let owner = abi_value(MediaAbiValue::Decoder(
            decoder(
                &format(),
                DecoderOptions {
                    max_input_bytes: 64,
                    max_frames_per_call: 1,
                },
            )
            .unwrap(),
        ));
        assert_eq!(LIVE_VALUES.load(Ordering::Relaxed), baseline + 1);
        let first = finish_v1(owner);
        assert!(!first.is_null());
        assert_eq!(LIVE_VALUES.load(Ordering::Relaxed), baseline);
        let second = finish_v1(owner);
        assert!(!second.is_null());
        assert_eq!(LIVE_VALUES.load(Ordering::Relaxed), baseline);
        unsafe {
            crate::dec_ref(first);
            crate::dec_ref(second);
        }
    }
}
