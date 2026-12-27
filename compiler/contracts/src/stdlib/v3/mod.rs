mod abi;
#[path = "../../../../../libraries/std/collections/api/array.rs"]
mod collections_array_catalog;
#[path = "../../../../../libraries/std/collections/api/iter.rs"]
mod collections_iter_catalog;
#[path = "../../../../../libraries/std/collections/api/list.rs"]
mod collections_list_catalog;
#[path = "../../../../../libraries/std/collections/api/map_set.rs"]
mod collections_map_set_catalog;
#[path = "../../../../../libraries/std/collections/api/ref_box.rs"]
mod collections_ref_box_catalog;
#[path = "../../../../../libraries/std/collections/api/storage.rs"]
mod collections_storage_catalog;
#[path = "../../../../../libraries/std/collections/api/vec_table.rs"]
mod collections_vec_table_catalog;
#[path = "../../../../../libraries/std/concurrency/api/channel_atomic.rs"]
mod concurrency_channel_atomic_catalog;
#[path = "../../../../../libraries/std/concurrency/api/declarations.rs"]
mod concurrency_declarations_catalog;
#[path = "../../../../../libraries/std/concurrency/api/parallel.rs"]
mod concurrency_parallel_catalog;
#[path = "../../../../../libraries/std/concurrency/api/values.rs"]
mod concurrency_values_catalog;
#[path = "../../../../../libraries/std/db/api/values.rs"]
mod db_catalog;
mod declaration_catalog;
#[path = "../../../../../libraries/std/encode/api/values.rs"]
mod encode_catalog;
#[path = "../../../../../libraries/std/encode/api/reads.rs"]
mod encode_reads_catalog;
#[path = "../../../../../libraries/std/errors/api/values.rs"]
mod errors_catalog;
mod execution;
mod frontend;
#[path = "../../../../../libraries/std/interop/api/declarations.rs"]
mod interop_declarations_catalog;
#[path = "../../../../../libraries/std/interop/api/platform.rs"]
mod interop_platform_catalog;
pub use interop_platform_catalog::LAUNCH_ROUTES as FFI_LAUNCH_ROUTES;
#[path = "../../../../../libraries/std/interop/api/values.rs"]
mod interop_values_catalog;
#[path = "../../../../../libraries/std/io/api/values.rs"]
mod io_catalog;
mod key;
#[path = "../../../../../libraries/std/math/api/complex.rs"]
mod math_complex_catalog;
#[path = "../../../../../libraries/std/math/api/scalar.rs"]
mod math_scalar_catalog;
mod native_operation;
#[path = "../../../../../libraries/std/math/api/values.rs"]
mod math_values_catalog;
#[path = "../../../../../libraries/std/net/api/declarations.rs"]
mod net_declarations_catalog;
#[path = "../../../../../libraries/std/net/api/values.rs"]
mod net_values_catalog;
#[path = "../../../../../libraries/std/observability/api/values.rs"]
mod observability_catalog;
#[path = "../../../../../libraries/plugins/db/api/catalog.rs"]
mod official_db_catalog;
#[path = "../../../../../libraries/plugins/encoding/api/catalog.rs"]
mod official_encoding_catalog;
#[path = "../../../../../libraries/plugins/locale/api/catalog.rs"]
mod official_locale_catalog;
#[path = "../../../../../libraries/plugins/math/api/catalog.rs"]
mod official_math_catalog;
#[path = "../../../../../libraries/plugins/net/api/catalog.rs"]
mod official_net_catalog;
#[path = "../../../../../libraries/plugins/observe/api/catalog.rs"]
mod official_observe_catalog;
#[path = "../../../../../libraries/plugins/core-parse/api/catalog.rs"]
mod official_parse_catalog;
#[path = "../../../../../libraries/plugins/testing/api/catalog.rs"]
mod official_testing_catalog;
#[path = "../../../../../libraries/plugins/text/api/catalog.rs"]
mod official_text_catalog;
#[path = "../../../../../libraries/plugins/time/api/catalog.rs"]
mod official_time_catalog;
#[path = "../../../../../libraries/std/parse/api/values/mod.rs"]
mod parse_values_catalog;
#[path = "../../../../../libraries/std/path/api/values.rs"]
mod path_catalog;
#[path = "../../../../../libraries/std/platform/api/declarations.rs"]
mod platform_declarations_catalog;
#[path = "../../../../../libraries/std/platform/api/values.rs"]
mod platform_values_catalog;
#[path = "../../../../../runtime/profiles/gpu-gui/api/catalog.rs"]
mod profile_gpu_gui_catalog;
#[path = "../../../../../runtime/profiles/host/api/catalog.rs"]
mod profile_host_catalog;
#[path = "../../../../../runtime/profiles/net/api/catalog.rs"]
mod profile_net_catalog;
#[path = "../../../../../runtime/profiles/package/api/catalog.rs"]
mod profile_package_catalog;
#[path = "../../../../../runtime/profiles/platform/api/catalog.rs"]
mod profile_platform_catalog;
#[path = "../../../../../runtime/profiles/service/api/catalog.rs"]
mod profile_service_catalog;
#[path = "../../../../../runtime/profiles/system/api/catalog.rs"]
mod profile_system_catalog;
#[path = "../../../../../runtime/profiles/web/api/catalog.rs"]
mod profile_web_catalog;
mod provider_members;
#[path = "../../../../../libraries/std/crypto-identity/api/values.rs"]
mod random_crypto_identity_catalog;
mod record_layout;
mod record_order;
mod representatives;
mod runtime_type_lifecycles;
mod surface;
#[path = "../../../../../libraries/std/system/api/audit.rs"]
mod system_audit_catalog;
#[path = "../../../../../libraries/std/system/api/config.rs"]
mod system_config_catalog;
#[path = "../../../../../libraries/std/system/api/flags.rs"]
mod system_flags_catalog;
#[path = "../../../../../libraries/std/system/api/inspect.rs"]
mod system_inspect_catalog;
#[path = "../../../../../libraries/std/system/api/runtime.rs"]
mod system_runtime_catalog;
#[path = "../../../../../libraries/std/testing/api/values.rs"]
mod testing_catalog;
#[path = "../../../../../libraries/std/text/api/bytes.rs"]
mod text_bytes_catalog;
#[path = "../../../../../libraries/std/text/api/values.rs"]
mod text_catalog;
#[path = "../../../../../libraries/std/time/api/values.rs"]
mod time_catalog;
#[path = "../../../../../libraries/std/tools/api/lsp.rs"]
mod tools_lsp_catalog;
#[path = "../../../../../libraries/std/tools/api/syntax.rs"]
mod tools_syntax_catalog;
#[path = "../../../../../libraries/std/tools/api/test.rs"]
mod tools_test_catalog;
mod type_semantics;
mod validation;

use serde::{Deserialize, Serialize};

pub use abi::*;
pub use collections_array_catalog::ARRAY_MAP;
pub use collections_iter_catalog::{
    catalog_contract as collections_iter_catalog_contract, collect_error_kind_tag, INTO_ITER,
    ITER_COLLECT_BUFFER, ITER_MAX_WITH_KEY,
};
pub use collections_list_catalog::catalog_contract as collections_list_catalog_contract;
pub use collections_map_set_catalog::{
    catalog_contract as collections_map_set_catalog_contract, MAP_CONTAINS_KEY, MAP_GET, MAP_LEN,
    MAP_UPDATE,
};
pub use collections_ref_box_catalog::catalog_contract as collections_ref_box_catalog_contract;
pub use collections_storage_catalog::{
    catalog_contract as collections_storage_catalog_contract, is_storage_projection,
    BUFFER_BORROW_AT, BUFFER_FREEZE, BUFFER_FROM_ITER, BUFFER_GENERATE, BUFFER_GET, BUFFER_LEN,
    BUFFER_MAX_BY_KEY, BUFFER_NEW, BUFFER_POP, BUFFER_PUSH, BUFFER_READ_AT, BUFFER_RESERVE,
    BUFFER_SET, BUFFER_SHARE, BUFFER_SHRINK_TO_FIT, BUFFER_SWAP, BUFFER_VIEW, BUFFER_WITH_CAPACITY,
    QUEUE_LEN, QUEUE_NEW, QUEUE_POP_FRONT, QUEUE_PUSH_BACK, READ_VIEW_BORROW_AT, READ_VIEW_GET,
    READ_VIEW_LEN, SLOT_BORROW, SLOT_FREEZE, SLOT_GET, SLOT_NEW, SLOT_SET, SLOT_SHARE,
    STORAGE_PROJECTIONS,
};
pub use collections_vec_table_catalog::{
    catalog_contract as collections_vec_table_catalog_contract, TABLE_CONTAINS_KEY, TABLE_FREEZE,
    TABLE_GET, TABLE_INSERT, TABLE_ITER, TABLE_LEN, TABLE_NEW, TABLE_REMOVE, TABLE_SHARE,
    TABLE_UPDATE,
};
pub use concurrency_channel_atomic_catalog::catalog_contract as concurrency_channel_atomic_catalog_contract;
pub use concurrency_declarations_catalog::catalog_contract as concurrency_declarations_catalog_contract;
pub use concurrency_parallel_catalog::{
    ParallelErrorKind, ParallelRangeChunks, PARALLEL_GENERATE, PARALLEL_GENERATE_SYMBOL,
    PARALLEL_REDUCE_CHUNKS, PARALLEL_REDUCE_CHUNKS_SYMBOL, PARALLEL_REDUCE_RANGE,
    PARALLEL_REDUCE_RANGE_SYMBOL,
};
pub use concurrency_values_catalog::catalog_contract as concurrency_values_catalog_contract;
pub(crate) use concurrency_values_catalog::CONCURRENCY_RUNTIME_OPERATIONS;
pub use db_catalog::catalog_contract as db_catalog_contract;
pub use declaration_catalog::catalog_contract as declaration_catalog_contract;
pub use declaration_catalog::{StreamAccessErrorTag, StreamStateTag};
pub use encode_catalog::catalog_contract as encode_catalog_contract;
pub use errors_catalog::catalog_contract as errors_catalog_contract;
pub use execution::*;
pub use frontend::*;
pub use interop_declarations_catalog::catalog_contract as interop_declarations_catalog_contract;
pub use interop_declarations_catalog::{
    C_OUTPUT_BUFFER_TYPE, C_OUTPUT_ERROR_TAGS, C_OUTPUT_ERROR_TYPE, C_STRING_ERROR_TAGS,
    C_STRING_ERROR_TYPE, C_STRING_TYPE, C_STR_VIEW_TYPE, FFI_ERROR_KIND_TAGS,
};
pub use interop_platform_catalog::catalog_contract as interop_platform_catalog_contract;
pub use interop_values_catalog::catalog_contract as interop_values_catalog_contract;
pub use io_catalog::catalog_contract as io_catalog_contract;
pub use io_catalog::IO_READ_TEXT_PARAMETER_NAMES;
pub use key::*;
pub use math_values_catalog::{
    catalog_contract as math_values_catalog_contract, math_angle_constant,
};
pub use net_declarations_catalog::catalog_contract as net_declarations_catalog_contract;
pub use net_values_catalog::catalog_contract as net_values_catalog_contract;
pub use observability_catalog::catalog_contract as observability_catalog_contract;
pub use official_db_catalog::catalog_contract as official_db_catalog_contract;
pub use official_db_catalog::{
    direct_symbol as official_db_direct_symbol, ABI_VARIANT as OFFICIAL_DB_ABI_VARIANT,
    PACKAGE_ID as OFFICIAL_DB_PACKAGE_ID, PACKAGE_NAMESPACE as OFFICIAL_DB_PACKAGE_NAMESPACE,
};
pub use official_encoding_catalog::{
    archive_contract as official_archive_catalog_contract,
    direct_symbol as official_encoding_direct_symbol,
    encode_contract as official_encode_catalog_contract,
    ARCHIVE_ABI_VARIANT as OFFICIAL_ARCHIVE_ABI_VARIANT,
    ARCHIVE_NAMESPACE as OFFICIAL_ARCHIVE_PACKAGE_NAMESPACE,
    ARCHIVE_PACKAGE_ID as OFFICIAL_ARCHIVE_PACKAGE_ID,
    ENCODE_ABI_VARIANT as OFFICIAL_ENCODE_ABI_VARIANT,
    ENCODE_NAMESPACE as OFFICIAL_ENCODE_PACKAGE_NAMESPACE,
    ENCODE_PACKAGE_ID as OFFICIAL_ENCODE_PACKAGE_ID,
};
pub use official_locale_catalog::catalog_contract as official_locale_catalog_contract;
pub use official_locale_catalog::{
    direct_symbol as official_locale_direct_symbol, ABI_VARIANT as OFFICIAL_LOCALE_ABI_VARIANT,
    PACKAGE_ID as OFFICIAL_LOCALE_PACKAGE_ID,
    PACKAGE_NAMESPACE as OFFICIAL_LOCALE_PACKAGE_NAMESPACE,
    PACKAGE_VERSION as OFFICIAL_LOCALE_PACKAGE_VERSION,
};
pub use official_math_catalog::catalog_contract as official_math_catalog_contract;
pub use official_math_catalog::{
    direct_symbol as official_math_direct_symbol, ABI_VARIANT as OFFICIAL_MATH_ABI_VARIANT,
    PACKAGE_ID as OFFICIAL_MATH_PACKAGE_ID, PACKAGE_NAMESPACE as OFFICIAL_MATH_PACKAGE_NAMESPACE,
};
pub use official_net_catalog::catalog_contract as official_net_catalog_contract;
pub use official_net_catalog::{
    direct_symbol as official_net_direct_symbol, ABI_VARIANT as OFFICIAL_NET_ABI_VARIANT,
    PACKAGE_ID as OFFICIAL_NET_PACKAGE_ID, PACKAGE_NAMESPACE as OFFICIAL_NET_PACKAGE_NAMESPACE,
};
pub use official_observe_catalog::catalog_contract as official_observe_catalog_contract;
pub use official_observe_catalog::{
    direct_symbol as official_observe_direct_symbol, ABI_VARIANT as OFFICIAL_OBSERVE_ABI_VARIANT,
    PACKAGE_ID as OFFICIAL_OBSERVE_PACKAGE_ID,
    PACKAGE_NAMESPACE as OFFICIAL_OBSERVE_PACKAGE_NAMESPACE,
};
pub(crate) use official_parse_catalog::canonical_value_path as official_parse_value_path;
pub use official_parse_catalog::catalog_contract as official_parse_catalog_contract;
pub use official_parse_catalog::{
    direct_symbol as official_parse_direct_symbol, ABI_VARIANT as OFFICIAL_PARSE_ABI_VARIANT,
    PACKAGE_ID as OFFICIAL_PARSE_PACKAGE_ID, PACKAGE_NAMESPACE as OFFICIAL_PARSE_PACKAGE_NAMESPACE,
};
pub use official_testing_catalog::catalog_contract as official_testing_catalog_contract;
pub use official_testing_catalog::{
    direct_symbol as official_testing_direct_symbol, ABI_VARIANT as OFFICIAL_TESTING_ABI_VARIANT,
    PACKAGE_ID as OFFICIAL_TESTING_PACKAGE_ID,
    PACKAGE_NAMESPACE as OFFICIAL_TESTING_PACKAGE_NAMESPACE,
};
pub use official_text_catalog::catalog_contract as official_text_catalog_contract;
pub use official_text_catalog::REGISTER_PURE_FILTER as OFFICIAL_TEXT_REGISTER_PURE_FILTER;
pub use official_text_catalog::{
    direct_symbol as official_text_direct_symbol, ABI_VARIANT as OFFICIAL_TEXT_ABI_VARIANT,
    PACKAGE_ID as OFFICIAL_TEXT_PACKAGE_ID, PACKAGE_NAMESPACE as OFFICIAL_TEXT_PACKAGE_NAMESPACE,
};
pub use official_text_catalog::{
    REGISTER_SECURE_FILTER as OFFICIAL_TEXT_REGISTER_SECURE_FILTER,
    RENDER_TO_SINK as OFFICIAL_TEXT_RENDER_TO_SINK,
    RENDER_TO_SINK_WITH_CAPABILITIES as OFFICIAL_TEXT_RENDER_TO_SINK_WITH_CAPABILITIES,
    RENDER_WITH_CAPABILITIES as OFFICIAL_TEXT_RENDER_WITH_CAPABILITIES,
};
pub use official_time_catalog::catalog_contract as official_time_catalog_contract;
pub use official_time_catalog::{
    direct_symbol as official_time_direct_symbol, ABI_VARIANT as OFFICIAL_TIME_ABI_VARIANT,
    PACKAGE_ID as OFFICIAL_TIME_PACKAGE_ID, PACKAGE_NAMESPACE as OFFICIAL_TIME_PACKAGE_NAMESPACE,
};
pub use parse_values_catalog::{
    catalog_contract as parse_values_catalog_contract, explicit_signature as parse_value_signature,
    parse_stream_terminal_owns_continuation,
};
pub use path_catalog::catalog_contract as path_catalog_contract;
pub use path_catalog::PATH_RELATIVE_TO_PARAMETER_NAMES;
pub use platform_declarations_catalog::catalog_contract as platform_declarations_catalog_contract;
pub use platform_values_catalog::catalog_contract as platform_values_catalog_contract;
pub use profile_gpu_gui_catalog::{
    audio_contract as profile_audio_catalog_contract, gpu_contract as profile_gpu_catalog_contract,
    gui_contract as profile_gui_catalog_contract, media_contract as profile_media_catalog_contract,
    AUDIO_ABI_VARIANT as PROFILE_AUDIO_ABI_VARIANT, AUDIO_CONFORMANCE_MASK,
    AUDIO_NAMESPACE as PROFILE_AUDIO_NAMESPACE, AUDIO_PROFILE_ID as PROFILE_AUDIO_ID,
    AUDIO_SYSTEM_MASK, SYSTEM_AUDIO_LAUNCH_SYMBOL,
};
pub use profile_gpu_gui_catalog::{
    direct_symbol as profile_gpu_gui_direct_symbol, graphics_conformance_mask,
    graphics_desktop_target, graphics_launch_route, graphics_parameter_ownership,
    graphics_profile_abi, graphics_profile_version_supported, graphics_provider_mask,
    graphics_target_supported, GraphicsProfileArtifact, GraphicsProfileProvider,
    GPU_ABI_VARIANT as PROFILE_GPU_ABI_VARIANT, GPU_CONFORMANCE_MASK,
    GPU_NAMESPACE as PROFILE_GPU_NAMESPACE, GPU_PROFILE_ID as PROFILE_GPU_ID, GPU_SYSTEM_MASK,
    GRAPHICS_PROFILE_VERSION, GUI_ABI_VARIANT as PROFILE_GUI_ABI_VARIANT, GUI_CONFORMANCE_MASK,
    GUI_NAMESPACE as PROFILE_GUI_NAMESPACE, GUI_PROFILE_ID as PROFILE_GUI_ID, GUI_SYSTEM_MASK,
    MEDIA_ABI_VARIANT as PROFILE_MEDIA_ABI_VARIANT, MEDIA_CONFORMANCE_MASK,
    MEDIA_NAMESPACE as PROFILE_MEDIA_NAMESPACE, MEDIA_PROFILE_ID as PROFILE_MEDIA_ID,
    MEDIA_SYSTEM_MASK, SYSTEM_GRAPHICS_LAUNCH_SYMBOL, SYSTEM_GUI_LAUNCH_SYMBOL,
    SYSTEM_MEDIA_LAUNCH_SYMBOL,
};
pub use profile_host_catalog::catalog_contract as profile_host_catalog_contract;
pub use profile_host_catalog::{
    direct_symbol as profile_host_direct_symbol, ABI_VARIANT as PROFILE_HOST_ABI_VARIANT,
    PROFILE_ID as PROFILE_HOST_ID, PROFILE_NAMESPACE as PROFILE_HOST_NAMESPACE,
};
pub use profile_net_catalog::catalog_contract as profile_net_catalog_contract;
pub use profile_net_catalog::{
    direct_symbol as profile_net_direct_symbol, ABI_VARIANT as PROFILE_NET_ABI_VARIANT,
    PROFILE_ID as PROFILE_NET_ID, PROFILE_NAMESPACE as PROFILE_NET_NAMESPACE,
};
pub use profile_package_catalog::catalog_contract as profile_package_catalog_contract;
pub use profile_package_catalog::{
    direct_symbol as profile_package_direct_symbol, ABI_VARIANT as PROFILE_PACKAGE_ABI_VARIANT,
    PROFILE_ID as PROFILE_PACKAGE_ID, PROFILE_NAMESPACE as PROFILE_PACKAGE_NAMESPACE,
};
pub use profile_platform_catalog::catalog_contract as profile_platform_catalog_contract;
pub use profile_platform_catalog::{
    direct_symbol as profile_platform_direct_symbol, ABI_VARIANT as PROFILE_PLATFORM_ABI_VARIANT,
    PROFILE_ID as PROFILE_PLATFORM_ID, PROFILE_NAMESPACE as PROFILE_PLATFORM_NAMESPACE,
};
pub use profile_service_catalog::catalog_contract as profile_service_catalog_contract;
pub use profile_service_catalog::{
    direct_symbol as profile_service_direct_symbol, ABI_VARIANT as PROFILE_SERVICE_ABI_VARIANT,
    NAMED_RESPONSE_STATUSES, PROFILE_ID as PROFILE_SERVICE_ID,
    PROFILE_NAMESPACE as PROFILE_SERVICE_NAMESPACE, RESPONSE_STATUS_FROM_INT,
    RESPONSE_STATUS_OTHER_TAG,
};
pub use profile_system_catalog::catalog_contract as profile_system_catalog_contract;
pub use profile_system_catalog::{
    direct_symbol as profile_system_direct_symbol, ABI_VARIANT as PROFILE_SYSTEM_ABI_VARIANT,
    PROFILE_ID as PROFILE_SYSTEM_ID, PROFILE_NAMESPACE as PROFILE_SYSTEM_NAMESPACE,
};
pub use profile_web_catalog::catalog_contract as profile_web_catalog_contract;
pub use profile_web_catalog::{
    direct_symbol as profile_web_direct_symbol, ABI_VARIANT as PROFILE_WEB_ABI_VARIANT,
    PROFILE_ID as PROFILE_WEB_ID, PROFILE_NAMESPACE as PROFILE_WEB_NAMESPACE, WEB_FETCH_CAPABILITY,
    WEB_FETCH_SYMBOL,
};
pub use provider_members::{
    provider_contract, provider_members, runtime_profile_operation, runtime_profile_package,
    ProviderMember, NATIVE_FIXTURE_PROVIDER,
};
pub use random_crypto_identity_catalog::{
    catalog_contract as random_crypto_identity_catalog_contract, RANDOM_WEIGHTED_INDEX,
    RANDOM_WEIGHTED_INDEX_SYMBOL,
};
pub use record_layout::*;
pub use record_order::*;
pub use representatives::*;
pub use runtime_type_lifecycles::*;
pub use surface::*;
pub use system_audit_catalog::{
    catalog_contract as system_audit_catalog_contract, AUDIT_ENVELOPE_TYPE,
};
pub use system_config_catalog::catalog_contract as system_config_catalog_contract;
pub use system_flags_catalog::catalog_contract as system_flags_catalog_contract;
pub use system_inspect_catalog::catalog_contract as system_inspect_catalog_contract;
pub use system_runtime_catalog::catalog_contract as system_runtime_catalog_contract;
pub use testing_catalog::catalog_contract as testing_catalog_contract;
pub use text_catalog::catalog_contract as text_catalog_contract;
pub use text_catalog::{
    is_text_float_conversion_operation, is_text_position_operation,
    is_text_utf8_conversion_operation, text_value_can_panic, TEXT_GENERATE, UTF8_DECODER_MAX_BYTES,
};
pub use time_catalog::catalog_contract as time_catalog_contract;
pub use tools_lsp_catalog::catalog_contract as tools_lsp_catalog_contract;
pub use tools_syntax_catalog::catalog_contract as tools_syntax_catalog_contract;
pub use tools_test_catalog::catalog_contract as tools_test_catalog_contract;
pub use type_semantics::*;
pub use validation::*;

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StdlibContractV3 {
    pub surfaces: Vec<SurfaceCatalogEntry>,
    pub frontend: Vec<FrontendSemantics>,
    pub execution: Vec<ExecutionContractV3>,
    pub artifact_abis: Vec<ArtifactAbiContractV3>,
}

pub const STDLIB_CONTRACT_V3_SCHEMA_VERSION: &str = "reml.stdlib-contract/3";

type CatalogSlot = &'static std::sync::OnceLock<StdlibContractV3>;

fn catalog_slots(
) -> &'static std::sync::Mutex<std::collections::HashMap<usize, CatalogSlot>> {
    static SLOTS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<usize, CatalogSlot>>,
    > = std::sync::OnceLock::new();
    SLOTS.get_or_init(Default::default)
}

/// Builds one catalog at most once per process and shares it by reference.
///
/// Concurrent callers of the same catalog wait for a single build, while different catalogs
/// build in parallel. Catalogs live for the rest of the process.
pub fn catalog_ref(build: fn() -> StdlibContractV3) -> &'static StdlibContractV3 {
    let slot: CatalogSlot = *catalog_slots()
        .lock()
        .expect("catalog slot table")
        .entry(build as usize)
        .or_insert_with(|| Box::leak(Box::new(std::sync::OnceLock::new())));
    slot.get_or_init(build)
}

/// Function addresses of the catalogs `catalog_ref` has been asked for so far.
#[cfg(test)]
fn requested_catalogs() -> Vec<usize> {
    catalog_slots()
        .lock()
        .expect("catalog slot table")
        .keys()
        .copied()
        .collect()
}

/// Catalogs every type check reads, whether through `authored_contract` or the type prelude.
const STARTUP_CATALOGS: &[fn() -> StdlibContractV3] = &[
    io_catalog_contract,
    concurrency_declarations_catalog_contract,
    concurrency_channel_atomic_catalog_contract,
    concurrency_values_catalog_contract,
    declaration_catalog_contract,
    interop_declarations_catalog_contract,
    interop_platform_catalog_contract,
    interop_values_catalog_contract,
    math_values_catalog_contract,
    net_declarations_catalog_contract,
    net_values_catalog_contract,
    observability_catalog_contract,
    path_catalog_contract,
    parse_values_catalog_contract,
    platform_declarations_catalog_contract,
    platform_values_catalog_contract,
    random_crypto_identity_catalog_contract,
    time_catalog_contract,
    tools_lsp_catalog_contract,
    tools_syntax_catalog_contract,
    tools_test_catalog_contract,
    db_catalog_contract,
    collections_list_catalog_contract,
    collections_iter_catalog_contract,
    collections_map_set_catalog_contract,
    collections_ref_box_catalog_contract,
    collections_storage_catalog_contract,
    collections_vec_table_catalog_contract,
    text_catalog_contract,
    encode_catalog_contract,
    errors_catalog_contract,
    system_audit_catalog_contract,
    system_config_catalog_contract,
    system_flags_catalog_contract,
    system_inspect_catalog_contract,
    system_runtime_catalog_contract,
    testing_catalog_contract,
];

/// Starts building the startup catalogs on up to `threads` helper threads and returns at once.
///
/// Type checking registers the whole standard library before it looks at the program, so
/// building the catalogs while the caller parses overlaps most of that cost. A thread that
/// the caller needs a catalog from simply waits for the build that is already running.
pub fn prewarm_startup_catalogs(threads: usize) {
    for lane in 0..threads {
        std::thread::spawn(move || {
            for build in STARTUP_CATALOGS.iter().skip(lane).step_by(threads) {
                catalog_ref(*build);
            }
        });
    }
}

/// Returns the authored contract built once per process.
///
/// `authored_contract` rebuilds every catalog on each call, which dominated type checking
/// start-up. Callers that only read the contract should use this shared reference;
/// callers that need ownership keep using `authored_contract`.
pub fn authored_contract_ref() -> &'static StdlibContractV3 {
    static CACHE: std::sync::OnceLock<StdlibContractV3> = std::sync::OnceLock::new();
    CACHE.get_or_init(authored_contract)
}

/// Single-writer authored contract as of W3.
pub fn authored_contract() -> StdlibContractV3 {
    let mut contract = StdlibContractV3::default();
    let io = catalog_ref(io_catalog_contract).clone();
    let concurrency_declarations = catalog_ref(concurrency_declarations_catalog_contract).clone();
    let concurrency_channel_atomic = catalog_ref(concurrency_channel_atomic_catalog_contract).clone();
    let concurrency_values = catalog_ref(concurrency_values_catalog_contract).clone();
    let declarations = catalog_ref(declaration_catalog_contract).clone();
    let interop_declarations = catalog_ref(interop_declarations_catalog_contract).clone();
    let interop_platform = catalog_ref(interop_platform_catalog_contract).clone();
    let interop_values = catalog_ref(interop_values_catalog_contract).clone();
    let math_values = catalog_ref(math_values_catalog_contract).clone();
    let net_declarations = catalog_ref(net_declarations_catalog_contract).clone();
    let net_values = catalog_ref(net_values_catalog_contract).clone();
    let observability = catalog_ref(observability_catalog_contract).clone();
    let path = catalog_ref(path_catalog_contract).clone();
    let parse_values = catalog_ref(parse_values_catalog_contract).clone();
    let platform_declarations = catalog_ref(platform_declarations_catalog_contract).clone();
    let platform_values = catalog_ref(platform_values_catalog_contract).clone();
    let random_crypto_identity = catalog_ref(random_crypto_identity_catalog_contract).clone();
    let time = catalog_ref(time_catalog_contract).clone();
    let tools_lsp = catalog_ref(tools_lsp_catalog_contract).clone();
    let tools_syntax = catalog_ref(tools_syntax_catalog_contract).clone();
    let tools_test = catalog_ref(tools_test_catalog_contract).clone();
    let db = catalog_ref(db_catalog_contract).clone();
    let collections_list = catalog_ref(collections_list_catalog_contract).clone();
    let collections_iter = catalog_ref(collections_iter_catalog_contract).clone();
    let collections_map_set = catalog_ref(collections_map_set_catalog_contract).clone();
    let collections_ref_box = catalog_ref(collections_ref_box_catalog_contract).clone();
    let collections_storage = catalog_ref(collections_storage_catalog_contract).clone();
    let collections_vec_table = catalog_ref(collections_vec_table_catalog_contract).clone();
    let text = catalog_ref(text_catalog_contract).clone();
    let encode = catalog_ref(encode_catalog_contract).clone();
    let errors = catalog_ref(errors_catalog_contract).clone();
    let system_audit = catalog_ref(system_audit_catalog_contract).clone();
    let system_config = catalog_ref(system_config_catalog_contract).clone();
    let system_flags = catalog_ref(system_flags_catalog_contract).clone();
    let system_inspect = catalog_ref(system_inspect_catalog_contract).clone();
    let system_runtime = catalog_ref(system_runtime_catalog_contract).clone();
    let testing = catalog_ref(testing_catalog_contract).clone();
    contract.surfaces.extend(io.surfaces);
    contract.frontend.extend(io.frontend);
    contract.execution.extend(io.execution);
    contract.artifact_abis.extend(io.artifact_abis);
    contract.surfaces.extend(concurrency_declarations.surfaces);
    contract.frontend.extend(concurrency_declarations.frontend);
    contract
        .surfaces
        .extend(concurrency_channel_atomic.surfaces);
    contract
        .frontend
        .extend(concurrency_channel_atomic.frontend);
    contract
        .execution
        .extend(concurrency_channel_atomic.execution);
    contract
        .artifact_abis
        .extend(concurrency_channel_atomic.artifact_abis);
    contract.surfaces.extend(concurrency_values.surfaces);
    contract.frontend.extend(concurrency_values.frontend);
    contract.execution.extend(concurrency_values.execution);
    contract
        .artifact_abis
        .extend(concurrency_values.artifact_abis);
    contract.surfaces.extend(declarations.surfaces);
    contract.frontend.extend(declarations.frontend);
    contract.execution.extend(declarations.execution);
    contract.surfaces.extend(interop_declarations.surfaces);
    contract.frontend.extend(interop_declarations.frontend);
    contract.surfaces.extend(interop_values.surfaces);
    contract.frontend.extend(interop_values.frontend);
    contract.execution.extend(interop_values.execution);
    contract.artifact_abis.extend(interop_values.artifact_abis);
    contract.surfaces.extend(math_values.surfaces);
    contract.frontend.extend(math_values.frontend);
    contract.execution.extend(math_values.execution);
    contract.artifact_abis.extend(math_values.artifact_abis);
    contract.surfaces.extend(interop_platform.surfaces);
    contract.frontend.extend(interop_platform.frontend);
    contract.execution.extend(interop_platform.execution);
    contract
        .artifact_abis
        .extend(interop_platform.artifact_abis);
    contract.surfaces.extend(net_declarations.surfaces);
    contract.frontend.extend(net_declarations.frontend);
    contract.surfaces.extend(net_values.surfaces);
    contract.frontend.extend(net_values.frontend);
    contract.execution.extend(net_values.execution);
    contract.artifact_abis.extend(net_values.artifact_abis);
    contract.surfaces.extend(observability.surfaces);
    contract.frontend.extend(observability.frontend);
    contract.execution.extend(observability.execution);
    contract.artifact_abis.extend(observability.artifact_abis);
    contract.surfaces.extend(platform_declarations.surfaces);
    contract.frontend.extend(platform_declarations.frontend);
    contract.surfaces.extend(platform_values.surfaces);
    contract.frontend.extend(platform_values.frontend);
    contract.execution.extend(platform_values.execution);
    contract.artifact_abis.extend(platform_values.artifact_abis);
    contract.surfaces.extend(random_crypto_identity.surfaces);
    contract.frontend.extend(random_crypto_identity.frontend);
    contract.execution.extend(random_crypto_identity.execution);
    contract
        .artifact_abis
        .extend(random_crypto_identity.artifact_abis);
    contract.surfaces.extend(path.surfaces);
    contract.frontend.extend(path.frontend);
    contract.execution.extend(path.execution);
    contract.artifact_abis.extend(path.artifact_abis);
    contract.surfaces.extend(parse_values.surfaces);
    contract.frontend.extend(parse_values.frontend);
    contract.execution.extend(parse_values.execution);
    contract.artifact_abis.extend(parse_values.artifact_abis);
    contract.surfaces.extend(time.surfaces);
    contract.frontend.extend(time.frontend);
    contract.execution.extend(time.execution);
    contract.artifact_abis.extend(time.artifact_abis);
    contract.surfaces.extend(tools_lsp.surfaces);
    contract.frontend.extend(tools_lsp.frontend);
    contract.execution.extend(tools_lsp.execution);
    contract.artifact_abis.extend(tools_lsp.artifact_abis);
    contract.surfaces.extend(tools_syntax.surfaces);
    contract.frontend.extend(tools_syntax.frontend);
    contract.execution.extend(tools_syntax.execution);
    contract.artifact_abis.extend(tools_syntax.artifact_abis);
    contract.surfaces.extend(tools_test.surfaces);
    contract.frontend.extend(tools_test.frontend);
    contract.execution.extend(tools_test.execution);
    contract.artifact_abis.extend(tools_test.artifact_abis);
    contract.surfaces.extend(db.surfaces);
    contract.frontend.extend(db.frontend);
    contract.execution.extend(db.execution);
    contract.artifact_abis.extend(db.artifact_abis);
    contract.surfaces.extend(collections_list.surfaces);
    contract.frontend.extend(collections_list.frontend);
    contract.execution.extend(collections_list.execution);
    contract
        .artifact_abis
        .extend(collections_list.artifact_abis);
    contract.surfaces.extend(collections_iter.surfaces);
    contract.frontend.extend(collections_iter.frontend);
    contract.execution.extend(collections_iter.execution);
    contract
        .artifact_abis
        .extend(collections_iter.artifact_abis);
    contract.surfaces.extend(collections_map_set.surfaces);
    contract.frontend.extend(collections_map_set.frontend);
    contract.execution.extend(collections_map_set.execution);
    contract
        .artifact_abis
        .extend(collections_map_set.artifact_abis);
    contract.surfaces.extend(collections_ref_box.surfaces);
    contract.frontend.extend(collections_ref_box.frontend);
    contract.execution.extend(collections_ref_box.execution);
    contract
        .artifact_abis
        .extend(collections_ref_box.artifact_abis);
    contract.surfaces.extend(collections_storage.surfaces);
    contract.frontend.extend(collections_storage.frontend);
    contract.execution.extend(collections_storage.execution);
    contract
        .artifact_abis
        .extend(collections_storage.artifact_abis);
    collections_array_catalog::extend(&mut contract);
    concurrency_parallel_catalog::extend(&mut contract);
    contract.surfaces.extend(collections_vec_table.surfaces);
    contract.frontend.extend(collections_vec_table.frontend);
    contract.execution.extend(collections_vec_table.execution);
    contract
        .artifact_abis
        .extend(collections_vec_table.artifact_abis);
    contract.surfaces.extend(text.surfaces);
    contract.frontend.extend(text.frontend);
    contract.execution.extend(text.execution);
    contract.artifact_abis.extend(text.artifact_abis);
    contract.surfaces.extend(encode.surfaces);
    contract.frontend.extend(encode.frontend);
    contract.execution.extend(encode.execution);
    contract.artifact_abis.extend(encode.artifact_abis);
    contract.surfaces.extend(errors.surfaces);
    contract.frontend.extend(errors.frontend);
    contract.execution.extend(errors.execution);
    contract.artifact_abis.extend(errors.artifact_abis);
    contract.surfaces.extend(system_audit.surfaces);
    contract.frontend.extend(system_audit.frontend);
    contract.execution.extend(system_audit.execution);
    contract.artifact_abis.extend(system_audit.artifact_abis);
    contract.surfaces.extend(system_config.surfaces);
    contract.frontend.extend(system_config.frontend);
    contract.execution.extend(system_config.execution);
    contract.artifact_abis.extend(system_config.artifact_abis);
    contract.surfaces.extend(system_flags.surfaces);
    contract.frontend.extend(system_flags.frontend);
    contract.execution.extend(system_flags.execution);
    contract.artifact_abis.extend(system_flags.artifact_abis);
    contract.surfaces.extend(system_inspect.surfaces);
    contract.frontend.extend(system_inspect.frontend);
    contract.execution.extend(system_inspect.execution);
    contract.artifact_abis.extend(system_inspect.artifact_abis);
    contract.surfaces.extend(system_runtime.surfaces);
    contract.frontend.extend(system_runtime.frontend);
    contract.execution.extend(system_runtime.execution);
    contract.artifact_abis.extend(system_runtime.artifact_abis);
    contract.surfaces.extend(testing.surfaces);
    contract.frontend.extend(testing.frontend);
    contract.execution.extend(testing.execution);
    contract.artifact_abis.extend(testing.artifact_abis);
    let prelude_constructors = [SLOT_NEW, BUFFER_NEW]
        .map(|path| SurfaceKey::from_category_path(super::StdlibCategory::Value, path));
    for surface in &mut contract.surfaces {
        if prelude_constructors.contains(&surface.key) {
            continue;
        }
        // The TimeFormat compatibility spellings are governed by P20b-025, not the retired P20a names.
        surface.aliases.retain(|alias| alias.owner == "P20b-025");
    }
    for frontend in &mut contract.frontend {
        if !prelude_constructors.contains(&frontend.surface_key) {
            frontend.aliases.clear();
        }
    }
    contract
        .surfaces
        .sort_by(|left, right| left.key.cmp(&right.key));
    contract
        .frontend
        .sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    contract
        .execution
        .sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    contract
        .artifact_abis
        .sort_by(|left, right| left.abi_key.cmp(&right.abi_key));
    contract
}

#[cfg(test)]
mod tests {
    #[test]
    fn startup_catalogs_cover_every_catalog_of_the_authored_contract() {
        let _ = super::authored_contract();
        let mut requested = super::requested_catalogs();
        let mut startup = super::STARTUP_CATALOGS
            .iter()
            .map(|build| *build as usize)
            .collect::<Vec<_>>();
        requested.sort_unstable();
        startup.sort_unstable();
        startup.dedup();
        assert_eq!(
            requested, startup,
            "STARTUP_CATALOGS must list exactly the catalogs authored_contract builds"
        );
    }

    #[test]
    fn authored_contract_ref_is_built_once_and_equals_a_fresh_build() {
        let first = super::authored_contract_ref();
        assert!(std::ptr::eq(first, super::authored_contract_ref()));
        assert_eq!(first, &super::authored_contract());
    }

    #[test]
    fn shared_catalogs_equal_freshly_built_ones() {
        let shared = super::catalog_ref(super::io_catalog_contract);
        assert!(std::ptr::eq(
            shared,
            super::catalog_ref(super::io_catalog_contract)
        ));
        assert_eq!(shared, &super::io_catalog_contract());
    }

    use super::*;

    fn validation_sample() -> StdlibContractV3 {
        math_values_catalog_contract()
    }

    #[test]
    fn authored_contract_builds_every_surface_from_the_v3_catalog() {
        let contract = authored_contract();
        validate_catalog_v3(&contract).expect("authored aggregate catalog valid");
        assert_eq!(
            contract.surfaces.len(),
            crate::stdlib_api::manifest().counts.total
        );
        assert_eq!(contract.frontend.len(), contract.surfaces.len());
    }

    #[test]
    fn authored_contract_excludes_retired_p20a_name_migrations() {
        let contract = authored_contract();
        let (constructors, time_formats): (Vec<_>, Vec<_>) = contract
            .surfaces
            .iter()
            .flat_map(|surface| surface.aliases.iter().map(move |alias| (surface, alias)))
            .partition(|(surface, _)| surface.category == super::super::StdlibCategory::Value);
        assert_eq!(time_formats.len(), 3);
        assert!(time_formats.iter().all(|(surface, alias)| {
            surface.canonical_path.strip_prefix("TimeFormat::") == Some(alias.path.as_str())
                && alias.owner == "P20b-025"
        }));
        assert_eq!(
            constructors
                .iter()
                .map(|(surface, alias)| (surface.canonical_path.as_str(), alias.path.as_str()))
                .collect::<Vec<_>>(),
            [(BUFFER_NEW, "Buffer"), (SLOT_NEW, "Slot")]
        );
        let frontend_aliases = contract
            .frontend
            .iter()
            .flat_map(|entry| {
                entry
                    .aliases
                    .iter()
                    .map(move |alias| (&entry.surface_key, alias))
            })
            .collect::<Vec<_>>();
        assert_eq!(
            frontend_aliases,
            constructors
                .iter()
                .map(|(surface, alias)| (&surface.key, *alias))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn rejects_frontend_dependency_cycles() {
        let mut contract = validation_sample();
        let left = contract.frontend[0].surface_key.clone();
        let right = contract.frontend[1].surface_key.clone();
        contract.frontend[0]
            .depends_on
            .push(RegistrationDependency::Surface { key: right });
        contract.frontend[1]
            .depends_on
            .push(RegistrationDependency::Surface { key: left });
        let errors = validate_contract_v3(&contract).expect_err("cycle rejected");
        assert!(errors
            .iter()
            .any(|error| error.code == "frontend_dependency_cycle"));
    }

    #[test]
    fn rejects_direct_routes_without_abi() {
        let mut contract = validation_sample();
        let direct = contract
            .execution
            .iter()
            .find(|entry| matches!(entry.route, ExecutionRouteV3::DirectNative { .. }))
            .expect("direct route")
            .surface_key
            .clone();
        contract
            .artifact_abis
            .retain(|abi| !matches!(&abi.owner, AbiOwnerKey::Surface { key } if key == &direct));
        let errors = validate_contract_v3(&contract).expect_err("missing ABI rejected");
        assert!(errors
            .iter()
            .any(|error| error.code == "direct_route_abi_missing"));
    }

    #[test]
    fn rejects_conflicting_providers_for_the_same_artifact_symbol() {
        let mut contract = validation_sample();
        let duplicate = contract.artifact_abis[0].providers[0].clone();
        contract.artifact_abis[0].providers.push(duplicate);
        let errors = validate_contract_v3(&contract).expect_err("provider conflict rejected");
        assert!(errors
            .iter()
            .any(|error| error.code == "abi_provider_conflict"));
    }

    #[test]
    fn common_v3_model_represents_representative_hard_families() {
        let contract = hard_family_representative_contract();
        validate_contract_v3(&contract).expect("hard-family representative valid");
        let order = registration_order(&contract.frontend).expect("registration DAG");
        assert_eq!(order.len(), contract.surfaces.len());
        assert!(contract
            .artifact_abis
            .iter()
            .any(|abi| { matches!(abi.owner, AbiOwnerKey::InternalOperation { .. }) }));
        assert!(contract.artifact_abis.iter().any(|abi| {
            matches!(abi.shape, AbiShape::Explicit { .. })
                && abi.providers.iter().any(|provider| {
                    provider.role == ProviderRole::HostImport
                        && provider.strength == ArtifactProviderStrength::Imported
                })
        }));
    }

    #[test]
    fn rejects_duplicate_surfaces_and_invalid_constructor_owners() {
        let mut duplicate = validation_sample();
        duplicate.surfaces.push(duplicate.surfaces[0].clone());
        let errors = validate_contract_v3(&duplicate).expect_err("duplicate rejected");
        assert!(errors
            .iter()
            .any(|error| error.code == "duplicate_surface_key"));

        let mut invalid_owner = hard_family_representative_contract();
        let constructor = invalid_owner
            .surfaces
            .iter_mut()
            .find_map(|surface| match &mut surface.declaration {
                SurfaceDeclaration::Constructor(declaration) => Some(declaration),
                _ => None,
            })
            .expect("constructor representative");
        constructor.owner_type = SurfaceKey::new("type:MissingOwner");
        let errors = validate_contract_v3(&invalid_owner).expect_err("owner rejected");
        assert!(errors
            .iter()
            .any(|error| error.code == "invalid_constructor_owner"));
    }

    #[test]
    fn rejects_missing_signatures_and_empty_custom_hooks() {
        let mut missing_signature = validation_sample();
        missing_signature
            .frontend
            .iter_mut()
            .find(|entry| matches!(entry.binding, crate::stdlib::FrontendBinding::Generated))
            .expect("generated binding representative")
            .signature = None;
        let errors = validate_contract_v3(&missing_signature).expect_err("signature rejected");
        assert!(errors
            .iter()
            .any(|error| error.code == "generated_binding_missing_signature"));

        let mut empty_hook = authored_contract();
        let custom = empty_hook
            .execution
            .iter_mut()
            .find(|execution| matches!(execution.route, ExecutionRouteV3::CustomLlvm { .. }))
            .expect("custom lowering representative");
        custom.route = ExecutionRouteV3::CustomLlvm {
            id: crate::stdlib::BuiltinLoweringId::new(""),
            abi_keys: Vec::new(),
        };
        let errors = validate_contract_v3(&empty_hook).expect_err("hook rejected");
        assert!(errors
            .iter()
            .any(|error| error.code == "custom_lowering_hook_missing"));
    }
}
