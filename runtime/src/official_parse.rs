//! 公式構文解析ツールの文書スナップショットと更新ABI。

use crate::{
    parse::{
        ffi::{
            reml_parse_eof, reml_parse_parser_release, reml_parse_parser_retain,
            reml_parse_parser_t, reml_std_parse_till_v1, reml_string_t, run_tooling_cst,
        },
        CstChild, CstNode, ParseError,
    },
    run_config::RunConfig,
};
use std::{
    ffi::c_void,
    panic::{catch_unwind, AssertUnwindSafe},
    sync::Arc,
};

mod diagnostics;

const MAGIC: u64 = 0x5245_4d4c_5052_5345;
const ABI_VERSION: u32 = 1;
const SNAPSHOT_WITNESS: u64 = 0x5450_534e_4150_0001;
const MAX_HARD_BYTES: usize = 16 * 1024 * 1024;
const MAX_HARD_NODES: usize = 4 * 1024 * 1024;
const MAX_HARD_DIAGNOSTICS: usize = 65_536;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct OfficialParseDescriptorBundleV1 {
    magic: u64,
    abi_version: u32,
    descriptor_size: u32,
    package_checksum: [u8; 32],
    snapshot_witness: u64,
}

static DESCRIPTOR: OfficialParseDescriptorBundleV1 = OfficialParseDescriptorBundleV1 {
    magic: MAGIC,
    abi_version: ABI_VERSION,
    descriptor_size: std::mem::size_of::<OfficialParseDescriptorBundleV1>() as u32,
    package_checksum: [0x50; 32],
    snapshot_witness: SNAPSHOT_WITNESS,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(i32)]
enum ToolingError {
    InvalidDocument = 0,
    InvalidChangeSet = 1,
    StaleSnapshot = 2,
    LimitExceeded = 3,
    ParserFailure = 4,
    DescriptorMismatch = 5,
}

#[derive(Clone, Debug)]
struct Limits {
    max_bytes: usize,
    max_nodes: usize,
    max_diagnostics: usize,
    preserve_trivia: bool,
}

#[derive(Clone, Debug)]
struct Snapshot {
    source_id: String,
    version: usize,
    text: String,
    limits: Limits,
    parser: Arc<ParserOwner>,
    cst: Arc<CstNode>,
    diagnostics: Arc<[ParseError]>,
}

#[derive(Debug)]
struct ParserOwner(*mut reml_parse_parser_t);

// ParserのABI所有権は共有Arcを保持し、Parser本体はSend + Syncである。
unsafe impl Send for ParserOwner {}
unsafe impl Sync for ParserOwner {}

impl Drop for ParserOwner {
    fn drop(&mut self) {
        reml_parse_parser_release(self.0);
    }
}

#[allow(
    dead_code,
    reason = "opaque CST fields are inspected by independent ABI consumers"
)]
#[derive(Clone, Debug)]
struct Tree {
    source_id: String,
    version: usize,
    text: String,
    cst: Arc<CstNode>,
}

#[allow(
    dead_code,
    reason = "opaque source-map fields are inspected by independent ABI consumers"
)]
#[derive(Clone, Debug)]
struct Map {
    source_id: String,
    version: usize,
    byte_len: usize,
}

#[allow(
    dead_code,
    reason = "opaque accessor results are owned by ABI consumers"
)]
#[derive(Clone, Debug)]
enum ParseValue {
    Snapshot(Snapshot),
    Tree(Tree),
    Map(Map),
}

#[derive(Clone, Debug)]
struct Change {
    expected_version: usize,
    start: usize,
    end: usize,
    replacement: String,
}

extern "C" fn release_payload(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload.cast::<ParseValue>()) });
    }
}

fn opaque(value: ParseValue) -> *mut c_void {
    let payload = Box::into_raw(Box::new(value)).cast::<c_void>();
    let owner = unsafe { crate::reml_foreign_owner_new(payload, release_payload as *mut c_void) };
    if owner.is_null() {
        release_payload(payload);
    }
    owner
}

unsafe fn opaque_ref(value: *mut c_void) -> Option<&'static ParseValue> {
    unsafe {
        crate::reml_foreign_owner_payload_for(value, release_payload as *mut c_void)
            .cast::<ParseValue>()
            .as_ref()
    }
}

unsafe fn descriptor(value: *const OfficialParseDescriptorBundleV1) -> Result<(), ToolingError> {
    let Some(value) = (unsafe { value.as_ref() }) else {
        return Err(ToolingError::DescriptorMismatch);
    };
    if value.magic != MAGIC
        || value.abi_version != ABI_VERSION
        || value.descriptor_size != std::mem::size_of::<OfficialParseDescriptorBundleV1>() as u32
        || value.package_checksum != DESCRIPTOR.package_checksum
        || value.snapshot_witness != SNAPSHOT_WITNESS
    {
        return Err(ToolingError::DescriptorMismatch);
    }
    Ok(())
}

unsafe fn ok(value: *mut c_void) -> *mut c_void {
    unsafe { crate::reml_result_ok_payload(value) }
}
unsafe fn err(error: ToolingError) -> *mut c_void {
    let payload = unsafe { crate::reml_adt_new(error as i32, std::ptr::null_mut()) };
    unsafe { crate::reml_result_err_payload(payload) }
}
unsafe fn usize_value(value: *mut c_void) -> Option<usize> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_INT {
        return None;
    }
    usize::try_from(unsafe { crate::reml_unbox_i64(value) }).ok()
}
unsafe fn bool_value(value: *mut c_void) -> Option<bool> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_BOOL {
        return None;
    }
    Some(unsafe { crate::reml_unbox_bool(value) })
}

unsafe fn decode_document(value: *mut c_void) -> Option<(String, usize, String)> {
    let source_id = unsafe { crate::net_string_from_value(crate::p50_record_field(value, 0, 3)?) }?;
    let text = unsafe { crate::net_string_from_value(crate::p50_record_field(value, 1, 3)?) }?;
    let version = unsafe { usize_value(crate::p50_record_field(value, 2, 3)?) }?;
    (!source_id.is_empty() && source_id.len() <= 4096).then_some((source_id, version, text))
}

unsafe fn decode_limits(value: *mut c_void) -> Option<Limits> {
    let limits = Limits {
        max_bytes: unsafe { usize_value(crate::p50_record_field(value, 0, 4)?) }?,
        max_diagnostics: unsafe { usize_value(crate::p50_record_field(value, 1, 4)?) }?,
        max_nodes: unsafe { usize_value(crate::p50_record_field(value, 2, 4)?) }?,
        preserve_trivia: unsafe { bool_value(crate::p50_record_field(value, 3, 4)?) }?,
    };
    (limits.max_bytes > 0
        && limits.max_bytes <= MAX_HARD_BYTES
        && limits.max_nodes > 0
        && limits.max_nodes <= MAX_HARD_NODES
        && limits.max_diagnostics <= MAX_HARD_DIAGNOSTICS)
        .then_some(limits)
}

fn cst_within_limit(cst: &mut CstNode, limits: &Limits) -> bool {
    let mut pending = vec![cst];
    let mut remaining = limits.max_nodes;
    while let Some(node) = pending.pop() {
        if !limits.preserve_trivia {
            node.trivia_leading.clear();
            node.trivia_trailing.clear();
        }
        let count = 1
            + node.trivia_leading.len()
            + node.trivia_trailing.len()
            + node
                .children
                .iter()
                .filter(|child| !matches!(child, CstChild::Node(_)))
                .count();
        let Some(next) = remaining.checked_sub(count) else {
            return false;
        };
        remaining = next;
        pending.extend(node.children.iter_mut().filter_map(|child| match child {
            CstChild::Node(child) => Some(child.as_mut()),
            _ => None,
        }));
    }
    true
}

fn parse_snapshot(
    parser: Arc<ParserOwner>,
    source_id: String,
    version: usize,
    text: String,
    limits: Limits,
) -> Result<Snapshot, ToolingError> {
    if text.len() > limits.max_bytes {
        return Err(ToolingError::LimitExceeded);
    }
    let config = RunConfig {
        require_eof: true,
        ..RunConfig::default()
    }
    .with_extension("recover", |mut settings| {
        settings.insert("mode".into(), "collect".into());
        settings.insert("max_diagnostics".into(), limits.max_diagnostics.into());
        settings
    });
    let (cst, mut diagnostics) = run_tooling_cst(parser.0, &text, &config);
    if diagnostics.len() > limits.max_diagnostics
        || diagnostics.iter().any(|error| {
            error.code.is_some_and(|code| {
                code.starts_with("parse.resource.") || code.starts_with("parser.budget.")
            })
        })
    {
        return Err(ToolingError::LimitExceeded);
    }
    let mut cst = cst.ok_or(ToolingError::ParserFailure)?;
    if !cst_within_limit(&mut cst, &limits) {
        return Err(ToolingError::LimitExceeded);
    }
    diagnostics.sort_by_key(|error| (error.position.byte, error.code));
    Ok(Snapshot {
        source_id,
        version,
        text,
        limits,
        parser,
        cst: Arc::new(cst),
        diagnostics: diagnostics.into(),
    })
}

unsafe fn decode_change(value: *mut c_void) -> Option<Change> {
    Some(Change {
        end: unsafe { usize_value(crate::p50_record_field(value, 0, 4)?) }?,
        expected_version: unsafe { usize_value(crate::p50_record_field(value, 1, 4)?) }?,
        start: unsafe { usize_value(crate::p50_record_field(value, 3, 4)?) }?,
        replacement: unsafe {
            crate::net_string_from_value(crate::p50_record_field(value, 2, 4)?)
        }?,
    })
}

fn apply_changes(previous: &Snapshot, changes: &[Change]) -> Result<Snapshot, ToolingError> {
    if changes.is_empty() {
        return Ok(previous.clone());
    }
    let mut last_end = 0usize;
    let mut replacement_bytes = 0usize;
    for change in changes {
        if change.expected_version != previous.version {
            return Err(ToolingError::StaleSnapshot);
        }
        if change.start > change.end
            || change.end > previous.text.len()
            || change.start < last_end
            || !previous.text.is_char_boundary(change.start)
            || !previous.text.is_char_boundary(change.end)
        {
            return Err(ToolingError::InvalidChangeSet);
        }
        replacement_bytes = replacement_bytes
            .checked_add(change.replacement.len())
            .ok_or(ToolingError::LimitExceeded)?;
        last_end = change.end;
    }
    let removed = changes
        .iter()
        .map(|change| change.end - change.start)
        .sum::<usize>();
    let capacity = previous
        .text
        .len()
        .checked_sub(removed)
        .and_then(|base| base.checked_add(replacement_bytes))
        .ok_or(ToolingError::LimitExceeded)?;
    if capacity > previous.limits.max_bytes {
        return Err(ToolingError::LimitExceeded);
    }
    let mut text = String::with_capacity(capacity);
    let mut cursor = 0;
    for change in changes {
        text.push_str(&previous.text[cursor..change.start]);
        text.push_str(&change.replacement);
        cursor = change.end;
    }
    text.push_str(&previous.text[cursor..]);
    let version = previous
        .version
        .checked_add(1)
        .filter(|version| i64::try_from(*version).is_ok())
        .ok_or(ToolingError::LimitExceeded)?;
    parse_snapshot(
        Arc::clone(&previous.parser),
        previous.source_id.clone(),
        version,
        text,
        previous.limits.clone(),
    )
}

#[no_mangle]
pub extern "C" fn reml_official_parse_descriptor_bundle_v1(
) -> *const OfficialParseDescriptorBundleV1 {
    &DESCRIPTOR
}

#[no_mangle]
pub extern "C" fn reml_official_parse_tooling_parse_document_v1(
    parser: *mut c_void,
    document: *mut c_void,
    options: *mut c_void,
    bundle: *const OfficialParseDescriptorBundleV1,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        if let Err(error) = descriptor(bundle) {
            return err(error);
        }
        if parser.is_null() {
            return err(ToolingError::ParserFailure);
        }
        let Some((source_id, version, text)) = decode_document(document) else {
            return err(ToolingError::InvalidDocument);
        };
        let Some(limits) = decode_limits(options) else {
            return err(ToolingError::LimitExceeded);
        };
        let parser = parser.cast();
        reml_parse_parser_retain(parser);
        match parse_snapshot(
            Arc::new(ParserOwner(parser)),
            source_id,
            version,
            text,
            limits,
        ) {
            Ok(snapshot) => ok(opaque(ParseValue::Snapshot(snapshot))),
            Err(error) => err(error),
        }
    }))
    .unwrap_or_else(|_| unsafe { err(ToolingError::ParserFailure) })
}

#[no_mangle]
pub extern "C" fn reml_official_parse_tooling_update_v1(
    previous: *mut c_void,
    changes: *mut c_void,
    bundle: *const OfficialParseDescriptorBundleV1,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        if let Err(error) = descriptor(bundle) {
            return err(error);
        }
        let Some(ParseValue::Snapshot(previous)) = opaque_ref(previous) else {
            return err(ToolingError::InvalidDocument);
        };
        let raw = crate::runtime_collect_ptr_list(changes);
        let Some(changes) = raw
            .into_iter()
            .map(|value| decode_change(value))
            .collect::<Option<Vec<_>>>()
        else {
            return err(ToolingError::InvalidChangeSet);
        };
        match apply_changes(previous, &changes) {
            Ok(next) => ok(opaque(ParseValue::Snapshot(next))),
            Err(error) => err(error),
        }
    }))
    .unwrap_or_else(|_| unsafe { err(ToolingError::ParserFailure) })
}

#[no_mangle]
pub extern "C" fn reml_official_parse_tooling_concrete_tree_v1(
    snapshot: *mut c_void,
    bundle: *const OfficialParseDescriptorBundleV1,
) -> *mut c_void {
    unsafe {
        if descriptor(bundle).is_err() {
            return std::ptr::null_mut();
        }
        let Some(ParseValue::Snapshot(value)) = opaque_ref(snapshot) else {
            return std::ptr::null_mut();
        };
        opaque(ParseValue::Tree(Tree {
            source_id: value.source_id.clone(),
            version: value.version,
            text: value.text.clone(),
            cst: Arc::clone(&value.cst),
        }))
    }
}

#[no_mangle]
pub extern "C" fn reml_official_parse_tooling_source_map_v1(
    snapshot: *mut c_void,
    bundle: *const OfficialParseDescriptorBundleV1,
) -> *mut c_void {
    unsafe {
        if descriptor(bundle).is_err() {
            return std::ptr::null_mut();
        }
        let Some(ParseValue::Snapshot(value)) = opaque_ref(snapshot) else {
            return std::ptr::null_mut();
        };
        opaque(ParseValue::Map(Map {
            source_id: value.source_id.clone(),
            version: value.version,
            byte_len: value.text.len(),
        }))
    }
}

#[no_mangle]
pub extern "C" fn reml_official_parse_tooling_diagnostics_v1(
    snapshot: *mut c_void,
    bundle: *const OfficialParseDescriptorBundleV1,
) -> *mut c_void {
    unsafe {
        if descriptor(bundle).is_err() {
            return std::ptr::null_mut();
        }
        let Some(ParseValue::Snapshot(value)) = opaque_ref(snapshot) else {
            return std::ptr::null_mut();
        };
        crate::runtime_owned_list(
            value
                .diagnostics
                .iter()
                .map(|error| diagnostics::public_payload(value, error))
                .collect(),
        )
    }
}

#[no_mangle]
pub extern "C" fn reml_official_parse_tooling_encode_publish_diagnostics_v1(
    snapshot: *mut c_void,
    additional: *mut c_void,
    related_documents: *mut c_void,
    bundle: *const OfficialParseDescriptorBundleV1,
) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        if let Err(error) = descriptor(bundle) {
            return err(error);
        }
        let Some(ParseValue::Snapshot(snapshot)) = opaque_ref(snapshot) else {
            return err(ToolingError::InvalidDocument);
        };
        let additional = crate::tools_lsp_syntax_abi::std_tools_lsp_collect_diagnostics(additional);
        let documents = crate::runtime_collect_ptr_list(related_documents)
            .into_iter()
            .map(|document| decode_document(document))
            .collect::<Option<Vec<_>>>();
        let Some(documents) = documents else {
            return err(ToolingError::InvalidDocument);
        };
        match diagnostics::encode_publish(snapshot, additional, &documents) {
            Ok(message) => ok(crate::runtime_box_string(&message)),
            Err(error) => err(error),
        }
    }))
    .unwrap_or_else(|_| unsafe { err(ToolingError::InvalidDocument) })
}

#[no_mangle]
pub extern "C" fn reml_official_parse_parser_fixture_v1() -> *mut c_void {
    let eof = reml_parse_eof();
    let parser = reml_std_parse_till_v1(eof);
    reml_parse_parser_release(eof);
    parser.cast()
}

fn decode_ffi(value: reml_string_t) -> Option<String> {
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

#[no_mangle]
pub extern "C" fn reml_official_parse_document_fixture_v1(
    source_id: reml_string_t,
    version: u64,
    text: reml_string_t,
) -> *mut c_void {
    let (Some(source_id), Some(text), Ok(version)) = (
        decode_ffi(source_id),
        decode_ffi(text),
        i64::try_from(version),
    ) else {
        return std::ptr::null_mut();
    };
    unsafe {
        crate::runtime_owned_record(vec![
            crate::runtime_box_string(&source_id),
            crate::runtime_box_string(&text),
            crate::reml_box_i64(version),
        ])
    }
}

#[no_mangle]
pub extern "C" fn reml_official_parse_options_fixture_v1(
    max_bytes: u64,
    max_nodes: u64,
    max_diagnostics: u64,
    preserve_trivia: bool,
) -> *mut c_void {
    let (Ok(max_bytes), Ok(max_nodes), Ok(max_diagnostics)) = (
        i64::try_from(max_bytes),
        i64::try_from(max_nodes),
        i64::try_from(max_diagnostics),
    ) else {
        return std::ptr::null_mut();
    };
    unsafe {
        crate::runtime_owned_record(vec![
            crate::reml_box_i64(max_bytes),
            crate::reml_box_i64(max_diagnostics),
            crate::reml_box_i64(max_nodes),
            crate::reml_box_bool(preserve_trivia as u8),
        ])
    }
}

#[no_mangle]
pub extern "C" fn reml_official_parse_change_fixture_v1(
    version: u64,
    start: u64,
    end: u64,
    replacement: reml_string_t,
) -> *mut c_void {
    let (Ok(version), Ok(start), Ok(end), Some(replacement)) = (
        i64::try_from(version),
        i64::try_from(start),
        i64::try_from(end),
        decode_ffi(replacement),
    ) else {
        return std::ptr::null_mut();
    };
    unsafe {
        crate::runtime_owned_record(vec![
            crate::reml_box_i64(end),
            crate::reml_box_i64(version),
            crate::runtime_box_string(&replacement),
            crate::reml_box_i64(start),
        ])
    }
}

#[no_mangle]
pub extern "C" fn reml_official_parse_singleton_change_list_v1(change: *mut c_void) -> *mut c_void {
    if change.is_null() {
        return std::ptr::null_mut();
    }
    unsafe { crate::runtime_build_ptr_list_payload(&[change]) }
}

#[no_mangle]
pub extern "C" fn reml_official_parse_result_is_ok_v1(result: *mut c_void) -> bool {
    unsafe { crate::reml_is_ctor_tag(result, 0) }
}

#[no_mangle]
pub extern "C" fn reml_official_parse_error_tag_v1(result: *mut c_void) -> i32 {
    unsafe {
        if !crate::reml_is_ctor_tag(result, 1) {
            return -1;
        }
        let error = crate::reml_adt_payload(result);
        (0..=5)
            .find(|tag| crate::reml_is_ctor_tag(error, *tag))
            .unwrap_or(-1)
    }
}

#[no_mangle]
pub extern "C" fn reml_official_parse_snapshot_version_v1(result_or_snapshot: *mut c_void) -> i64 {
    unsafe {
        let value = if crate::reml_is_ctor_tag(result_or_snapshot, 0) {
            crate::reml_adt_payload(result_or_snapshot)
        } else {
            result_or_snapshot
        };
        match opaque_ref(value) {
            Some(ParseValue::Snapshot(snapshot)) => i64::try_from(snapshot.version).unwrap_or(-1),
            _ => -1,
        }
    }
}

#[no_mangle]
pub extern "C" fn reml_official_parse_value_release_v1(value: *mut c_void) {
    if !value.is_null() {
        unsafe { crate::dec_ref(value) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits() -> Limits {
        Limits {
            max_bytes: 128,
            max_nodes: 128,
            max_diagnostics: 8,
            preserve_trivia: false,
        }
    }
    fn snapshot(text: &str, version: usize) -> Snapshot {
        parse_snapshot(
            Arc::new(ParserOwner(reml_official_parse_parser_fixture_v1().cast())),
            "fixture.reml".into(),
            version,
            text.into(),
            limits(),
        )
        .expect("スナップショットを作成できる")
    }

    #[test]
    fn ordered_utf8_changes_publish_one_successor() {
        let old = snapshot("α + beta", 7);
        let next = apply_changes(
            &old,
            &[
                Change {
                    expected_version: 7,
                    start: 0,
                    end: 2,
                    replacement: "雪だるま".into(),
                },
                Change {
                    expected_version: 7,
                    start: 5,
                    end: 9,
                    replacement: "γ".into(),
                },
            ],
        )
        .expect("valid edit");
        assert_eq!(old.text, "α + beta");
        assert_eq!(old.version, 7);
        assert_eq!(next.text, "雪だるま + γ");
        assert_eq!(next.version, 8);
    }

    #[test]
    fn stale_overlap_and_scalar_split_are_rejected_atomically() {
        let old = snapshot("αbeta", 3);
        assert_eq!(
            apply_changes(
                &old,
                &[Change {
                    expected_version: 2,
                    start: 0,
                    end: 0,
                    replacement: "x".into()
                }]
            )
            .unwrap_err(),
            ToolingError::StaleSnapshot
        );
        assert_eq!(
            apply_changes(
                &old,
                &[Change {
                    expected_version: 3,
                    start: 1,
                    end: 2,
                    replacement: "x".into()
                }]
            )
            .unwrap_err(),
            ToolingError::InvalidChangeSet
        );
        assert_eq!(
            apply_changes(
                &old,
                &[
                    Change {
                        expected_version: 3,
                        start: 0,
                        end: 2,
                        replacement: "x".into()
                    },
                    Change {
                        expected_version: 3,
                        start: 1,
                        end: 3,
                        replacement: "y".into()
                    }
                ]
            )
            .unwrap_err(),
            ToolingError::InvalidChangeSet
        );
        assert_eq!(old.text, "αbeta");
        assert_eq!(old.version, 3);
    }

    #[test]
    fn descriptor_and_limits_fail_closed() {
        assert_eq!(
            unsafe { descriptor(std::ptr::null()) },
            Err(ToolingError::DescriptorMismatch)
        );
        assert_eq!(unsafe { descriptor(&DESCRIPTOR) }, Ok(()));
        let mut tiny = limits();
        tiny.max_bytes = 2;
        let mut old = snapshot("ab", 7);
        old.limits = tiny;
        let error = apply_changes(
            &old,
            &[Change {
                expected_version: 7,
                start: 2,
                end: 2,
                replacement: "cd".into(),
            }],
        )
        .unwrap_err();
        assert_eq!(error, ToolingError::LimitExceeded);
    }

    #[test]
    fn tree_and_map_snapshots_retain_document_identity() {
        let snapshot = snapshot("let x", 9);
        let tree = Tree {
            source_id: snapshot.source_id.clone(),
            version: snapshot.version,
            text: snapshot.text.clone(),
            cst: Arc::clone(&snapshot.cst),
        };
        let map = Map {
            source_id: snapshot.source_id.clone(),
            version: snapshot.version,
            byte_len: snapshot.text.len(),
        };
        assert_eq!((tree.source_id.as_str(), tree.version), ("fixture.reml", 9));
        assert_eq!(tree.cst.span.end.byte, 5);
        assert_eq!(
            (map.source_id.as_str(), map.version, map.byte_len),
            ("fixture.reml", 9, 5)
        );
        assert_eq!(tree.text, "let x");
    }

    #[test]
    fn warning_with_related_locations_uses_each_documents_utf16_coordinates() {
        let mut document = snapshot("a😀x", 7);
        document.diagnostics = vec![
            ParseError::new(
                "unexpected input",
                crate::parse::InputPosition { byte: 5, line: 1, column: 3 },
            )
            .with_extension(
                "parse.plan.diagnostic",
                serde_json::json!({
                    "code": "parser.fixture",
                    "message": "unexpected x",
                    "severity": "warning",
                    "primary_span": { "start": 5, "end": 6 },
                    "secondary_spans": [
                        { "span": { "start": 1, "end": 5 }, "label": "preceding token" },
                        { "source_id": "grammar.reml", "span": { "start": 1, "end": 5 }, "label": "grammar" }
                    ]
                }),
            ),
        ]
        .into();

        let error = &document.diagnostics[0];
        let payload = unsafe { diagnostics::public_payload(&document, error) };
        let diagnostic =
            unsafe { crate::diagnostic_payload_abi::runtime_guard_diagnostic_from_public(payload) }
                .expect("canonical public diagnostic");
        assert_eq!(diagnostic.code, "parser.fixture");
        assert_eq!(diagnostic.extensions["parse.document"]["version"], 7);
        let primary = crate::p50_record_field(payload, 9, 23).expect("primary span");
        let end = crate::p50_record_field(primary, 1, 2).expect("end position");
        let byte = crate::p50_record_field(end, 0, 3).expect("end byte");
        assert_eq!(unsafe { crate::reml_unbox_i64(byte) }, 6);
        unsafe { crate::dec_ref(payload) };

        assert_eq!(
            diagnostics::encode_publish(&document, Vec::new(), &[]).unwrap_err(),
            ToolingError::InvalidDocument,
        );
        let encoded = diagnostics::encode_publish(
            &document,
            Vec::new(),
            &[("grammar.reml".into(), 3, "b🙂".into())],
        )
        .unwrap();
        let encoded: serde_json::Value = serde_json::from_str(&encoded).unwrap();
        let published = &encoded["params"]["diagnostics"][0];
        assert_eq!(encoded["params"]["version"], 7);
        assert_eq!(published["severity"], 2);
        assert_eq!(published["code"], "parser.fixture");
        assert_eq!(published["range"]["start"]["character"], 3);
        assert_eq!(published["range"]["end"]["character"], 4);
        assert_eq!(
            published["relatedInformation"][0]["location"]["uri"],
            "fixture.reml"
        );
        assert_eq!(
            published["relatedInformation"][1]["location"]["uri"],
            "grammar.reml"
        );
        assert_eq!(
            published["relatedInformation"][1]["location"]["range"]["end"]["character"],
            3
        );
    }
}
