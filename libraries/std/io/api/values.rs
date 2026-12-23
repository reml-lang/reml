//! `std.io` FG1 catalog authoring source.
//!
//! W3 moves only identity and declaration ownership. The frontend, execution, and ABI
//! remain with the old consumers until their migration checks pass.

use crate::stdlib::{
    Availability, AvailabilityContract, AvailabilityEvidence, BuiltinLoweringId, CallingConvention,
    CustomSchemeId, EffectSet, Engine, EngineAvailability, EvidencePolicy, FrontendBinding,
    NativeFallbackPolicyV2, Ownership, OwnershipContract, Parameter, PrimitiveType, Signature,
    Stability, StdlibCategory, StructuralRecordField, TargetAvailability, TypeExpr, TypeParameter,
};

use super::{
    AbiKey, AbiOwnerKey, AbiParameter, AbiScalar, AbiShape, AbiType, ArtifactAbiContractV3,
    ArtifactKind, ArtifactProvider, ArtifactProviderStrength, ConstructorDeclaration,
    ConstructorTagPolicy, ExecutionContractV3, ExecutionRouteV3, FailureEnvelope,
    FingerprintPolicy, FrontendSemantics, ProviderRole, RecordField, RegistrationDependency,
    RegistrationPhase, StdlibContractV3, SurfaceAlias, SurfaceCatalogEntry, SurfaceDeclaration,
    SurfaceKey, TypeDeclaration, TypeDeclarationKind,
};

const SPEC_OWNER: &str = "libraries/std/io/reference.md";
pub const IO_READ_TEXT_PARAMETER_NAMES: [&str; 3] = ["path", "max_input_bytes", "options"];

const TEXT_OPTION_CONSTRUCTORS: &[(&str, u32)] = &[
    ("BomHandling::Auto", 0),
    ("BomHandling::Require", 1),
    ("BomHandling::Ignore", 2),
    ("InvalidSequenceStrategy::Error", 0),
    ("InvalidSequenceStrategy::Replace", 1),
];

const ROOT_OPTIONS_CONSTRUCTORS: &[(&str, u32)] = &[
    ("RootOpenOptions::DenySymlinks", 0),
    ("RootOpenOptions::AllowWithinRoot", 1),
];
const ATOMIC_WRITE_CONSTRUCTORS: &[(&str, u32)] = &[
    ("AtomicWriteDurability::VisibilityOnly", 0),
    ("AtomicWriteDurability::Sync", 1),
    ("AtomicWriteError::BeforeReplace", 0),
    ("AtomicWriteError::AfterReplace", 1),
];
const WATCH_CONSTRUCTORS: &[(&str, u32)] = &[
    ("WatchEvent::Created", 0),
    ("WatchEvent::Modified", 1),
    ("WatchEvent::Deleted", 2),
    ("WatchEvent::RescanRequired", 3),
];
const WATCH_SOURCE: &str = "runtime/src/stdlib/io/watcher.rs";
const FILE_CHANGE_SOURCE: &str = "runtime/src/stdlib/io/file_changes.rs";
const FILE_CHANGE_FIXTURE: &str =
    "tools/reml/tests/fixtures/reliability/io/io_file_changes.reml";
const ROOTED_IO_SOURCE: &str = "runtime/src/stdlib/io/rooted.rs";
const ROOTED_IO_FIXTURE: &str = "tools/reml/tests/fixtures/reliability/io/io_rooted.reml";
const FORMAT_ERROR_SOURCE: &str = "runtime/src/stdlib/io/abi.rs";
const FORMAT_ERROR_FIXTURE: &str = "tools/reml/tests/reliability_io.rs";

const IO_ERROR_KIND_CONSTRUCTORS: &[&str] = &[
    "IoErrorKind::NotFound",
    "IoErrorKind::PermissionDenied",
    "IoErrorKind::ConnectionRefused",
    "IoErrorKind::InvalidInput",
    "IoErrorKind::TimedOut",
    "IoErrorKind::WriteZero",
    "IoErrorKind::Interrupted",
    "IoErrorKind::UnexpectedEof",
    "IoErrorKind::OutOfMemory",
    "IoErrorKind::LimitExceeded",
    "IoErrorKind::SecurityViolation",
    "IoErrorKind::UnsupportedPlatform",
    "IoErrorKind::Closed",
    "IoErrorKind::BrokenPipe",
    "IoErrorKind::OutsideRoot",
    "IoErrorKind::SymlinkForbidden",
    "IoErrorKind::AlreadyExists",
    "IoErrorKind::CrossDevice",
];

const IO_OPEN_MODE_CONSTRUCTORS: &[(&str, u32)] = &[
    ("IoOpenMode::Read", 0),
    ("IoOpenMode::Write", 1),
    ("IoOpenMode::Append", 2),
    ("IoOpenMode::Create", 3),
    ("IoOpenMode::Truncate", 4),
    ("IoOpenMode::CreateWith", 5),
];

const VALUE_SURFACES: &[(&str, &str)] = &[
    ("std.io.open", "file"),
    ("std.io.create", "file"),
    ("std.io.fs.atomic_replace", "filesystem"),
    ("std.io.fs.write_atomic", "filesystem"),
    ("std.io.fs.with_atomic_writer", "filesystem"),
    ("std.io.fs.copy_file", "filesystem"),
    ("std.io.fs.create_dir", "filesystem"),
    ("std.io.fs.metadata", "filesystem"),
    ("std.io.fs.move_path", "filesystem"),
    ("std.io.fs.read_dir", "filesystem"),
    ("std.io.fs.remove", "filesystem"),
    ("std.io.fs.same_file", "filesystem"),
    ("std.io.fs.inspect_symlink", "filesystem"),
    ("std.io.fs.open_root", "filesystem"),
    ("std.io.fs.open_under", "filesystem"),
    ("std.io.fs.temp_dir", "filesystem"),
    ("std.io.fs.walk", "filesystem"),
    ("std.io.watch", "watcher"),
    ("std.io.watch_with_limits", "watcher"),
    ("std.io.dispatch_watcher", "watcher"),
    ("std.io.request_watch_stop", "watcher"),
    ("std.io.close_watcher", "watcher"),
    ("std.io.sync_all", "file"),
    ("std.io.sync_data", "file"),
    ("std.io.print", "print"),
    ("std.io.println", "print"),
    ("std.io.eprintln", "print"),
    ("std.io.eprintln_error", "error"),
    ("std.io.format_error", "error"),
    ("std.io.stdout", "print"),
    ("std.io.stderr", "print"),
    ("std.io.read_bytes", "file"),
    ("std.io.read_stdin", "stream"),
    ("std.io.stream.flush", "stream"),
    ("std.io.stream.open_reader", "stream"),
    ("std.io.stream.open_writer", "stream"),
    ("std.io.stream.read", "stream"),
    ("std.io.stream.read_exact", "stream"),
    ("std.io.stream.write", "stream"),
    ("std.io.stream.write_all", "stream"),
    ("std.io.read_text", "text"),
    ("std.io.write_bytes", "file"),
    ("std.io.write_text", "text"),
    ("std.io.write_text_with_options", "text"),
    ("std.io.append_text", "text"),
    ("std.io.with_lines", "buffered"),
    ("std.io.with_stdin_lines", "buffered"),
    ("std.io.reader_open", "stream"),
    ("std.io.writer_create", "stream"),
    ("std.io.stream.copy", "stream"),
    ("std.io.with_reader", "stream"),
    ("std.io.with_writer", "stream"),
    ("std.io.decode_options_default", "text"),
    ("std.io.encode_options_default", "text"),
    ("std.io.decode_stream", "text"),
    ("std.io.encode_stream", "text"),
    ("std.io.buffered", "buffered"),
    ("std.io.read_line", "buffered"),
    ("std.io.stream.close", "stream"),
    ("std.io.log_io", "audit"),
];

const TYPE_SURFACES: &[(&str, &str, &str, &[&str])] = &[
    ("File", "file", "runtime/hosts/io/src/file.rs", &[]),
    ("FileOptions", "file", "libraries/std/io/src/options.rs", &[]),
    ("FileMetadata", "file", "runtime/hosts/io/src/metadata.rs", &[]),
    ("Permissions", "file", "runtime/hosts/io/src/permissions.rs", &[]),
    ("IoError", "file", "libraries/std/io/src/error.rs", &[]),
    (
        "AtomicWriteError",
        "filesystem",
        "runtime/core/src/file_changes.rs",
        &[],
    ),
    (
        "AtomicWriteDurability",
        "filesystem",
        "runtime/core/src/file_changes.rs",
        &[],
    ),
    (
        "DirectoryRoot",
        "filesystem",
        "runtime/core/src/rooted_io.rs",
        &[],
    ),
    ("WatchEvent", "watcher", "runtime/hosts/io/src/watcher/mod.rs", &[]),
    ("WatchLimits", "watcher", "runtime/hosts/io/src/watcher/mod.rs", &[]),
    ("Watcher", "watcher", "runtime/hosts/io/src/watcher/mod.rs", &[]),
    (
        "WatchStop",
        "watcher",
        "runtime/hosts/io/src/watcher/queue.rs",
        &[],
    ),
    (
        "RootOpenOptions",
        "filesystem",
        "runtime/core/src/rooted_io.rs",
        &[],
    ),
    (
        "SymlinkInspection",
        "filesystem",
        "runtime/core/src/rooted_io.rs",
        &[],
    ),
    ("IoOpenMode", "effect", "libraries/std/io/src/options.rs", &[]),
    ("IoHandle", "effect", "runtime/hosts/io/src/file.rs", &[]),
    ("IoLogEvent", "effect", "libraries/std/io/src/logging.rs", &[]),
    ("IoErrorKind", "file", "libraries/std/io/src/error.rs", &[]),
    ("BomHandling", "text", "libraries/std/io/src/text_stream.rs", &[]),
    (
        "InvalidSequenceStrategy",
        "text",
        "libraries/std/io/src/text_stream.rs",
        &[],
    ),
    ("Reader", "stream", "libraries/std/io/src/reader.rs", &[]),
    ("Writer", "stream", "libraries/std/io/src/writer.rs", &[]),
    ("Close", "stream", "runtime/hosts/io/src/file.rs::File::close", &[]),
    ("TempDir", "filesystem", "runtime/hosts/io/src/scope.rs", &[]),
    (
        "BufferedReader",
        "buffered",
        "libraries/std/io/src/buffered.rs",
        &["R"],
    ),
    (
        "TextDecodeOptions",
        "text",
        "libraries/std/io/src/text_stream.rs",
        &[],
    ),
    (
        "TextEncodeOptions",
        "text",
        "libraries/std/io/src/text_stream.rs",
        &[],
    ),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUE_SURFACES
        .iter()
        .map(|(path, subfamily)| value_surface(path, subfamily))
        .collect::<Vec<_>>();
    surfaces.extend(
        TYPE_SURFACES
            .iter()
            .map(|(path, subfamily, layout_owner, parameters)| {
                type_surface(path, subfamily, layout_owner, parameters)
            }),
    );
    surfaces.extend(
        IO_ERROR_KIND_CONSTRUCTORS
            .iter()
            .map(|path| constructor_surface(path, io_error_kind_tag(path))),
    );
    surfaces.extend(
        TEXT_OPTION_CONSTRUCTORS
            .iter()
            .chain(IO_OPEN_MODE_CONSTRUCTORS)
            .chain(ROOT_OPTIONS_CONSTRUCTORS)
            .chain(ATOMIC_WRITE_CONSTRUCTORS)
            .chain(WATCH_CONSTRUCTORS)
            .map(|(path, tag)| constructor_surface(path, *tag)),
    );
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));
    let mut frontend = TYPE_SURFACES
        .iter()
        .map(|(path, _, _, _)| declaration_frontend(path))
        .collect::<Vec<_>>();
    frontend.extend(
        IO_ERROR_KIND_CONSTRUCTORS
            .iter()
            .map(|path| constructor_frontend(path)),
    );
    frontend.extend(
        TEXT_OPTION_CONSTRUCTORS
            .iter()
            .chain(IO_OPEN_MODE_CONSTRUCTORS)
            .chain(ROOT_OPTIONS_CONSTRUCTORS)
            .chain(ATOMIC_WRITE_CONSTRUCTORS)
            .chain(WATCH_CONSTRUCTORS)
            .map(|(path, _)| constructor_frontend(path)),
    );
    frontend.extend(VALUE_SURFACES.iter().map(|(path, _)| value_frontend(path)));
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut execution = VALUE_SURFACES
        .iter()
        .map(|(path, _)| value_execution(path))
        .collect::<Vec<_>>();
    execution.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    let mut artifact_abis = VALUE_SURFACES
        .iter()
        .filter_map(|(path, _)| direct_abi(path))
        .collect::<Vec<_>>();
    artifact_abis.sort_by(|left, right| left.abi_key.cmp(&right.abi_key));
    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

fn is_rooted_io(path: &str) -> bool {
    matches!(
        path,
        "std.io.fs.inspect_symlink" | "std.io.fs.open_root" | "std.io.fs.open_under"
    )
}

fn is_file_change(path: &str) -> bool {
    matches!(
        path,
        "std.io.fs.copy_file"
            | "std.io.fs.move_path"
            | "std.io.fs.atomic_replace"
            | "std.io.fs.write_atomic"
    )
}

fn is_watcher(path: &str) -> bool {
    matches!(
        path,
        "std.io.watch"
            | "std.io.watch_with_limits"
            | "std.io.dispatch_watcher"
            | "std.io.request_watch_stop"
            | "std.io.close_watcher"
    )
}

fn direct_abi(path: &str) -> Option<ArtifactAbiContractV3> {
    let symbol = match path {
        "std.io.open" => "reml_std_io_open",
        "std.io.print" => "reml_std_io_print",
        "std.io.println" => "reml_std_io_println",
        "std.io.eprintln" => "reml_std_io_eprintln",
        "std.io.eprintln_error" => "reml_std_io_eprintln_error_v1",
        "std.io.format_error" => "reml_std_io_format_error_v1",
        "std.io.stdout" => "reml_std_io_stdout",
        "std.io.stderr" => "reml_std_io_stderr",
        "std.io.create" => "reml_std_io_create",
        "std.io.fs.atomic_replace" => "reml_std_io_fs_atomic_replace_v2",
        "std.io.fs.write_atomic" => "reml_std_io_fs_write_atomic",
        "std.io.fs.with_atomic_writer" => "reml_std_io_fs_with_atomic_writer_v1",
        "std.io.fs.copy_file" => "reml_std_io_fs_copy_v2",
        "std.io.fs.create_dir" => "reml_std_io_fs_create_dir",
        "std.io.fs.metadata" => "reml_std_io_metadata",
        "std.io.fs.move_path" => "reml_std_io_fs_move_v2",
        "std.io.fs.read_dir" => "reml_std_io_fs_read_dir",
        "std.io.fs.remove" => "reml_std_io_fs_remove",
        "std.io.fs.same_file" => "reml_std_io_fs_same_file",
        "std.io.fs.inspect_symlink" => "reml_std_io_fs_inspect_symlink",
        "std.io.fs.open_root" => "reml_std_io_fs_open_root",
        "std.io.fs.open_under" => "reml_std_io_fs_open_under",
        "std.io.fs.temp_dir" => "reml_std_io_fs_temp_dir",
        "std.io.fs.walk" => "reml_std_io_fs_walk",
        "std.io.watch" => "reml_std_io_watch",
        "std.io.watch_with_limits" => "reml_std_io_watch_with_limits",
        "std.io.dispatch_watcher" => "reml_std_io_dispatch_watcher",
        "std.io.request_watch_stop" => "reml_std_io_request_watch_stop",
        "std.io.close_watcher" => "reml_std_io_close_watcher",
        "std.io.sync_all" => "reml_std_io_sync_all",
        "std.io.sync_data" => "reml_std_io_sync_data",
        "std.io.reader_open" => "reml_std_io_reader_open",
        "std.io.writer_create" => "reml_std_io_writer_create",
        "std.io.stream.copy" => "reml_std_io_copy",
        "std.io.with_reader" => "reml_std_io_with_reader",
        "std.io.with_writer" => "reml_std_io_with_writer",
        "std.io.decode_options_default" => "reml_std_io_decode_options_default",
        "std.io.encode_options_default" => "reml_std_io_encode_options_default",
        "std.io.decode_stream" => "reml_std_io_decode_stream",
        "std.io.encode_stream" => "reml_std_io_encode_stream",
        "std.io.buffered" => "reml_std_io_buffered_with_reader_v3",
        "std.io.read_line" => "reml_std_io_read_line_v2",
        "std.io.read_bytes" => "reml_std_io_read_bytes",
        "std.io.read_stdin" => "reml_std_io_read_stdin",
        "std.io.stream.flush" => "reml_std_io_stream_flush_v1",
        "std.io.stream.open_reader" => "reml_std_io_stream_open_reader",
        "std.io.stream.open_writer" => "reml_std_io_stream_open_writer",
        "std.io.stream.read" => "reml_std_io_stream_read_v2",
        "std.io.stream.read_exact" => "reml_std_io_stream_read_exact_v1",
        "std.io.stream.write" => "reml_std_io_stream_write_v1",
        "std.io.stream.write_all" => "reml_std_io_stream_write_all_v1",
        "std.io.read_text" => "reml_std_io_read_text",
        "std.io.write_bytes" => "reml_std_io_write_bytes",
        "std.io.write_text" => "reml_std_io_write_text_default_v1",
        "std.io.write_text_with_options" => "reml_std_io_write_text",
        "std.io.append_text" => "reml_std_io_append_text_v1",
        "std.io.with_lines" => "reml_std_io_with_lines_v1",
        "std.io.with_stdin_lines" => "reml_std_io_with_stdin_lines_v1",
        "std.io.stream.close" => "reml_std_io_stream_close",
        "std.io.log_io" => "reml_std_io_log_io",
        _ => return None,
    };
    let rust_only = if matches!(path, "std.io.format_error" | "std.io.eprintln_error") {
        Some(FORMAT_ERROR_SOURCE)
    } else if is_text_convenience(path) {
        Some(TEXT_CONVENIENCE_SOURCE)
    } else if is_watcher(path) {
        Some(WATCH_SOURCE)
    } else if is_file_change(path) {
        Some(FILE_CHANGE_SOURCE)
    } else if is_rooted_io(path) {
        Some(ROOTED_IO_SOURCE)
    } else {
        None
    };
    let mut providers = Vec::new();
    if let Some(source) = rust_only {
        providers.push(provider(
            ArtifactKind::RustStaticlib,
            symbol,
            ArtifactProviderStrength::StrongRust,
            source,
        ));
    } else if matches!(path, "std.io.stream.copy" | "std.io.fs.metadata") {
        providers.push(provider(
            ArtifactKind::RustStaticlib,
            symbol,
            ArtifactProviderStrength::StrongRust,
            "runtime/src/lib.rs",
        ));
    }
    if uses_embedded_native_io(path) {
        let mut embedded = provider(
            ArtifactKind::RustStaticlib,
            symbol,
            ArtifactProviderStrength::StrongC,
            "runtime/native/src/std_io_exports.c",
        );
        embedded.target = "arm64-apple-darwin".into();
        providers.push(embedded);
    } else if rust_only.is_none() {
        providers.push(provider(
            ArtifactKind::NativeArchive,
            symbol,
            ArtifactProviderStrength::WeakC,
            "runtime/native/src/std_io_exports.c",
        ));
    }
    if is_print(path) {
        let mut wasi = provider(
            ArtifactKind::NativeObject,
            symbol,
            ArtifactProviderStrength::StrongC,
            "runtime/wasm/wasi_command_adapter.c",
        );
        wasi.target = "wasm32-wasip2".into();
        providers.push(wasi);
    }
    Some(ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:value:{path}")),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: io_abi_shape(path),
        providers,
        runtime_owner: if let Some(source) = rust_only {
            source.into()
        } else if matches!(path, "std.io.stream.copy" | "std.io.fs.metadata") {
            "runtime/src/lib.rs".into()
        } else {
            "not-applicable".into()
        },
        native_owner: if rust_only.is_some() {
            "not-applicable"
        } else {
            "runtime/native/src/std_io_exports.c"
        }
        .into(),
    })
}

fn provider(
    artifact: ArtifactKind,
    symbol: &str,
    strength: ArtifactProviderStrength,
    source_owner: &str,
) -> ArtifactProvider {
    ArtifactProvider {
        artifact,
        target: "native".into(),
        feature_condition: Vec::new(),
        symbol: symbol.into(),
        role: ProviderRole::Canonical,
        strength,
        abi_variant: "std-io-v1".into(),
        source_owner: source_owner.into(),
        implementation_hook: None,
    }
}

fn io_abi_shape(path: &str) -> AbiShape {
    let pointer = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership: Ownership::Borrowed,
    };
    let string = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Struct {
            layout_id: "reml_string_t".into(),
        },
        ownership: Ownership::Copy,
    };
    let i64_parameter = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Scalar {
            scalar: AbiScalar::I64,
        },
        ownership: Ownership::Copy,
    };
    let u64_parameter = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Scalar {
            scalar: AbiScalar::U64,
        },
        ownership: Ownership::Copy,
    };
    let parameters = match path {
        "std.io.print" | "std.io.println" | "std.io.eprintln" => vec![pointer("text")],
        "std.io.format_error" | "std.io.eprintln_error" => vec![pointer("error")],
        "std.io.decode_options_default"
        | "std.io.encode_options_default"
        | "std.io.stdout"
        | "std.io.stderr" => Vec::new(),
        "std.io.open"
        | "std.io.fs.metadata"
        | "std.io.fs.create_dir"
        | "std.io.fs.read_dir"
        | "std.io.fs.remove" => vec![pointer("path")],
        "std.io.fs.temp_dir" => vec![string("prefix")],
        "std.io.fs.walk" => vec![
            pointer("path"),
            i64_parameter("max_depth"),
            i64_parameter("max_entries"),
        ],
        "std.io.fs.atomic_replace" | "std.io.fs.copy_file" | "std.io.fs.move_path" => {
            vec![pointer("source"), pointer("destination")]
        }
        "std.io.fs.same_file" => vec![pointer("left"), pointer("right")],
        "std.io.watch" => vec![
            pointer("paths"),
            pointer("callback"),
            u64_parameter("launch_id"),
        ],
        "std.io.watch_with_limits" => vec![
            pointer("paths"),
            pointer("limits"),
            pointer("callback"),
            u64_parameter("launch_id"),
        ],
        "std.io.dispatch_watcher" => vec![pointer("watcher"), u64_parameter("timeout_ms")],
        "std.io.request_watch_stop" => vec![pointer("stop")],
        "std.io.close_watcher" => vec![pointer("watcher")],
        "std.io.fs.write_atomic" => vec![
            pointer("destination"),
            pointer("contents"),
            pointer("durability"),
        ],
        "std.io.fs.with_atomic_writer" => vec![pointer("destination"), pointer("closure")],
        "std.io.fs.inspect_symlink" | "std.io.fs.open_root" => vec![pointer("path")],
        "std.io.fs.open_under" => vec![pointer("root"), pointer("child"), pointer("options")],
        "std.io.create" => vec![pointer("path"), pointer("options")],
        "std.io.sync_all" | "std.io.sync_data" => vec![pointer("file")],
        "std.io.reader_open" | "std.io.writer_create" => vec![string("path")],
        "std.io.stream.copy" => vec![pointer("reader"), pointer("writer")],
        "std.io.with_reader" | "std.io.with_writer" | "std.io.with_lines" => {
            vec![pointer("path"), pointer("closure")]
        }
        "std.io.with_stdin_lines" => vec![pointer("closure")],
        "std.io.decode_stream" => vec![pointer("reader"), pointer("options")],
        "std.io.encode_stream" => {
            vec![pointer("writer"), string("text"), pointer("options")]
        }
        "std.io.buffered" => vec![
            pointer("reader"),
            i64_parameter("capacity"),
            pointer("read_callback"),
        ],
        "std.io.read_line" => vec![pointer("buffered_reader")],
        "std.io.read_bytes" => vec![pointer("path"), i64_parameter("limit")],
        "std.io.read_stdin" => vec![i64_parameter("limit")],
        "std.io.stream.flush" => vec![pointer("writer"), pointer("flush_callback")],
        "std.io.stream.open_reader" => vec![pointer("path")],
        "std.io.stream.open_writer" => vec![pointer("path"), pointer("options")],
        "std.io.stream.read" => vec![
            pointer("reader"),
            i64_parameter("max_bytes"),
            pointer("read_callback"),
        ],
        "std.io.stream.read_exact" => vec![
            pointer("reader"),
            i64_parameter("size"),
            pointer("read_exact_callback"),
        ],
        "std.io.stream.write" | "std.io.stream.write_all" => vec![
            pointer("writer"),
            pointer("bytes"),
            pointer("write_callback"),
        ],
        "std.io.read_text" => vec![
            pointer(IO_READ_TEXT_PARAMETER_NAMES[0]),
            AbiParameter {
                name: IO_READ_TEXT_PARAMETER_NAMES[1].into(),
                ty: AbiType::Scalar {
                    scalar: AbiScalar::U64,
                },
                ownership: Ownership::Copy,
            },
            pointer(IO_READ_TEXT_PARAMETER_NAMES[2]),
        ],
        "std.io.write_bytes" => vec![pointer("path"), pointer("bytes"), pointer("options")],
        "std.io.write_text" | "std.io.append_text" => vec![pointer("path"), string("text")],
        "std.io.write_text_with_options" => {
            vec![pointer("path"), string("text"), pointer("options")]
        }
        "std.io.stream.close" => vec![pointer("resource")],
        "std.io.log_io" => vec![
            string("event"),
            pointer("path"),
            pointer("duration"),
            pointer("sink"),
        ],
        _ => unreachable!("direct std.io ABI path"),
    };
    AbiShape::Explicit {
        parameters,
        result: if path == "std.io.format_error" {
            AbiType::Struct {
                layout_id: "reml_string_t".into(),
            }
        } else {
            AbiType::Pointer {
                mutable: true,
                pointee: "reml_value".into(),
            }
        },
        result_ownership: Ownership::Owned,
        failure: FailureEnvelope::None,
    }
}

fn mir_file_io_source(path: &str) -> Option<&'static str> {
    match path {
        "std.io.decode_stream" | "std.io.reader_open" => {
            Some("compiler/interpreter/src/eval/scoped_io.rs")
        }
        "std.io.buffered" | "std.io.read_line" => {
            Some("compiler/interpreter/src/eval/named_operations/buffered_io.rs")
        }
        "std.io.stream.read"
        | "std.io.stream.read_exact"
        | "std.io.format_error"
        | "std.io.eprintln_error"
        | "std.io.stdout"
        | "std.io.stderr"
        | "std.io.fs.with_atomic_writer"
        | "std.io.fs.same_file" => Some("compiler/interpreter/src/eval/named_operations/io.rs"),
        path if is_rooted_io(path) || is_file_change(path) => {
            Some("compiler/interpreter/src/eval/named_operations/io.rs")
        }
        "std.io.with_lines" | "std.io.with_stdin_lines" => {
            Some("compiler/interpreter/src/eval/scoped_io.rs")
        }
        "std.io.decode_options_default"
        | "std.io.read_text"
        | "std.io.write_text"
        | "std.io.write_text_with_options"
        | "std.io.append_text" => Some("compiler/interpreter/src/eval/named_operations/io.rs"),
        _ => None,
    }
}

const TEXT_CONVENIENCE_SOURCE: &str = "runtime/src/stdlib/io/text_files.rs";

fn is_text_convenience(path: &str) -> bool {
    matches!(
        path,
        "std.io.write_text"
            | "std.io.append_text"
            | "std.io.with_lines"
            | "std.io.with_stdin_lines"
    )
}

fn is_print(path: &str) -> bool {
    matches!(path, "std.io.print" | "std.io.println" | "std.io.eprintln")
}

fn uses_embedded_native_io(path: &str) -> bool {
    matches!(
        path,
        "std.io.buffered"
            | "std.io.read_line"
            | "std.io.stream.read"
            | "std.io.fs.with_atomic_writer"
    )
}

fn value_execution(path: &str) -> ExecutionContractV3 {
    let stream_custom = matches!(
        path,
        "std.io.stream.flush"
            | "std.io.stream.read"
            | "std.io.stream.read_exact"
            | "std.io.stream.write"
            | "std.io.stream.write_all"
    );
    let route = match path {
        "std.io.stream.flush"
        | "std.io.stream.read"
        | "std.io.stream.read_exact"
        | "std.io.stream.write"
        | "std.io.stream.write_all" => ExecutionRouteV3::CustomLlvm {
            id: BuiltinLoweringId::new(format!("{}.static-witness-lowering-v1", path)),
            abi_keys: vec![AbiKey::new(format!("abi:value:{path}"))],
        },
        _ => ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        },
    };
    let supported = !matches!(route, ExecutionRouteV3::Unsupported { .. });
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: route.clone(),
        availability: io_availability(path, supported),
        evidence_policy: EvidencePolicy {
            fixtures: vec![if matches!(route, ExecutionRouteV3::CustomLlvm { .. }) {
                "compiler/backend/llvm/src/codegen.rs".into()
            } else if matches!(path, "std.io.format_error" | "std.io.eprintln_error") {
                FORMAT_ERROR_FIXTURE.into()
            } else if matches!(
                path,
                "std.io.fs.with_atomic_writer" | "std.io.with_stdin_lines"
            ) {
                "tools/reml/tests/reliability_io.rs".into()
            } else if is_text_convenience(path) {
                "tools/reml/tests/fixtures/reliability/io/io_text_convenience.reml".into()
            } else if is_watcher(path) {
                "tools/reml/tests/fixtures/reliability/io/io_watcher.reml".into()
            } else if is_file_change(path) {
                FILE_CHANGE_FIXTURE.into()
            } else if is_rooted_io(path) {
                ROOTED_IO_FIXTURE.into()
            } else {
                "runtime/native/src/std_io_exports.c".into()
            }],
            required_engines: if supported {
                if is_print(path) {
                    vec![
                        Engine::DirectRuntime,
                        Engine::LlvmAot,
                        Engine::Wasm,
                        Engine::Interpreter,
                    ]
                } else if stream_custom {
                    if mir_file_io_source(path).is_some() {
                        vec![Engine::LlvmAot, Engine::Interpreter]
                    } else {
                        vec![Engine::LlvmAot]
                    }
                } else if mir_file_io_source(path).is_some() {
                    vec![Engine::DirectRuntime, Engine::LlvmAot, Engine::Interpreter]
                } else {
                    vec![Engine::DirectRuntime, Engine::LlvmAot]
                }
            } else {
                Vec::new()
            },
            owner: "SIC2-W4-io-FG5".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: if stream_custom {
            "compiler/backend/llvm/src/codegen.rs::IoStreamWitness".into()
        } else if supported {
            "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_direct_symbol".into()
        } else {
            "libraries/std/io/src".into()
        },
    }
}

fn io_availability(path: &str, supported: bool) -> AvailabilityContract {
    let mir_file_io = mir_file_io_source(path);
    let stream_custom = matches!(
        path,
        "std.io.stream.flush"
            | "std.io.stream.read"
            | "std.io.stream.read_exact"
            | "std.io.stream.write"
            | "std.io.stream.write_all"
    );
    let source = if stream_custom {
        "compiler/backend/llvm/src/codegen.rs"
    } else if matches!(path, "std.io.format_error" | "std.io.eprintln_error") {
        FORMAT_ERROR_SOURCE
    } else if is_text_convenience(path) {
        TEXT_CONVENIENCE_SOURCE
    } else if is_watcher(path) {
        WATCH_SOURCE
    } else if is_file_change(path) {
        FILE_CHANGE_SOURCE
    } else if is_rooted_io(path) {
        ROOTED_IO_SOURCE
    } else {
        "runtime/native/src/std_io_exports.c"
    };
    let availability = |status: Availability, reason: &str| AvailabilityEvidence {
        status,
        reason: reason.into(),
        owner: "SIC2-W4-io-FG5".into(),
        evidence: if status == Availability::Supported {
            let mut evidence = vec![source.into()];
            if is_print(path) {
                evidence.extend([
                    "compiler/interpreter/src/eval/named_operations/io.rs".into(),
                    "runtime/wasm/wasi_command_adapter.c".into(),
                    "tools/reml/tests/fixtures/reliability/io/io_print_results.reml".into(),
                ]);
            }
            if let Some(mir_source) = mir_file_io {
                evidence.push(mir_source.into());
                match path {
                    "std.io.decode_stream" => {}
                    "std.io.buffered" => evidence.push(
                        "tools/reml/tests/fixtures/reliability/io/io_buffered_recovery.reml"
                            .into(),
                    ),
                    "std.io.reader_open" | "std.io.read_line" => evidence.push(
                        "tools/reml/tests/fixtures/reliability/io/io_read_lines.reml"
                            .into(),
                    ),
                    "std.io.stream.read_exact" => evidence.push(
                        "tools/reml/tests/fixtures/reliability/io/io_read_exact_eof.reml"
                            .into(),
                    ),
                    "std.io.stream.read" => evidence.push(
                        "tools/reml/tests/fixtures/reliability/io/io_stream_read.reml"
                            .into(),
                    ),
                    "std.io.read_text" => evidence.push(
                        "tools/reml/tests/fixtures/reliability/io/io_read_text_limits.reml"
                            .into(),
                    ),
                    "std.io.stdout" | "std.io.stderr" => evidence.push(
                        "tools/reml/tests/fixtures/reliability/io/io_stdio_writer.reml"
                            .into(),
                    ),
                    "std.io.fs.same_file" => evidence.push(
                        "tools/reml/tests/fixtures/reliability/io/io_same_file.reml".into(),
                    ),
                    path if is_rooted_io(path) => evidence.push(ROOTED_IO_FIXTURE.into()),
                    path if is_file_change(path) => evidence.push(FILE_CHANGE_FIXTURE.into()),
                    _ => evidence.push("tools/reml/tests/reliability_io.rs".into()),
                }
            }
            evidence
        } else {
            Vec::new()
        },
        reopen_condition: if status == Availability::Supported {
            "provider削除またはavailability matrix変更時に再監査する".into()
        } else {
            "対応するengine/target providerとfamily fixtureを追加する".into()
        },
    };
    let supported_engine = |engine| EngineAvailability {
        engine,
        availability: availability(
            Availability::Supported,
            "current backend/runtime providerとrepresentative testを確認",
        ),
    };
    let unsupported_engine = |engine, reason| EngineAvailability {
        engine,
        availability: availability(Availability::Unsupported, reason),
    };
    let engines = if !supported {
        vec![
            unsupported_engine(Engine::DirectRuntime, "canonical operation providerがない"),
            unsupported_engine(Engine::LlvmAot, "canonical lowering/providerがない"),
            unsupported_engine(Engine::Wasm, "canonical wasm lowering/providerがない"),
            unsupported_engine(Engine::Interpreter, "interpreter hookがない"),
        ]
    } else if is_print(path) {
        vec![
            supported_engine(Engine::DirectRuntime),
            supported_engine(Engine::LlvmAot),
            supported_engine(Engine::Wasm),
            supported_engine(Engine::Interpreter),
        ]
    } else if stream_custom {
        vec![
            unsupported_engine(
                Engine::DirectRuntime,
                "trait witness callbackを注入するtyped lowering専用routeである",
            ),
            supported_engine(Engine::LlvmAot),
            unsupported_engine(Engine::Wasm, "WASI trait dispatch証拠がない"),
            if mir_file_io.is_some() {
                supported_engine(Engine::Interpreter)
            } else {
                unsupported_engine(Engine::Interpreter, "interpreter hookがない")
            },
        ]
    } else {
        vec![
            supported_engine(Engine::DirectRuntime),
            supported_engine(Engine::LlvmAot),
            unsupported_engine(Engine::Wasm, "native C ABI providerはwasmへ公開しない"),
            if mir_file_io.is_some() {
                supported_engine(Engine::Interpreter)
            } else {
                unsupported_engine(Engine::Interpreter, "interpreter hookがない")
            },
        ]
    };
    let target = |target: &str, status: Availability, reason: &str| TargetAvailability {
        target: target.into(),
        availability: availability(status, reason),
    };
    AvailabilityContract {
        engines,
        targets: vec![
            target(
                "native",
                if supported {
                    Availability::Supported
                } else {
                    Availability::Unsupported
                },
                if uses_embedded_native_io(path) {
                    "Darwin arm64 LLVM と Rust 同梱ランタイムで提供"
                } else if supported {
                    "native backend/runtime providerを確認"
                } else {
                    "native canonical operation providerがない"
                },
            ),
            target(
                "wasm32-wasip2",
                if is_print(path) {
                    Availability::Supported
                } else {
                    Availability::Unsupported
                },
                if is_print(path) {
                    "WASIコマンドで標準出力と標準エラーの型付き結果を検証"
                } else if supported {
                    "native C ABI providerはwasmへ公開しない"
                } else {
                    "canonical wasm lowering/providerがない"
                },
            ),
        ],
        required_features: Vec::new(),
    }
}

fn value_surface(path: &str, subfamily: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: path.rsplit_once('.').expect("std.io value path").0.into(),
        catalog_family: "io".into(),
        subfamily: Some(subfamily.into()),
        aliases: io_value_aliases(path),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: SPEC_OWNER.into(),
    }
}

fn type_surface(
    path: &str,
    subfamily: &str,
    layout_owner: &str,
    parameters: &[&str],
) -> SurfaceCatalogEntry {
    let named = |path: &str| TypeExpr::named(path, Vec::new());
    let option = |ty| TypeExpr::named("Option", vec![ty]);
    let field = |name: &str, ty, layout_index| RecordField {
        name: name.into(),
        ty,
        layout_index,
    };
    let declaration = match path {
        "Reader" | "Writer" | "Close" => io_trait_declaration(path),
        "TempDir" => TypeDeclarationKind::Record {
            fields: vec![field("path", named("PathBuf"), 0)],
        },
        "TextDecodeOptions" => TypeDeclarationKind::Record {
            fields: vec![
                field("buffer_size", TypeExpr::primitive(PrimitiveType::Int), 0),
                field("bom_handling", named("BomHandling"), 1),
                field("invalid_sequence", named("InvalidSequenceStrategy"), 2),
                field("max_output_bytes", option(named("UInt")), 3),
            ],
        },
        "TextEncodeOptions" => TypeDeclarationKind::Record {
            fields: vec![
                field("buffer_size", TypeExpr::primitive(PrimitiveType::Int), 0),
                field("include_bom", TypeExpr::primitive(PrimitiveType::Bool), 1),
            ],
        },
        "BomHandling" | "InvalidSequenceStrategy" => TypeDeclarationKind::Sum {
            constructors: TEXT_OPTION_CONSTRUCTORS
                .iter()
                .filter(|(name, _)| name.split_once("::").unwrap().0 == path)
                .map(|(name, _)| SurfaceKey::from_category_path(StdlibCategory::Constructor, name))
                .collect(),
        },
        "FileOptions" => TypeDeclarationKind::Record {
            fields: vec![
                field("append", TypeExpr::primitive(PrimitiveType::Bool), 0),
                field("truncate", TypeExpr::primitive(PrimitiveType::Bool), 1),
                field("permissions", option(named("Permissions")), 2),
            ],
        },
        "FileMetadata" => TypeDeclarationKind::Record {
            fields: vec![
                field("size", named("UInt"), 0),
                field("created", option(named("Timestamp")), 1),
                field("modified", option(named("Timestamp")), 2),
                field("permissions", named("Permissions"), 3),
            ],
        },
        "Permissions" => TypeDeclarationKind::Record {
            fields: vec![
                field("unix_mode", option(named("UInt")), 0),
                field("windows_attributes", option(named("UInt")), 1),
            ],
        },
        "IoError" => TypeDeclarationKind::Record {
            fields: vec![
                field("kind", named("IoErrorKind"), 0),
                field("message", named("Str"), 1),
                field("path", option(named("Path")), 2),
                field("operation", option(named("Str")), 3),
                field("capability", option(named("CapabilityId")), 4),
                field(
                    "read_exact_eof",
                    option(TypeExpr::record(vec![
                        StructuralRecordField {
                            name: "partial".into(),
                            ty: TypeExpr::primitive(PrimitiveType::Bytes),
                        },
                        StructuralRecordField {
                            name: "requested".into(),
                            ty: TypeExpr::primitive(PrimitiveType::Int),
                        },
                    ])),
                    5,
                ),
            ],
        },
        "IoErrorKind" => TypeDeclarationKind::Sum {
            constructors: IO_ERROR_KIND_CONSTRUCTORS
                .iter()
                .map(|path| SurfaceKey::from_category_path(StdlibCategory::Constructor, path))
                .collect(),
        },
        "SymlinkInspection" => TypeDeclarationKind::Record {
            fields: vec![
                field("path", named("Path"), 0),
                field("target", option(named("Str")), 1),
            ],
        },
        "WatchLimits" => TypeDeclarationKind::Record {
            fields: vec![
                field("event_queue_capacity", named("UInt"), 0),
                field(
                    "exclude_patterns",
                    TypeExpr::named("List", vec![named("Str")]),
                    1,
                ),
                field("max_depth", option(named("UInt")), 2),
                field("max_events_per_second", option(named("UInt")), 3),
            ],
        },
        "WatchEvent" => TypeDeclarationKind::Sum {
            constructors: WATCH_CONSTRUCTORS
                .iter()
                .map(|(constructor, _)| {
                    SurfaceKey::from_category_path(StdlibCategory::Constructor, constructor)
                })
                .collect(),
        },
        "AtomicWriteError" | "AtomicWriteDurability" => TypeDeclarationKind::Sum {
            constructors: ATOMIC_WRITE_CONSTRUCTORS
                .iter()
                .filter(|(constructor, _)| {
                    constructor
                        .split_once("::")
                        .is_some_and(|(owner, _)| owner == path)
                })
                .map(|(constructor, _)| {
                    SurfaceKey::from_category_path(StdlibCategory::Constructor, constructor)
                })
                .collect(),
        },
        "RootOpenOptions" => TypeDeclarationKind::Sum {
            constructors: ROOT_OPTIONS_CONSTRUCTORS
                .iter()
                .map(|(path, _)| SurfaceKey::from_category_path(StdlibCategory::Constructor, path))
                .collect(),
        },
        "IoOpenMode" => TypeDeclarationKind::Sum {
            constructors: IO_OPEN_MODE_CONSTRUCTORS
                .iter()
                .map(|(path, _)| SurfaceKey::from_category_path(StdlibCategory::Constructor, path))
                .collect(),
        },
        "IoLogEvent" => TypeDeclarationKind::Record {
            fields: vec![
                field("operation", named("Str"), 0),
                field("path", option(named("Path")), 1),
                field("bytes", option(named("UInt64")), 2),
                field("capability", option(named("CapabilityId")), 3),
                field("severity", named("LogLevel"), 4),
                field("message", option(named("Str")), 5),
            ],
        },
        _ => TypeDeclarationKind::Opaque {
            layout_owner: layout_owner.into(),
        },
    };
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: if subfamily == "effect" {
            Stability::Experimental
        } else {
            Stability::Stable
        },
        namespace: "std.io".into(),
        catalog_family: "io".into(),
        subfamily: Some(subfamily.into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: parameters
                .iter()
                .map(|name| TypeParameter {
                    name: (*name).into(),
                    constraints: if path == "BufferedReader" {
                        vec!["Reader".into()]
                    } else {
                        Vec::new()
                    },
                })
                .collect(),
            declaration,
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

/// Keeps the public Reader and Writer trait contracts independent of the resource carrier.
fn io_trait_declaration(name: &str) -> TypeDeclarationKind {
    let named = |name: &str| TypeExpr::named(name, vec![]);
    let bytes = || TypeExpr::primitive(PrimitiveType::Bytes);
    let int = || TypeExpr::primitive(PrimitiveType::Int);
    let method = |suffix: &str, parameters: Vec<Parameter>, result, ownership| Signature {
        id: format!("{name}.{suffix}"),
        type_parameters: vec![],
        parameters,
        result: TypeExpr::named("Result", vec![result, named("IoError")]),
        effects: EffectSet {
            effects: if suffix == "read" {
                vec!["io".into(), "read".into(), "write".into(), "panic".into()]
            } else {
                vec!["io".into(), "write".into()]
            },
            open_row: None,
        },
        ownership: OwnershipContract {
            parameters: ownership,
            result: Ownership::Owned,
        },
    };
    let param = |name: &str, ty| Parameter {
        name: name.into(),
        ty,
    };
    let receiver = || param("self", TypeExpr::variable("Self"));
    TypeDeclarationKind::Trait {
        associated_types: vec![],
        methods: if name == "Reader" {
            vec![
                method(
                    "read",
                    vec![
                        receiver(),
                        param("buf", TypeExpr::named("Buffer", vec![named("UInt8")])),
                    ],
                    int(),
                    vec![Ownership::BorrowedMut, Ownership::BorrowedMut],
                ),
                method(
                    "read_exact",
                    vec![receiver(), param("size", int())],
                    bytes(),
                    vec![Ownership::BorrowedMut, Ownership::Copy],
                ),
            ]
        } else if name == "Writer" {
            vec![
                method(
                    "write",
                    vec![receiver(), param("buf", bytes())],
                    int(),
                    vec![Ownership::BorrowedMut, Ownership::Borrowed],
                ),
                method(
                    "flush",
                    vec![receiver()],
                    TypeExpr::primitive(PrimitiveType::Unit),
                    vec![Ownership::BorrowedMut],
                ),
            ]
        } else {
            vec![method(
                "close",
                vec![receiver()],
                TypeExpr::primitive(PrimitiveType::Unit),
                vec![Ownership::Owned],
            )]
        },
    }
}

fn constructor_surface(path: &str, explicit_tag: u32) -> SurfaceCatalogEntry {
    let (owner, constructor) = path.split_once("::").expect("constructor owner");
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Constructor, path),
        canonical_path: path.into(),
        category: StdlibCategory::Constructor,
        stability: if owner == "IoOpenMode" {
            Stability::Experimental
        } else {
            Stability::Stable
        },
        namespace: "std.io".into(),
        catalog_family: "io".into(),
        subfamily: Some(
            match owner {
                "IoErrorKind" => "file",
                "IoOpenMode" => "effect",
                "WatchEvent" => "watcher",
                "RootOpenOptions" | "AtomicWriteError" | "AtomicWriteDurability" => "filesystem",
                _ => "text",
            }
            .into(),
        ),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters: if owner == "IoOpenMode" && constructor == "CreateWith" {
                vec![TypeExpr::named("FileOptions", Vec::new())]
            } else if owner == "AtomicWriteError" {
                vec![TypeExpr::named("IoError", Vec::new())]
            } else if owner == "WatchEvent" {
                let path = TypeExpr::named("Path", Vec::new());
                vec![if constructor == "RescanRequired" {
                    TypeExpr::named("List", vec![path])
                } else {
                    path
                }]
            } else {
                Vec::new()
            },
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(explicit_tag),
        }),
        specification_owner: SPEC_OWNER.into(),
    }
}

fn io_error_kind_tag(path: &str) -> u32 {
    match path.rsplit_once("::").expect("IoErrorKind constructor").1 {
        "NotFound" => 0,
        "PermissionDenied" => 1,
        "ConnectionRefused" => 2,
        "InvalidInput" => 3,
        "TimedOut" => 4,
        "WriteZero" => 5,
        "Interrupted" => 6,
        "UnexpectedEof" => 7,
        "OutOfMemory" => 8,
        // Preserves runtime ABI tags 0 through 10 and appends additional variants.
        "SecurityViolation" => 9,
        "UnsupportedPlatform" => 10,
        "LimitExceeded" => 11,
        "Closed" => 12,
        "BrokenPipe" => 13,
        "OutsideRoot" => 14,
        "SymlinkForbidden" => 15,
        "AlreadyExists" => 16,
        "CrossDevice" => 17,
        other => unreachable!("unknown IoErrorKind constructor: {other}"),
    }
}

fn declaration_frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        signature: None,
        binding: FrontendBinding::None,
        registration_phase: RegistrationPhase::StdlibType,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs".into(),
    }
}

fn constructor_frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Constructor, path),
        signature: None,
        binding: FrontendBinding::None,
        registration_phase: RegistrationPhase::Constructor,
        depends_on: vec![RegistrationDependency::Surface {
            key: SurfaceKey::from_category_path(
                StdlibCategory::Type,
                path.split_once("::").expect("constructor owner").0,
            ),
        }],
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs".into(),
    }
}

fn value_frontend(path: &str) -> FrontendSemantics {
    let binding = if path == "std.io.stream.copy" {
        FrontendBinding::Custom {
            id: CustomSchemeId("std.io.stream.copy.boundary-scheme-v1".into()),
        }
    } else if matches!(
        path,
        "std.io.stream.flush"
            | "std.io.stream.read"
            | "std.io.stream.read_exact"
            | "std.io.stream.write"
            | "std.io.stream.write_all"
    ) {
        FrontendBinding::Custom {
            id: CustomSchemeId(format!("{path}.static-witness-scheme-v1")),
        }
    } else if path == "std.io.buffered" {
        FrontendBinding::Custom {
            id: CustomSchemeId("std.io.buffered.reader-scheme-v1".into()),
        }
    } else if path == "std.io.read_line" {
        FrontendBinding::Custom {
            id: CustomSchemeId("std.io.read-line.reader-scheme-v1".into()),
        }
    } else if path == "std.io.stream.close" {
        FrontendBinding::Custom {
            id: CustomSchemeId("std.io.stream.close.static-witness-scheme-v1".into()),
        }
    } else {
        FrontendBinding::Generated
    };
    // metadata と remove も独自の入力境界を登録する。
    let source_owner = if matches!(binding, FrontendBinding::Custom { .. })
        || matches!(path, "std.io.fs.metadata" | "std.io.fs.remove")
    {
        "compiler/analysis/src/typeck/driver/stdlib_surface/values.rs::apply_std_io_public_boundaries"
    } else {
        "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_io"
    };
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: Some(io_signature(path)),
        binding,
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: io_dependencies(path),
        produces: Vec::new(),
        aliases: io_value_aliases(path),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: source_owner.into(),
    }
}

fn io_value_aliases(path: &str) -> Vec<SurfaceAlias> {
    let aliases: &[&str] = match path {
        "std.io.print" => &["print"],
        "std.io.println" => &[
            "println",
            "Core.Base.println",
            "Core.Prelude.println",
            "IO.println",
            "Core.IO.println",
        ],
        _ => &[],
    };
    aliases
        .iter()
        .map(|alias| SurfaceAlias {
            path: (*alias).into(),
            owner: SPEC_OWNER.into(),
            removal_gate: None,
        })
        .collect()
}

fn io_dependencies(path: &str) -> Vec<RegistrationDependency> {
    let names: &[&str] = match path {
        "std.io.open" => &["File", "IoError"],
        "std.io.create" => &["File", "FileOptions", "IoError"],
        "std.io.fs.metadata" => &["FileMetadata", "IoError"],
        "std.io.fs.inspect_symlink" => &["SymlinkInspection", "IoError"],
        "std.io.fs.open_root" => &["DirectoryRoot", "IoError"],
        "std.io.fs.write_atomic" => &["AtomicWriteDurability", "AtomicWriteError", "IoError"],
        "std.io.fs.open_under" => &["DirectoryRoot", "RootOpenOptions", "File", "IoError"],
        "std.io.fs.read_dir" => &["IoError"],
        "std.io.fs.temp_dir" => &["TempDir", "IoError"],
        "std.io.fs.walk" => &["IoError"],
        "std.io.watch" => &["IoError", "Watcher", "WatchEvent", "WatchStop"],
        "std.io.watch_with_limits" => &[
            "IoError",
            "Watcher",
            "WatchEvent",
            "WatchStop",
            "WatchLimits",
        ],
        "std.io.dispatch_watcher" | "std.io.close_watcher" => &["IoError", "Watcher"],
        "std.io.request_watch_stop" => &["IoError", "WatchStop"],
        "std.io.fs.atomic_replace"
        | "std.io.fs.copy_file"
        | "std.io.fs.create_dir"
        | "std.io.fs.move_path"
        | "std.io.fs.remove"
        | "std.io.fs.same_file" => &["IoError"],
        "std.io.sync_all" | "std.io.sync_data" => &["File", "IoError"],
        "std.io.reader_open" => &["Reader", "IoError"],
        "std.io.writer_create" => &["Writer", "IoError"],
        "std.io.stream.copy" => &["IoError"],
        "std.io.with_reader" => &["Reader", "IoError"],
        "std.io.with_writer" | "std.io.fs.with_atomic_writer" => &["Writer", "IoError"],
        "std.io.decode_options_default" => &["TextDecodeOptions"],
        "std.io.encode_options_default" => &["TextEncodeOptions"],
        "std.io.buffered" | "std.io.read_line" => &["BufferedReader", "IoError"],
        "std.io.read_bytes" | "std.io.read_stdin" => &["IoError"],
        "std.io.read_text" => &["TextDecodeOptions", "IoError"],
        "std.io.stream.flush"
        | "std.io.stream.read"
        | "std.io.stream.read_exact"
        | "std.io.stream.write"
        | "std.io.stream.write_all" => &["IoError"],
        "std.io.stream.open_reader" => &["File", "IoError"],
        "std.io.stream.open_writer" => &["FileOptions", "File", "IoError"],
        "std.io.write_bytes" | "std.io.write_text_with_options" => &["FileOptions", "IoError"],
        "std.io.write_text"
        | "std.io.append_text"
        | "std.io.with_lines"
        | "std.io.with_stdin_lines" => &["IoError"],
        "std.io.stream.close" => &["Close", "IoError"],
        "std.io.decode_stream" => &["Reader", "TextDecodeOptions"],
        "std.io.encode_stream" => &["Writer", "TextEncodeOptions"],
        "std.io.print"
        | "std.io.println"
        | "std.io.eprintln"
        | "std.io.format_error"
        | "std.io.eprintln_error" => &["IoError"],
        "std.io.stdout" | "std.io.stderr" => &["Writer"],
        "std.io.log_io" => &[],
        _ => unreachable!("fixed io path"),
    };
    names
        .iter()
        .map(|name| RegistrationDependency::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Type, name),
        })
        .collect()
}

fn io_signature(path: &str) -> Signature {
    let named = |path: &str| TypeExpr::named(path, Vec::new());
    let string = || TypeExpr::primitive(PrimitiveType::String);
    let int = || TypeExpr::primitive(PrimitiveType::Int);
    let unit = || TypeExpr::primitive(PrimitiveType::Unit);
    let variable = |name: &str| TypeExpr::variable(name);
    let result = |ok, error| TypeExpr::named("Result", vec![ok, error]);
    let io_result = |ok| result(ok, named("IoError"));
    let option = |value| TypeExpr::named("Option", vec![value]);
    let function = |parameters, result| TypeExpr::Function {
        parameters,
        result: Box::new(result),
        effects: EffectSet::default(),
    };
    let watch_callback = || TypeExpr::Function {
        parameters: vec![named("WatchEvent"), named("WatchStop")],
        result: Box::new(unit()),
        effects: EffectSet {
            effects: vec!["io".into(), "io.blocking".into(), "write".into()],
            open_row: None,
        },
    };
    let watch_paths = || TypeExpr::named("List", vec![named("Path")]);
    let (type_parameters, parameters, output) = match path {
        "std.io.watch" => (
            vec![],
            vec![watch_paths(), watch_callback()],
            io_result(named("Watcher")),
        ),
        "std.io.watch_with_limits" => (
            vec![],
            vec![watch_paths(), named("WatchLimits"), watch_callback()],
            io_result(named("Watcher")),
        ),
        "std.io.dispatch_watcher" => (
            vec![],
            vec![named("Watcher"), named("UInt")],
            io_result(TypeExpr::primitive(PrimitiveType::Bool)),
        ),
        "std.io.request_watch_stop" => (vec![], vec![named("WatchStop")], io_result(unit())),
        "std.io.close_watcher" => (vec![], vec![named("Watcher")], io_result(unit())),
        "std.io.open" => (vec![], vec![named("Path")], io_result(named("File"))),
        "std.io.create" => (
            vec![],
            vec![named("Path"), named("FileOptions")],
            io_result(named("File")),
        ),
        "std.io.fs.metadata" => (
            vec![],
            vec![named("Path")],
            io_result(named("FileMetadata")),
        ),
        "std.io.print" | "std.io.println" | "std.io.eprintln" => {
            (vec![], vec![string()], io_result(unit()))
        }
        "std.io.format_error" => (vec![], vec![named("IoError")], string()),
        "std.io.eprintln_error" => (vec![], vec![named("IoError")], io_result(unit())),
        "std.io.stdout" | "std.io.stderr" => (vec![], vec![], named("Writer")),
        "std.io.fs.atomic_replace" | "std.io.fs.move_path" => (
            vec![],
            vec![named("Path"), named("Path")],
            io_result(unit()),
        ),
        "std.io.fs.write_atomic" => (
            vec![],
            vec![
                named("Path"),
                TypeExpr::primitive(PrimitiveType::Bytes),
                named("AtomicWriteDurability"),
            ],
            result(unit(), named("AtomicWriteError")),
        ),
        "std.io.fs.copy_file" => (
            vec![],
            vec![named("Path"), named("Path")],
            io_result(named("UInt")),
        ),
        "std.io.fs.inspect_symlink" => (
            vec![],
            vec![named("Path")],
            io_result(named("SymlinkInspection")),
        ),
        "std.io.fs.open_root" => (
            vec![],
            vec![named("Path")],
            io_result(named("DirectoryRoot")),
        ),
        "std.io.fs.open_under" => (
            vec![],
            vec![
                named("DirectoryRoot"),
                named("Path"),
                option(named("RootOpenOptions")),
            ],
            io_result(named("File")),
        ),
        "std.io.fs.same_file" => (
            vec![],
            vec![named("Path"), named("Path")],
            io_result(TypeExpr::primitive(PrimitiveType::Bool)),
        ),
        "std.io.fs.create_dir" | "std.io.fs.remove" => {
            (vec![], vec![named("Path")], io_result(unit()))
        }
        "std.io.fs.read_dir" => (
            vec![],
            vec![named("Path")],
            io_result(TypeExpr::named("List", vec![named("PathBuf")])),
        ),
        "std.io.fs.temp_dir" => (vec![], vec![string()], io_result(named("TempDir"))),
        "std.io.fs.walk" => (
            vec![],
            vec![named("Path"), named("UInt"), named("UInt")],
            io_result(TypeExpr::named("List", vec![named("PathBuf")])),
        ),
        "std.io.sync_all" | "std.io.sync_data" => (vec![], vec![named("File")], io_result(unit())),
        "std.io.reader_open" => (vec![], vec![string()], io_result(named("Reader"))),
        "std.io.writer_create" => (vec![], vec![string()], io_result(named("Writer"))),
        "std.io.stream.copy" => (
            vec!["R", "W"],
            vec![variable("R"), variable("W")],
            io_result(named("UInt")),
        ),
        "std.io.with_reader" => (
            vec!["T"],
            vec![
                named("Path"),
                function(vec![named("Reader")], io_result(variable("T"))),
            ],
            io_result(variable("T")),
        ),
        "std.io.with_lines" => (
            vec!["T"],
            vec![
                named("Path"),
                function(
                    vec![TypeExpr::named("Iter", vec![io_result(string())])],
                    io_result(variable("T")),
                ),
            ],
            io_result(variable("T")),
        ),
        "std.io.with_stdin_lines" => (
            vec!["T"],
            vec![function(
                vec![TypeExpr::named("Iter", vec![io_result(string())])],
                io_result(variable("T")),
            )],
            io_result(variable("T")),
        ),
        "std.io.with_writer" | "std.io.fs.with_atomic_writer" => (
            vec!["T"],
            vec![
                named("Path"),
                function(vec![named("Writer")], io_result(variable("T"))),
            ],
            io_result(variable("T")),
        ),
        "std.io.decode_options_default" => (vec![], vec![], named("TextDecodeOptions")),
        "std.io.encode_options_default" => (vec![], vec![], named("TextEncodeOptions")),
        "std.io.buffered" => (
            vec!["R"],
            vec![variable("R"), int()],
            TypeExpr::named(
                "Result",
                vec![
                    TypeExpr::named("BufferedReader", vec![variable("R")]),
                    TypeExpr::record(vec![
                        StructuralRecordField {
                            name: "cause".into(),
                            ty: named("IoError"),
                        },
                        StructuralRecordField {
                            name: "reader".into(),
                            ty: variable("R"),
                        },
                    ]),
                ],
            ),
        ),
        "std.io.read_line" => (
            vec!["R"],
            vec![TypeExpr::named("BufferedReader", vec![variable("R")])],
            io_result(option(string())),
        ),
        "std.io.read_bytes" => (
            vec![],
            vec![named("Path"), named("UInt")],
            io_result(TypeExpr::primitive(PrimitiveType::Bytes)),
        ),
        "std.io.read_stdin" => (
            vec![],
            vec![named("UInt")],
            io_result(TypeExpr::primitive(PrimitiveType::Bytes)),
        ),
        "std.io.stream.flush" => (vec!["W"], vec![variable("W")], io_result(unit())),
        "std.io.stream.open_reader" => (vec![], vec![named("Path")], io_result(named("File"))),
        "std.io.stream.open_writer" => (
            vec![],
            vec![named("Path"), named("FileOptions")],
            io_result(named("File")),
        ),
        "std.io.stream.read" | "std.io.stream.read_exact" => (
            vec!["R"],
            vec![variable("R"), named("UInt")],
            io_result(TypeExpr::primitive(PrimitiveType::Bytes)),
        ),
        "std.io.stream.write" => (
            vec!["W"],
            vec![variable("W"), TypeExpr::primitive(PrimitiveType::Bytes)],
            io_result(named("UInt")),
        ),
        "std.io.stream.write_all" => (
            vec!["W"],
            vec![variable("W"), TypeExpr::primitive(PrimitiveType::Bytes)],
            io_result(unit()),
        ),
        "std.io.read_text" => (
            vec![],
            vec![named("Path"), named("UInt"), named("TextDecodeOptions")],
            io_result(string()),
        ),
        "std.io.write_bytes" => (
            vec![],
            vec![
                named("Path"),
                TypeExpr::primitive(PrimitiveType::Bytes),
                named("FileOptions"),
            ],
            io_result(unit()),
        ),
        "std.io.write_text" | "std.io.append_text" => {
            (vec![], vec![named("Path"), string()], io_result(unit()))
        }
        "std.io.write_text_with_options" => (
            vec![],
            vec![named("Path"), string(), named("FileOptions")],
            io_result(unit()),
        ),
        "std.io.stream.close" => (vec!["R"], vec![variable("R")], io_result(unit())),
        "std.io.decode_stream" => (
            vec![],
            vec![named("Reader"), named("TextDecodeOptions")],
            result(string(), named("Diagnostic")),
        ),
        "std.io.encode_stream" => (
            vec![],
            vec![named("Writer"), string(), named("TextEncodeOptions")],
            result(int(), named("Diagnostic")),
        ),
        "std.io.log_io" => (
            vec![],
            vec![
                string(),
                option(named("Path")),
                named("Duration"),
                named("AuditSink"),
            ],
            result(unit(), named("Diagnostic")),
        ),
        _ => unreachable!("fixed io path"),
    };
    let type_parameters = type_parameters
        .into_iter()
        .map(|name| TypeParameter {
            name: name.into(),
            constraints: match (path, name) {
                ("std.io.stream.copy", "R") => vec!["Reader".into()],
                ("std.io.stream.copy", "W") => vec!["Writer".into()],
                ("std.io.buffered", "R") => vec!["Reader".into()],
                ("std.io.read_line", "R") => vec!["Reader".into()],
                ("std.io.stream.close", "R") => vec!["Close".into()],
                ("std.io.stream.read", "R") | ("std.io.stream.read_exact", "R") => {
                    vec!["Reader".into()]
                }
                ("std.io.stream.flush", "W")
                | ("std.io.stream.write", "W")
                | ("std.io.stream.write_all", "W") => vec!["Writer".into()],
                _ => Vec::new(),
            },
        })
        .collect::<Vec<_>>();
    let parameter_count = parameters.len();
    let ownership = OwnershipContract {
        parameters: match path {
            "std.io.open" | "std.io.fs.inspect_symlink" | "std.io.fs.open_root" => {
                vec![Ownership::Borrowed]
            }
            "std.io.fs.open_under" | "std.io.fs.write_atomic" | "std.io.watch_with_limits" => {
                vec![Ownership::Borrowed; 3]
            }
            "std.io.watch" => vec![Ownership::Borrowed; 2],
            "std.io.dispatch_watcher" => vec![Ownership::Borrowed, Ownership::Copy],
            "std.io.request_watch_stop" | "std.io.close_watcher" => vec![Ownership::Borrowed],
            "std.io.create" => vec![Ownership::Borrowed, Ownership::Borrowed],
            "std.io.print"
            | "std.io.println"
            | "std.io.eprintln"
            | "std.io.format_error"
            | "std.io.eprintln_error" => {
                vec![Ownership::Borrowed]
            }
            "std.io.fs.atomic_replace"
            | "std.io.fs.copy_file"
            | "std.io.fs.move_path"
            | "std.io.fs.same_file" => {
                vec![Ownership::Borrowed, Ownership::Borrowed]
            }
            "std.io.fs.create_dir"
            | "std.io.fs.metadata"
            | "std.io.fs.read_dir"
            | "std.io.fs.remove" => vec![Ownership::Borrowed],
            "std.io.fs.temp_dir" => vec![Ownership::Copy],
            "std.io.fs.walk" => vec![Ownership::Borrowed, Ownership::Copy, Ownership::Copy],
            "std.io.sync_all" | "std.io.sync_data" => vec![Ownership::BorrowedMut],
            "std.io.reader_open" | "std.io.writer_create" => vec![Ownership::Copy],
            "std.io.with_reader"
            | "std.io.with_writer"
            | "std.io.with_lines"
            | "std.io.fs.with_atomic_writer" => {
                vec![Ownership::Borrowed, Ownership::Borrowed]
            }
            "std.io.buffered" => vec![Ownership::Owned, Ownership::Copy],
            "std.io.read_line" => vec![Ownership::BorrowedMut],
            "std.io.read_bytes" => vec![Ownership::Borrowed, Ownership::Copy],
            "std.io.read_stdin" => vec![Ownership::Copy],
            "std.io.with_stdin_lines" => vec![Ownership::Borrowed],
            "std.io.stream.flush" => vec![Ownership::BorrowedMut],
            "std.io.stream.open_reader" => vec![Ownership::Borrowed],
            "std.io.stream.open_writer" => vec![Ownership::Borrowed, Ownership::Borrowed],
            "std.io.stream.read" | "std.io.stream.read_exact" => {
                vec![Ownership::BorrowedMut, Ownership::Copy]
            }
            "std.io.stream.write" | "std.io.stream.write_all" => {
                vec![Ownership::BorrowedMut, Ownership::Borrowed]
            }
            "std.io.read_text" => {
                vec![Ownership::Borrowed, Ownership::Copy, Ownership::Borrowed]
            }
            "std.io.write_bytes" => vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
            "std.io.write_text" | "std.io.append_text" => {
                vec![Ownership::Borrowed, Ownership::Borrowed]
            }
            "std.io.write_text_with_options" => vec![
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
            "std.io.stream.close" => vec![Ownership::Owned],
            "std.io.decode_stream" => vec![Ownership::BorrowedMut, Ownership::Borrowed],
            "std.io.encode_stream" => {
                vec![Ownership::BorrowedMut, Ownership::Copy, Ownership::Borrowed]
            }
            "std.io.log_io" => vec![
                Ownership::Copy,
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed,
            ],
            _ => vec![Ownership::Owned; parameter_count],
        },
        result: Ownership::Owned,
    };
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters,
        parameters: parameters
            .into_iter()
            .enumerate()
            .map(|(index, ty)| Parameter {
                name: match path {
                    "std.io.read_text" => IO_READ_TEXT_PARAMETER_NAMES[index].into(),
                    "std.io.format_error" | "std.io.eprintln_error" => "error".into(),
                    "std.io.fs.same_file" => ["left", "right"][index].into(),
                    "std.io.fs.inspect_symlink" | "std.io.fs.open_root" => "path".into(),
                    "std.io.fs.open_under" => ["root", "child", "options"][index].into(),
                    "std.io.watch" => ["paths", "callback"][index].into(),
                    "std.io.watch_with_limits" => ["paths", "limits", "callback"][index].into(),
                    "std.io.dispatch_watcher" => ["watcher", "timeout_ms"][index].into(),
                    "std.io.close_watcher" => "watcher".into(),
                    "std.io.request_watch_stop" => "stop".into(),
                    "std.io.fs.write_atomic" => {
                        ["destination", "contents", "durability"][index].into()
                    }
                    "std.io.fs.with_atomic_writer" => ["destination", "f"][index].into(),
                    _ => format!("arg{index}"),
                },
                ty,
            })
            .collect(),
        result: output,
        effects: if path == "std.io.read_line" {
            EffectSet {
                effects: vec![
                    "io".into(),
                    "io.blocking".into(),
                    "read".into(),
                    "write".into(),
                    "panic".into(),
                ],
                open_row: None,
            }
        } else if path == "std.io.stream.read" {
            EffectSet {
                effects: vec!["io".into(), "read".into(), "write".into(), "panic".into()],
                open_row: None,
            }
        } else if matches!(
            path,
            "std.io.decode_stream"
                | "std.io.encode_stream"
                | "std.io.sync_all"
                | "std.io.sync_data"
                | "std.io.dispatch_watcher"
        ) {
            EffectSet {
                effects: vec!["io".into(), "io.blocking".into(), "write".into()],
                open_row: None,
            }
        } else if path == "std.io.request_watch_stop" {
            EffectSet {
                effects: vec!["io".into()],
                open_row: None,
            }
        } else if matches!(
            path,
            "std.io.stream.flush"
                | "std.io.stream.read_exact"
                | "std.io.stream.write"
                | "std.io.stream.write_all"
        ) {
            EffectSet {
                effects: vec!["io".into(), "write".into()],
                open_row: None,
            }
        } else if matches!(
            path,
            "std.io.open"
                | "std.io.watch"
                | "std.io.watch_with_limits"
                | "std.io.close_watcher"
                | "std.io.create"
                | "std.io.read_bytes"
                | "std.io.read_stdin"
                | "std.io.read_text"
                | "std.io.stream.copy"
                | "std.io.fs.atomic_replace"
                | "std.io.fs.write_atomic"
                | "std.io.fs.with_atomic_writer"
                | "std.io.fs.copy_file"
                | "std.io.fs.create_dir"
                | "std.io.fs.metadata"
                | "std.io.fs.move_path"
                | "std.io.fs.read_dir"
                | "std.io.fs.remove"
                | "std.io.fs.same_file"
                | "std.io.fs.inspect_symlink"
                | "std.io.fs.open_root"
                | "std.io.fs.open_under"
                | "std.io.fs.temp_dir"
                | "std.io.fs.walk"
                | "std.io.reader_open"
                | "std.io.writer_create"
                | "std.io.stream.open_reader"
                | "std.io.stream.open_writer"
                | "std.io.write_bytes"
                | "std.io.write_text"
                | "std.io.write_text_with_options"
                | "std.io.append_text"
                | "std.io.with_lines"
                | "std.io.with_stdin_lines"
                | "std.io.with_reader"
                | "std.io.with_writer"
        ) {
            EffectSet {
                effects: vec!["io".into(), "io.blocking".into()],
                open_row: None,
            }
        } else if matches!(
            path,
            "std.io.print"
                | "std.io.println"
                | "std.io.eprintln"
                | "std.io.stdout"
                | "std.io.stderr"
                | "std.io.stream.close"
                | "std.io.eprintln_error"
        ) {
            EffectSet {
                effects: vec!["io".into()],
                open_row: None,
            }
        } else if path == "std.io.log_io" {
            EffectSet {
                effects: vec!["audit".into()],
                open_row: None,
            }
        } else {
            EffectSet::default()
        },
        ownership,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{stdlib::v3::validate_frontend_contract_v3, stdlib_api::manifest};

    #[test]
    fn println_preserves_io_effect_and_returns_an_owned_io_result() {
        let contract = catalog_contract();
        let surface = contract
            .surfaces
            .iter()
            .find(|surface| surface.canonical_path == "std.io.println")
            .expect("println surface");
        assert_eq!(
            surface
                .aliases
                .iter()
                .map(|alias| alias.path.as_str())
                .collect::<Vec<_>>(),
            vec![
                "println",
                "Core.Base.println",
                "Core.Prelude.println",
                "IO.println",
                "Core.IO.println",
            ]
        );
        let frontend = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == "value:std.io.println")
            .expect("println frontend binding");
        let signature = frontend.signature.as_ref().expect("println signature");
        assert_eq!(signature.effects.effects, ["io"]);
        assert_eq!(signature.ownership.parameters, [Ownership::Borrowed]);
        assert_eq!(signature.ownership.result, Ownership::Owned);
        assert_eq!(
            signature.result,
            TypeExpr::named(
                "Result",
                vec![
                    TypeExpr::primitive(PrimitiveType::Unit),
                    TypeExpr::named("IoError", vec![]),
                ]
            ),
        );

        let execution = contract
            .execution
            .iter()
            .find(|entry| entry.surface_key.as_str() == "value:std.io.println")
            .expect("println execution contract");
        assert!(matches!(
            &execution.route,
            ExecutionRouteV3::DirectNative { abi_key }
                if abi_key.as_str() == "abi:value:std.io.println"
        ));
        assert_eq!(
            execution
                .availability
                .engines
                .iter()
                .map(|row| (row.engine, row.availability.status))
                .collect::<Vec<_>>(),
            vec![
                (Engine::DirectRuntime, Availability::Supported),
                (Engine::LlvmAot, Availability::Supported),
                (Engine::Wasm, Availability::Supported),
                (Engine::Interpreter, Availability::Supported),
            ]
        );
    }

    #[test]
    fn io_fg1_catalog_has_unique_entries_for_60_values_27_types_and_39_constructors() {
        let contract = catalog_contract();
        validate_frontend_contract_v3(&contract).expect("io frontend contract valid");
        assert_eq!(contract.surfaces.len(), 126);
        assert_eq!(contract.frontend.len(), 126);
        let create_with = contract
            .surfaces
            .iter()
            .find(|entry| entry.canonical_path == "IoOpenMode::CreateWith")
            .expect("IoOpenMode::CreateWith の契約");
        assert!(
            matches!(&create_with.declaration, SurfaceDeclaration::Constructor(declaration)
            if declaration.parameters == [TypeExpr::named("FileOptions", Vec::new())])
        );
        let read_line = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == "value:std.io.read_line")
            .expect("read_line frontend binding");
        let read_line_signature = read_line.signature.as_ref().expect("read_line signature");
        assert_eq!(
            read_line_signature.ownership.parameters,
            vec![Ownership::BorrowedMut]
        );
        assert_eq!(read_line_signature.ownership.result, Ownership::Owned);
        assert_eq!(contract.execution.len(), 60);
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::DirectNative { .. }))
                .count(),
            55
        );
        assert!(contract.execution.iter().all(|entry| {
            entry.availability.engines.len() == 4
                && entry.availability.targets.len() == 2
                && entry.availability.engines.iter().all(|engine| {
                    engine.availability.status != Availability::Supported
                        || !engine.availability.evidence.is_empty()
                })
                && entry.availability.targets.iter().all(|target| {
                    target.availability.status != Availability::Supported
                        || !target.availability.evidence.is_empty()
                })
        }));
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::CustomLlvm { .. }))
                .count(),
            5
        );
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::Unsupported { .. }))
                .count(),
            0
        );
        for path in ["std.io.sync_all", "std.io.sync_data"] {
            let entry = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .unwrap_or_else(|| panic!("{path} execution contract"));
            assert!(matches!(entry.route, ExecutionRouteV3::DirectNative { .. }));
            assert_eq!(
                entry
                    .availability
                    .engines
                    .iter()
                    .find(|engine| engine.engine == Engine::LlvmAot)
                    .expect("LLVM AOT availability")
                    .availability
                    .status,
                Availability::Supported
            );
        }
        assert_eq!(contract.artifact_abis.len(), 60);
        assert_eq!(
            contract
                .artifact_abis
                .iter()
                .flat_map(|abi| &abi.providers)
                .filter(|provider| provider.strength == ArtifactProviderStrength::StrongRust)
                .count(),
            20
        );
        assert_eq!(
            contract
                .artifact_abis
                .iter()
                .flat_map(|abi| &abi.providers)
                .filter(|provider| provider.strength == ArtifactProviderStrength::WeakC)
                .count(),
            38
        );
        for (operation, symbol) in [
            (
                "std.io.fs.with_atomic_writer",
                "reml_std_io_fs_with_atomic_writer_v1",
            ),
            ("std.io.buffered", "reml_std_io_buffered_with_reader_v3"),
            ("std.io.read_line", "reml_std_io_read_line_v2"),
            ("std.io.stream.read", "reml_std_io_stream_read_v2"),
        ] {
            let abi = contract
                .artifact_abis
                .iter()
                .find(|abi| abi.logical_operation == operation)
                .expect("Rust 同梱ランタイムの ABI が必要");
            let [provider] = abi.providers.as_slice() else {
                panic!("{operation} の提供元は一つである必要がある");
            };
            assert_eq!(provider.symbol, symbol);
            assert_eq!(provider.target, "arm64-apple-darwin");
            assert_eq!(provider.artifact, ArtifactKind::RustStaticlib);
            assert_eq!(provider.strength, ArtifactProviderStrength::StrongC);
        }
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Value)
                .count(),
            60
        );
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Type)
                .count(),
            27
        );
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Constructor)
                .count(),
            39
        );
        let canonical = manifest()
            .entries
            .into_iter()
            .map(|entry| (entry.category, entry.source_path))
            .collect::<std::collections::BTreeSet<_>>();
        assert!(contract.surfaces.iter().all(|surface| {
            let category = match surface.category {
                StdlibCategory::Value => crate::stdlib_api::StdApiCategory::Value,
                StdlibCategory::Type => crate::stdlib_api::StdApiCategory::Type,
                StdlibCategory::Constructor => crate::stdlib_api::StdApiCategory::Constructor,
            };
            canonical.contains(&(category, surface.source_path().into_owned()))
        }));
    }

    #[test]
    fn text_options_has_stable_public_records_and_enum_tags() {
        let contract = catalog_contract();
        for (name, labels) in [
            (
                "TextDecodeOptions",
                vec![
                    "buffer_size",
                    "bom_handling",
                    "invalid_sequence",
                    "max_output_bytes",
                ],
            ),
            ("TextEncodeOptions", vec!["buffer_size", "include_bom"]),
        ] {
            let surface = contract
                .surfaces
                .iter()
                .find(|s| s.canonical_path == name)
                .unwrap();
            let SurfaceDeclaration::Type(decl) = &surface.declaration else {
                panic!("型")
            };
            let TypeDeclarationKind::Record { fields } = &decl.declaration else {
                panic!("record")
            };
            assert_eq!(
                fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
                labels
            );
            assert_eq!(
                fields.iter().map(|f| f.layout_index).collect::<Vec<_>>(),
                (0..fields.len()).collect::<Vec<_>>()
            );
            if name == "TextDecodeOptions" {
                assert_eq!(
                    fields[3].ty,
                    TypeExpr::named("Option", vec![TypeExpr::named("UInt", Vec::new())]),
                );
            }
        }
        for (name, tag) in TEXT_OPTION_CONSTRUCTORS {
            let surface = contract
                .surfaces
                .iter()
                .find(|s| s.canonical_path == *name)
                .unwrap();
            let SurfaceDeclaration::Constructor(decl) = &surface.declaration else {
                panic!("constructor")
            };
            assert_eq!(decl.explicit_tag, Some(*tag));
            assert!(decl.parameters.is_empty());
            assert_eq!(
                decl.owner_type,
                SurfaceKey::from_category_path(
                    StdlibCategory::Type,
                    name.split_once("::").unwrap().0
                )
            );
        }
    }

    #[test]
    fn io_traits_preserve_methods_mutable_borrows_and_buffered_bounds() {
        let contract = catalog_contract();
        for name in ["Reader", "Writer"] {
            let surface = contract
                .surfaces
                .iter()
                .find(|s| s.canonical_path == name)
                .unwrap();
            let SurfaceDeclaration::Type(decl) = &surface.declaration else {
                panic!("型契約")
            };
            let TypeDeclarationKind::Trait {
                associated_types,
                methods,
            } = &decl.declaration
            else {
                panic!("公開trait")
            };
            assert!(decl.type_parameters.is_empty());
            assert!(associated_types.is_empty());
            assert_eq!(methods.len(), 2);
            assert!(methods
                .iter()
                .all(|m| m.ownership.parameters[0] == Ownership::BorrowedMut));
            if name == "Reader" {
                assert_eq!(methods[0].id, "Reader.read");
                assert_eq!(methods[0].effects.effects, ["io", "read", "write", "panic"]);
                assert_eq!(methods[0].ownership.parameters[1], Ownership::BorrowedMut);
                assert_eq!(
                    methods[0].parameters[1].ty,
                    TypeExpr::named("Buffer", vec![TypeExpr::named("UInt8", vec![])])
                );
                assert_eq!(methods[1].id, "Reader.read_exact");
                assert_eq!(
                    methods[1].parameters[1].ty,
                    TypeExpr::primitive(PrimitiveType::Int)
                );
                assert_eq!(
                    methods[1].result,
                    TypeExpr::named(
                        "Result",
                        vec![
                            TypeExpr::primitive(PrimitiveType::Bytes),
                            TypeExpr::named("IoError", vec![])
                        ]
                    )
                );
            } else {
                assert_eq!(methods[0].id, "Writer.write");
                assert_eq!(methods[1].id, "Writer.flush");
            }
        }
        let surface = contract
            .surfaces
            .iter()
            .find(|s| s.canonical_path == "BufferedReader")
            .unwrap();
        let SurfaceDeclaration::Type(decl) = &surface.declaration else {
            panic!("型契約")
        };
        assert_eq!(decl.type_parameters[0].constraints, ["Reader"]);
    }

    #[test]
    fn copy_declares_reader_writer_bounds_and_blocking_effect() {
        let contract = catalog_contract();
        let frontend = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == "value:std.io.stream.copy")
            .expect("copy frontend");
        let signature = frontend.signature.as_ref().expect("copy signature");
        assert_eq!(signature.type_parameters[0].constraints, ["Reader"]);
        assert_eq!(signature.type_parameters[1].constraints, ["Writer"]);
        assert_eq!(signature.effects.effects, ["io", "io.blocking"]);
        assert!(matches!(frontend.binding, FrontendBinding::Custom { .. }));

        for path in ["std.io.fs.metadata", "std.io.fs.remove"] {
            let signature = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .and_then(|entry| entry.signature.as_ref())
                .expect("filesystem signature");
            assert_eq!(signature.effects.effects, ["io", "io.blocking"]);
        }
    }

    #[test]
    fn file_records_preserve_public_field_contracts() {
        let contract = catalog_contract();
        let record_fields = |name: &str| {
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.key.as_str() == format!("type:{name}"))
                .unwrap_or_else(|| panic!("{name} type surface"));
            match &surface.declaration {
                SurfaceDeclaration::Type(TypeDeclaration {
                    declaration: TypeDeclarationKind::Record { fields },
                    ..
                }) => fields,
                other => panic!("{name} must be a record: {other:?}"),
            }
        };

        let options = record_fields("FileOptions");
        assert_eq!(
            options
                .iter()
                .map(|field| (field.name.as_str(), field.layout_index))
                .collect::<Vec<_>>(),
            vec![("append", 0), ("truncate", 1), ("permissions", 2)]
        );
        assert_eq!(
            format!("{:?}", options[2].ty),
            format!(
                "{:?}",
                TypeExpr::named("Option", vec![TypeExpr::named("Permissions", vec![])])
            )
        );

        let metadata = record_fields("FileMetadata");
        assert_eq!(
            metadata
                .iter()
                .map(|field| (field.name.as_str(), field.layout_index))
                .collect::<Vec<_>>(),
            vec![
                ("size", 0),
                ("created", 1),
                ("modified", 2),
                ("permissions", 3)
            ]
        );

        let permissions = record_fields("Permissions");
        assert_eq!(
            permissions
                .iter()
                .map(|field| (field.name.as_str(), field.layout_index))
                .collect::<Vec<_>>(),
            vec![("unix_mode", 0), ("windows_attributes", 1)]
        );
        assert!(permissions.iter().all(|field| {
            format!("{:?}", field.ty)
                == format!(
                    "{:?}",
                    TypeExpr::named("Option", vec![TypeExpr::named("UInt", vec![])])
                )
        }));
    }

    #[test]
    fn io_errors_preserve_public_fields_and_closed_sums() {
        let contract = catalog_contract();
        let io_error = contract
            .surfaces
            .iter()
            .find(|surface| surface.key.as_str() == "type:IoError")
            .expect("IoError type surface");
        let SurfaceDeclaration::Type(TypeDeclaration {
            declaration: TypeDeclarationKind::Record { fields },
            ..
        }) = &io_error.declaration
        else {
            panic!("IoError must be a record")
        };
        assert_eq!(
            fields
                .iter()
                .map(|field| (field.name.as_str(), field.layout_index))
                .collect::<Vec<_>>(),
            vec![
                ("kind", 0),
                ("message", 1),
                ("path", 2),
                ("operation", 3),
                ("capability", 4),
                ("read_exact_eof", 5),
            ]
        );

        let io_error_kind = contract
            .surfaces
            .iter()
            .find(|surface| surface.key.as_str() == "type:IoErrorKind")
            .expect("IoErrorKind type surface");
        let SurfaceDeclaration::Type(TypeDeclaration {
            declaration: TypeDeclarationKind::Sum { constructors },
            ..
        }) = &io_error_kind.declaration
        else {
            panic!("IoErrorKind must be a closed sum")
        };
        assert_eq!(constructors.len(), 18);
        assert_eq!(constructors[12].as_str(), "constructor:IoErrorKind::Closed");
        assert_eq!(
            constructors[13].as_str(),
            "constructor:IoErrorKind::BrokenPipe"
        );
        let mut tags = contract
            .surfaces
            .iter()
            .filter_map(|surface| match &surface.declaration {
                SurfaceDeclaration::Constructor(constructor)
                    if constructor.owner_type.as_str() == "type:IoErrorKind" =>
                {
                    constructor.explicit_tag
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        tags.sort_unstable();
        assert_eq!(tags, (0..18).collect::<Vec<_>>());
    }

    #[test]
    fn read_text_names_its_unsigned_input_limit_in_the_source_and_native_abi() {
        let signature = io_signature("std.io.read_text");
        assert!(signature
            .parameters
            .iter()
            .map(|parameter| parameter.name.as_str())
            .eq(IO_READ_TEXT_PARAMETER_NAMES));
        let AbiShape::Explicit { parameters, .. } = io_abi_shape("std.io.read_text") else {
            panic!("read_text ABI must be explicit");
        };
        assert_eq!(parameters[1].name, "max_input_bytes");
        assert_eq!(
            parameters[1].ty,
            AbiType::Scalar {
                scalar: AbiScalar::U64
            }
        );
    }

    #[test]
    fn file_text_and_decode_operations_expose_mir_providers() {
        let contract = catalog_contract();
        for path in [
            "std.io.decode_options_default",
            "std.io.decode_stream",
            "std.io.read_text",
            "std.io.write_text",
            "std.io.reader_open",
            "std.io.buffered",
            "std.io.read_line",
            "std.io.stream.read",
            "std.io.stream.read_exact",
        ] {
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .unwrap_or_else(|| panic!("{path} execution"));
            assert!(execution
                .evidence_policy
                .required_engines
                .contains(&Engine::Interpreter));
            let interpreter = execution
                .availability
                .engines
                .iter()
                .find(|row| row.engine == Engine::Interpreter)
                .expect("interpreter availability");
            assert_eq!(interpreter.availability.status, Availability::Supported);
            assert!(interpreter
                .availability
                .evidence
                .iter()
                .any(|evidence| Some(evidence.as_str()) == mir_file_io_source(path)));
        }
    }

    #[test]
    fn p50_first_eight_io_values_preserve_canonical_signatures_and_native_abi() {
        let contract = catalog_contract();
        for path in [
            "std.io.buffered",
            "std.io.create",
            "std.io.decode_options_default",
            "std.io.decode_stream",
            "std.io.encode_options_default",
            "std.io.encode_stream",
            "std.io.log_io",
            "std.io.open",
        ] {
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .unwrap_or_else(|| panic!("{path} execution"));
            assert!(matches!(
                execution.route,
                ExecutionRouteV3::DirectNative { .. }
            ));
            assert_eq!(
                execution
                    .availability
                    .engines
                    .iter()
                    .find(|entry| entry.engine == Engine::Wasm)
                    .expect("wasm availability")
                    .availability
                    .status,
                Availability::Unsupported
            );
            assert!(contract
                .artifact_abis
                .iter()
                .any(|abi| abi.logical_operation == path));
        }

        let signature = |path: &str| {
            contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .and_then(|entry| entry.signature.as_ref())
                .unwrap_or_else(|| panic!("{path} signature"))
        };
        assert_eq!(
            signature("std.io.buffered").type_parameters[0].constraints,
            ["Reader"]
        );
        assert_eq!(
            signature("std.io.decode_stream").ownership.parameters,
            [Ownership::BorrowedMut, Ownership::Borrowed]
        );
        assert_eq!(
            signature("std.io.encode_stream").ownership.parameters,
            [Ownership::BorrowedMut, Ownership::Copy, Ownership::Borrowed]
        );
        assert_eq!(
            signature("std.io.log_io").ownership.parameters,
            [
                Ownership::Copy,
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed
            ]
        );
        assert_eq!(signature("std.io.log_io").effects.effects, ["audit"]);
        assert_eq!(
            signature("std.io.open").effects.effects,
            ["io", "io.blocking"]
        );
        assert_eq!(
            signature("std.io.create").ownership.parameters,
            [Ownership::Borrowed, Ownership::Borrowed]
        );
    }

    #[test]
    fn p50_second_seven_io_values_preserve_canonical_signatures_and_native_abi() {
        let contract = catalog_contract();
        let signature = |path: &str| {
            contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .and_then(|entry| entry.signature.as_ref())
                .unwrap_or_else(|| panic!("{path} signature"))
        };
        for path in [
            "std.io.read_line",
            "std.io.reader_open",
            "std.io.sync_all",
            "std.io.sync_data",
            "std.io.with_reader",
            "std.io.with_writer",
            "std.io.writer_create",
        ] {
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .unwrap_or_else(|| panic!("{path} execution"));
            assert!(matches!(
                execution.route,
                ExecutionRouteV3::DirectNative { .. }
            ));
            assert!(contract
                .artifact_abis
                .iter()
                .any(|abi| abi.logical_operation == path));
        }
        assert_eq!(
            signature("std.io.read_line").type_parameters[0].constraints,
            ["Reader"]
        );
        assert_eq!(
            signature("std.io.read_line").ownership.parameters,
            [Ownership::BorrowedMut]
        );
        for path in ["std.io.sync_all", "std.io.sync_data"] {
            assert_eq!(
                signature(path).ownership.parameters,
                [Ownership::BorrowedMut]
            );
            assert_eq!(
                signature(path).effects.effects,
                ["io", "io.blocking", "write"]
            );
        }
        for path in ["std.io.reader_open", "std.io.writer_create"] {
            assert_eq!(signature(path).ownership.parameters, [Ownership::Copy]);
            assert_eq!(signature(path).effects.effects, ["io", "io.blocking"]);
        }
        let projected: serde_json::Value =
            serde_json::from_str(include_str!("../../../../compiler/contracts/data/stdlib/v3/families/io.json")).unwrap();
        for path in ["std.io.read_bytes", "std.io.read_stdin", "std.io.read_text"] {
            assert_eq!(signature(path).effects.effects, ["io", "io.blocking"]);
            let key = format!("value:{path}");
            let compiled = projected["contract"]["frontend"]
                .as_array()
                .unwrap()
                .iter()
                .find(|entry| entry["surfaceKey"] == key)
                .unwrap();
            assert_eq!(
                serde_json::to_value(signature(path)).unwrap(),
                compiled["signature"]
            );
        }
        for path in [
            "std.io.with_reader",
            "std.io.with_writer",
            "std.io.fs.with_atomic_writer",
        ] {
            assert_eq!(signature(path).type_parameters.len(), 1);
            assert_eq!(
                signature(path).ownership.parameters,
                [Ownership::Borrowed, Ownership::Borrowed]
            );
            assert_eq!(signature(path).effects.effects, ["io", "io.blocking"]);
        }
    }

    #[test]
    fn p50_third_eight_io_values_preserve_static_witnesses_and_direct_abi() {
        let contract = catalog_contract();
        let signature = |path: &str| {
            contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .and_then(|entry| entry.signature.as_ref())
                .unwrap_or_else(|| panic!("{path} signature"))
        };
        for (path, constraint, parameter_count) in [
            ("std.io.stream.flush", "Writer", 2),
            ("std.io.stream.read", "Reader", 3),
            ("std.io.stream.read_exact", "Reader", 3),
            ("std.io.stream.write", "Writer", 3),
            ("std.io.stream.write_all", "Writer", 3),
        ] {
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .unwrap_or_else(|| panic!("{path} execution"));
            let ExecutionRouteV3::CustomLlvm { id, abi_keys } = &execution.route else {
                panic!("{path} must use custom LLVM witness lowering")
            };
            assert_eq!(id.0, format!("{path}.static-witness-lowering-v1"));
            assert_eq!(abi_keys, &[AbiKey::new(format!("abi:value:{path}"))]);
            let required_engines: &[Engine] = match path {
                "std.io.stream.read" | "std.io.stream.read_exact" => {
                    &[Engine::LlvmAot, Engine::Interpreter]
                }
                _ => &[Engine::LlvmAot],
            };
            assert_eq!(execution.evidence_policy.required_engines, required_engines);
            assert_eq!(signature(path).type_parameters[0].constraints, [constraint]);
            let effects: &[&str] = if path == "std.io.stream.read" {
                &["io", "read", "write", "panic"]
            } else {
                &["io", "write"]
            };
            assert_eq!(signature(path).effects.effects, effects);
            let abi = contract
                .artifact_abis
                .iter()
                .find(|abi| abi.logical_operation == path)
                .unwrap_or_else(|| panic!("{path} ABI"));
            let AbiShape::Explicit { parameters, .. } = &abi.shape else {
                panic!("{path} must use an explicit callback ABI")
            };
            assert_eq!(parameters.len(), parameter_count);
            assert_eq!(
                parameters.last().expect("callback").ownership,
                Ownership::Borrowed
            );
        }
        assert_eq!(
            signature("std.io.stream.write").ownership.parameters,
            [Ownership::BorrowedMut, Ownership::Borrowed]
        );
        assert_eq!(
            signature("std.io.stream.write_all").ownership.parameters,
            [Ownership::BorrowedMut, Ownership::Borrowed]
        );

        for path in [
            "std.io.stream.open_reader",
            "std.io.stream.open_writer",
            "std.io.write_bytes",
            "std.io.write_text",
        ] {
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key.as_str() == format!("value:{path}"))
                .unwrap_or_else(|| panic!("{path} execution"));
            assert!(matches!(
                execution.route,
                ExecutionRouteV3::DirectNative { .. }
            ));
            assert_eq!(signature(path).effects.effects, ["io", "io.blocking"]);
        }
        assert_eq!(
            signature("std.io.write_bytes").ownership.parameters,
            [
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed
            ]
        );
        assert_eq!(
            signature("std.io.write_text_with_options")
                .ownership
                .parameters,
            [
                Ownership::Borrowed,
                Ownership::Borrowed,
                Ownership::Borrowed
            ]
        );
    }
}
