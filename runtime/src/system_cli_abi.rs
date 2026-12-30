//! Opaque shared CLI handles, decoders, native payloads, and parsing entry points.
#[cfg(test)]
use super::reml_array_from;
use super::{
    collections_set_into_ptr, config_string_array_from_value, config_string_from_value, dec_ref,
    inc_ref, p50_errors_record_fields, reml_adt_new, reml_adt_payload, reml_box_bool,
    reml_get_type_tag, reml_is_ctor_tag, reml_record_from, reml_result_err_payload,
    reml_result_ok_payload, reml_tuple_from, reml_unbox_i64, reml_unbox_string, runtime_box_string,
    runtime_boxed_string_equals_abi, runtime_build_ptr_list_payload, runtime_collect_ptr_list,
    runtime_map_insert_owned_local, runtime_set_values, runtime_string_from_abi,
    runtime_string_to_abi, Map_u002Eempty_map, Map_u002Eget, REML_TAG_ARRAY, REML_TAG_INT,
    REML_TAG_LIST, REML_TAG_STRING, RESULT_TAG_ERR, RESULT_TAG_OK,
};
use crate::native_value_access::native_typed_payload;
use reml_contracts::cli_decoder::{self, Command, Decoder, ErrorKind, Invocation};
use std::{ffi::c_void, ptr::null_mut, sync::Arc};
const CLI_BUILDER_HANDLE_MAGIC: u64 = 0x434C494255494C44; // "CLIBUILD"
const CLI_SPEC_HANDLE_MAGIC: u64 = 0x434C495350454320; // "CLISPEC "
const CLI_ARG_DECODER_HANDLE_MAGIC: u64 = 0x434C494445434F44; // "CLIDECOD"
const CLI_COMMAND_HANDLE_MAGIC: u64 = 0x434C49434F4D4D44; // "CLICOMMD"

#[repr(C)]
struct RuntimeCliBuilderHandle {
    magic: u64,
    value: crate::cli::CliBuilder,
}

#[repr(C)]
struct RuntimeCliSpecHandle {
    magic: u64,
    value: crate::cli::CliSpec,
}

#[repr(C)]
struct RuntimeCliArgDecoderHandle {
    magic: u64,
    decoder: Arc<Decoder<CliCallback>>,
}

#[repr(C)]
struct RuntimeCliCommandHandle {
    magic: u64,
    command: Command<CliCallback>,
}

struct CliCallback(usize);

impl CliCallback {
    fn retain(value: *mut c_void) -> Option<Self> {
        if value.is_null() {
            return None;
        }
        unsafe { inc_ref(value) };
        Some(Self(value as usize))
    }

    fn call(&self, value: *mut c_void) -> *mut c_void {
        let mut arguments = [value];
        unsafe { crate::callback::call(self.0 as *mut c_void, &mut arguments) }
    }
}

impl Drop for CliCallback {
    fn drop(&mut self) {
        unsafe { dec_ref(self.0 as *mut c_void) };
    }
}

struct OwnedCliValue(*mut c_void);

impl OwnedCliValue {
    fn into_raw(mut self) -> *mut c_void {
        std::mem::replace(&mut self.0, null_mut())
    }
}

impl Drop for OwnedCliValue {
    fn drop(&mut self) {
        unsafe { dec_ref(self.0) };
    }
}

fn cli_builder_handle_from_value(
    value: *mut c_void,
) -> Option<std::mem::ManuallyDrop<Arc<RuntimeCliBuilderHandle>>> {
    if value.is_null() {
        return None;
    }
    let handle = std::mem::ManuallyDrop::new(unsafe {
        Arc::from_raw(value as *const RuntimeCliBuilderHandle)
    });
    (handle.magic == CLI_BUILDER_HANDLE_MAGIC).then_some(handle)
}

fn cli_spec_handle_from_value(
    value: *mut c_void,
) -> Option<std::mem::ManuallyDrop<Arc<RuntimeCliSpecHandle>>> {
    if value.is_null() {
        return None;
    }
    let handle =
        std::mem::ManuallyDrop::new(unsafe { Arc::from_raw(value as *const RuntimeCliSpecHandle) });
    (handle.magic == CLI_SPEC_HANDLE_MAGIC).then_some(handle)
}

fn runtime_box_cli_builder(builder: crate::cli::CliBuilder) -> *mut c_void {
    Arc::into_raw(Arc::new(RuntimeCliBuilderHandle {
        magic: CLI_BUILDER_HANDLE_MAGIC,
        value: builder,
    }))
    .cast_mut()
    .cast()
}

fn runtime_box_cli_spec(spec: crate::cli::CliSpec) -> *mut c_void {
    Arc::into_raw(Arc::new(RuntimeCliSpecHandle {
        magic: CLI_SPEC_HANDLE_MAGIC,
        value: spec,
    }))
    .cast_mut()
    .cast()
}

/// Builds the public read-only `CliValues` record in the contract's layoutIndex order.
fn runtime_box_public_cli_values(values: crate::cli::CliValues) -> *mut c_void {
    let flags = cli_flags_owner(&values.flags);
    let args = cli_args_owner(&values.args);
    let command = values
        .command
        .as_deref()
        .map(|value| unsafe { runtime_box_string(value) })
        .unwrap_or(std::ptr::null_mut());
    let fields = [flags, args, command];
    cli_record_from_owned(fields)
}

unsafe fn public_cli_values_fields(value: *mut c_void) -> Option<Vec<*mut c_void>> {
    unsafe { p50_errors_record_fields(value, 3) }
}

// These opaque payloads carry a native object header so generic lists can own them.
fn cli_arg_decoder_handle_from_value<'a>(
    value: *mut c_void,
) -> Option<&'a RuntimeCliArgDecoderHandle> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != 0 {
        return None;
    }
    let handle = unsafe { &*value.cast::<RuntimeCliArgDecoderHandle>() };
    (handle.magic == CLI_ARG_DECODER_HANDLE_MAGIC).then_some(handle)
}

fn cli_command_handle_from_value<'a>(value: *mut c_void) -> Option<&'a RuntimeCliCommandHandle> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != 0 {
        return None;
    }
    let handle = unsafe { &*value.cast::<RuntimeCliCommandHandle>() };
    (handle.magic == CLI_COMMAND_HANDLE_MAGIC).then_some(handle)
}

fn runtime_box_cli_arg_decoder(decoder: Decoder<CliCallback>) -> *mut c_void {
    native_typed_payload(RuntimeCliArgDecoderHandle {
        magic: CLI_ARG_DECODER_HANDLE_MAGIC,
        decoder: Arc::new(decoder),
    })
}

fn runtime_box_cli_command(command: Command<CliCallback>) -> *mut c_void {
    native_typed_payload(RuntimeCliCommandHandle {
        magic: CLI_COMMAND_HANDLE_MAGIC,
        command,
    })
}

fn cli_error_kind_tag(kind: crate::cli::CliErrorKind) -> i32 {
    match kind {
        crate::cli::CliErrorKind::MissingArgument => 0,
        crate::cli::CliErrorKind::UnknownFlag => 1,
        crate::cli::CliErrorKind::UnknownCommand => 2,
        crate::cli::CliErrorKind::ValueParseFailed => 3,
    }
}

enum CliErrorLayout {
    Legacy,
    Source,
}

unsafe fn runtime_box_cli_error(
    error: &crate::cli::CliError,
    layout: CliErrorLayout,
) -> *mut c_void {
    let kind = unsafe { reml_adt_new(cli_error_kind_tag(error.kind), std::ptr::null_mut()) };
    let message = unsafe { runtime_box_string(&error.message) };
    let hint = error
        .hint
        .as_deref()
        .map(|value| unsafe { runtime_box_string(value) })
        .unwrap_or(std::ptr::null_mut());
    let fields = match layout {
        CliErrorLayout::Legacy => [kind, message, hint],
        CliErrorLayout::Source => [hint, kind, message],
    };
    cli_record_from_owned(fields)
}

fn runtime_cli_error_result(
    kind: crate::cli::CliErrorKind,
    message: impl Into<String>,
) -> *mut c_void {
    let error = crate::cli::CliError::new(kind, message);
    unsafe { reml_result_err_payload(runtime_box_cli_error(&error, CliErrorLayout::Source)) }
}

fn decode_cli_value(callback: &CliCallback, text: &str) -> Result<OwnedCliValue, *mut c_void> {
    let input = OwnedCliValue(unsafe { runtime_box_string(text) });
    let result = validated_cli_decoder_result(callback.call(input.0));
    if !unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) } {
        return Err(result);
    }
    let owner = OwnedCliValue(result);
    let payload = unsafe { reml_adt_payload(owner.0) };
    unsafe { inc_ref(payload) };
    Ok(OwnedCliValue(payload))
}

fn evaluate_cli(invocation: Invocation<'_, CliCallback>) -> Result<OwnedCliValue, *mut c_void> {
    let result = match invocation {
        Invocation::Flag(present) => unsafe { reml_box_bool(u8::from(present)) },
        Invocation::Value { text, callback } => return decode_cli_value(callback, text),
        Invocation::Option { text: None, .. } => null_mut(),
        Invocation::Option {
            text: Some(text),
            callback,
        } => crate::errors_adt_abi::reml_std_errors_option_some_v1(
            decode_cli_value(callback, text)?.into_raw(),
        ),
        Invocation::Pair(left, right) => {
            let left = evaluate_cli(*left)?;
            let right = evaluate_cli(*right)?;
            let mut fields = [left.0, right.0];
            unsafe { reml_tuple_from(2, fields.as_mut_ptr()) }
        }
        Invocation::Map(inner, callback) => {
            let value = evaluate_cli(*inner)?;
            callback.call(value.0)
        }
    };
    Ok(OwnedCliValue(result))
}

fn runtime_cli_parse_command(command: &Command<CliCallback>, args: &[String]) -> *mut c_void {
    let invocation = match cli_decoder::match_command(command, args) {
        Ok(invocation) => invocation,
        Err(error) => {
            use crate::cli::CliErrorKind;
            let kind = match error.kind {
                ErrorKind::MissingArgument => CliErrorKind::MissingArgument,
                ErrorKind::UnknownFlag => CliErrorKind::UnknownFlag,
                ErrorKind::UnknownCommand => CliErrorKind::UnknownCommand,
                ErrorKind::ValueParseFailed => CliErrorKind::ValueParseFailed,
            };
            return runtime_cli_error_result(kind, error.message);
        }
    };
    match evaluate_cli(invocation) {
        Ok(value) => unsafe { reml_result_ok_payload(value.into_raw()) },
        Err(error) => error,
    }
}

/// Snapshot of the process argument vector used when `std.system.cli.parse` omits its arguments.
#[export_name = "argv"]
pub extern "C" fn reml_runtime_system_argv() -> *mut c_void {
    let values = std::env::args_os()
        .skip(1)
        .map(|value| unsafe { runtime_box_string(&value.to_string_lossy()) })
        .collect::<Vec<_>>();
    unsafe {
        let list = runtime_build_ptr_list_payload(&values);
        for value in values {
            dec_ref(value);
        }
        list
    }
}

#[export_name = "reml_std_system_cli_flag"]
pub extern "C" fn reml_runtime_system_cli_flag(
    name: crate::parse::ffi::reml_string_t,
    help: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    runtime_box_cli_arg_decoder(Decoder::Flag {
        name: unsafe { runtime_string_from_abi(name) },
        help: unsafe { runtime_string_from_abi(help) },
    })
}

#[export_name = "reml_std_system_cli_command"]
pub extern "C" fn reml_runtime_system_cli_command(
    name: crate::parse::ffi::reml_string_t,
    about: crate::parse::ffi::reml_string_t,
    decoder: *mut c_void,
) -> *mut c_void {
    let Some(decoder) = cli_arg_decoder_handle_from_value(decoder) else {
        return std::ptr::null_mut();
    };
    runtime_box_cli_command(Command {
        name: unsafe { runtime_string_from_abi(name) },
        about: unsafe { runtime_string_from_abi(about) },
        decoder: Arc::clone(&decoder.decoder),
    })
}

#[export_name = "reml_std_system_cli_option"]
pub extern "C" fn reml_runtime_system_cli_option(
    name: crate::parse::ffi::reml_string_t,
    help: crate::parse::ffi::reml_string_t,
    value_decoder: *mut c_void,
) -> *mut c_void {
    let Some(callback) = CliCallback::retain(value_decoder) else {
        return null_mut();
    };
    runtime_box_cli_arg_decoder(Decoder::Option {
        name: unsafe { runtime_string_from_abi(name) },
        help: unsafe { runtime_string_from_abi(help) },
        callback,
    })
}

#[export_name = "reml_std_system_cli_positional"]
pub extern "C" fn reml_runtime_system_cli_positional(
    name: crate::parse::ffi::reml_string_t,
    help: crate::parse::ffi::reml_string_t,
    value_decoder: *mut c_void,
) -> *mut c_void {
    let Some(callback) = CliCallback::retain(value_decoder) else {
        return null_mut();
    };
    runtime_box_cli_arg_decoder(Decoder::Positional {
        name: unsafe { runtime_string_from_abi(name) },
        help: unsafe { runtime_string_from_abi(help) },
        callback,
    })
}

#[export_name = "reml_std_system_cli_subcommand"]
pub extern "C" fn reml_runtime_system_cli_subcommand(
    name: crate::parse::ffi::reml_string_t,
    command: *mut c_void,
) -> *mut c_void {
    let Some(command) = cli_command_handle_from_value(command) else {
        return std::ptr::null_mut();
    };
    runtime_box_cli_arg_decoder(Decoder::Commands(vec![Command {
        name: unsafe { runtime_string_from_abi(name) },
        about: command.command.about.clone(),
        decoder: Arc::clone(&command.command.decoder),
    }]))
}

#[export_name = "reml_std_system_cli_zip"]
pub extern "C" fn reml_runtime_system_cli_zip(
    left: *mut c_void,
    right: *mut c_void,
) -> *mut c_void {
    let (Some(left), Some(right)) = (
        cli_arg_decoder_handle_from_value(left),
        cli_arg_decoder_handle_from_value(right),
    ) else {
        return null_mut();
    };
    runtime_box_cli_arg_decoder(Decoder::Zip(
        Arc::clone(&left.decoder),
        Arc::clone(&right.decoder),
    ))
}

#[export_name = "reml_std_system_cli_map"]
pub extern "C" fn reml_runtime_system_cli_map(
    decoder: *mut c_void,
    transform: *mut c_void,
) -> *mut c_void {
    let Some(decoder) = cli_arg_decoder_handle_from_value(decoder) else {
        return null_mut();
    };
    let Some(transform) = CliCallback::retain(transform) else {
        return null_mut();
    };
    runtime_box_cli_arg_decoder(Decoder::Map(Arc::clone(&decoder.decoder), transform))
}

#[export_name = "reml_std_system_cli_subcommands"]
pub extern "C" fn reml_runtime_system_cli_subcommands(commands: *mut c_void) -> *mut c_void {
    if !commands.is_null()
        && !matches!(
            unsafe { reml_get_type_tag(commands) },
            REML_TAG_LIST | REML_TAG_ARRAY
        )
    {
        return null_mut();
    }
    let mut copied = Vec::new();
    for command in unsafe { runtime_collect_ptr_list(commands) } {
        let Some(command) = cli_command_handle_from_value(command) else {
            return null_mut();
        };
        copied.push(Command {
            name: command.command.name.clone(),
            about: command.command.about.clone(),
            decoder: Arc::clone(&command.command.decoder),
        });
    }
    runtime_box_cli_arg_decoder(Decoder::Commands(copied))
}

#[export_name = "reml_std_system_cli_parse"]
pub extern "C" fn reml_runtime_system_cli_parse(
    command: *mut c_void,
    args: *mut c_void,
) -> *mut c_void {
    crate::callback::propagating(|| {
        let Some(command) = cli_command_handle_from_value(command) else {
            return runtime_cli_error_result(
                crate::cli::CliErrorKind::ValueParseFailed,
                "invalid CliCommand handle",
            );
        };
        let args = match read_cli_arguments(args) {
            Ok(args) => args,
            Err(message) => {
                return runtime_cli_error_result(
                    crate::cli::CliErrorKind::ValueParseFailed,
                    message,
                );
            }
        };
        runtime_cli_parse_command(&command.command, &args)
    })
}

fn read_cli_arguments(args: *mut c_void) -> Result<Vec<String>, String> {
    if !args.is_null()
        && !matches!(
            unsafe { reml_get_type_tag(args) },
            REML_TAG_LIST | REML_TAG_ARRAY
        )
    {
        return Err("CLI arguments require List<Str>".into());
    }
    unsafe { runtime_collect_ptr_list(args) }
        .into_iter()
        .map(|item| {
            unsafe { config_string_from_value(item) }?
                .ok_or_else(|| "CLI argument is missing".into())
        })
        .collect()
}

#[export_name = "reml_std_system_cli_render_help"]
pub extern "C" fn reml_runtime_system_cli_render_help(
    command: *mut c_void,
    width: usize,
) -> crate::parse::ffi::reml_string_t {
    let Some(command) = cli_command_handle_from_value(command) else {
        return unsafe { runtime_string_to_abi("") };
    };
    unsafe { runtime_string_to_abi(&cli_decoder::render_help(&command.command, width)) }
}

#[export_name = "reml_std_system_cli_dispatch"]
pub extern "C" fn reml_runtime_system_cli_dispatch(command: *mut c_void, run: *mut c_void) -> i64 {
    crate::callback::propagating(|| {
        let Some(command) = cli_command_handle_from_value(command) else {
            return 2;
        };
        if run.is_null() {
            return 2;
        }
        let args = std::env::args_os()
            .skip(1)
            .map(|value| value.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        let parsed = runtime_cli_parse_command(&command.command, &args);
        run_cli_parsed(parsed, run)
    })
}

#[export_name = "reml_std_system_cli_arg_decoder_retain_v1"]
pub unsafe extern "C" fn reml_runtime_system_cli_arg_decoder_retain(value: *mut c_void) {
    if cli_arg_decoder_handle_from_value(value).is_some() {
        unsafe { inc_ref(value) };
    }
}

#[export_name = "reml_std_system_cli_arg_decoder_release_v1"]
pub unsafe extern "C" fn reml_runtime_system_cli_arg_decoder_release(value: *mut c_void) {
    if cli_arg_decoder_handle_from_value(value).is_some() {
        unsafe { dec_ref(value) };
    }
}

#[export_name = "reml_std_system_cli_command_retain_v1"]
pub unsafe extern "C" fn reml_runtime_system_cli_command_retain(value: *mut c_void) {
    if cli_command_handle_from_value(value).is_some() {
        unsafe { inc_ref(value) };
    }
}

#[export_name = "reml_std_system_cli_command_release_v1"]
pub unsafe extern "C" fn reml_runtime_system_cli_command_release(value: *mut c_void) {
    if cli_command_handle_from_value(value).is_some() {
        unsafe { dec_ref(value) };
    }
}

#[export_name = "Flags_u002Ebuilder"]
pub extern "C" fn reml_runtime_flags_builder() -> *mut c_void {
    runtime_box_cli_builder(crate::cli::builder())
}

/// Retains one shared ownership reference to the `CliBuilder`.
///
/// # Safety
///
/// `builder` must represent an unreleased ownership reference returned by the builder API or retain.
#[export_name = "reml_std_system_flags_cli_builder_retain_v1"]
pub unsafe extern "C" fn reml_runtime_cli_builder_retain(builder: *mut c_void) {
    if !builder.is_null() {
        unsafe { Arc::increment_strong_count(builder as *const RuntimeCliBuilderHandle) };
    }
}

/// Releases one shared ownership reference to the `CliBuilder`.
///
/// # Safety
///
/// `builder` must represent an unreleased ownership reference.
#[export_name = "reml_std_system_flags_cli_builder_release_v1"]
pub unsafe extern "C" fn reml_runtime_cli_builder_release(builder: *mut c_void) {
    if !builder.is_null() {
        unsafe { Arc::decrement_strong_count(builder as *const RuntimeCliBuilderHandle) };
    }
}

/// Retains one shared ownership reference to the `CliSpec`.
///
/// # Safety
///
/// `spec` must represent an unreleased ownership reference returned by the build API or retain.
#[export_name = "reml_std_system_flags_cli_spec_retain_v1"]
pub unsafe extern "C" fn reml_runtime_cli_spec_retain(spec: *mut c_void) {
    if !spec.is_null() {
        unsafe { Arc::increment_strong_count(spec as *const RuntimeCliSpecHandle) };
    }
}

/// Releases one shared ownership reference to the `CliSpec`.
///
/// # Safety
///
/// `spec` must represent an unreleased ownership reference.
#[export_name = "reml_std_system_flags_cli_spec_release_v1"]
pub unsafe extern "C" fn reml_runtime_cli_spec_release(spec: *mut c_void) {
    if !spec.is_null() {
        unsafe { Arc::decrement_strong_count(spec as *const RuntimeCliSpecHandle) };
    }
}

#[export_name = "CliBuilder_u002Eflag"]
pub extern "C" fn reml_runtime_cli_builder_flag(
    builder: *mut c_void,
    name: crate::parse::ffi::reml_string_t,
    help: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let builder = cli_builder_handle_from_value(builder)
        .map(|handle| handle.value.clone())
        .unwrap_or_else(crate::cli::builder);
    runtime_box_cli_builder(crate::cli::flag(
        builder,
        unsafe { runtime_string_from_abi(name) },
        unsafe { runtime_string_from_abi(help) },
    ))
}

#[export_name = "CliBuilder_u002Earg"]
pub extern "C" fn reml_runtime_cli_builder_arg(
    builder: *mut c_void,
    name: crate::parse::ffi::reml_string_t,
    help: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let builder = cli_builder_handle_from_value(builder)
        .map(|handle| handle.value.clone())
        .unwrap_or_else(crate::cli::builder);
    runtime_box_cli_builder(crate::cli::arg(
        builder,
        unsafe { runtime_string_from_abi(name) },
        unsafe { runtime_string_from_abi(help) },
    ))
}

#[export_name = "CliBuilder_u002Ecommand"]
pub extern "C" fn reml_runtime_cli_builder_command(
    builder: *mut c_void,
    name: crate::parse::ffi::reml_string_t,
    help: crate::parse::ffi::reml_string_t,
    spec: *mut c_void,
) -> *mut c_void {
    let builder = cli_builder_handle_from_value(builder)
        .map(|handle| handle.value.clone())
        .unwrap_or_else(crate::cli::builder);
    let spec = cli_spec_handle_from_value(spec)
        .map(|handle| handle.value.clone())
        .unwrap_or_else(|| crate::cli::build(crate::cli::builder()));
    runtime_box_cli_builder(crate::cli::command(
        builder,
        unsafe { runtime_string_from_abi(name) },
        unsafe { runtime_string_from_abi(help) },
        spec,
    ))
}

#[export_name = "CliBuilder_u002Ebuild"]
pub extern "C" fn reml_runtime_cli_builder_build(builder: *mut c_void) -> *mut c_void {
    let builder = cli_builder_handle_from_value(builder)
        .map(|handle| handle.value.clone())
        .unwrap_or_else(crate::cli::builder);
    runtime_box_cli_spec(crate::cli::build(builder))
}

#[export_name = "Flags_u002Eparse"]
pub extern "C" fn reml_runtime_flags_parse(spec: *mut c_void, argv: *mut c_void) -> *mut c_void {
    let Some(spec) = cli_spec_handle_from_value(spec).map(|handle| handle.value.clone()) else {
        let error = crate::cli::CliError::new(
            crate::cli::CliErrorKind::ValueParseFailed,
            "invalid cli spec handle",
        );
        return unsafe {
            reml_result_err_payload(runtime_box_cli_error(&error, CliErrorLayout::Legacy))
        };
    };
    let argv = match unsafe { config_string_array_from_value(argv) } {
        Ok(argv) => argv,
        Err(message) => {
            let error =
                crate::cli::CliError::new(crate::cli::CliErrorKind::ValueParseFailed, message);
            return unsafe {
                reml_result_err_payload(runtime_box_cli_error(&error, CliErrorLayout::Legacy))
            };
        }
    };
    match crate::cli::parse(spec, argv) {
        Ok(values) => unsafe { reml_result_ok_payload(runtime_box_public_cli_values(values)) },
        Err(error) => unsafe {
            reml_result_err_payload(runtime_box_cli_error(&error, CliErrorLayout::Legacy))
        },
    }
}

#[export_name = "Flags_u002Eget_flag"]
pub extern "C" fn reml_runtime_flags_get_flag(
    values: *mut c_void,
    name: crate::parse::ffi::reml_string_t,
) -> bool {
    if let Some(fields) = unsafe { public_cli_values_fields(values) } {
        return unsafe { runtime_set_values(fields[0]) }.is_some_and(|flags| {
            flags
                .iter()
                .any(|flag| unsafe { runtime_boxed_string_equals_abi(*flag, &name) })
        });
    }
    false
}

#[export_name = "Flags_u002Eget_arg"]
pub extern "C" fn reml_runtime_flags_get_arg(
    values: *mut c_void,
    name: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    if let Some(fields) = unsafe { public_cli_values_fields(values) } {
        let value = Map_u002Eget(fields[1], name);
        if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_STRING {
            return std::ptr::null_mut();
        }
        let value = unsafe { runtime_string_from_abi(reml_unbox_string(value)) };
        return unsafe { runtime_box_string(&value) };
    }
    std::ptr::null_mut()
}
fn validated_cli_decoder_result(result: *mut c_void) -> *mut c_void {
    if result.is_null()
        || !(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) }
            || unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) })
    {
        if !result.is_null() {
            unsafe { dec_ref(result) };
        }
        return runtime_cli_error_result(
            crate::cli::CliErrorKind::ValueParseFailed,
            "ValueDecoder returned an invalid Result",
        );
    }
    result
}

fn cli_dispatch_payload(parsed: *mut c_void) -> Result<*mut c_void, i64> {
    if parsed.is_null() || !unsafe { reml_is_ctor_tag(parsed, RESULT_TAG_OK) } {
        if !parsed.is_null() {
            unsafe { dec_ref(parsed) };
        }
        return Err(2);
    }
    let payload = unsafe { reml_adt_payload(parsed) };
    if !payload.is_null() {
        unsafe { inc_ref(payload) };
    }
    unsafe { dec_ref(parsed) };
    Ok(payload)
}

fn run_cli_parsed(parsed: *mut c_void, run: *mut c_void) -> i64 {
    let payload = match cli_dispatch_payload(parsed) {
        Ok(payload) => payload,
        Err(code) => return code,
    };
    let mut arguments = [payload];
    let outcome = unsafe { crate::callback::call(run, &mut arguments) };
    if !payload.is_null() {
        unsafe { dec_ref(payload) };
    }
    cli_dispatch_exit(outcome)
}

fn cli_dispatch_exit(outcome: *mut c_void) -> i64 {
    if outcome.is_null() || !unsafe { reml_is_ctor_tag(outcome, RESULT_TAG_OK) } {
        if !outcome.is_null() {
            unsafe { dec_ref(outcome) };
        }
        return 1;
    }
    let exit_code = unsafe { reml_adt_payload(outcome) };
    if exit_code.is_null() || unsafe { reml_get_type_tag(exit_code) } != REML_TAG_INT {
        unsafe { dec_ref(outcome) };
        return 1;
    }
    let exit_code = unsafe { reml_unbox_i64(exit_code) };
    unsafe { dec_ref(outcome) };
    exit_code
}

fn cli_record_from_owned(mut fields: [*mut c_void; 3]) -> *mut c_void {
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    for value in fields {
        if !value.is_null() {
            unsafe { dec_ref(value) };
        }
    }
    record
}

fn cli_flags_owner(flags: &std::collections::BTreeSet<String>) -> *mut c_void {
    collections_set_into_ptr(
        flags
            .iter()
            .map(|value| unsafe { runtime_box_string(value) })
            .collect(),
        false,
    )
}

fn cli_args_owner(values: &std::collections::BTreeMap<String, String>) -> *mut c_void {
    let mut args = unsafe { Map_u002Eempty_map() };
    for (key, value) in values {
        let key = unsafe { runtime_box_string(key) };
        let value = unsafe { runtime_box_string(value) };
        args = unsafe { runtime_map_insert_owned_local(args, key, value) };
    }
    args
}

#[cfg(test)]
mod p50_system_cli_generic_abi_tests {
    use super::*;
    use crate::{reml_box_i64, reml_unbox_bool, runtime_release_string_abi};

    unsafe extern "C" {
        fn reml_closure_new(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void;
    }

    fn text(value: &'static str) -> crate::parse::ffi::reml_string_t {
        crate::parse::ffi::reml_string_t {
            data: value.as_ptr(),
            length: value.len() as i64,
        }
    }

    unsafe extern "C" fn decode_length(
        _env: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        let value = unsafe { *argv };
        let value = unsafe { runtime_string_from_abi(reml_unbox_string(value)) };
        unsafe { reml_result_ok_payload(reml_box_i64(value.len() as i64)) }
    }

    #[test]
    fn positional_args_preserve_decoded_values_and_render_deterministic_help() {
        let decoder =
            unsafe { reml_closure_new(std::ptr::null_mut(), decode_length as *mut c_void) };
        let positional =
            reml_runtime_system_cli_positional(text("input"), text("input value"), decoder);
        unsafe { dec_ref(decoder) };
        let command = reml_runtime_system_cli_command(text("reml"), text("compiler"), positional);
        unsafe { reml_runtime_system_cli_arg_decoder_release(positional) };

        let argument = unsafe { runtime_box_string("abc") };
        let mut arguments = [argument];
        let arguments = unsafe { reml_array_from(1, arguments.as_mut_ptr()) };
        unsafe { dec_ref(argument) };
        let parsed = reml_runtime_system_cli_parse(command, arguments);
        assert!(unsafe { reml_is_ctor_tag(parsed, RESULT_TAG_OK) });
        assert_eq!(unsafe { reml_unbox_i64(reml_adt_payload(parsed)) }, 3);

        let help = reml_runtime_system_cli_render_help(command, 80);
        let rendered = unsafe { runtime_string_from_abi(help) };
        assert!(rendered.contains("Usage: reml <input>"));
        assert!(rendered.contains("input value"));
        unsafe { runtime_release_string_abi(help) };

        unsafe { dec_ref(parsed) };
        unsafe { dec_ref(arguments) };
        unsafe { reml_runtime_system_cli_command_release(command) };
    }

    #[test]
    fn subcommand_retains_the_nested_command_and_parses_remaining_args() {
        let flag = reml_runtime_system_cli_flag(text("verbose"), text("verbose output"));
        let child = reml_runtime_system_cli_command(text("serve"), text("serve app"), flag);
        unsafe { reml_runtime_system_cli_arg_decoder_release(flag) };
        let subcommand = reml_runtime_system_cli_subcommand(text("serve"), child);
        unsafe { reml_runtime_system_cli_command_release(child) };
        let root = reml_runtime_system_cli_command(text("tool"), text("tool root"), subcommand);
        unsafe { reml_runtime_system_cli_arg_decoder_release(subcommand) };

        let mut values = [unsafe { runtime_box_string("serve") }, unsafe {
            runtime_box_string("--verbose")
        }];
        let arguments = unsafe { reml_array_from(values.len() as i64, values.as_mut_ptr()) };
        for value in values {
            unsafe { dec_ref(value) };
        }
        let parsed = reml_runtime_system_cli_parse(root, arguments);
        assert!(unsafe { reml_is_ctor_tag(parsed, RESULT_TAG_OK) });
        assert!(unsafe { reml_unbox_bool(reml_adt_payload(parsed)) });

        unsafe { dec_ref(parsed) };
        unsafe { dec_ref(arguments) };
        unsafe { reml_runtime_system_cli_command_release(root) };
    }
}
#[cfg(test)]
mod values_lifecycle_tests {
    use super::*;
    use crate::REML_TAG_RECORD;
    #[test]
    fn cli_result_owns_the_public_values_record_independently_of_accessors() {
        let spec = crate::cli::build(crate::cli::arg(
            crate::cli::builder(),
            "input",
            "input path",
        ));
        let values = crate::cli::parse(spec, vec!["input.reml".to_owned()])
            .expect("CLI argument should parse");
        let owner = runtime_box_public_cli_values(values);
        assert_eq!(unsafe { reml_get_type_tag(owner) }, REML_TAG_RECORD);
        assert!(unsafe { public_cli_values_fields(owner) }.is_some());

        let input_name = crate::parse::ffi::reml_string_t {
            data: "input".as_ptr(),
            length: "input".len() as i64,
        };
        let input = reml_runtime_flags_get_arg(owner, input_name);
        assert!(!input.is_null());
        assert_eq!(
            unsafe { runtime_string_from_abi(reml_unbox_string(input)) },
            "input.reml"
        );
        unsafe { dec_ref(input) };

        let missing_name = crate::parse::ffi::reml_string_t {
            data: "missing".as_ptr(),
            length: "missing".len() as i64,
        };
        assert!(reml_runtime_flags_get_arg(owner, missing_name).is_null());

        let result = unsafe { reml_result_ok_payload(owner) };
        unsafe { dec_ref(result) };

        let invalid = reml_runtime_flags_parse(std::ptr::null_mut(), std::ptr::null_mut());
        assert!(unsafe { reml_is_ctor_tag(invalid, RESULT_TAG_ERR) });
        assert!(unsafe { p50_errors_record_fields(reml_adt_payload(invalid), 3) }.is_some());
        unsafe { dec_ref(invalid) };
    }
}

#[cfg(all(test, not(feature = "metrics")))]
mod builder_owner_tests {
    use super::*;
    #[test]
    fn flags_builder_and_spec_share_ownership_of_nested_values() {
        fn text(value: &str) -> crate::parse::ffi::reml_string_t {
            crate::parse::ffi::reml_string_t {
                data: value.as_ptr(),
                length: value.len() as i64,
            }
        }

        let root = reml_runtime_flags_builder();
        let root_borrowed = std::mem::ManuallyDrop::new(unsafe {
            Arc::from_raw(root as *const RuntimeCliBuilderHandle)
        });
        assert_eq!(Arc::strong_count(&root_borrowed), 1);
        unsafe { reml_runtime_cli_builder_retain(root) };
        assert_eq!(Arc::strong_count(&root_borrowed), 2);
        unsafe { reml_runtime_cli_builder_release(root) };

        let flagged = reml_runtime_cli_builder_flag(root, text("verbose"), text("show details"));
        let flagged_borrowed = std::mem::ManuallyDrop::new(unsafe {
            Arc::from_raw(flagged as *const RuntimeCliBuilderHandle)
        });
        assert_eq!(Arc::strong_count(&flagged_borrowed), 1);

        let root_snapshot = reml_runtime_cli_builder_build(root);
        let root_snapshot_borrowed = std::mem::ManuallyDrop::new(unsafe {
            Arc::from_raw(root_snapshot as *const RuntimeCliSpecHandle)
        });
        assert!(root_snapshot_borrowed.value.entries.is_empty());
        unsafe { reml_runtime_cli_spec_release(root_snapshot) };

        let flagged_snapshot = reml_runtime_cli_builder_build(flagged);
        let flagged_snapshot_borrowed = std::mem::ManuallyDrop::new(unsafe {
            Arc::from_raw(flagged_snapshot as *const RuntimeCliSpecHandle)
        });
        assert_eq!(flagged_snapshot_borrowed.value.entries.len(), 1);
        unsafe { reml_runtime_cli_spec_release(flagged_snapshot) };

        let child_spec = reml_runtime_cli_builder_build(root);
        let child_borrowed = std::mem::ManuallyDrop::new(unsafe {
            Arc::from_raw(child_spec as *const RuntimeCliSpecHandle)
        });
        assert!(child_borrowed.value.entries.is_empty());
        unsafe { reml_runtime_cli_spec_retain(child_spec) };
        assert_eq!(Arc::strong_count(&child_borrowed), 2);
        unsafe { reml_runtime_cli_spec_release(child_spec) };

        let with_arg = reml_runtime_cli_builder_arg(flagged, text("input"), text("input path"));
        let with_command = reml_runtime_cli_builder_command(
            with_arg,
            text("check"),
            text("check input"),
            child_spec,
        );
        unsafe { reml_runtime_cli_spec_release(child_spec) };
        let final_spec = reml_runtime_cli_builder_build(with_command);
        let final_borrowed = std::mem::ManuallyDrop::new(unsafe {
            Arc::from_raw(final_spec as *const RuntimeCliSpecHandle)
        });
        assert_eq!(final_borrowed.value.entries.len(), 3);
        assert!(matches!(
            &final_borrowed.value.entries[2],
            crate::cli::CliEntry::Command { spec, .. } if spec.entries.is_empty()
        ));

        unsafe {
            reml_runtime_cli_builder_release(root);
            reml_runtime_cli_builder_release(flagged);
            reml_runtime_cli_builder_release(with_arg);
            reml_runtime_cli_builder_release(with_command);
            reml_runtime_cli_spec_release(final_spec);
        }
    }
}

#[cfg(test)]
mod cli_boundary_tests {
    use super::*;
    use crate::{config_string_from_value, reml_object_register_finalizer, reml_unbox_bool};
    use std::sync::atomic::{AtomicUsize, Ordering};
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    static RELEASED: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "C" {
        fn reml_closure_new(env: *mut c_void, code: *mut c_void) -> *mut c_void;
    }
    extern "C" fn count_release(context: *mut c_void) -> i32 {
        RELEASED.fetch_add(context as usize, Ordering::SeqCst);
        0
    }
    fn track(value: *mut c_void, weight: usize) -> *mut c_void {
        assert!(unsafe {
            reml_object_register_finalizer(value, weight as *mut c_void, count_release)
        });
        value
    }
    fn text(s: &str) -> crate::parse::ffi::reml_string_t {
        crate::parse::ffi::reml_string_t {
            data: s.as_ptr(),
            length: s.len() as i64,
        }
    }
    unsafe extern "C" fn length(
        _env: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        CALLS.fetch_add(1, Ordering::SeqCst);
        let s = unsafe { runtime_string_from_abi(reml_unbox_string(*argv)) };
        unsafe { reml_result_ok_payload(crate::reml_box_i64(s.len() as i64)) }
    }
    unsafe extern "C" fn invalid_result(
        _env: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        track(unsafe { *argv }, 2);
        track(unsafe { crate::reml_box_i64(4) }, 4)
    }
    fn parse(command: *mut c_void, args: &[&str]) -> *mut c_void {
        let mut values = args
            .iter()
            .map(|s| unsafe { runtime_box_string(s) })
            .collect::<Vec<_>>();
        let array = unsafe { reml_array_from(values.len() as i64, values.as_mut_ptr()) };
        for value in values {
            unsafe { dec_ref(value) };
        }
        let parsed = reml_runtime_system_cli_parse(command, array);
        unsafe { dec_ref(array) };
        parsed
    }
    fn error(result: *mut c_void, kind: i32, message: &str) {
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
        let fields = unsafe { p50_errors_record_fields(reml_adt_payload(result), 3) }.unwrap();
        assert!(unsafe { reml_is_ctor_tag(fields[1], kind) });
        assert_eq!(
            unsafe { config_string_from_value(fields[2]) }
                .unwrap()
                .as_deref(),
            Some(message)
        );
        unsafe { dec_ref(result) };
    }
    static RUN_MODE: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "C" fn run_outcome(
        _env: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        assert_eq!(unsafe { reml_unbox_i64(*argv) }, 17);
        assert_eq!(RELEASED.load(Ordering::SeqCst), 0);
        CALLS.fetch_add(1, Ordering::SeqCst);
        match RUN_MODE.load(Ordering::SeqCst) {
            0 => std::ptr::null_mut(),
            1 => unsafe { reml_result_err_payload(track(runtime_box_string("err"), 4)) },
            2 => unsafe { reml_result_ok_payload(track(runtime_box_string("bad exit"), 4)) },
            3 => unsafe { reml_result_ok_payload(track(crate::reml_box_i64(7), 4)) },
            4 => track(unsafe { crate::reml_box_i64(9) }, 4),
            _ => unsafe { reml_result_ok_payload(std::ptr::null_mut()) },
        }
    }
    #[test]
    fn cli_dispatch_keeps_payload_alive_and_distinguishes_parse_and_run_exit_codes() {
        let run = unsafe { reml_closure_new(std::ptr::null_mut(), run_outcome as *mut c_void) };
        CALLS.store(0, Ordering::SeqCst);
        RELEASED.store(0, Ordering::SeqCst);
        assert_eq!(run_cli_parsed(std::ptr::null_mut(), run), 2);
        let rejected = unsafe { reml_result_err_payload(track(runtime_box_string("parse"), 1)) };
        assert_eq!(run_cli_parsed(rejected, run), 2);
        assert_eq!(CALLS.load(Ordering::SeqCst), 0);
        assert_eq!(RELEASED.load(Ordering::SeqCst), 1);
        for (mode, expected) in [(0, 1), (1, 1), (2, 1), (3, 7), (4, 1), (5, 1)] {
            RUN_MODE.store(mode, Ordering::SeqCst);
            RELEASED.store(0, Ordering::SeqCst);
            CALLS.store(0, Ordering::SeqCst);
            let parsed = unsafe { reml_result_ok_payload(track(crate::reml_box_i64(17), 1)) };
            assert_eq!(run_cli_parsed(parsed, run), expected);
            assert_eq!(CALLS.load(Ordering::SeqCst), 1);
            assert_eq!(
                RELEASED.load(Ordering::SeqCst),
                if mode == 0 || mode == 5 { 1 } else { 5 }
            );
        }
        unsafe { dec_ref(run) };
    }
    #[test]
    fn cli_option_checks_missing_and_duplicate_values_and_runs_decoder_once() {
        CALLS.store(0, Ordering::SeqCst);
        RELEASED.store(0, Ordering::SeqCst);
        let value = track(
            unsafe { reml_closure_new(std::ptr::null_mut(), length as *mut c_void) },
            1,
        );
        let option = reml_runtime_system_cli_option(text("n"), text("数"), value);
        unsafe { dec_ref(value) };
        let command = reml_runtime_system_cli_command(text("tool"), text("説明"), option);
        unsafe { reml_runtime_system_cli_arg_decoder_release(option) };
        assert_eq!(RELEASED.load(Ordering::SeqCst), 0);
        let absent = parse(command, &[]);
        assert!(unsafe { reml_is_ctor_tag(absent, RESULT_TAG_OK) });
        assert!(unsafe { reml_adt_payload(absent) }.is_null());
        unsafe { dec_ref(absent) };
        error(
            parse(command, &["--n=1", "--n"]),
            0,
            "オプション値が不足しています: --n",
        );
        error(
            parse(command, &["--n=1", "--n=2"]),
            3,
            "オプションが重複しています: --n",
        );
        error(parse(command, &["--other"]), 1, "未知のフラグです: --other");
        assert_eq!(CALLS.load(Ordering::SeqCst), 0);
        for (args, expected) in [(&["--n="][..], 0), (&["--n", "--other"][..], 7)] {
            let result = parse(command, args);
            assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
            assert_eq!(
                unsafe { reml_unbox_i64(reml_adt_payload(result)) },
                expected
            );
            unsafe { dec_ref(result) };
        }
        assert_eq!(CALLS.load(Ordering::SeqCst), 2);
        unsafe { reml_runtime_system_cli_command_release(command) };
        assert_eq!(RELEASED.load(Ordering::SeqCst), 1);
    }
    #[test]
    fn cli_decoder_releases_invalid_results_and_preserves_flag_and_help_boundaries() {
        RELEASED.store(0, Ordering::SeqCst);
        let value = track(
            unsafe { reml_closure_new(std::ptr::null_mut(), invalid_result as *mut c_void) },
            1,
        );
        let positional = reml_runtime_system_cli_positional(text("入力"), text("説明"), value);
        unsafe { dec_ref(value) };
        let command = reml_runtime_system_cli_command(text("道具"), text("説明"), positional);
        unsafe { reml_runtime_system_cli_arg_decoder_release(positional) };
        error(parse(command, &[]), 0, "必須引数が不足しています: 入力");
        error(
            parse(command, &["a", "b"]),
            3,
            "位置引数入力の後に余分な引数があります",
        );
        assert_eq!(RELEASED.load(Ordering::SeqCst), 0);
        error(
            parse(command, &["a"]),
            3,
            "ValueDecoder returned an invalid Result",
        );
        assert_eq!(RELEASED.load(Ordering::SeqCst), 6);
        let help = reml_runtime_system_cli_render_help(command, 0);
        let rendered = unsafe { runtime_string_from_abi(help) };
        assert!(rendered.lines().all(|s| s.chars().count() <= 1));
        assert!(rendered.contains("道\n具"));
        unsafe {
            crate::runtime_release_string_abi(help);
            reml_runtime_system_cli_command_release(command);
        }
        assert_eq!(RELEASED.load(Ordering::SeqCst), 7);
        let flag = reml_runtime_system_cli_flag(text("v"), text("verbose"));
        let command = reml_runtime_system_cli_command(text("tool"), text(""), flag);
        unsafe { reml_runtime_system_cli_arg_decoder_release(flag) };
        let result = parse(command, &["--v", "--v"]);
        assert!(unsafe { reml_unbox_bool(reml_adt_payload(result)) });
        unsafe { dec_ref(result) };
        error(
            parse(command, &["plain"]),
            3,
            "不明な引数が指定されました: plain",
        );
        unsafe { reml_runtime_system_cli_command_release(command) };
    }
}
