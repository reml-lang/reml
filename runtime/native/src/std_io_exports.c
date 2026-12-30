#include "../include/reml_runtime.h"
#include "../include/reml_os.h"
/*
 * Native export bridge for the std.io facade.
 *
 * The source rename phase moves file names and paths to the std_* naming convention.
 * Weak hooks and exported symbols retain their compatibility names.
 */
#include <stdbool.h>
#include <errno.h>
#include <fcntl.h>
#include <sys/stat.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "test_io_fixture.h"

#if defined(_WIN32)
#include <io.h>
#include <windows.h>
#else
#include <pthread.h>
#include <signal.h>
#include <unistd.h>
#endif

#if defined(__APPLE__)
#include <dirent.h>
#elif defined(__linux__)
#include <stdio_ext.h>
#endif

#if defined(__GNUC__) || defined(__clang__)
#define REML_WEAK __attribute__((weak))
#else
#define REML_WEAK
#endif

/* Matches STANDARD_IO_EFFECT_OWNER in the shared compiler contract. */
#define REML_STANDARD_IO_PREFIX "stdlib::std.io::Io::"

void* reml_std_io_effect_v1(const char* effect, void* payload, uint64_t launch);

#if defined(REML_RUNTIME_RUST_EMBEDDED)
extern bool reml_standard_io_unpack_bytes_v1(void* value, unsigned char** data, size_t* length);
extern void reml_standard_io_release_bytes_v1(unsigned char* data, size_t length);
extern void* reml_standard_io_box_bytes_v1(const unsigned char* data, size_t length);
#endif

static reml_string_t reml_static_string(const char* value) {
    if (value == NULL) {
        reml_string_t empty = {NULL, 0};
        return empty;
    }
    reml_string_t text = {(char*)value, (int64_t)strlen(value)};
    return text;
}

static void* reml_io_box_text_copy(reml_string_t text) {
    size_t size = (size_t)text.length;
    char* bytes = mem_alloc(size + 1U);
    if (size != 0) memcpy(bytes, text.data, size);
    bytes[size] = '\0';
    reml_string_register_owned_data(bytes);
    return reml_box_string((reml_string_t){bytes, text.length});
}

static bool reml_copy_path_to_c_string(reml_string_t text, char* buffer, size_t capacity) {
    if (buffer == NULL || capacity == 0) {
        return false;
    }
    if (text.data == NULL || text.length <= 0) {
        return false;
    }
    if ((size_t)text.length >= capacity) {
        return false;
    }
    if (memchr(text.data, '\0', (size_t)text.length) != NULL) {
        return false;
    }
    memcpy(buffer, text.data, (size_t)text.length);
    buffer[text.length] = '\0';
    return true;
}

static int32_t reml_io_error_kind_tag(const char* code) {
    int32_t kind_tag = 3; /* InvalidInput is the explicit fallback. */
    if (strcmp(code, "io.not_found") == 0) {
        kind_tag = 0;
    } else if (strcmp(code, "io.permission_denied") == 0) {
        kind_tag = 1;
    } else if (strcmp(code, "io.timed_out") == 0) {
        kind_tag = 4;
    } else if (strcmp(code, "io.write_zero") == 0) {
        kind_tag = 5;
    } else if (strcmp(code, "io.interrupted") == 0) {
        kind_tag = 6;
    } else if (strcmp(code, "io.unexpected_eof") == 0) {
        kind_tag = 7;
    } else if (strcmp(code, "io.out_of_memory") == 0) {
        kind_tag = 8;
    } else if (strcmp(code, "io.security_violation") == 0) {
        kind_tag = 9;
    } else if (strcmp(code, "io.unsupported_platform") == 0) {
        kind_tag = 10;
    } else if (strcmp(code, "io.limit_exceeded") == 0) {
        kind_tag = 11;
    } else if (strcmp(code, "io.closed") == 0) {
        kind_tag = 12;
    } else if (strcmp(code, "io.broken_pipe") == 0) {
        kind_tag = 13;
    }
    return kind_tag;
}

static void* reml_io_error_result_with_detail(
    const char* code, reml_string_t message, const char* operation, void* path, void* read_exact_eof
) {
    void* message_value = reml_box_string(message);
    void* kind_value = reml_adt_new(reml_io_error_kind_tag(code), NULL);
    void* operation_value = operation == NULL ? NULL :
        reml_option_some(reml_box_string(reml_static_string(operation)));
    void* fields[] = {kind_value, message_value, path, operation_value, NULL, read_exact_eof};
    void* payload = reml_record_from(6, fields);
    dec_ref(message_value);
    dec_ref(kind_value);
    dec_ref(operation_value);
    return reml_result_err_payload(payload);
}

static void* reml_io_error_result_with_operation(
    const char* code, reml_string_t message, const char* operation
) {
    return reml_io_error_result_with_detail(code, message, operation, NULL, NULL);
}

static void* reml_io_error_result_text(const char* code, reml_string_t message) {
    return reml_io_error_result_with_operation(code, message, NULL);
}

static void* reml_io_error_result(const char* code, const char* message) {
    return reml_io_error_result_text(code, reml_static_string(message));
}

static void* reml_io_file_error_result(
    const char* code, const char* operation, void* path, const char* message
) {
    /* Pathはボックス化した文字列なので、非NULLの値がそのままSome(Path)になる。 */
    return reml_io_error_result_with_detail(code, reml_static_string(message), operation, path, NULL);
}

static void* reml_io_path_style_error(void) {
    return reml_io_error_result("io.invalid_input", "path style does not match the host");
}

/*
 * The public codec API returns std.errors.Diagnostic.
 * This provider constructs the 23 fields in contract order. The backend then
 * recursively converts them to structural layout, including nested public records,
 * using their field types at the same boundary.
 */
static void* reml_io_diagnostic_with_layout(
    const char* code, const char* message, int64_t byte_offset, bool structural
) {
    static const char diagnostic_schema[] =
        "schema_version" "\x1f" "id" "\x1f" "message" "\x1f" "severity" "\x1f"
        "severity_hint" "\x1f" "domain" "\x1f" "source_dsl" "\x1f" "code" "\x1f"
        "codes" "\x1f" "primary" "\x1f" "location" "\x1f" "span_trace" "\x1f"
        "secondary" "\x1f" "notes" "\x1f" "hints" "\x1f" "structured_hints" "\x1f"
        "fixits" "\x1f" "expected" "\x1f" "recoverability" "\x1f" "extensions" "\x1f"
        "audit_metadata" "\x1f" "audit" "\x1f" "timestamp";
    static const char position_schema[] = "byte" "\x1f" "line" "\x1f" "column";
    static const char span_schema[] = "start" "\x1f" "end";
    static const char structural_schema[] =
        "audit" "\x1f" "audit_metadata" "\x1f" "code" "\x1f" "codes" "\x1f"
        "domain" "\x1f" "expected" "\x1f" "extensions" "\x1f" "fixits" "\x1f"
        "hints" "\x1f" "id" "\x1f" "location" "\x1f" "message" "\x1f"
        "notes" "\x1f" "primary" "\x1f" "recoverability" "\x1f" "schema_version" "\x1f"
        "secondary" "\x1f" "severity" "\x1f" "severity_hint" "\x1f" "source_dsl" "\x1f"
        "span_trace" "\x1f" "structured_hints" "\x1f" "timestamp";
    static const char structural_position_schema[] = "byte" "\x1f" "column" "\x1f" "line";
    static const char structural_span_schema[] = "end" "\x1f" "start";
    static const char audit_schema[] =
        "audit_id" "\x1f" "change_set" "\x1f" "capability" "\x1f" "metadata";

    void* zero = reml_box_i64(0);
    void* one = reml_box_i64(1);
    void* byte = reml_box_i64(byte_offset);
    void* position_fields[3] = {byte, one, one};
    void* position = reml_record_from(3, position_fields);
    reml_source_metadata_register_record(
        position, structural ? structural_position_schema : position_schema, (int64_t)(sizeof(position_schema) - 1));

    void* span_fields[2] = {position, position};
    void* primary = reml_record_from(2, span_fields);
    reml_source_metadata_register_record(
        primary, structural ? structural_span_schema : span_schema, (int64_t)(sizeof(span_schema) - 1));

    void* empty_map = reml_std_collections_map_empty_map();
    void* audit_fields[4] = {NULL, NULL, NULL, empty_map};
    void* audit = reml_record_from(4, audit_fields);
    reml_source_metadata_register_record(
        audit, audit_schema, (int64_t)(sizeof(audit_schema) - 1));

    /* Timestamp is a public opaque carrier using the native runtime's existing [seconds, nanos] layout. */
    void* timestamp_fields[2] = {zero, zero};
    void* timestamp = reml_record_from(2, timestamp_fields);

    void* schema_version = reml_box_string(reml_static_string("4.0.0"));
    void* message_value = reml_io_box_text_copy(reml_static_string(message));
    void* severity = reml_adt_new(0, NULL); /* Severity::Error */
    void* domain = reml_adt_new(6, NULL); /* DiagnosticDomain::Io */
    void* code_value = reml_box_string(reml_static_string(code));
    void* codes = reml_std_collections_list_push_front(NULL, code_value);
    void* recoverability = reml_adt_new(1, NULL); /* Recoverability::Fatal */
    void* fields[23] = {
        schema_version, NULL, message_value, severity, NULL, domain, NULL,
        code_value, codes, primary, NULL, NULL, NULL, NULL, NULL, NULL,
        NULL, NULL, recoverability, empty_map, empty_map, audit, timestamp,
    };
    void* structural_fields[23] = {
        audit, empty_map, code_value, codes, domain, NULL, empty_map, NULL,
        NULL, NULL, NULL, message_value, NULL, primary, recoverability, schema_version,
        NULL, severity, NULL, NULL, NULL, NULL, timestamp,
    };
    void* diagnostic = reml_record_from(23, structural ? structural_fields : fields);
    reml_source_metadata_register_record(
        diagnostic,
        structural ? structural_schema : diagnostic_schema,
        (int64_t)(structural ? sizeof(structural_schema) - 1 : sizeof(diagnostic_schema) - 1));

    dec_ref(recoverability);
    dec_ref(codes);
    dec_ref(code_value);
    dec_ref(domain);
    dec_ref(severity);
    dec_ref(message_value);
    dec_ref(schema_version);
    dec_ref(timestamp);
    dec_ref(audit);
    dec_ref(empty_map);
    dec_ref(primary);
    dec_ref(position);
    dec_ref(byte);
    dec_ref(one);
    dec_ref(zero);
    return reml_result_err_payload(diagnostic);
}

static void* reml_io_diagnostic_at(const char* code, const char* message, int64_t byte_offset) {
    return reml_io_diagnostic_with_layout(code, message, byte_offset, false);
}

static void* reml_io_diagnostic_result(const char* code, const char* message) {
    return reml_io_diagnostic_at(code, message, 0);
}

static const char* reml_io_errno_code(void) {
    if (errno == ENOENT) {
        return "io.not_found";
    }
    if (errno == EACCES || errno == EPERM) {
        return "io.permission_denied";
    }
    if (errno == ENOTSUP) {
        return "io.unsupported_platform";
    }
    if (errno == ENOMEM) {
        return "io.out_of_memory";
    }
    if (errno == EPIPE) {
        return "io.broken_pipe";
    }
    return "io.invalid_input";
}

static void* reml_io_file_errno_error(const char* operation, void* path, const char* message) {
    const char* code = reml_io_errno_code();
    const char* reason = strerror(errno);
    if (reason == NULL) return reml_io_file_error_result(code, operation, path, message);
    char detail[512];
    snprintf(detail, sizeof(detail), " (%s)", reason);
    return reml_io_error_result_with_detail(code,
        reml_str_concat(reml_static_string(message), reml_static_string(detail)), operation, path, NULL);
}

#if !defined(_WIN32)
typedef struct {
    sigset_t pipe;
    sigset_t previous;
    bool already_pending;
} reml_stdio_sigpipe_guard_t;

static int reml_stdio_block_sigpipe(reml_stdio_sigpipe_guard_t* guard) {
    sigemptyset(&guard->pipe);
    sigaddset(&guard->pipe, SIGPIPE);
    int error = pthread_sigmask(SIG_BLOCK, &guard->pipe, &guard->previous);
    if (error != 0) return error;
    sigset_t pending;
    if (sigpending(&pending) != 0) {
        error = errno;
        pthread_sigmask(SIG_SETMASK, &guard->previous, NULL);
        return error;
    }
    guard->already_pending = sigismember(&pending, SIGPIPE) == 1;
    return 0;
}

static void reml_stdio_restore_sigpipe(const reml_stdio_sigpipe_guard_t* guard, int error) {
    sigset_t pending;
    if (error == EPIPE && !guard->already_pending &&
        sigpending(&pending) == 0 && sigismember(&pending, SIGPIPE) == 1) {
        int received;
        sigwait(&guard->pipe, &received);
    }
    pthread_sigmask(SIG_SETMASK, &guard->previous, NULL);
}
#endif

static bool reml_io_is_stdio(reml_io_file_t* output) {
    return output->native != NULL && (output->native == stdout || output->native == stderr);
}

#if !defined(_WIN32)
static void reml_stdio_discard_failed_buffer(FILE* output) {
#if defined(__APPLE__)
    fpurge(output);
#elif defined(__linux__)
    __fpurge(output);
#endif
    clearerr(output);
}
#endif

static size_t reml_io_write_stream(reml_io_file_t* output, const void* bytes, size_t length) {
#if !defined(_WIN32)
    if (reml_io_is_stdio(output)) {
        reml_stdio_sigpipe_guard_t guard;
        int error = reml_stdio_block_sigpipe(&guard);
        if (error != 0) {
            errno = error;
            output->failed = true;
            return 0;
        }
        size_t count = reml_io_file_write(bytes, length, output);
        error = reml_io_file_error(output) ? errno : 0;
        if (error == EPIPE) {
            reml_stdio_discard_failed_buffer(output->native);
            output->failed = true;
            count = 0;
        }
        reml_stdio_restore_sigpipe(&guard, error);
        errno = error;
        return count;
    }
#endif
    return reml_io_file_write(bytes, length, output);
}

static int reml_io_flush_stream(reml_io_file_t* output) {
#if !defined(_WIN32)
    if (reml_io_is_stdio(output)) {
        reml_stdio_sigpipe_guard_t guard;
        int error = reml_stdio_block_sigpipe(&guard);
        if (error != 0) {
            errno = error;
            return EOF;
        }
        int result = reml_io_file_flush(output);
        error = result != 0 ? errno : 0;
        if (error == EPIPE) reml_stdio_discard_failed_buffer(output->native);
        reml_stdio_restore_sigpipe(&guard, error);
        errno = error;
        return result;
    }
#endif
    return reml_io_file_flush(output);
}

static const char* reml_io_write_all_stdio(reml_os_file_t* output, const char* bytes, size_t length) {
    while (length != 0) {
        size_t count = 0;
        size_t requested = length < 65536U ? length : 65536U;
        if (reml_os_file_write(output, bytes, requested, &count) != REML_OS_SUCCESS) {
#if defined(_WIN32)
            DWORD error = GetLastError();
            if (error == ERROR_BROKEN_PIPE || error == ERROR_NO_DATA) {
                return "io.broken_pipe";
            }
#else
            if (errno == EINTR) continue;
#endif
            return reml_io_errno_code();
        }
        if (count == 0) return "io.write_zero";
        bytes += count;
        length -= count;
    }
    return NULL;
}

/* 戻り値は `()`。標準出力の失敗は記録し、終了コードで知らせる。標準エラーの失敗は知らせる先がない。 */
static void* reml_io_print(void* text, reml_os_file_t output, bool newline, bool report) {
    if (text == NULL || reml_get_type_tag(text) != REML_TAG_STRING) return NULL;
    reml_string_t value = reml_unbox_string(text);
    if (value.length < 0 || (value.length > 0 && value.data == NULL) ||
        (uint64_t)value.length > SIZE_MAX) {
        return NULL;
    }
    const char* failure = NULL;
#if !defined(_WIN32)
    reml_stdio_sigpipe_guard_t guard;
    int signal_error = reml_stdio_block_sigpipe(&guard);
    if (signal_error != 0) {
        errno = signal_error;
        failure = reml_io_errno_code();
    } else
#endif
    {
        failure = reml_io_write_all_stdio(&output, value.data, (size_t)value.length);
        if (failure == NULL && newline) failure = reml_io_write_all_stdio(&output, "\n", 1);
#if !defined(_WIN32)
        reml_stdio_restore_sigpipe(&guard, failure == NULL ? 0 : errno);
#endif
    }
    if (failure != NULL && report) reml_stdio_record_failure(strcmp(failure, "io.broken_pipe") == 0);
    return NULL;
}

REML_WEAK void* reml_std_io_print(void* text) {
    return reml_io_print(text, reml_os_stdout(), false, true);
}

REML_WEAK void* reml_std_io_println(void* text) {
    return reml_io_print(text, reml_os_stdout(), true, true);
}

REML_WEAK void* reml_std_io_eprintln(void* text) {
    return reml_io_print(text, reml_os_stderr(), true, false);
}

static void reml_io_stdio_release(void* stream) {
    (void)stream;
}

REML_WEAK void* reml_std_io_stdout(void) {
    return reml_foreign_owner_new(stdout, (void*)reml_io_stdio_release);
}

REML_WEAK void* reml_std_io_stderr(void) {
    return reml_foreign_owner_new(stderr, (void*)reml_io_stdio_release);
}

static reml_string_t reml_io_message_with_close_failure(reml_string_t message, const char* code) {
    char suffix[96];
    if (message.length > 0 && message.data != NULL) {
        snprintf(suffix, sizeof(suffix), "; close failed (%s)", code);
        return reml_str_concat(message, reml_static_string(suffix));
    }
    snprintf(suffix, sizeof(suffix), "%s)", code);
    return reml_str_concat(reml_static_string("close failed ("), reml_static_string(suffix));
}

static void* reml_io_open_resource(void* path, const char* mode, const char* message);
static bool reml_io_path_value(void* value, char* buffer, size_t capacity);
static reml_io_file_t* reml_io_file_payload(void* owner, reml_io_file_t* borrowed);
static void reml_io_file_release(void* payload);
static void reml_io_owned_file_release(void* payload);
static void reml_effect_io_release(void* payload);
static bool reml_io_has_effect_handler(const char* effect);
static void* reml_io_file_effect(const char* effect, void* first, void* second, uint64_t launch);
static bool reml_io_effect_copy_bytes(void* value, char* bytes, size_t limit, size_t* count);

typedef struct {
    reml_io_file_t* file;
    void* path_value;
    bool readable;
    bool fixture;
    uint64_t launch;
    char path[1024];
} reml_io_effect_handle_t;

typedef struct {
    void* handle;
} reml_io_effect_scope_t;

typedef struct {
    reml_io_file_t* file;
    void* path;
} reml_io_owned_file_t;

static void reml_io_effect_scope_release(void* payload) {
    reml_io_effect_scope_t* scope = payload;
    dec_ref(scope->handle);
    free(scope);
}

static reml_io_effect_scope_t* reml_io_effect_scope(void* owner) {
    return reml_foreign_owner_payload_for(owner, (void*)reml_io_effect_scope_release);
}

static bool reml_io_uses_effect(void* owner) {
    return reml_io_effect_scope(owner) != NULL ||
        reml_foreign_owner_payload_for(owner, (void*)reml_effect_io_release) != NULL;
}

static void* reml_io_resource_path(void* owner) {
    reml_io_owned_file_t* file = reml_foreign_owner_payload_for(owner, (void*)reml_io_owned_file_release);
    if (file != NULL) return file->path;
    reml_io_effect_scope_t* scope = reml_io_effect_scope(owner);
    if (scope != NULL) owner = scope->handle;
    reml_io_effect_handle_t* handle = reml_foreign_owner_payload_for(owner, (void*)reml_effect_io_release);
    return handle == NULL ? NULL : handle->path_value;
}

/* 読み取った分だけ書き込み、失敗時は更新前の呼び出し元バッファを保つ。 */
void* reml_io_read_chunk_v1(void* reader, char* bytes, size_t length, size_t* count) {
    reml_io_effect_scope_t* scope = reml_io_effect_scope(reader);
    if (scope != NULL) {
        reader = scope->handle;
        if (reader == NULL) return reml_io_error_result("io.closed", "I/O scope has ended");
    }
    reml_io_effect_handle_t* effect = reml_foreign_owner_payload_for(reader, (void*)reml_effect_io_release);
    *count = 0;
    if (effect != NULL) {
        if (effect->file == NULL) return reml_io_error_result("io.closed", "IoHandle is closed");
        if (length == 0) return NULL;
        void* result = reml_io_file_effect(REML_STANDARD_IO_PREFIX "read", reader,
            reml_box_i64((int64_t)length), effect->launch);
        if (reml_is_ctor_Err(result)) return result;
        bool valid = reml_is_ctor_Ok(result) &&
            reml_io_effect_copy_bytes(reml_ctor_payload_Ok(result), bytes, length, count);
        dec_ref(result);
        return valid ? NULL : reml_io_error_result("io.invalid_input", "Io.read returned an invalid Bytes length");
    }

    reml_io_file_t borrowed;
    reml_io_file_t* input = reml_io_file_payload(reader, &borrowed);
    if (input == NULL) return reml_io_file_error_result(
        "io.invalid_input", "Read", reml_io_resource_path(reader), "read expects an active Reader");
    if (length == 0) return NULL;
    *count = reml_io_file_read(bytes, length, input);
    return *count == 0 && reml_io_file_error(input)
        ? reml_io_file_error_result(reml_io_errno_code(), "Read", reml_io_resource_path(reader),
            "Reader read failed") : NULL;
}

static bool reml_io_is_file_owner(const reml_foreign_owner_t* owner) {
    return owner->release == reml_io_file_release || owner->release == reml_io_owned_file_release ||
        owner->release == reml_effect_io_release;
}

/* 失効はcloseより先に行い、最後の参照を破棄してもcloseを繰り返さない。 */
static int reml_io_close_file_owner(reml_foreign_owner_t* owner) {
    void* payload = owner->payload;
    if (owner->release == reml_effect_io_release && payload != NULL) {
        reml_io_effect_handle_t* handle = payload;
        reml_io_file_t* file = handle->file;
        if (file == NULL) {
            errno = EBADF;
            return -1;
        }
        handle->file = NULL;
        return reml_io_file_close(file);
    }
    if (owner->release == reml_io_owned_file_release && payload != NULL) {
        reml_io_owned_file_t* owned = payload;
        reml_io_file_t* file = owned->file;
        owned->file = NULL;
        return file == NULL ? 0 : reml_io_file_close(file);
    }
    owner->payload = NULL;
    if (payload == NULL) return 0;
    return fclose((FILE*)payload);
}

static void* reml_io_own_file(reml_io_file_t* file, void* path) {
    reml_io_owned_file_t* owned = malloc(sizeof(*owned));
    if (owned == NULL) {
        (void)reml_io_file_close(file);
        return NULL;
    }
    *owned = (reml_io_owned_file_t){.file = file, .path = path};
    inc_ref(path);
    void* owner = reml_foreign_owner_new(owned, (void*)reml_io_owned_file_release);
    if (owner == NULL) reml_io_owned_file_release(owned);
    return owner;
}

#if defined(__unix__) || defined(__APPLE__)
/* 所有権を受け取ったFDを、既存のFile契約で管理する。 */
void* reml_io_own_read_fd_v1(int fd) {
    FILE* stream = fdopen(fd, "rb");
    if (stream == NULL) {
        int error = errno;
        (void)close(fd);
        errno = error;
        return NULL;
    }
    void* owner = reml_foreign_owner_new(stream, (void*)reml_io_file_release);
    if (owner == NULL) {
        (void)fclose(stream);
        errno = ENOMEM;
    }
    return owner;
}
#endif

static bool reml_io_try_duration(void* value, int64_t* seconds, int64_t* nanos) {
    if (value == NULL || reml_get_type_tag(value) != REML_TAG_RECORD) {
        return false;
    }
    reml_record_t* record = (reml_record_t*)value;
    if (record->field_count != 2 || record->values == NULL ||
        record->values[0] == NULL || reml_get_type_tag(record->values[0]) != REML_TAG_INT ||
        record->values[1] == NULL || reml_get_type_tag(record->values[1]) != REML_TAG_INT) {
        return false;
    }
    *seconds = reml_unbox_i64(record->values[0]);
    *nanos = reml_unbox_i64(record->values[1]);
    return *seconds >= 0 && *nanos >= 0 && *nanos < 1000000000LL;
}

static bool reml_io_try_permissions(void* value, bool* has_unix_mode, unsigned int* unix_mode) {
    *has_unix_mode = false;
    if (value == NULL) {
        *unix_mode = 0;
        return true;
    }
    if (reml_get_type_tag(value) != REML_TAG_RECORD) {
        return false;
    }
    reml_record_t* record = (reml_record_t*)value;
    if (record->field_count != 2 || record->values == NULL || record->values[1] != NULL) {
        return false;
    }
    if (record->values[0] == NULL) {
        *unix_mode = 0;
        return true;
    }
    if (reml_get_type_tag(record->values[0]) != REML_TAG_INT) {
        return false;
    }
    int64_t mode = reml_unbox_i64(record->values[0]);
    if (mode < 0 || mode > 07777) {
        return false;
    }
    *has_unix_mode = true;
    *unix_mode = (unsigned int)mode;
    return true;
}

static bool reml_io_try_file_options(
    void* value,
    bool* append,
    bool* truncate,
    bool* has_permissions,
    unsigned int* unix_mode
) {
    if (value == NULL || reml_get_type_tag(value) != REML_TAG_RECORD) {
        return false;
    }
    reml_record_t* record = (reml_record_t*)value;
    if (record->field_count != 3 || record->values == NULL || record->values[0] == NULL ||
        reml_get_type_tag(record->values[0]) != REML_TAG_BOOL || record->values[1] == NULL ||
        reml_get_type_tag(record->values[1]) != REML_TAG_BOOL) {
        return false;
    }
    *append = reml_unbox_bool(record->values[0]) != 0;
    *truncate = reml_unbox_bool(record->values[1]) != 0;
    if (*append && *truncate) {
        return false;
    }
    return reml_io_try_permissions(record->values[2], has_permissions, unix_mode);
}

static const char* reml_io_close_scoped_resource(void* owner_ptr) {
    if (owner_ptr == NULL || reml_get_type_tag(owner_ptr) != REML_TAG_FOREIGN_OWNER) {
        return NULL;
    }
    reml_foreign_owner_t* owner = (reml_foreign_owner_t*)owner_ptr;
    if (!reml_io_is_file_owner(owner)) {
        return "io.invalid_input";
    }
    return reml_io_close_file_owner(owner) != 0 ? reml_io_errno_code() : NULL;
}

static void* reml_io_attach_close_failure(void* result, const char* code, void* path) {
    if (!reml_is_ctor_Err(result)) {
        dec_ref(result);
        return reml_io_error_result_with_detail(
            code, reml_io_message_with_close_failure((reml_string_t){0}, code), "Close", path, NULL);
    }
    void* payload = reml_ctor_payload_Err(result);
    if (payload == NULL || reml_get_type_tag(payload) != REML_TAG_RECORD) {
        return result;
    }
    const reml_record_t* error = payload;
    if ((error->field_count != 5 && error->field_count != 6) ||
        error->values == NULL || error->values[1] == NULL ||
        reml_get_type_tag(error->values[1]) != REML_TAG_STRING) {
        return result;
    }
    void* fields[6];
    memcpy(fields, error->values, (size_t)error->field_count * sizeof(*fields));
    fields[1] = reml_box_string(
        reml_io_message_with_close_failure(reml_unbox_string(fields[1]), code));
    void* updated = reml_record_from(error->field_count, fields);
    reml_string_t schema;
    if (reml_source_metadata_record(payload, &schema)) {
        reml_source_metadata_register_record(updated, schema.data, schema.length);
    }
    dec_ref(fields[1]);
    dec_ref(result);
    return reml_result_err_payload(updated);
}

static void* reml_io_close_effect_scope(void* owner) {
    reml_io_effect_scope_t* scope = reml_io_effect_scope(owner);
    void* handle = scope->handle;
    if (handle == NULL) return NULL;
    scope->handle = NULL;
    reml_io_effect_handle_t* file = reml_foreign_owner_payload_for(handle, (void*)reml_effect_io_release);
    reml_effect_defer_t release;
    reml_effect_defer_push(&release, dec_ref, handle);
    void* result = reml_io_file_effect(REML_STANDARD_IO_PREFIX "close", handle, NULL, file->launch);
    reml_effect_defer_pop(&release);
    dec_ref(handle);
    return result;
}

static void reml_io_discard_effect_scope(void* owner) {
    dec_ref(reml_io_close_effect_scope(owner));
}

static void reml_io_discard_file_scope(void* owner) {
    (void)reml_io_close_scoped_resource(owner);
}

/* resourceはこの関数が所有する。途中で継続が破棄された場合も先に閉じる。 */
static void* reml_io_run_scope(void* resource, void* path, void* closure, bool standard, bool propagate) {
    reml_effect_defer_t discard;
    reml_effect_defer_t release;
    reml_effect_defer_push(&release, dec_ref, resource);
    reml_effect_defer_push(&discard,
        standard ? reml_io_discard_effect_scope : reml_io_discard_file_scope, resource);
    void* args[] = {resource};
    uint64_t before = reml_panic_generation();
    void* callback_result = reml_call_propagating(closure, 1, args);
    if (propagate && reml_panic_generation() == before) {
        reml_native_task_poll_cancellation_v1();
    }

    reml_effect_defer_pop(&discard);
    void* closed = NULL;
    const char* close_code;
    if (standard) {
        reml_effect_defer_t release_result;
        reml_effect_defer_push(&release_result, dec_ref, callback_result);
        closed = reml_io_close_effect_scope(resource);
        reml_effect_defer_pop(&release_result);
        close_code = reml_is_ctor_Err(closed) ? "Io.close" : NULL;
    } else {
        close_code = reml_io_close_scoped_resource(resource);
    }
    reml_effect_defer_pop(&release);
    dec_ref(resource);

    if (reml_panic_generation() != before) {
        dec_ref(callback_result);
        dec_ref(closed);
        if (standard && close_code != NULL) {
            reml_panic_record_io_close_failure_v1();
        } else if (close_code != NULL) {
            reml_string_t failure = reml_io_message_with_close_failure((reml_string_t){0}, close_code);
            reml_panic_cleanup_enter();
            reml_panic_raise(failure.data, failure.length);
            reml_panic_cleanup_leave();
            reml_string_release(failure);
        }
        if (!propagate) reml_panic_finish();
        return NULL;
    }
    if (callback_result == NULL) {
        callback_result = reml_io_error_result("io.invalid_input", "scoped I/O closure returned null");
    }
    if (standard && close_code != NULL && !reml_is_ctor_Err(callback_result)) {
        dec_ref(callback_result);
        return closed;
    }
    dec_ref(closed);
    return close_code != NULL ? reml_io_attach_close_failure(callback_result, close_code, path)
                              : callback_result;
}

static void* reml_io_with_resource(
    void* path,
    void* closure,
    const char* mode,
    const char* message,
    bool propagate
) {
    void* open_result;

    if (path == NULL || reml_get_type_tag(path) != REML_TAG_STRING ||
        closure == NULL || reml_get_type_tag(closure) != REML_TAG_CLOSURE) {
        return reml_io_error_result(
            "io.invalid_input", "scoped I/O expects a path and closure");
    }
    if (propagate && reml_native_task_poll_cancellation_v1()) {
        return NULL;
    }

    bool standard = reml_io_has_effect_handler(REML_STANDARD_IO_PREFIX "open");
    reml_io_effect_scope_t* scope = NULL;
    reml_effect_defer_t release;
    if (standard) {
        scope = calloc(1, sizeof(*scope));
        if (scope == NULL) return reml_io_error_result("io.out_of_memory", "I/O scope allocation failed");
        reml_effect_defer_push(&release, free, scope);
        /* Read and Truncate match rb and wb, including creation by with_writer. */
        open_result = reml_io_file_effect(REML_STANDARD_IO_PREFIX "open", path,
            reml_adt_new(mode[0] == 'r' ? 0 : 4, NULL), 0);
        reml_effect_defer_pop(&release);
    } else {
        open_result = reml_io_open_resource(path, mode, message);
    }
    if (!reml_is_ctor_Ok(open_result)) {
        free(scope);
        return open_result;
    }
    void* resource = reml_take_ctor_payload_Ok(open_result);
    if (standard) {
        if (reml_foreign_owner_payload_for(resource, (void*)reml_effect_io_release) == NULL) {
            dec_ref(resource);
            free(scope);
            return reml_io_error_result("io.invalid_input", "Io.open returned an invalid IoHandle");
        }
        scope->handle = resource;
        resource = reml_foreign_owner_new(scope, (void*)reml_io_effect_scope_release);
        if (resource == NULL) {
            reml_io_effect_scope_release(scope);
            return reml_io_error_result("io.out_of_memory", "I/O scope owner allocation failed");
        }
    }
    return reml_io_run_scope(resource, path, closure, standard, propagate);
}

REML_WEAK void* reml_std_io_with_reader(void* path, void* closure) {
    return reml_io_with_resource(path, closure, "rb", "with_reader open failed", false);
}

REML_WEAK void* reml_std_io_with_writer(void* path, void* closure) {
    return reml_io_with_resource(path, closure, "wb", "with_writer create failed", false);
}

void* reml_io_with_reader_propagating(void* path, void* closure) {
    return reml_io_with_resource(path, closure, "rb", "with_reader open failed", true);
}

void* reml_io_with_writer_propagating(void* path, void* closure) {
    return reml_io_with_resource(path, closure, "wb", "with_writer create failed", true);
}

#if defined(REML_RUNTIME_RUST_EMBEDDED)
#if defined(__APPLE__) || defined(__linux__)
extern void* reml_io_prepare_atomic_writer_v1(void* destination, void** stage, int* fd, void** path);
extern void* reml_io_commit_atomic_writer_v1(void* stage, void* destination);
extern void reml_io_discard_atomic_writer_v1(void* stage);

/* 排他的に作成したファイル記述子を Writer に移し、パスを開き直さない。 */
static void* reml_io_own_write_fd(int fd, void* path) {
    reml_io_file_t* file = calloc(1, sizeof(*file));
    if (file == NULL) {
        (void)close(fd);
        errno = ENOMEM;
        return NULL;
    }
    file->native = fdopen(fd, "wb");
    if (file->native == NULL) {
        int saved = errno;
        (void)close(fd);
        free(file);
        errno = saved;
        return NULL;
    }
    void* owner = reml_io_own_file(file, path);
    if (owner == NULL) errno = ENOMEM;
    return owner;
}
#endif

void* reml_io_with_atomic_writer_propagating_v1(void* destination, void* closure) {
#if defined(__APPLE__) || defined(__linux__)
    if (closure == NULL || reml_get_type_tag(closure) != REML_TAG_CLOSURE) {
        return reml_io_error_result("io.invalid_input", "with_atomic_writer expects a closure");
    }
    if (reml_native_task_poll_cancellation_v1()) return NULL;

    void* stage;
    void* path;
    int fd;
    void* failure = reml_io_prepare_atomic_writer_v1(destination, &stage, &fd, &path);
    if (failure != NULL) return failure;
    void* writer = reml_io_own_write_fd(fd, path);
    if (writer == NULL) {
        failure = reml_io_file_errno_error("OpenWrite", path, "could not open staged Writer");
        dec_ref(path);
        reml_io_discard_atomic_writer_v1(stage);
        return failure;
    }

    reml_effect_defer_t discard_stage;
    reml_effect_defer_t release_path;
    reml_effect_defer_push(&discard_stage, reml_io_discard_atomic_writer_v1, stage);
    reml_effect_defer_push(&release_path, dec_ref, path);
    void* result = reml_io_run_scope(writer, path, closure, false, true);
    reml_effect_defer_pop(&release_path);
    dec_ref(path);
    reml_effect_defer_pop(&discard_stage);

    if (!reml_is_ctor_Ok(result)) {
        reml_io_discard_atomic_writer_v1(stage);
        return result;
    }
    if (reml_native_task_poll_cancellation_v1()) {
        reml_io_discard_atomic_writer_v1(stage);
        dec_ref(result);
        return NULL;
    }
    failure = reml_io_commit_atomic_writer_v1(stage, destination);
    if (failure == NULL) return result;
    dec_ref(result);
    return failure;
#else
    (void)closure;
    return reml_io_file_error_result("io.unsupported_platform", "OpenWrite", destination,
        "with_atomic_writer provider is unavailable");
#endif
}

void* reml_std_io_fs_with_atomic_writer_v1(void* destination, void* closure) {
    uint64_t before = reml_panic_generation();
    void* result = reml_io_with_atomic_writer_propagating_v1(destination, closure);
    if (reml_panic_generation() != before) reml_panic_finish();
    return result;
}
#endif

static void* reml_io_copy_effect_resources(void* reader, void* writer) {
    const size_t capacity = 8192;
    char* bytes = mem_alloc(capacity);
    reml_effect_defer_t release_bytes;
    reml_effect_defer_push(&release_bytes, mem_free, bytes);
    uint64_t total = 0;
    void* result = NULL;
    while (result == NULL) {
        size_t count = 0;
        result = reml_io_read_chunk_v1(reader, bytes, capacity, &count);
        if (result != NULL || count == 0) break;
        size_t offset = 0;
        while (offset < count) {
            size_t remaining = count - offset;
            void* input = reml_box_string((reml_string_t){bytes + offset, (int64_t)remaining});
            reml_effect_defer_t release_input;
            reml_effect_defer_push(&release_input, dec_ref, input);
            void* written = reml_std_io_writer_write_v1(writer, input);
            reml_effect_defer_pop(&release_input);
            dec_ref(input);
            if (reml_is_ctor_Err(written)) {
                result = written;
                break;
            }
            void* payload = reml_is_ctor_Ok(written) ? reml_ctor_payload_Ok(written) : NULL;
            int64_t size = payload != NULL && reml_get_type_tag(payload) == REML_TAG_INT
                ? reml_unbox_i64(payload) : -1;
            dec_ref(written);
            if (size <= 0 || (uint64_t)size > remaining || (uint64_t)size > UINT64_MAX - total) {
                const char* code = size == 0 ? "io.write_zero"
                    : (size > 0 && (uint64_t)size > UINT64_MAX - total
                        ? "io.limit_exceeded" : "io.invalid_input");
                result = reml_io_file_error_result(code, "Write", reml_io_resource_path(writer),
                    "copy could not advance the destination");
                break;
            }
            offset += (size_t)size;
            total += (uint64_t)size;
        }
    }
    reml_effect_defer_pop(&release_bytes);
    mem_free(bytes);
    if (result != NULL) return result;
    void* flushed = reml_std_io_writer_flush_v1(writer);
    if (reml_is_ctor_Err(flushed)) return flushed;
    bool valid = reml_is_ctor_Ok(flushed);
    dec_ref(flushed);
    return valid ? reml_result_ok_payload(reml_box_u64(total))
        : reml_io_file_error_result("io.invalid_input", "Flush", reml_io_resource_path(writer),
            "copy received an invalid flush result");
}

void* reml_runtime_io_copy_resources(void* reader, void* writer) {
    char src_path[1024];
    char dst_path[1024];
    unsigned char buffer[64 * 1024];
    reml_io_file_t borrowed_src;
    reml_io_file_t borrowed_dst;
    reml_io_file_t* src = NULL;
    reml_io_file_t* dst = NULL;
    bool owns_src = false;
    bool owns_dst = false;
    uint64_t total = 0;
    void* source_path = NULL;
    void* destination_path = NULL;
    void* failure = NULL;

    if (reader == NULL || writer == NULL) {
        return reml_io_error_result("io.invalid_input", "copy expects reader and writer resources");
    }
    if (reml_io_uses_effect(reader) || reml_io_uses_effect(writer)) {
        reml_io_effect_scope_t* read_scope = reml_io_effect_scope(reader);
        reml_io_effect_scope_t* write_scope = reml_io_effect_scope(writer);
        void* source = read_scope == NULL ? reader : read_scope->handle;
        void* destination = write_scope == NULL ? writer : write_scope->handle;
        if (source == NULL || destination == NULL) {
            return reml_io_error_result("io.closed", "copy resource is outside its scope");
        }
        if (source == destination || reml_get_type_tag(source) != REML_TAG_FOREIGN_OWNER ||
            reml_get_type_tag(destination) != REML_TAG_FOREIGN_OWNER) {
            return reml_io_error_result("io.invalid_input", "copy expects distinct Reader and Writer resources");
        }
        if (reml_io_file_payload(source, &borrowed_src) == NULL ||
            reml_io_file_payload(destination, &borrowed_dst) == NULL) {
            return reml_io_error_result("io.closed", "copy requires open Reader and Writer resources");
        }
        return reml_io_copy_effect_resources(reader, writer);
    }

    if (reml_get_type_tag(reader) == REML_TAG_FOREIGN_OWNER &&
        reml_get_type_tag(writer) == REML_TAG_FOREIGN_OWNER) {
        src = reml_io_file_payload(reader, &borrowed_src);
        dst = reml_io_file_payload(writer, &borrowed_dst);
        source_path = reml_io_resource_path(reader);
        destination_path = reml_io_resource_path(writer);
        if (src == NULL || dst == NULL) {
            return reml_io_error_result("io.invalid_input", "copy resource is outside its scope");
        }
    } else if (reml_get_type_tag(reader) == REML_TAG_STRING &&
               reml_get_type_tag(writer) == REML_TAG_STRING) {
        source_path = reader;
        destination_path = writer;
        if (!reml_io_path_value(reader, src_path, sizeof(src_path))) {
            return reml_io_file_error_result("io.invalid_input", "OpenRead", reader, "copy source path is invalid");
        }
        if (!reml_io_path_value(writer, dst_path, sizeof(dst_path))) {
            return reml_io_file_error_result("io.invalid_input", "OpenWrite", writer, "copy destination path is invalid");
        }
        src = reml_io_file_open(src_path, "rb");
        if (src == NULL) {
            return reml_io_file_errno_error("OpenRead", reader, "copy could not open source");
        }
        owns_src = true;
        dst = reml_io_file_open(dst_path, "wb");
        if (dst == NULL) {
            failure = reml_io_file_errno_error("OpenWrite", writer, "copy could not open destination");
            (void)reml_io_file_close(src);
            return failure;
        }
        owns_dst = true;
    } else {
        return reml_io_error_result("io.invalid_input", "copy resource kinds do not match");
    }

    while (!reml_io_file_eof(src)) {
        size_t read = reml_io_file_read(buffer, sizeof(buffer), src);
        bool read_failed = reml_io_file_error(src);
        int read_errno = errno;
        if (read > 0) {
            if (reml_io_write_stream(dst, buffer, read) != read || reml_io_file_error(dst)) {
                failure = reml_io_file_errno_error("Write", destination_path, "copy destination write failed");
                break;
            }
            total += (uint64_t)read;
        }
        if (read_failed) {
            errno = read_errno;
            failure = reml_io_file_errno_error("Read", source_path, "copy source read failed");
            break;
        }
        if (read == 0) break;
    }

    if (failure == NULL && reml_io_flush_stream(dst) != 0) {
        failure = reml_io_file_errno_error("Flush", destination_path, "copy destination flush failed");
    }
    if (owns_dst && reml_io_file_close(dst) != 0 && failure == NULL) {
        failure = reml_io_file_error_result(reml_io_errno_code(), "Close", destination_path,
            "copy destination close failed");
    }
    if (owns_src && reml_io_file_close(src) != 0 && failure == NULL) {
        failure = reml_io_file_error_result(reml_io_errno_code(), "Close", source_path, "copy source close failed");
    }

    return failure != NULL ? failure : reml_result_ok_payload(reml_box_i64((int64_t)total));
}

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void* reml_std_io_copy(void* reader, void* writer) {
    return reml_runtime_io_copy_resources(reader, writer);
}
#endif

static void* reml_io_box_permissions_snapshot(const char* path, const struct stat* stat_info) {
    void* unix_mode = NULL;
    void* windows_attributes = NULL;
    void* permission_fields[2];

#if defined(_WIN32)
    (void)stat_info;
    DWORD attributes = GetFileAttributesA(path);
    if (attributes != INVALID_FILE_ATTRIBUTES) {
        windows_attributes = reml_box_i64((int64_t)attributes);
    }
#else
    (void)path;
    unix_mode = reml_box_i64((int64_t)(stat_info->st_mode & 07777));
#endif

    permission_fields[0] = unix_mode;
    permission_fields[1] = windows_attributes;
    void* permissions = reml_record_from(2, permission_fields);
    static const char schema[] = "unix_mode" "\x1f" "windows_attributes";
    reml_source_metadata_register_record(permissions, schema, (int64_t)(sizeof(schema) - 1));
    dec_ref(unix_mode);
    dec_ref(windows_attributes);
    return permissions;
}

/* Existing private std.time Timestamp layout: [clock_domain, nanos, seconds]. */
static void* reml_io_box_timestamp_snapshot(int64_t seconds) {
    void* fields[3] = {
        reml_box_i64(0),
        reml_box_i64(0),
        reml_box_i64(seconds),
    };
    void* timestamp = reml_record_from(3, fields);
    dec_ref(fields[0]);
    dec_ref(fields[1]);
    dec_ref(fields[2]);
    return timestamp;
}

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void* reml_std_io_metadata(void* path_value) {
    if (!reml_path_has_native_style(path_value)) {
        return reml_io_path_style_error();
    }
    if (reml_io_fixture_active()) {
        return reml_io_error_result("io.unsupported_platform", "metadata is unavailable in the I/O fixture");
    }
    char path_buffer[1024];
    struct stat stat_info;
    void* metadata_fields[4];

    if (path_value == NULL || reml_get_type_tag(path_value) != REML_TAG_STRING) {
        return reml_io_error_result("io.invalid_input", "metadata expects a path");
    }

    if (!reml_copy_path_to_c_string(reml_unbox_string(path_value), path_buffer, sizeof(path_buffer))) {
        return reml_io_error_result("io.invalid_input", "metadata path is invalid");
    }

    if (stat(path_buffer, &stat_info) != 0) {
        return reml_io_error_result(reml_io_errno_code(), "metadata lookup failed");
    }

    metadata_fields[0] = reml_box_i64((int64_t)stat_info.st_size);
    metadata_fields[1] = NULL;
    metadata_fields[2] = reml_io_box_timestamp_snapshot((int64_t)stat_info.st_mtime);
    metadata_fields[3] = reml_io_box_permissions_snapshot(path_buffer, &stat_info);
    void* metadata = reml_record_from(4, metadata_fields);
    static const char schema[] =
        "size" "\x1f" "created" "\x1f" "modified" "\x1f" "permissions";
    reml_source_metadata_register_record(metadata, schema, (int64_t)(sizeof(schema) - 1));
    dec_ref(metadata_fields[0]);
    dec_ref(metadata_fields[2]);
    dec_ref(metadata_fields[3]);
    return reml_result_ok_payload(metadata);
}
#endif

static bool reml_io_path_value(void* value, char* buffer, size_t capacity) {
    return value != NULL && reml_get_type_tag(value) == REML_TAG_STRING &&
        reml_path_has_native_style(value) &&
        reml_copy_path_to_c_string(reml_unbox_string(value), buffer, capacity);
}

static bool reml_io_same_file_metadata(const struct stat* left, const struct stat* right) {
    return left->st_dev == right->st_dev && left->st_ino == right->st_ino;
}

static bool reml_io_same_file(const char* left, const char* right) {
    struct stat left_stat;
    struct stat right_stat;
    return stat(left, &left_stat) == 0 && stat(right, &right_stat) == 0 &&
        reml_io_same_file_metadata(&left_stat, &right_stat);
}

static void* reml_io_same_file_error(const char* code, const char* message, void* path) {
    return reml_io_error_result_with_detail(code, reml_static_string(message), "same_file", path, NULL);
}

REML_WEAK void* reml_std_io_fs_same_file(void* left, void* right) {
    void* paths[] = {left, right};
    reml_string_t texts[2];
    for (size_t i = 0; i < 2; i++) {
        void* path = paths[i];
        if (reml_get_type_tag(path) != REML_TAG_STRING) {
            return reml_io_same_file_error("io.invalid_input", "same_file expects a Path", NULL);
        }
        if (!reml_path_has_native_style(path)) {
            return reml_io_same_file_error("io.invalid_input", "path style does not match the host", path);
        }
        texts[i] = reml_unbox_string(path);
        if (texts[i].data == NULL || texts[i].length <= 0
            || (uint64_t)texts[i].length >= SIZE_MAX
            || memchr(texts[i].data, '\0', (size_t)texts[i].length) != NULL) {
            return reml_io_same_file_error("io.invalid_input", "same_file path is invalid", path);
        }
    }
    if (reml_io_fixture_active()) {
        return reml_io_same_file_error("io.unsupported_platform", "the I/O fixture has no file identity", left);
    }
    const char* host = getenv("REML_STANDARD_IO_HOST_V1");
    if (host != NULL && strcmp(host, "restricted") == 0) {
        return reml_io_same_file_error(
            "io.unsupported_platform", "file identity is unavailable in this execution profile", left);
    }
#if defined(_WIN32) || defined(__wasi__)
    return reml_io_same_file_error("io.unsupported_platform", "file identity is unavailable on this host", left);
#else
    struct stat metadata[2];
    for (size_t i = 0; i < 2; i++) {
        size_t length = (size_t)texts[i].length;
        char* path = malloc(length + 1);
        if (path == NULL) {
            return reml_io_same_file_error("io.out_of_memory", "same_file path allocation failed", paths[i]);
        }
        memcpy(path, texts[i].data, length);
        path[length] = '\0';
        int status = stat(path, &metadata[i]);
        const char* code = status != 0 ? reml_io_errno_code() : NULL;
        free(path);
        if (code != NULL) {
            return reml_io_same_file_error(code, "same_file metadata lookup failed", paths[i]);
        }
    }
    bool same = reml_io_same_file_metadata(&metadata[0], &metadata[1]);
    return reml_result_ok_payload(reml_box_bool(same));
#endif
}

REML_WEAK void* reml_std_io_fs_create_dir(void* path_value) {
    if (!reml_path_has_native_style(path_value)) {
        return reml_io_path_style_error();
    }
    if (reml_io_fixture_active()) {
        return reml_io_error_result("io.unsupported_platform", "create_dir is unavailable in the I/O fixture");
    }
    char path[1024];
    if (!reml_io_path_value(path_value, path, sizeof(path))) {
        return reml_io_error_result("io.invalid_input", "create_dir path is invalid");
    }
#if defined(_WIN32)
    return reml_io_error_result("io.unsupported_platform", "create_dir provider is not audited on Windows");
#else
    if (mkdir(path, 0777) != 0) {
        return reml_io_error_result(reml_io_errno_code(), "create_dir failed");
    }
    return reml_result_ok_payload(NULL);
#endif
}

REML_WEAK void* reml_std_io_fs_copy(void* source_value, void* destination_value) {
    if (!reml_path_has_native_style(source_value) || !reml_path_has_native_style(destination_value)) {
        return reml_io_path_style_error();
    }
    if (reml_io_fixture_active()) {
        return reml_io_error_result("io.unsupported_platform", "filesystem copy is unavailable in the I/O fixture");
    }
    char source[1024];
    char destination[1024];
    if (!reml_io_path_value(source_value, source, sizeof(source)) ||
        !reml_io_path_value(destination_value, destination, sizeof(destination))) {
        return reml_io_error_result("io.invalid_input", "filesystem copy paths are invalid");
    }
    if (strcmp(source, destination) == 0 || reml_io_same_file(source, destination)) {
        return reml_io_error_result("io.invalid_input", "filesystem copy source and destination are the same file");
    }
#if defined(__APPLE__)
    return reml_runtime_io_copy_resources(source_value, destination_value);
#else
    return reml_io_error_result("io.unsupported_platform", "filesystem copy provider is not audited on this target");
#endif
}

REML_WEAK void* reml_std_io_fs_move(void* source_value, void* destination_value) {
    if (!reml_path_has_native_style(source_value) || !reml_path_has_native_style(destination_value)) {
        return reml_io_path_style_error();
    }
    if (reml_io_fixture_active()) {
        return reml_io_error_result("io.unsupported_platform", "move is unavailable in the I/O fixture");
    }
    char source[1024];
    char destination[1024];
    if (!reml_io_path_value(source_value, source, sizeof(source)) ||
        !reml_io_path_value(destination_value, destination, sizeof(destination)) ||
        strcmp(source, destination) == 0 || reml_io_same_file(source, destination)) {
        return reml_io_error_result("io.invalid_input", "move paths are invalid or identify the same file");
    }
#if defined(__APPLE__)
    if (renamex_np(source, destination, RENAME_EXCL) != 0) {
        return reml_io_error_result(reml_io_errno_code(), "non-overwriting move failed");
    }
    return reml_result_ok_payload(NULL);
#else
    return reml_io_error_result("io.unsupported_platform", "move provider is not audited on this target");
#endif
}

REML_WEAK void* reml_std_io_fs_atomic_replace(void* source_value, void* destination_value) {
    if (!reml_path_has_native_style(source_value) || !reml_path_has_native_style(destination_value)) {
        return reml_io_path_style_error();
    }
    if (reml_io_fixture_active()) {
        return reml_io_error_result("io.unsupported_platform", "atomic_replace is unavailable in the I/O fixture");
    }
    char source[1024];
    char destination[1024];
    struct stat source_stat;
    struct stat destination_stat;
    if (!reml_io_path_value(source_value, source, sizeof(source)) ||
        !reml_io_path_value(destination_value, destination, sizeof(destination)) ||
        strcmp(source, destination) == 0 || reml_io_same_file(source, destination)) {
        return reml_io_error_result("io.invalid_input", "atomic_replace requires distinct regular-file paths");
    }
#if defined(__APPLE__)
    if (stat(source, &source_stat) != 0) {
        return reml_io_error_result(reml_io_errno_code(), "atomic_replace source stat failed");
    }
    if (!S_ISREG(source_stat.st_mode)) {
        return reml_io_error_result("io.invalid_input", "atomic_replace source must be a regular file");
    }
    if (stat(destination, &destination_stat) == 0) {
        if (S_ISDIR(destination_stat.st_mode)) {
            return reml_io_error_result("io.invalid_input", "atomic_replace destination must not be a directory");
        }
    } else if (errno != ENOENT) {
        return reml_io_error_result(reml_io_errno_code(), "atomic_replace destination stat failed");
    }
    if (rename(source, destination) != 0) {
        return reml_io_error_result(reml_io_errno_code(), "atomic_replace rename failed");
    }
    return reml_result_ok_payload(NULL);
#else
    return reml_io_error_result("io.unsupported_platform", "atomic_replace provider is not audited on this target");
#endif
}

REML_WEAK void* reml_std_io_fs_remove(void* path_value) {
    if (!reml_path_has_native_style(path_value)) {
        return reml_io_path_style_error();
    }
    if (reml_io_fixture_active()) {
        return reml_io_error_result("io.unsupported_platform", "remove is unavailable in the I/O fixture");
    }
    char path[1024];
    if (!reml_io_path_value(path_value, path, sizeof(path))) {
        return reml_io_error_result("io.invalid_input", "remove path is invalid");
    }
#if defined(__APPLE__)
    struct stat info;
    if (lstat(path, &info) != 0) {
        return reml_io_error_result(reml_io_errno_code(), "remove path is missing or inaccessible");
    }
    if (S_ISDIR(info.st_mode)) {
        return reml_io_error_result("io.invalid_input", "remove does not delete directories");
    }
    if (unlink(path) != 0) {
        return reml_io_error_result(reml_io_errno_code(), "remove failed");
    }
    return reml_result_ok_payload(NULL);
#else
    return reml_io_error_result("io.unsupported_platform", "remove provider is not audited on this target");
#endif
}

static int reml_io_compare_paths(const void* left, const void* right) {
    return strcmp(*(const char* const*)left, *(const char* const*)right);
}

REML_WEAK void* reml_std_io_fs_read_dir(void* path_value) {
    if (!reml_path_has_native_style(path_value)) {
        return reml_io_path_style_error();
    }
    if (reml_io_fixture_active()) {
        return reml_io_error_result("io.unsupported_platform", "read_dir is unavailable in the I/O fixture");
    }
    char directory_path[1024];
    if (!reml_io_path_value(path_value, directory_path, sizeof(directory_path))) {
        return reml_io_error_result("io.invalid_input", "read_dir path is invalid");
    }
#if defined(__APPLE__)
    DIR* directory = opendir(directory_path);
    if (directory == NULL) {
        return reml_io_error_result(reml_io_errno_code(), "read_dir open failed");
    }
    size_t count = 0;
    size_t capacity = 8;
    char** paths = (char**)calloc(capacity, sizeof(char*));
    if (paths == NULL) {
        closedir(directory);
        return reml_io_error_result("io.out_of_memory", "read_dir allocation failed");
    }
    errno = 0;
    for (struct dirent* entry = readdir(directory); entry != NULL; entry = readdir(directory)) {
        if (strcmp(entry->d_name, ".") == 0 || strcmp(entry->d_name, "..") == 0) continue;
        size_t base_length = strlen(directory_path);
        size_t name_length = strlen(entry->d_name);
        bool separator = base_length > 0 && directory_path[base_length - 1] != '/';
        char* joined = (char*)malloc(base_length + (separator ? 1 : 0) + name_length + 1);
        if (joined == NULL) {
            errno = ENOMEM;
            break;
        }
        memcpy(joined, directory_path, base_length);
        size_t offset = base_length;
        if (separator) joined[offset++] = '/';
        memcpy(joined + offset, entry->d_name, name_length + 1);
        if (count == capacity) {
            capacity *= 2;
            char** grown = (char**)realloc(paths, capacity * sizeof(char*));
            if (grown == NULL) {
                free(joined);
                errno = ENOMEM;
                break;
            }
            paths = grown;
        }
        paths[count++] = joined;
    }
    int saved_errno = errno;
    closedir(directory);
    if (saved_errno != 0) {
        for (size_t index = 0; index < count; ++index) free(paths[index]);
        free(paths);
        errno = saved_errno;
        return reml_io_error_result(reml_io_errno_code(), "read_dir iteration failed");
    }
    qsort(paths, count, sizeof(char*), reml_io_compare_paths);
    void* list = NULL;
    for (size_t index = count; index > 0; --index) {
        size_t length = strlen(paths[index - 1]);
        char* owned = (char*)mem_alloc(length + 1);
        memcpy(owned, paths[index - 1], length + 1);
        reml_string_register_owned_data(owned);
        void* path = reml_path_box_native((reml_string_t){owned, (int64_t)length});
        void* next = reml_std_collections_list_push_front(list, path);
        dec_ref(path);
        dec_ref(list);
        list = next;
        free(paths[index - 1]);
    }
    free(paths);
    return reml_result_ok_payload(list);
#else
    return reml_io_error_result("io.unsupported_platform", "read_dir provider is not audited on this target");
#endif
}

#if defined(__APPLE__)
typedef enum {
    REML_IO_WALK_OK = 0,
    REML_IO_WALK_IO_ERROR,
    REML_IO_WALK_LIMIT_EXCEEDED,
    REML_IO_WALK_OUT_OF_MEMORY,
} reml_io_walk_status_t;

typedef struct {
    char** paths;
    size_t count;
    size_t capacity;
    size_t max_entries;
    int saved_errno;
} reml_io_walk_collector_t;

static void reml_io_walk_release(reml_io_walk_collector_t* collector) {
    if (collector == NULL) return;
    for (size_t index = 0; index < collector->count; ++index) {
        free(collector->paths[index]);
    }
    free(collector->paths);
    collector->paths = NULL;
    collector->count = 0;
    collector->capacity = 0;
}

static reml_io_walk_status_t reml_io_walk_push(
    reml_io_walk_collector_t* collector,
    char* owned_path
) {
    if (collector->count == collector->max_entries) {
        free(owned_path);
        return REML_IO_WALK_LIMIT_EXCEEDED;
    }
    if (collector->count == collector->capacity) {
        size_t next_capacity = collector->capacity == 0U ? 8U : collector->capacity * 2U;
        if (next_capacity > collector->max_entries) next_capacity = collector->max_entries;
        char** grown = (char**)realloc(collector->paths, next_capacity * sizeof(char*));
        if (grown == NULL) {
            free(owned_path);
            return REML_IO_WALK_OUT_OF_MEMORY;
        }
        collector->paths = grown;
        collector->capacity = next_capacity;
    }
    collector->paths[collector->count++] = owned_path;
    return REML_IO_WALK_OK;
}

static reml_io_walk_status_t reml_io_walk_directory(
    const char* directory_path,
    size_t depth,
    size_t max_depth,
    reml_io_walk_collector_t* collector
) {
    DIR* directory = opendir(directory_path);
    if (directory == NULL) {
        collector->saved_errno = errno;
        return REML_IO_WALK_IO_ERROR;
    }
    reml_io_walk_status_t status = REML_IO_WALK_OK;
    errno = 0;
    for (struct dirent* entry = readdir(directory); entry != NULL; entry = readdir(directory)) {
        if (strcmp(entry->d_name, ".") == 0 || strcmp(entry->d_name, "..") == 0) continue;
        size_t base_length = strlen(directory_path);
        size_t name_length = strlen(entry->d_name);
        bool separator = base_length > 0U && directory_path[base_length - 1U] != '/';
        if (base_length > SIZE_MAX - name_length - 2U) {
            status = REML_IO_WALK_OUT_OF_MEMORY;
            break;
        }
        char* joined = (char*)malloc(base_length + (separator ? 1U : 0U) + name_length + 1U);
        if (joined == NULL) {
            status = REML_IO_WALK_OUT_OF_MEMORY;
            break;
        }
        memcpy(joined, directory_path, base_length);
        size_t offset = base_length;
        if (separator) joined[offset++] = '/';
        memcpy(joined + offset, entry->d_name, name_length + 1U);

        struct stat info;
        if (lstat(joined, &info) != 0) {
            collector->saved_errno = errno;
            free(joined);
            status = REML_IO_WALK_IO_ERROR;
            break;
        }
        bool descend = S_ISDIR(info.st_mode) && depth < max_depth;
        status = reml_io_walk_push(collector, joined);
        if (status != REML_IO_WALK_OK) break;
        if (descend) {
            status = reml_io_walk_directory(joined, depth + 1U, max_depth, collector);
            if (status != REML_IO_WALK_OK) break;
        }
        errno = 0;
    }
    if (status == REML_IO_WALK_OK && errno != 0) {
        collector->saved_errno = errno;
        status = REML_IO_WALK_IO_ERROR;
    }
    if (closedir(directory) != 0 && status == REML_IO_WALK_OK) {
        collector->saved_errno = errno;
        status = REML_IO_WALK_IO_ERROR;
    }
    return status;
}
#endif

REML_WEAK void* reml_std_io_fs_walk(void* path_value, int64_t max_depth, int64_t max_entries) {
    if (!reml_path_has_native_style(path_value)) {
        return reml_io_path_style_error();
    }
    if (reml_io_fixture_active()) {
        return reml_io_error_result("io.unsupported_platform", "walk is unavailable in the I/O fixture");
    }
    char root[1024];
    if (max_depth < 0 || max_entries < 0 ||
        !reml_io_path_value(path_value, root, sizeof(root))) {
        return reml_io_error_result("io.invalid_input", "walk path or limits are invalid");
    }
#if defined(__APPLE__)
    struct stat root_info;
    if (lstat(root, &root_info) != 0) {
        return reml_io_error_result(reml_io_errno_code(), "walk root stat failed");
    }
    if (!S_ISDIR(root_info.st_mode)) {
        return reml_io_error_result("io.invalid_input", "walk root must be a directory");
    }
    if (max_depth == 0) {
        return reml_result_ok_payload(NULL);
    }
    reml_io_walk_collector_t collector = {
        NULL, 0U, 0U, (size_t)max_entries, 0,
    };
    reml_io_walk_status_t status =
        reml_io_walk_directory(root, 1U, (size_t)max_depth, &collector);
    if (status != REML_IO_WALK_OK) {
        int saved_errno = collector.saved_errno;
        reml_io_walk_release(&collector);
        if (status == REML_IO_WALK_LIMIT_EXCEEDED) {
            return reml_io_error_result("io.limit_exceeded", "walk entry limit exceeded");
        }
        if (status == REML_IO_WALK_OUT_OF_MEMORY) {
            return reml_io_error_result("io.out_of_memory", "walk allocation failed");
        }
        errno = saved_errno;
        return reml_io_error_result(reml_io_errno_code(), "walk traversal failed");
    }
    qsort(collector.paths, collector.count, sizeof(char*), reml_io_compare_paths);
    void* list = NULL;
    for (size_t index = collector.count; index > 0U; --index) {
        size_t length = strlen(collector.paths[index - 1U]);
        char* owned = (char*)mem_alloc(length + 1U);
        memcpy(owned, collector.paths[index - 1U], length + 1U);
        reml_string_register_owned_data(owned);
        void* path = reml_path_box_native((reml_string_t){owned, (int64_t)length});
        void* next = reml_std_collections_list_push_front(list, path);
        dec_ref(path);
        dec_ref(list);
        list = next;
    }
    reml_io_walk_release(&collector);
    return reml_result_ok_payload(list);
#else
    (void)root;
    return reml_io_error_result("io.unsupported_platform", "walk provider is not audited on this target");
#endif
}

#if defined(__APPLE__)
typedef struct {
    char* path;
} reml_io_temp_dir_token_t;

static int reml_io_remove_tree(const char* path) {
    struct stat info;
    if (lstat(path, &info) != 0) {
        return errno == ENOENT ? 0 : -1;
    }
    if (!S_ISDIR(info.st_mode)) {
        return unlink(path);
    }
    DIR* directory = opendir(path);
    if (directory == NULL) return -1;
    int first_error = 0;
    errno = 0;
    for (struct dirent* entry = readdir(directory); entry != NULL; entry = readdir(directory)) {
        if (strcmp(entry->d_name, ".") == 0 || strcmp(entry->d_name, "..") == 0) continue;
        size_t path_length = strlen(path);
        size_t name_length = strlen(entry->d_name);
        bool separator = path_length > 0U && path[path_length - 1U] != '/';
        if (path_length > SIZE_MAX - name_length - 2U) {
            if (first_error == 0) first_error = ENOMEM;
            continue;
        }
        char* child = (char*)malloc(path_length + (separator ? 1U : 0U) + name_length + 1U);
        if (child == NULL) {
            if (first_error == 0) first_error = ENOMEM;
            continue;
        }
        memcpy(child, path, path_length);
        size_t offset = path_length;
        if (separator) child[offset++] = '/';
        memcpy(child + offset, entry->d_name, name_length + 1U);
        if (reml_io_remove_tree(child) != 0 && first_error == 0) first_error = errno;
        free(child);
        errno = 0;
    }
    if (errno != 0 && first_error == 0) first_error = errno;
    if (closedir(directory) != 0 && first_error == 0) first_error = errno;
    if (first_error == 0 && rmdir(path) != 0) first_error = errno;
    if (first_error != 0) {
        errno = first_error;
        return -1;
    }
    return 0;
}

static int reml_io_temp_dir_finalize(void* context) {
    reml_io_temp_dir_token_t* token = (reml_io_temp_dir_token_t*)context;
    int result = reml_io_remove_tree(token->path);
    int saved_errno = errno;
    free(token->path);
    free(token);
    errno = saved_errno;
    return result;
}

static bool reml_io_valid_temp_prefix(reml_string_t prefix) {
    if (prefix.data == NULL || prefix.length <= 0 || prefix.length > 64) return false;
    if ((prefix.length == 1 && prefix.data[0] == '.') ||
        (prefix.length == 2 && prefix.data[0] == '.' && prefix.data[1] == '.')) {
        return false;
    }
    for (int64_t index = 0; index < prefix.length; ++index) {
        unsigned char byte = (unsigned char)prefix.data[index];
        bool valid = (byte >= 'a' && byte <= 'z') || (byte >= 'A' && byte <= 'Z') ||
            (byte >= '0' && byte <= '9') || byte == '.' || byte == '_' || byte == '-';
        if (!valid) return false;
    }
    return true;
}
#endif

REML_WEAK void* reml_std_io_fs_temp_dir(reml_string_t prefix) {
    if (reml_io_fixture_active()) {
        return reml_io_error_result("io.unsupported_platform", "temp_dir is unavailable in the I/O fixture");
    }
#if defined(__APPLE__)
    if (!reml_io_valid_temp_prefix(prefix)) {
        return reml_io_error_result("io.invalid_input", "temp_dir prefix is invalid");
    }
    const char* temporary_root = getenv("TMPDIR");
    if (temporary_root == NULL || temporary_root[0] == '\0') temporary_root = "/tmp";
    size_t root_length = strlen(temporary_root);
    bool separator = root_length > 0U && temporary_root[root_length - 1U] != '/';
    size_t prefix_length = (size_t)prefix.length;
    if (root_length > SIZE_MAX - prefix_length - 8U) {
        return reml_io_error_result("io.out_of_memory", "temp_dir path is too large");
    }
    size_t template_length = root_length + (separator ? 1U : 0U) + prefix_length + 6U;
    char* path_template = (char*)malloc(template_length + 1U);
    if (path_template == NULL) {
        return reml_io_error_result("io.out_of_memory", "temp_dir allocation failed");
    }
    memcpy(path_template, temporary_root, root_length);
    size_t offset = root_length;
    if (separator) path_template[offset++] = '/';
    memcpy(path_template + offset, prefix.data, prefix_length);
    offset += prefix_length;
    memcpy(path_template + offset, "XXXXXX", 7U);
    if (mkdtemp(path_template) == NULL) {
        free(path_template);
        return reml_io_error_result(reml_io_errno_code(), "temp_dir creation failed");
    }
    if (chmod(path_template, 0700) != 0) {
        int saved_errno = errno;
        (void)rmdir(path_template);
        free(path_template);
        errno = saved_errno;
        return reml_io_error_result(reml_io_errno_code(), "temp_dir mode setup failed");
    }
    reml_io_temp_dir_token_t* token =
        (reml_io_temp_dir_token_t*)malloc(sizeof(*token));
    if (token == NULL) {
        (void)rmdir(path_template);
        free(path_template);
        return reml_io_error_result("io.out_of_memory", "temp_dir token allocation failed");
    }
    token->path = path_template;
    char* owned_path = (char*)mem_alloc(template_length + 1U);
    memcpy(owned_path, path_template, template_length + 1U);
    reml_string_register_owned_data(owned_path);
    void* path_value = reml_path_box_native((reml_string_t){owned_path, (int64_t)template_length});
    void* fields[1] = {path_value};
    void* temp_dir = reml_record_from(1, fields);
    static const char schema[] = "path";
    reml_source_metadata_register_record(temp_dir, schema, (int64_t)(sizeof(schema) - 1));
    dec_ref(path_value);
    if (!reml_object_register_finalizer(path_value, token, reml_io_temp_dir_finalize)) {
        (void)reml_io_temp_dir_finalize(token);
        dec_ref(temp_dir);
        return reml_io_error_result("io.out_of_memory", "temp_dir finalizer registration failed");
    }
    return reml_result_ok_payload(temp_dir);
#else
    (void)prefix;
    return reml_io_error_result("io.unsupported_platform", "temp_dir provider is not audited on this target");
#endif
}

static void* reml_io_record_field_owned(void* value, int64_t expected_fields, int64_t index) {
    if (value == NULL || reml_get_type_tag(value) != REML_TAG_RECORD) {
        return NULL;
    }
    reml_record_t* record = (reml_record_t*)value;
    if (record->field_count != expected_fields || record->values == NULL) {
        return NULL;
    }
    void* field = record->values[index];
    inc_ref(field);
    return field;
}

REML_WEAK void* reml_std_io_metadata_size(void* metadata) {
    return reml_io_record_field_owned(metadata, 4, 0);
}

REML_WEAK void* reml_std_io_metadata_permissions(void* metadata) {
    return reml_io_record_field_owned(metadata, 4, 3);
}

REML_WEAK void* reml_std_io_permissions_unix_mode(void* permissions) {
    return reml_io_record_field_owned(permissions, 2, 0);
}

REML_WEAK void* reml_std_io_permissions_windows_attributes(void* permissions) {
    return reml_io_record_field_owned(permissions, 2, 1);
}

REML_WEAK void* reml_std_io_buffered(void* reader, int64_t capacity) {
    static const int64_t min_capacity = 4 * 1024;
    static const int64_t max_capacity = 1024 * 1024;
    void* capacity_value = NULL;
    void* fields[2];
    void* buffered_reader = NULL;

    if (reader == NULL) {
        return reml_io_error_result("io.invalid_input", "buffered expects a reader");
    }
    if (capacity < 0) {
        return reml_io_error_result(
            "io.invalid_input", "buffered capacity must be between 0 and 1048576");
    }
    if (capacity > max_capacity) {
        return reml_io_error_result(
            "io.limit_exceeded", "buffered capacity exceeds 1048576");
    }

    capacity_value = reml_box_i64(capacity < min_capacity ? min_capacity : capacity);
    fields[0] = reader;
    fields[1] = capacity_value;
    buffered_reader = reml_record_from(2, fields);
    static const char schema[] = "reader" "\x1f" "capacity";
    reml_source_metadata_register_record(
        buffered_reader, schema, (int64_t)(sizeof(schema) - 1));
    dec_ref(capacity_value);
    return reml_result_ok_payload(buffered_reader);
}

static void* reml_io_buffered_with_reader(void* reader, int64_t capacity, void* callback, bool typed) {
    void* capacity_value = reml_box_i64(capacity < 4096 ? 4096 : capacity);
    void* fields[] = {reader, capacity_value, callback, NULL};
    void* result = reml_record_from(typed ? 4 : 3, fields);
    dec_ref(capacity_value);
    return reml_result_ok_payload(result);
}

// 元の C ABI は既存の成果物で使用される。
void* reml_std_io_buffered_with_reader_v1(void* reader, int64_t capacity, void* callback) {
    if (callback == NULL || reml_get_type_tag(callback) != REML_TAG_CLOSURE || capacity < 0) {
        return reml_io_error_result("io.invalid_input", "buffered expects a Reader callback and nonnegative capacity");
    }
    if (capacity > 1024 * 1024) {
        return reml_io_error_result("io.limit_exceeded", "buffered capacity exceeds 1048576");
    }
    return reml_io_buffered_with_reader(reader, capacity, callback, false);
}

static void* reml_effect_io_error(
    const char* operation, const char* code, const char* message, void* path, const char* capability
);

static void* reml_io_buffered_checked(void* reader, int64_t capacity, void* callback, bool typed) {
    const char* code = "io.invalid_input";
    const char* message;
    if (capacity < 0) {
        message = "buffered capacity must be nonnegative";
    } else if (capacity > 1024 * 1024) {
        code = "io.limit_exceeded";
        message = "buffered capacity exceeds 1048576";
    } else if (callback == NULL || reml_get_type_tag(callback) != REML_TAG_CLOSURE) {
        message = "buffered expects a Reader callback";
    } else {
        return reml_io_buffered_with_reader(reader, capacity, callback, typed);
    }
    void* error = reml_effect_io_error("buffered", code, message, NULL, NULL);
    void* fields[] = {reml_ctor_payload_Err(error), reader};
    void* failure = reml_record_from(2, fields);
    static const char schema[] = "cause" "\x1f" "reader";
    reml_source_metadata_register_record(failure, schema, (int64_t)(sizeof(schema) - 1));
    dec_ref(error);
    return reml_result_err_payload(failure);
}

REML_WEAK void* reml_std_io_buffered_with_reader_v2(void* reader, int64_t capacity, void* callback) {
    return reml_io_buffered_checked(reader, capacity, callback, false);
}

#if defined(REML_RUNTIME_RUST_EMBEDDED)
void* reml_std_io_buffered_with_reader_v3(void* reader, int64_t capacity, void* callback) {
    return reml_io_buffered_checked(reader, capacity, callback, true);
}
#endif

static reml_io_file_t* reml_io_file_payload(void* owner, reml_io_file_t* borrowed) {
    if (owner == NULL || reml_get_type_tag(owner) != REML_TAG_FOREIGN_OWNER) {
        return NULL;
    }
    reml_foreign_owner_t* resource = (reml_foreign_owner_t*)owner;
    if (resource->release == reml_io_owned_file_release && resource->payload != NULL) {
        return ((reml_io_owned_file_t*)resource->payload)->file;
    }
    if (resource->release == reml_effect_io_release && resource->payload != NULL) {
        return ((reml_io_effect_handle_t*)resource->payload)->file;
    }
    if ((resource->release != reml_io_file_release && resource->release != reml_io_stdio_release)
        || resource->payload == NULL) {
        return NULL;
    }
    *borrowed = (reml_io_file_t){.native = (FILE*)resource->payload};
    return borrowed;
}

/* Validates the canonical nullary ADT. */
static bool reml_io_option_enum(void* value, int32_t maximum, int64_t* result) {
    if (value == NULL) return false;
    if (reml_get_type_tag(value) != REML_TAG_ADT || reml_adt_payload(value) != NULL) {
        return false;
    }
    for (int32_t tag = 0; tag <= maximum; ++tag) {
        if (reml_is_ctor_tag(value, tag)) {
            *result = tag;
            return true;
        }
    }
    return false;
}

typedef struct {
    size_t buffer_size;
    int64_t bom_handling;
    int64_t invalid_sequence;
    size_t max_output_bytes;
} reml_io_decode_settings_t;

static bool reml_io_decode_options(void* options, reml_io_decode_settings_t* settings) {
    if (options == NULL || reml_get_type_tag(options) != REML_TAG_RECORD) {
        return false;
    }
    reml_record_t* record = (reml_record_t*)options;
    if (record->field_count != 4 || record->values == NULL ||
        record->values[0] == NULL || record->values[1] == NULL ||
        record->values[2] == NULL) {
        return false;
    }
    if (reml_get_type_tag(record->values[0]) != REML_TAG_INT ||
        !reml_io_option_enum(record->values[1], 2, &settings->bom_handling) ||
        !reml_io_option_enum(record->values[2], 1, &settings->invalid_sequence)) {
        return false;
    }
    int64_t buffer_size = reml_unbox_i64(record->values[0]);
    if (buffer_size < 0 || buffer_size > 1024 * 1024) {
        return false;
    }
    uint64_t limit = INT64_MAX;
    if (record->values[3] != NULL) {
        if (reml_get_type_tag(record->values[3]) != REML_TAG_INT) {
            return false;
        }
        uint64_t requested = (uint64_t)reml_unbox_i64(record->values[3]);
        if (requested < limit) {
            limit = requested;
        }
    }
    settings->buffer_size = buffer_size < 256 ? 256U : (size_t)buffer_size;
    settings->max_output_bytes = limit < SIZE_MAX ? (size_t)limit : SIZE_MAX - 1U;
    return true;
}

static bool reml_io_encode_options(
    void* options,
    int64_t* buffer_size,
    bool* include_bom
) {
    if (options == NULL || reml_get_type_tag(options) != REML_TAG_RECORD) {
        return false;
    }
    reml_record_t* record = (reml_record_t*)options;
    if (record->field_count != 2 || record->values == NULL ||
        record->values[0] == NULL || record->values[1] == NULL) {
        return false;
    }
    if (reml_get_type_tag(record->values[0]) != REML_TAG_INT ||
        reml_get_type_tag(record->values[1]) != REML_TAG_BOOL) {
        return false;
    }
    *buffer_size = reml_unbox_i64(record->values[0]);
    *include_bom = reml_unbox_bool(record->values[1]) != 0;
    return *buffer_size >= 0 && *buffer_size <= 1024 * 1024;
}

typedef enum {
    REML_UTF8_VALID, REML_UTF8_INVALID, REML_UTF8_INCOMPLETE,
} reml_utf8_sequence_t;

/* On failure width is the length of the maximal subpart, including an incomplete suffix. */
static reml_utf8_sequence_t reml_io_utf8_sequence(
    const unsigned char* bytes,
    size_t length,
    size_t offset,
    size_t* width
) {
    unsigned char first = bytes[offset];
    *width = 1U;
    if (first < 0x80U) {
        return REML_UTF8_VALID;
    }
    size_t expected;
    if (first >= 0xc2U && first <= 0xdfU) {
        expected = 2U;
    } else if (first >= 0xe0U && first <= 0xefU) {
        expected = 3U;
    } else if (first >= 0xf0U && first <= 0xf4U) {
        expected = 4U;
    } else {
        return REML_UTF8_INVALID;
    }
    if (length - offset < 2U) {
        return REML_UTF8_INCOMPLETE;
    }
    unsigned char second = bytes[offset + 1U];
    if ((second & 0xc0U) != 0x80U ||
        (first == 0xe0U && second < 0xa0U) || (first == 0xedU && second >= 0xa0U) ||
        (first == 0xf0U && second < 0x90U) || (first == 0xf4U && second >= 0x90U)) {
        return REML_UTF8_INVALID;
    }
    *width = 2U;
    while (*width < expected && *width < length - offset &&
            (bytes[offset + *width] & 0xc0U) == 0x80U) {
        *width += 1U;
    }
    if (*width == expected) {
        return REML_UTF8_VALID;
    }
    return *width == length - offset ? REML_UTF8_INCOMPLETE : REML_UTF8_INVALID;
}

static void* reml_io_box_owned_bytes(char* data, size_t length) {
    reml_string_t text = {data, (int64_t)length};
    reml_string_register_owned_data(data);
    return reml_box_string(text);
}

static void* reml_io_bytes_view(void* value, reml_string_t* bytes, char** storage) {
    if (value != NULL && reml_get_type_tag(value) == REML_TAG_STRING) {
        *bytes = reml_unbox_string(value);
        if (bytes->length >= 0 && (uint64_t)bytes->length <= SIZE_MAX &&
            (bytes->length == 0 || bytes->data != NULL)) {
            return NULL;
        }
    } else if (value != NULL && reml_get_type_tag(value) == REML_TAG_ARRAY) {
        const reml_array_t* array = value;
        if (array->len >= 0 && (uint64_t)array->len < SIZE_MAX &&
            (array->len == 0 || array->items != NULL)) {
            char* copy = mem_alloc((size_t)array->len + 1U);
            if (copy == NULL) {
                return reml_io_error_result("io.out_of_memory", "Bytes allocation failed");
            }
            for (int64_t index = 0; index < array->len; ++index) {
                void* item = array->items[index];
                int64_t byte = item != NULL && reml_get_type_tag(item) == REML_TAG_INT
                    ? reml_unbox_i64(item) : -1;
                if (byte < 0 || byte > 255) {
                    mem_free(copy);
                    return reml_io_error_result("io.invalid_input", "invalid value in Bytes");
                }
                copy[index] = (char)(unsigned char)byte;
            }
            copy[array->len] = '\0';
            *storage = copy;
            *bytes = (reml_string_t){copy, array->len};
            return NULL;
        }
    }
    return reml_io_error_result("io.invalid_input", "expected valid Bytes");
}

typedef enum {
    REML_IO_BOUNDED_OK = 0,
    REML_IO_BOUNDED_READ_ERROR,
    REML_IO_BOUNDED_LIMIT_EXCEEDED,
    REML_IO_BOUNDED_OUT_OF_MEMORY,
} reml_io_bounded_read_status_t;

static reml_io_bounded_read_status_t reml_io_read_bounded(
    reml_io_file_t* input,
    uint64_t limit,
    char** output,
    size_t* output_length
) {
    if (input == NULL || output == NULL || output_length == NULL) {
        return REML_IO_BOUNDED_READ_ERROR;
    }
    uint64_t storage_limit = SIZE_MAX - 1U < (uint64_t)INT64_MAX
        ? SIZE_MAX - 1U : (uint64_t)INT64_MAX;
    size_t ceiling = (size_t)(limit < storage_limit ? limit : storage_limit);
    char chunk[4096];
    size_t capacity = ceiling < sizeof(chunk) ? ceiling : sizeof(chunk);
    char* bytes = (char*)mem_alloc(capacity + 1U);
    if (bytes == NULL) {
        return REML_IO_BOUNDED_OUT_OF_MEMORY;
    }
    size_t length = 0;
    for (;;) {
        size_t remaining = ceiling - length;
        size_t requested = remaining < sizeof(chunk) ? remaining + 1U : sizeof(chunk);
        size_t count = reml_io_file_read(chunk, requested, input);
        if (reml_io_file_error(input)) {
            int saved = errno;
            reml_io_file_clearerr(input);
            mem_free(bytes);
            errno = saved;
            return REML_IO_BOUNDED_READ_ERROR;
        }
        if (count > remaining) {
            mem_free(bytes);
            return limit > storage_limit
                ? REML_IO_BOUNDED_OUT_OF_MEMORY : REML_IO_BOUNDED_LIMIT_EXCEEDED;
        }
        size_t required = length + count;
        if (required > capacity) {
            size_t next_capacity = capacity;
            while (next_capacity < required) {
                next_capacity = next_capacity > ceiling / 2U ? ceiling : next_capacity * 2U;
            }
            char* grown = (char*)mem_alloc(next_capacity + 1U);
            if (grown == NULL) {
                mem_free(bytes);
                return REML_IO_BOUNDED_OUT_OF_MEMORY;
            }
            memcpy(grown, bytes, length);
            mem_free(bytes);
            bytes = grown;
            capacity = next_capacity;
        }
        memcpy(bytes + length, chunk, count);
        length = required;
        if (count == 0U || reml_io_file_eof(input)) break;
    }
    bytes[length] = '\0';
    *output = bytes;
    *output_length = length;
    return REML_IO_BOUNDED_OK;
}

static const char* reml_io_bounded_error_code(reml_io_bounded_read_status_t status) {
    switch (status) {
        case REML_IO_BOUNDED_LIMIT_EXCEEDED:
            return "io.limit_exceeded";
        case REML_IO_BOUNDED_OUT_OF_MEMORY:
            return "io.out_of_memory";
        case REML_IO_BOUNDED_READ_ERROR:
        default:
            return reml_io_errno_code();
    }
}

REML_WEAK void* reml_std_io_read_bytes(void* path_value, int64_t limit) {
    char path[1024];
    if (!reml_path_has_native_style(path_value)) {
        return reml_io_file_error_result("io.invalid_input", "Read", path_value, "path style does not match the host");
    }
    if (limit < 0 || !reml_io_path_value(path_value, path, sizeof(path))) {
        return reml_io_file_error_result("io.invalid_input", "Read", path_value, "read_bytes path or limit is invalid");
    }
#if defined(__APPLE__) || (defined(__linux__) && defined(__aarch64__) && defined(__GLIBC__))
    if (!reml_io_fixture_active()) {
        struct stat info;
        if (stat(path, &info) != 0) {
            return reml_io_file_errno_error("OpenRead", path_value, "read_bytes stat failed");
        }
        if (!S_ISREG(info.st_mode)) {
            return reml_io_file_error_result("io.invalid_input", "Read", path_value, "read_bytes requires a regular file");
        }
        if (info.st_size < 0 || (uint64_t)info.st_size > (uint64_t)limit) {
            return reml_io_file_error_result("io.limit_exceeded", "Read", path_value, "read_bytes file exceeds limit");
        }
    }
    reml_io_file_t* input = reml_io_file_open(path, "rb");
    if (input == NULL) {
        return reml_io_file_errno_error("OpenRead", path_value, "read_bytes open failed");
    }
    char* bytes = NULL;
    size_t length = 0;
    reml_io_bounded_read_status_t status =
        reml_io_read_bounded(input, limit, &bytes, &length);
    int read_errno = errno;
    int close_status = reml_io_file_close(input);
    if (status != REML_IO_BOUNDED_OK) {
        errno = read_errno;
        return reml_io_file_error_result(reml_io_bounded_error_code(status), "Read", path_value, "read_bytes failed");
    }
    if (close_status != 0) {
        mem_free(bytes);
        return reml_io_file_errno_error("Close", path_value, "read_bytes close failed");
    }
    return reml_result_ok_payload(reml_io_box_owned_bytes(bytes, length));
#else
    (void)path;
    return reml_io_file_error_result("io.unsupported_platform", "OpenRead", path_value,
        "read_bytes provider is not audited on this target");
#endif
}

REML_WEAK void* reml_std_io_read_stdin(int64_t limit) {
    if (limit < 0) {
        return reml_io_error_result("io.invalid_input", "read_stdin limit is invalid");
    }
    char* bytes = NULL;
    size_t length = 0;
    reml_io_file_t input = {.native = stdin};
    reml_io_bounded_read_status_t status =
        reml_io_read_bounded(&input, limit, &bytes, &length);
    if (status != REML_IO_BOUNDED_OK) {
        return reml_io_error_result(reml_io_bounded_error_code(status), "read_stdin failed");
    }
    return reml_result_ok_payload(reml_io_box_owned_bytes(bytes, length));
}

/* 標準入力の一括読み取りと同じ FILE バッファを使う。 */
int reml_io_read_stdin_byte(void) {
    for (;;) {
        int byte = fgetc(stdin);
        if (byte != EOF) return byte;
        if (!ferror(stdin)) return -1;
        int interrupted = errno == EINTR;
        clearerr(stdin);
        if (!interrupted) return -2;
    }
}

void* reml_io_stdin_error(const char* code, const char* message, const char* operation) {
    return reml_io_error_result_with_operation(code, reml_static_string(message), operation);
}

typedef enum {
    REML_DECODE_OK,
    REML_DECODE_READ_ERROR,
    REML_DECODE_OUTPUT_LIMIT,
    REML_DECODE_OUT_OF_MEMORY,
    REML_DECODE_MISSING_BOM,
    REML_DECODE_INVALID_UTF8,
} reml_io_decode_status_t;

typedef struct {
    char* data;
    size_t length;
    size_t capacity;
    uint64_t invalid_offset;
} reml_io_decoded_text_t;

static reml_io_decode_status_t reml_io_append_decoded(
    reml_io_decoded_text_t* text, const unsigned char* data, size_t length, size_t limit
) {
    if (length > limit - text->length) {
        return REML_DECODE_OUTPUT_LIMIT;
    }
    size_t required = text->length + length;
    if (text->data == NULL || required > text->capacity) {
        size_t capacity = text->capacity == 0 ? (limit < 256U ? limit : 256U) : text->capacity;
        while (capacity < required) {
            capacity = capacity > limit / 2U ? limit : capacity * 2U;
        }
        char* grown = (char*)mem_alloc(capacity + 1U);
        if (grown == NULL) {
            return REML_DECODE_OUT_OF_MEMORY;
        }
        if (text->data != NULL) {
            memcpy(grown, text->data, text->length);
            mem_free(text->data);
        }
        text->data = grown;
        text->capacity = capacity;
    }
    if (length != 0U) {
        memcpy(text->data + text->length, data, length);
    }
    text->length = required;
    return REML_DECODE_OK;
}

static reml_io_decode_status_t reml_io_decode_text(
    reml_io_file_t* file, const char* bytes, size_t byte_count, reml_io_decode_settings_t settings,
    reml_io_decoded_text_t* text
) {
    static const unsigned char bom[] = {0xefU, 0xbbU, 0xbfU};
    static const unsigned char replacement[] = {0xefU, 0xbfU, 0xbdU};
    unsigned char* buffer = (unsigned char*)mem_alloc(settings.buffer_size + 3U);
    if (buffer == NULL) {
        return REML_DECODE_OUT_OF_MEMORY;
    }
    size_t pending = 0;
    uint64_t total_read = 0;
    bool bom_checked = settings.bom_handling == 2;
    reml_io_decode_status_t status = REML_DECODE_OK;
    for (;;) {
        size_t count;
        bool eof;
        if (file != NULL) {
            count = reml_io_file_read(buffer + pending, settings.buffer_size, file);
            if (reml_io_file_error(file)) {
                int saved_errno = errno;
                reml_io_file_clearerr(file);
                mem_free(buffer);
                errno = saved_errno;
                return REML_DECODE_READ_ERROR;
            }
            eof = reml_io_file_eof(file);
        } else {
            size_t remaining = byte_count - (size_t)total_read;
            count = remaining < settings.buffer_size ? remaining : settings.buffer_size;
            memcpy(buffer + pending, bytes + (size_t)total_read, count);
            eof = count == remaining;
        }
        total_read += count;
        size_t length = pending + count;
        uint64_t base = total_read - length;
        size_t offset = 0;
        if (!bom_checked) {
            if (length < sizeof(bom) && !eof) {
                pending = length;
                continue;
            }
            bool has_bom = length >= sizeof(bom) && memcmp(buffer, bom, sizeof(bom)) == 0;
            if (settings.bom_handling == 1 && !has_bom) {
                status = REML_DECODE_MISSING_BOM;
                break;
            }
            offset = has_bom ? sizeof(bom) : 0U;
            bom_checked = true;
        }
        size_t run_start = offset;
        while (offset < length) {
            size_t width;
            reml_utf8_sequence_t sequence = reml_io_utf8_sequence(buffer, length, offset, &width);
            if (sequence == REML_UTF8_VALID) {
                offset += width;
                continue;
            }
            status = reml_io_append_decoded(
                text, buffer + run_start, offset - run_start, settings.max_output_bytes);
            if (status != REML_DECODE_OK) {
                break;
            }
            run_start = offset;
            if (sequence == REML_UTF8_INCOMPLETE && !eof) {
                break;
            }
            if (settings.invalid_sequence == 0) {
                text->invalid_offset = base + offset;
                status = REML_DECODE_INVALID_UTF8;
                break;
            }
            status = reml_io_append_decoded(
                text, replacement, sizeof(replacement), settings.max_output_bytes);
            if (status != REML_DECODE_OK) {
                break;
            }
            offset += width;
            run_start = offset;
        }
        if (status != REML_DECODE_OK) {
            break;
        }
        status = reml_io_append_decoded(
            text, buffer + run_start, offset - run_start, settings.max_output_bytes);
        if (status != REML_DECODE_OK || eof) {
            break;
        }
        pending = length - offset;
        memmove(buffer, buffer + offset, pending);
    }
    mem_free(buffer);
    if (status == REML_DECODE_OK) {
        text->data[text->length] = 0;
    }
    return status;
}

REML_WEAK void* reml_std_io_read_text(void* path_value, uint64_t max_input_bytes, void* options) {
    reml_io_decode_settings_t settings;
    char path[1024];
    if (!reml_path_has_native_style(path_value)) {
        return reml_io_file_error_result("io.invalid_input", "ReadText", path_value, "path style does not match the host");
    }
    if (!reml_io_path_value(path_value, path, sizeof(path)) ||
        !reml_io_decode_options(options, &settings)) {
        return reml_io_file_error_result("io.invalid_input", "ReadText", path_value, "read_text arguments are invalid");
    }
#if defined(__APPLE__)
    static const char input_limit_message[] = "read_text input exceeds max_input_bytes";
    if (!reml_io_fixture_active()) {
        struct stat info;
        if (stat(path, &info) != 0) {
            return reml_io_file_error_result(reml_io_errno_code(), "OpenRead", path_value, "read_text stat failed");
        }
        if (!S_ISREG(info.st_mode)) {
            return reml_io_file_error_result("io.invalid_input", "ReadText", path_value, "read_text requires a regular file");
        }
        if (info.st_size < 0 || (uint64_t)info.st_size > max_input_bytes) {
            return reml_io_file_error_result("io.limit_exceeded", "ReadText", path_value, input_limit_message);
        }
    }
    reml_io_file_t* input = reml_io_file_open(path, "rb");
    if (input == NULL) {
        return reml_io_file_error_result(reml_io_errno_code(), "OpenRead", path_value, "read_text open failed");
    }
    char* bytes = NULL;
    size_t byte_count = 0;
    reml_io_bounded_read_status_t read_status =
        reml_io_read_bounded(input, max_input_bytes, &bytes, &byte_count);
    int read_errno = errno;
    int close_status = reml_io_file_close(input);
    int close_errno = errno;
    if (read_status != REML_IO_BOUNDED_OK) {
        errno = read_errno;
        if (read_status == REML_IO_BOUNDED_READ_ERROR) {
            return reml_io_file_errno_error("Read", path_value, "read_text read failed");
        }
        const char* message = read_status == REML_IO_BOUNDED_LIMIT_EXCEEDED ? input_limit_message : "read_text allocation failed";
        return reml_io_file_error_result(reml_io_bounded_error_code(read_status), "ReadText", path_value, message);
    }
    reml_io_decoded_text_t text = {0};
    reml_io_decode_status_t status = reml_io_decode_text(NULL, bytes, byte_count, settings, &text);
    mem_free(bytes);
    if (status == REML_DECODE_OK && close_status == 0) {
        return reml_result_ok_payload(reml_io_box_owned_bytes(text.data, text.length));
    }
    mem_free(text.data);
    switch (status) {
        case REML_DECODE_OK:
            errno = close_errno;
            return reml_io_file_error_result(reml_io_errno_code(), "Close", path_value, "read_text close failed");
        case REML_DECODE_MISSING_BOM:
            return reml_io_file_error_result("io.invalid_input", "ReadText", path_value, "read_text requires a UTF-8 BOM");
        case REML_DECODE_INVALID_UTF8: {
            char offset[21];
            snprintf(offset, sizeof(offset), "%llu", (unsigned long long)text.invalid_offset);
            reml_string_t message = reml_str_concat(
                reml_static_string("read_text found invalid UTF-8 at byte "), reml_static_string(offset));
            return reml_io_error_result_with_detail("io.invalid_input", message, "ReadText", path_value, NULL);
        }
        case REML_DECODE_OUTPUT_LIMIT:
            return reml_io_file_error_result("io.limit_exceeded", "ReadText", path_value, "read_text decoded output exceeds max_output_bytes");
        case REML_DECODE_OUT_OF_MEMORY:
            return reml_io_file_error_result("io.out_of_memory", "ReadText", path_value, "read_text allocation failed");
        case REML_DECODE_READ_ERROR:
        default:
            errno = read_errno;
            return reml_io_file_error_result(reml_io_errno_code(), "Read", path_value, "read_text failed");
    }
#else
    (void)path;
    (void)max_input_bytes;
    return reml_io_file_error_result("io.unsupported_platform", "ReadText", path_value, "read_text provider is not audited on this target");
#endif
}

/* ABI for dynamic resources implementing the public trait. Borrows input owners for the duration of the call. */
void* reml_std_io_reader_read_v1(void* reader, void* buffer) {
    if (buffer == NULL) {
        return reml_io_error_result("io.invalid_input", "read expects an active Reader and mutable Bytes");
    }
    reml_string_t previous = {0};
    reml_array_t* array = NULL;
    int64_t length;
    if (reml_get_type_tag(buffer) == REML_TAG_STRING) {
        previous = reml_unbox_string(buffer);
        length = previous.length;
        if (length > 0 && previous.data == NULL) {
            return reml_io_error_result("io.invalid_input", "read received invalid Bytes");
        }
    } else if (reml_get_type_tag(buffer) == REML_TAG_ARRAY) {
        array = buffer;
        length = array->len;
        if (length > 0 && array->items == NULL) {
            return reml_io_error_result("io.invalid_input", "read received invalid Bytes");
        }
    } else {
        return reml_io_error_result("io.invalid_input", "read expects mutable Bytes");
    }
    if (length < 0 || (uint64_t)length >= SIZE_MAX) {
        return reml_io_error_result("io.invalid_input", "read received invalid Bytes");
    }
    char* bytes = mem_alloc((size_t)length + 1U);
    reml_effect_defer_t release;
    reml_effect_defer_push(&release, mem_free, bytes);
    size_t count = 0;
    void* failure = reml_io_read_chunk_v1(reader, bytes, (size_t)length, &count);
    reml_effect_defer_pop(&release);
    if (failure != NULL || count == 0) {
        mem_free(bytes);
        return failure != NULL ? failure : reml_result_ok_payload(reml_box_i64(0));
    }
    if (array != NULL) {
        for (size_t index = 0; index < count; ++index) {
            void* old = array->items[index];
            array->items[index] = reml_box_i64((unsigned char)bytes[index]);
            dec_ref(old);
        }
        mem_free(bytes);
    } else {
        memcpy(bytes + count, previous.data + count, (size_t)length - count);
        bytes[length] = '\0';
        reml_string_register_owned_data(bytes);
        *(reml_string_t*)buffer = (reml_string_t){bytes, length};
        reml_string_release(previous);
    }
    return reml_result_ok_payload(reml_box_i64((int64_t)count));
}

#if defined(REML_RUNTIME_RUST_EMBEDDED)
/* Discard partial I/O on failure and keep the write loan across effects. */
void* reml_std_io_reader_read_buffer_v2(void* reader, void* buffer) {
    void* loan = reml_buffer_borrow_mut_v1(buffer);
    if (loan == NULL) {
        return reml_io_error_result("io.invalid_input", "read requires an available Buffer<u8>");
    }
    reml_effect_defer_t release_loan;
    reml_effect_defer_push(&release_loan, dec_ref, loan);
    size_t length = 0;
    void* failure = NULL;
    size_t count = 0;
    uint64_t before = reml_panic_generation();
    if (!reml_buffer_len_v1(loan, &length) || length > INT64_MAX) {
        failure = reml_io_error_result("io.invalid_input", "read received an invalid buffer length");
    } else if (length == 0) {
        failure = reml_io_read_chunk_v1(reader, NULL, 0, &count);
    } else {
        char* bytes = malloc(length);
        if (bytes == NULL) {
            failure = reml_io_error_result("io.out_of_memory", "read could not allocate its scratch space");
        } else {
            reml_effect_defer_t release_bytes;
            reml_effect_defer_push(&release_bytes, free, bytes);
            failure = reml_io_read_chunk_v1(reader, bytes, length, &count);
            if (failure == NULL && reml_panic_generation() == before &&
                (count > length || !reml_buffer_write_bytes_v1(loan, (const uint8_t*)bytes, count))) {
                failure = reml_io_error_result("io.invalid_input", "read could not commit the byte prefix");
            }
            reml_effect_defer_pop(&release_bytes);
            free(bytes);
        }
    }
    reml_effect_defer_pop(&release_loan);
    dec_ref(loan);
    if (reml_panic_generation() != before) {
        dec_ref(failure);
        return NULL;
    }
    return failure == NULL ? reml_result_ok_payload(reml_box_i64((int64_t)count)) : failure;
}

void* reml_std_io_file_reader_read_buffer_v2(void* reader, void* buffer) {
    return reml_std_io_reader_read_buffer_v2(reader, buffer);
}

void* reml_closure__reml_std_io_reader_read_buffer_v2(void* env, int64_t argc, void** argv) {
    (void)env;
    return argc == 2 && argv != NULL
        ? reml_std_io_reader_read_buffer_v2(argv[0], argv[1])
        : reml_io_error_result("io.invalid_input", "Reader.read callback arguments are invalid");
}

void* reml_closure__reml_std_io_file_reader_read_buffer_v2(void* env, int64_t argc, void** argv) {
    return reml_closure__reml_std_io_reader_read_buffer_v2(env, argc, argv);
}
#endif

/* Takes ownership of the read buffer. The prefix may contain arbitrary bytes. */
static void* reml_io_read_exact_eof(
    int64_t requested, char* bytes, size_t length, const char* message, void* path
) {
    bytes[length] = '\0';
    void* fields[] = {reml_io_box_owned_bytes(bytes, length), reml_box_i64(requested)};
    void* detail = reml_record_from(2, fields);
    static const char schema[] = "partial" "\x1f" "requested";
    reml_source_metadata_register_record(detail, schema, (int64_t)(sizeof(schema) - 1));
    dec_ref(fields[0]);
    dec_ref(fields[1]);
    void* error = reml_io_error_result_with_detail(
        "io.unexpected_eof", reml_static_string(message), "ReadExact", path, detail);
    dec_ref(detail);
    return error;
}

void* reml_std_io_reader_read_exact_v1(void* reader, int64_t size) {
    reml_io_effect_scope_t* scope = reml_io_effect_scope(reader);
    if (scope != NULL) {
        return scope->handle == NULL
            ? reml_io_error_result("io.closed", "I/O scope has ended")
            : reml_std_io_file_reader_read_exact_v1(scope->handle, size);
    }
    reml_io_file_t borrowed;
    reml_io_file_t* input = reml_io_file_payload(reader, &borrowed);
    if (input == NULL || size < 0 || (uint64_t)size >= SIZE_MAX) {
        return reml_io_error_result("io.invalid_input", "read_exact expects an active Reader and a nonnegative size");
    }
    char* bytes = (char*)mem_alloc((size_t)size + 1U);
    size_t offset = 0;
    const char* short_read_message = "read_exact could not fill the requested bytes";
    while (offset < (size_t)size) {
        size_t count = reml_io_file_read(bytes + offset, (size_t)size - offset, input);
        offset += count;
        if (count == 0) {
            if (!reml_io_file_error(input)) {
                return reml_io_read_exact_eof(size, bytes, offset, short_read_message, reml_io_resource_path(reader));
            }
            const char* code = reml_io_errno_code();
            mem_free(bytes);
            return reml_io_file_error_result(code, "Read", reml_io_resource_path(reader), short_read_message);
        }
    }
    bytes[offset] = '\0';
    return reml_result_ok_payload(reml_io_box_owned_bytes(bytes, offset));
}

void* reml_std_io_writer_write_v1(void* writer, void* buffer) {
    reml_io_effect_scope_t* scope = reml_io_effect_scope(writer);
    if (scope != NULL) {
        return scope->handle == NULL
            ? reml_io_error_result("io.closed", "I/O scope has ended")
            : reml_std_io_file_writer_write_v1(scope->handle, buffer);
    }
    if (reml_io_uses_effect(writer)) return reml_std_io_file_writer_write_v1(writer, buffer);
    reml_io_file_t borrowed;
    reml_io_file_t* output = reml_io_file_payload(writer, &borrowed);
    if (output == NULL) {
        return reml_io_error_result("io.invalid_input", "write expects an active Writer and Bytes");
    }
    reml_string_t bytes;
    char* storage = NULL;
    void* failure = reml_io_bytes_view(buffer, &bytes, &storage);
    if (failure != NULL) return failure;
    size_t count = bytes.length == 0 ? 0 : reml_io_write_stream(output, bytes.data, (size_t)bytes.length);
    bool stdio = reml_io_is_stdio(output);
    bool failed = (count == 0 || stdio) && bytes.length > 0 &&
        (reml_io_file_error(output) || output->failed);
    const char* code = failed ? reml_io_errno_code() : NULL;
    if (storage != NULL) mem_free(storage);
    if (failed) {
        if (stdio) reml_io_file_clearerr(output);
        return reml_io_file_error_result(code, stdio ? "write" : "Write", reml_io_resource_path(writer),
            "Writer write failed");
    }
    return reml_result_ok_payload(reml_box_i64((int64_t)count));
}

void* reml_std_io_writer_flush_v1(void* writer) {
    reml_io_effect_scope_t* scope = reml_io_effect_scope(writer);
    if (scope != NULL) {
        return scope->handle == NULL
            ? reml_io_error_result("io.closed", "I/O scope has ended")
            : reml_std_io_file_writer_flush_v1(scope->handle);
    }
    if (reml_io_uses_effect(writer)) return reml_std_io_file_writer_flush_v1(writer);
    reml_io_file_t borrowed;
    reml_io_file_t* output = reml_io_file_payload(writer, &borrowed);
    if (output == NULL) {
        return reml_io_error_result("io.invalid_input", "flush expects an active Writer");
    }
    if (reml_io_flush_stream(output) != 0) {
        const char* code = reml_io_errno_code();
        if (reml_io_is_stdio(output)) reml_io_file_clearerr(output);
        return reml_io_file_error_result(code, reml_io_is_stdio(output) ? "flush" : "Flush",
            reml_io_resource_path(writer), "Writer flush failed");
    }
    return reml_result_ok_payload(NULL);
}

static void* reml_io_writer_callback_result(void* result) {
    if (!reml_is_ctor_Err(result)) return result;
    const reml_record_t* error = reml_ctor_payload_Err(result);
    if (error == NULL || reml_get_type_tag((void*)error) != REML_TAG_RECORD ||
        error->field_count != 6 || error->values == NULL) {
        return result;
    }
    void** value = error->values;
    // Reml records use name order at the callback boundary.
    void* fields[] = {value[4], value[0], value[1], value[3], value[2], value[5]};
    void* converted = reml_result_err_payload(reml_record_from(6, fields));
    dec_ref(result);
    return converted;
}

void* reml_closure__reml_std_io_writer_write_v1(void* env, int64_t argc, void** argv) {
    (void)env;
    void* result = argc == 2 && argv != NULL
        ? reml_std_io_writer_write_v1(argv[0], argv[1])
        : reml_io_error_result("io.invalid_input", "Writer.write callback arguments are invalid");
    return reml_io_writer_callback_result(result);
}

void* reml_closure__reml_std_io_writer_flush_v1(void* env, int64_t argc, void** argv) {
    (void)env;
    void* result = argc == 1 && argv != NULL
        ? reml_std_io_writer_flush_v1(argv[0])
        : reml_io_error_result("io.invalid_input", "Writer.flush callback arguments are invalid");
    return reml_io_writer_callback_result(result);
}

static bool reml_io_has_effect_handler(const char* effect) {
    const reml_effect_frame_t* frame = reml_effect_stack_find(effect);
    return frame != NULL && frame->handler_ptr != NULL;
}

static void* reml_io_effect_native_result(void* result) {
    if (!reml_is_ctor_Err(result)) return result;
    /* The direct native ABI uses declaration order for IoError. */
    const reml_record_t* error = reml_ctor_payload_Err(result);
    if (error == NULL || reml_get_type_tag((void*)error) != REML_TAG_RECORD ||
        (error->field_count != 5 && error->field_count != 6) || error->values == NULL) {
        dec_ref(result);
        return reml_io_error_result("io.invalid_input", "Io handler returned an invalid IoError");
    }
    void** values = error->values;
    void* fields[] = {
        values[1], values[2], values[4], values[3], values[0],
        error->field_count == 6 ? values[5] : NULL,
    };
    void* converted = reml_result_err_payload(reml_record_from(6, fields));
    dec_ref(result);
    return converted;
}

/* When second is present, it is owned by this call. first is borrowed. */
static void* reml_io_file_effect(const char* effect, void* first, void* second, uint64_t launch) {
    void* payload = first;
    reml_effect_defer_t cleanup;
    if (second != NULL) {
        void* args[] = {first, second};
        payload = reml_tuple_from(2, args);
        dec_ref(second);
        reml_effect_defer_push(&cleanup, dec_ref, payload);
    }
    void* result = reml_io_has_effect_handler(effect)
        ? reml_perform_standard_io_v1(effect, payload, launch)
        : reml_std_io_effect_v1(effect, payload, launch);
    if (second != NULL) {
        reml_effect_defer_pop(&cleanup);
        dec_ref(payload);
    }
    return reml_io_effect_native_result(result);
}

static bool reml_io_effect_copy_bytes(void* value, char* bytes, size_t limit, size_t* count) {
    if (value != NULL && reml_get_type_tag(value) == REML_TAG_STRING) {
        reml_string_t data = reml_unbox_string(value);
        if (data.length < 0 || (uint64_t)data.length > limit ||
            (data.length > 0 && data.data == NULL)) return false;
        *count = (size_t)data.length;
        if (*count > 0) memcpy(bytes, data.data, *count);
        return true;
    }
#if defined(REML_RUNTIME_RUST_EMBEDDED)
    unsigned char* data = NULL;
    if (!reml_standard_io_unpack_bytes_v1(value, &data, count)) return false;
    bool valid = *count <= limit;
    if (valid && *count > 0) memcpy(bytes, data, *count);
    reml_standard_io_release_bytes_v1(data, *count);
    return valid;
#else
    return false;
#endif
}

/* File shares the standard implementation of the public Reader and Writer traits. Symbols distinguish typed witnesses. */
void* reml_std_io_file_reader_read_v1(void* reader, void* buffer) {
    return reml_std_io_reader_read_v1(reader, buffer);
}

void* reml_std_io_file_reader_read_exact_v1(void* reader, int64_t size) {
    reml_io_effect_handle_t* handle = reml_foreign_owner_payload_for(reader, (void*)reml_effect_io_release);
    if (handle == NULL) return reml_std_io_reader_read_exact_v1(reader, size);
    if (handle->file == NULL) return reml_io_error_result("io.closed", "File is closed");
    if (size < 0 || (uint64_t)size >= SIZE_MAX) {
        return reml_io_error_result("io.invalid_input", "read_exact requires a nonnegative size");
    }
    char* bytes = mem_alloc((size_t)size + 1U);
    reml_effect_defer_t cleanup;
    reml_effect_defer_push(&cleanup, mem_free, bytes);
    size_t offset = 0;
    void* failure = NULL;
    while (offset < (size_t)size) {
        size_t remaining = (size_t)size - offset;
        void* result = reml_io_file_effect(REML_STANDARD_IO_PREFIX "read", reader,
            reml_box_i64((int64_t)remaining), handle->launch);
        if (reml_is_ctor_Err(result)) {
            failure = result;
            break;
        }
        size_t count = 0;
        bool valid = reml_is_ctor_Ok(result) &&
            reml_io_effect_copy_bytes(reml_ctor_payload_Ok(result), bytes + offset, remaining, &count);
        dec_ref(result);
        if (!valid) {
            failure = reml_io_error_result("io.invalid_input", "Io.read returned an invalid Bytes length");
            break;
        }
        if (count == 0) break;
        offset += count;
    }
    reml_effect_defer_pop(&cleanup);
    if (failure != NULL) {
        mem_free(bytes);
        return failure;
    }
    if (offset < (size_t)size) {
        return reml_io_read_exact_eof(
            size, bytes, offset, "read_exact reached EOF before filling the requested bytes", handle->path_value);
    }
    bytes[offset] = '\0';
    return reml_result_ok_payload(reml_io_box_owned_bytes(bytes, offset));
}

void* reml_std_io_file_writer_write_v1(void* writer, void* buffer) {
    reml_io_effect_handle_t* handle = reml_foreign_owner_payload_for(writer, (void*)reml_effect_io_release);
    if (handle == NULL) return reml_std_io_writer_write_v1(writer, buffer);
    if (handle->file == NULL) return reml_io_error_result("io.closed", "File is closed");
    if (buffer == NULL) {
        return reml_io_error_result("io.invalid_input", "File.write expects Bytes");
    }
    void* value = buffer;
    size_t length = 0;
    if (reml_get_type_tag(buffer) == REML_TAG_STRING) {
        reml_string_t data = reml_unbox_string(buffer);
        if (data.length < 0 || (data.length > 0 && data.data == NULL) || (uint64_t)data.length > SIZE_MAX) {
            return reml_io_error_result("io.invalid_input", "File.write received invalid Bytes");
        }
        length = (size_t)data.length;
#if defined(REML_RUNTIME_RUST_EMBEDDED)
        const char* bytes = length == 0 ? "" : data.data;
        value = reml_standard_io_box_bytes_v1((const unsigned char*)bytes, length);
#else
        inc_ref(value);
#endif
    } else {
#if defined(REML_RUNTIME_RUST_EMBEDDED)
        unsigned char* data = NULL;
        if (!reml_standard_io_unpack_bytes_v1(buffer, &data, &length)) {
            return reml_io_error_result("io.invalid_input", "File.write expects Bytes");
        }
        reml_standard_io_release_bytes_v1(data, length);
        inc_ref(value);
#else
        return reml_io_error_result("io.invalid_input", "File.write expects Bytes");
#endif
    }
    void* result = reml_io_file_effect(REML_STANDARD_IO_PREFIX "write", writer, value, handle->launch);
    if (reml_is_ctor_Err(result)) return result;
    void* count = reml_is_ctor_Ok(result) ? reml_ctor_payload_Ok(result) : NULL;
    if (count == NULL || reml_get_type_tag(count) != REML_TAG_INT ||
        reml_unbox_i64(count) < 0 || (uint64_t)reml_unbox_i64(count) > length) {
        dec_ref(result);
        return reml_io_error_result("io.invalid_input", "Io.write returned an invalid byte count");
    }
    return result;
}

void* reml_std_io_file_writer_flush_v1(void* writer) {
    reml_io_effect_handle_t* handle = reml_foreign_owner_payload_for(writer, (void*)reml_effect_io_release);
    if (handle == NULL) return reml_std_io_writer_flush_v1(writer);
    if (handle->file == NULL) return reml_io_error_result("io.closed", "File is closed");
    return reml_io_file_effect(REML_STANDARD_IO_PREFIX "flush", writer, NULL, handle->launch);
}

/*
 * Adapts the standard File trait implementation to the hidden callback ABI for generic streams.
 * Uses the same `(env, argc, argv)` shape as a Reml function wrapper so caller-defined implementations
 * use the same closure dispatch. The standard implementation leaves env unused.
 */
void* reml_closure__reml_std_io_file_reader_read_v1(
    void* env,
    int64_t argc,
    void** argv
) {
    (void)env;
    if (argc != 2 || argv == NULL) {
        return reml_io_error_result("io.invalid_input", "File Reader.read callback arguments are invalid");
    }
    return reml_std_io_file_reader_read_v1(argv[0], argv[1]);
}

void* reml_closure__reml_std_io_file_reader_read_exact_v1(
    void* env,
    int64_t argc,
    void** argv
) {
    (void)env;
    if (argc != 2 || argv == NULL || argv[1] == NULL ||
        reml_get_type_tag(argv[1]) != REML_TAG_INT) {
        return reml_io_error_result("io.invalid_input", "File Reader.read_exact callback arguments are invalid");
    }
    return reml_std_io_file_reader_read_exact_v1(argv[0], reml_unbox_i64(argv[1]));
}

void* reml_closure__reml_std_io_file_writer_write_v1(
    void* env,
    int64_t argc,
    void** argv
) {
    (void)env;
    if (argc != 2 || argv == NULL) {
        return reml_io_error_result("io.invalid_input", "File Writer.write callback arguments are invalid");
    }
    return reml_std_io_file_writer_write_v1(argv[0], argv[1]);
}

void* reml_closure__reml_std_io_file_writer_flush_v1(
    void* env,
    int64_t argc,
    void** argv
) {
    (void)env;
    if (argc != 1 || argv == NULL) {
        return reml_io_error_result("io.invalid_input", "File Writer.flush callback arguments are invalid");
    }
    return reml_std_io_file_writer_flush_v1(argv[0]);
}

static bool reml_io_callback_ok_i64(void* result, int64_t* value) {
    if (result == NULL || reml_get_type_tag(result) != REML_TAG_ADT ||
        !reml_is_ctor_Ok(result)) {
        return false;
    }
    void* payload = reml_ctor_payload_Ok(result);
    if (payload == NULL || reml_get_type_tag(payload) != REML_TAG_INT) {
        return false;
    }
    *value = reml_unbox_i64(payload);
    return true;
}

REML_WEAK void* reml_std_io_stream_flush_v1(void* writer, void* callback) {
    if (writer == NULL || callback == NULL || reml_get_type_tag(callback) != REML_TAG_CLOSURE) {
        return reml_io_error_result("io.invalid_input", "stream.flush expects a Writer witness");
    }
    void* args[] = {writer};
    void* result;
    if (!reml_call_checked_v1(callback, 1, args, &result)) return NULL;
    if (result == NULL || reml_get_type_tag(result) != REML_TAG_ADT ||
        (!reml_is_ctor_Ok(result) && !reml_is_ctor_Err(result))) {
        if (result != NULL) dec_ref(result);
        return reml_io_error_result("io.invalid_input", "Writer.flush returned a malformed Result");
    }
    return result;
}

REML_WEAK void* reml_std_io_stream_read_v1(
    void* reader,
    int64_t max_bytes,
    void* callback
) {
    if (reader == NULL || callback == NULL || reml_get_type_tag(callback) != REML_TAG_CLOSURE) {
        return reml_io_error_result("io.invalid_input", "stream.read expects a Reader witness");
    }
    if (max_bytes < 0) {
        return reml_io_error_result("io.invalid_input", "stream.read size is invalid");
    }
    if (max_bytes > 1024 * 1024) {
        return reml_io_error_result("io.limit_exceeded", "stream.read exceeds 1048576 bytes");
    }
    char* storage = (char*)malloc((size_t)max_bytes + 1U);
    if (storage == NULL) {
        return reml_io_error_result("io.out_of_memory", "stream.read allocation failed");
    }
    if (max_bytes > 0) memset(storage, 0, (size_t)max_bytes);
    storage[max_bytes] = '\0';
    void* buffer = reml_box_string((reml_string_t){storage, max_bytes});
    void* args[] = {reader, buffer};
    void* result = reml_call(callback, 2, args);
    free(storage);
    if (result != NULL && reml_get_type_tag(result) == REML_TAG_ADT && reml_is_ctor_Err(result)) {
        dec_ref(buffer);
        return result;
    }
    int64_t count = -1;
    if (!reml_io_callback_ok_i64(result, &count) || count < 0 || count > max_bytes) {
        dec_ref(buffer);
        if (result != NULL) dec_ref(result);
        return reml_io_error_result("io.invalid_input", "Reader.read returned an invalid byte count");
    }
    reml_string_t filled = reml_unbox_string(buffer);
    if (filled.length < count || (count > 0 && filled.data == NULL)) {
        dec_ref(buffer);
        dec_ref(result);
        return reml_io_error_result("io.invalid_input", "Reader.read returned an invalid Bytes buffer");
    }
    char* exact = (char*)mem_alloc((size_t)count + 1U);
    if (exact == NULL) {
        dec_ref(buffer);
        dec_ref(result);
        return reml_io_error_result("io.out_of_memory", "stream.read result allocation failed");
    }
    if (count > 0) memcpy(exact, filled.data, (size_t)count);
    exact[count] = '\0';
    dec_ref(buffer);
    dec_ref(result);
    return reml_result_ok_payload(reml_io_box_owned_bytes(exact, (size_t)count));
}

#if defined(REML_RUNTIME_RUST_EMBEDDED)
static void* reml_io_reader_buffer_call(void* reader, void* buffer, void* callback) {
    void* loan = reml_buffer_borrow_mut_v1(buffer);
    if (loan == NULL) {
        return reml_io_error_result("io.invalid_input", "Reader callback requires an available Buffer<u8>");
    }
    reml_effect_defer_t release_loan;
    reml_effect_defer_push(&release_loan, dec_ref, loan);
    void* args[] = {reader, loan};
    uint64_t before = reml_panic_generation();
    void* result = reml_call_propagating(callback, 2, args);
    reml_effect_defer_pop(&release_loan);
    dec_ref(loan);
    if (reml_panic_generation() != before) {
        dec_ref(result);
        return NULL;
    }
    return result;
}

void* reml_std_io_stream_read_v2(void* reader, int64_t max_bytes, void* callback) {
    if (reader == NULL || callback == NULL || reml_get_type_tag(callback) != REML_TAG_CLOSURE) {
        return reml_io_error_result("io.invalid_input", "stream.read expects a Reader witness");
    }
    if (max_bytes < 0) {
        return reml_io_error_result("io.invalid_input", "stream.read size is invalid");
    }
    if (max_bytes > 1024 * 1024) {
        return reml_io_error_result("io.limit_exceeded", "stream.read exceeds 1048576 bytes");
    }
    void* buffer = reml_buffer_zero_bytes_v1((size_t)max_bytes);
    if (buffer == NULL) {
        return reml_io_error_result("io.out_of_memory", "stream.read could not allocate its buffer");
    }
    reml_effect_defer_t release_buffer;
    reml_effect_defer_push(&release_buffer, dec_ref, buffer);
    uint64_t before = reml_panic_generation();
    void* result = reml_io_reader_buffer_call(reader, buffer, callback);
    if (reml_panic_generation() == before && !reml_is_ctor_Err(result)) {
        int64_t count;
        if (!reml_io_callback_ok_i64(result, &count) || count < 0 || count > max_bytes) {
            dec_ref(result);
            result = reml_io_error_result("io.invalid_input", "Reader.read returned an invalid byte count");
        } else {
            size_t length = 0;
            bool valid_length = reml_buffer_len_v1(buffer, &length) && length == (size_t)max_bytes;
            void* bytes = valid_length ? reml_buffer_snapshot_bytes_v1(buffer, (size_t)count) : NULL;
            dec_ref(result);
            result = !valid_length
                ? reml_io_error_result("io.invalid_input", "Reader.read changed the buffer length")
                : bytes == NULL
                ? reml_io_error_result("io.out_of_memory", "stream.read could not allocate its result")
                : reml_result_ok_payload(bytes);
        }
    }
    reml_effect_defer_pop(&release_buffer);
    dec_ref(buffer);
    return result;
}
#endif

REML_WEAK void* reml_std_io_stream_read_exact_v1(
    void* reader,
    int64_t size,
    void* callback
) {
    if (reader == NULL || callback == NULL || reml_get_type_tag(callback) != REML_TAG_CLOSURE) {
        return reml_io_error_result("io.invalid_input", "stream.read_exact expects a Reader witness");
    }
    if (size < 0) {
        return reml_io_error_result("io.invalid_input", "stream.read_exact size is invalid");
    }
    if (size > 1024 * 1024) {
        return reml_io_error_result("io.limit_exceeded", "stream.read_exact exceeds 1048576 bytes");
    }
    void* size_value = reml_box_i64(size);
    void* args[] = {reader, size_value};
    void* result;
    bool completed = reml_call_checked_v1(callback, 2, args, &result);
    dec_ref(size_value);
    if (!completed) return NULL;
    if (result != NULL && reml_get_type_tag(result) == REML_TAG_ADT && reml_is_ctor_Err(result)) {
        return result;
    }
    if (result == NULL || reml_get_type_tag(result) != REML_TAG_ADT || !reml_is_ctor_Ok(result)) {
        if (result != NULL) dec_ref(result);
        return reml_io_error_result("io.invalid_input", "Reader.read_exact returned a malformed Result");
    }
    /* A user Reader may return Bytes as an array of octets, as Text.utf8.encode does. */
    reml_string_t bytes;
    char* storage = NULL;
    void* failure = reml_io_bytes_view(reml_ctor_payload_Ok(result), &bytes, &storage);
    if (storage != NULL) mem_free(storage);
    if (failure != NULL) {
        dec_ref(result);
        return failure;
    }
    if (bytes.length != size) {
        dec_ref(result);
        return reml_io_error_result("io.invalid_input", "Reader.read_exact returned the wrong byte count");
    }
    return result;
}

REML_WEAK void* reml_std_io_stream_write_v1(void* writer, void* bytes, void* callback) {
    if (writer == NULL || callback == NULL || reml_get_type_tag(callback) != REML_TAG_CLOSURE) {
        return reml_io_error_result("io.invalid_input", "stream.write expects a Writer witness and Bytes");
    }
    reml_string_t input;
    char* storage = NULL;
    void* failure = reml_io_bytes_view(bytes, &input, &storage);
    if (failure != NULL) return failure;
    reml_effect_defer_t release_storage;
    if (storage != NULL) {
        bytes = reml_io_box_owned_bytes(storage, (size_t)input.length);
        reml_effect_defer_push(&release_storage, dec_ref, bytes);
    }
    void* args[] = {writer, bytes};
    void* result;
    bool completed = reml_call_checked_v1(callback, 2, args, &result);
    if (storage != NULL) {
        reml_effect_defer_pop(&release_storage);
        dec_ref(bytes);
    }
    if (!completed) return NULL;
    if (result != NULL && reml_get_type_tag(result) == REML_TAG_ADT && reml_is_ctor_Err(result)) {
        return result;
    }
    int64_t count = -1;
    if (!reml_io_callback_ok_i64(result, &count) || count < 0 || count > input.length) {
        if (result != NULL) dec_ref(result);
        return reml_io_error_result("io.invalid_input", "Writer.write returned an invalid byte count");
    }
    return result;
}

REML_WEAK void* reml_std_io_stream_write_all_v1(void* writer, void* bytes, void* callback) {
    if (writer == NULL || callback == NULL || reml_get_type_tag(callback) != REML_TAG_CLOSURE) {
        return reml_io_error_result("io.invalid_input", "stream.write_all expects a Writer witness and Bytes");
    }
    reml_string_t input;
    char* storage = NULL;
    void* failure = reml_io_bytes_view(bytes, &input, &storage);
    if (failure != NULL) return failure;
    reml_effect_defer_t release_storage;
    if (storage != NULL) reml_effect_defer_push(&release_storage, mem_free, storage);
    int64_t offset = 0;
    bool completed = true;
    while (offset < input.length) {
        size_t remaining = (size_t)(input.length - offset);
        char* copy = (char*)mem_alloc(remaining + 1U);
        if (copy == NULL) {
            failure = reml_io_error_result("io.out_of_memory", "stream.write_all allocation failed");
            break;
        }
        memcpy(copy, input.data + offset, remaining);
        copy[remaining] = '\0';
        void* slice = reml_io_box_owned_bytes(copy, remaining);
        void* args[] = {writer, slice};
        void* result;
        completed = reml_call_checked_v1(callback, 2, args, &result);
        dec_ref(slice);
        if (!completed) break;
        if (result != NULL && reml_get_type_tag(result) == REML_TAG_ADT && reml_is_ctor_Err(result)) {
            failure = result;
            break;
        }
        int64_t count = -1;
        if (!reml_io_callback_ok_i64(result, &count) || count < 0 || (size_t)count > remaining) {
            if (result != NULL) dec_ref(result);
            failure = reml_io_error_result("io.invalid_input", "Writer.write returned an invalid byte count");
            break;
        }
        dec_ref(result);
        if (count == 0) {
            failure = reml_io_error_result("io.write_zero", "Writer.write made no progress");
            break;
        }
        offset += count;
    }
    if (storage != NULL) {
        reml_effect_defer_pop(&release_storage);
        mem_free(storage);
    }
    if (!completed) return NULL;
    return failure == NULL ? reml_result_ok_payload(NULL) : failure;
}

// Release the callback Result owner and mutable Bytes after each call, transferring only Err to the caller.
static int reml_io_reader_callback_byte(void* reader, void* callback, int* byte, void** error) {
    void* buffer = reml_box_string((reml_string_t){"\0", 1});
    void* args[] = {reader, buffer};
    void* result = reml_call(callback, 2, args);
    if (result != NULL && reml_get_type_tag(result) == REML_TAG_ADT && reml_is_ctor_Err(result)) {
        dec_ref(buffer);
        *error = result;
        return -1;
    }
    bool valid = result != NULL && reml_get_type_tag(result) == REML_TAG_ADT && reml_is_ctor_Ok(result);
    void* count = valid ? reml_ctor_payload_Ok(result) : NULL;
    valid = count != NULL && reml_get_type_tag(count) == REML_TAG_INT;
    int64_t length = valid ? reml_unbox_i64(count) : -1;
    reml_string_t bytes = reml_unbox_string(buffer);
    valid = valid && length >= 0 && length <= 1 && (length == 0 || (bytes.data != NULL && bytes.length >= 1));
    if (valid && length == 1) { *byte = (unsigned char)bytes.data[0]; }
    dec_ref(buffer);
    if (result != NULL) { dec_ref(result); }
    if (!valid) {
        *error = reml_io_error_result("io.invalid_input", "Reader read returned an invalid byte count");
        return -1;
    }
    return (int)length;
}

#if defined(REML_RUNTIME_RUST_EMBEDDED)
static int reml_io_reader_buffer_byte(
    void* reader, void* callback, void* buffer, int* byte, void** error
) {
    uint64_t before = reml_panic_generation();
    void* result = reml_io_reader_buffer_call(reader, buffer, callback);
    if (reml_panic_generation() != before) return -1;
    if (reml_is_ctor_Err(result)) {
        *error = result;
        return -1;
    }
    int64_t count;
    bool valid = reml_io_callback_ok_i64(result, &count) && count >= 0 && count <= 1;
    dec_ref(result);
    size_t length = 0;
    if (!reml_buffer_len_v1(buffer, &length) || length != 1) {
        *error = reml_io_error_result("io.invalid_input", "Reader.read changed the buffer length");
        return -1;
    }
    if (valid && count == 1) {
        void* value = NULL;
        valid = reml_buffer_get_v1(buffer, 0, &value) && value != NULL &&
            reml_get_type_tag(value) == REML_TAG_INT;
        if (valid) {
            int64_t raw = reml_unbox_i64(value);
            valid = raw >= 0 && raw <= UINT8_MAX;
            if (valid) *byte = (int)raw;
        }
        dec_ref(value);
    }
    if (!valid) {
        *error = reml_io_error_result("io.invalid_input", "Reader.read returned an invalid byte count or buffer");
        return -1;
    }
    return (int)count;
}
#endif

static void* reml_io_read_line(void* buffered_reader, bool typed) {
    static const size_t max_line_bytes = 1024U * 1024U;
    reml_record_t* record;
    reml_io_file_t* input;
    int64_t requested_capacity;
    size_t capacity;
    size_t length = 0;
    char* bytes;
    int byte;

    if (buffered_reader == NULL ||
        reml_get_type_tag(buffered_reader) != REML_TAG_RECORD) {
        return reml_io_error_result(
            "io.invalid_input", "read_line expects a BufferedReader");
    }
    record = (reml_record_t*)buffered_reader;
    bool valid_shape = typed ? record->field_count == 4
        : record->field_count == 2 || record->field_count == 3;
    if (!valid_shape || record->values == NULL ||
        record->values[1] == NULL ||
        reml_get_type_tag(record->values[1]) != REML_TAG_INT) {
        return reml_io_error_result(
            "io.invalid_input", "read_line BufferedReader is malformed");
    }
    reml_io_file_t borrowed;
    input = reml_io_file_payload(record->values[0], &borrowed);
    void* path = reml_io_resource_path(record->values[0]);
    requested_capacity = reml_unbox_i64(record->values[1]);
    void* callback = record->field_count >= 3 ? record->values[2] : NULL;
    if ((record->field_count >= 3 && callback == NULL) ||
        (callback == NULL && input == NULL) ||
        (callback != NULL && reml_get_type_tag(callback) != REML_TAG_CLOSURE) || requested_capacity < 1 ||
        requested_capacity > (int64_t)max_line_bytes) {
        return reml_io_error_result(
            "io.invalid_input", "read_line BufferedReader is outside its valid scope");
    }

#if defined(REML_RUNTIME_RUST_EMBEDDED)
    void* read_buffer = NULL;
    reml_effect_defer_t release_buffer;
    if (typed) {
        read_buffer = reml_buffer_zero_bytes_v1(1);
        if (read_buffer == NULL) {
            return reml_io_error_result("io.out_of_memory", "read_line could not allocate its buffer");
        }
        reml_effect_defer_push(&release_buffer, dec_ref, read_buffer);
    }
#endif
    capacity = (size_t)requested_capacity;
    bytes = (char*)mem_alloc(capacity + 1U);
    reml_effect_defer_t release_bytes;
    reml_effect_defer_push(&release_bytes, mem_free, bytes);
    void* result;
    for (;;) {
        if (callback != NULL) {
            void* error = NULL;
            int outcome;
#if defined(REML_RUNTIME_RUST_EMBEDDED)
            if (typed) {
                outcome = reml_io_reader_buffer_byte(record->values[0], callback, read_buffer, &byte, &error);
            } else
#endif
            {
                outcome = reml_io_reader_callback_byte(record->values[0], callback, &byte, &error);
            }
            if (outcome < 0) { result = error; goto finish; }
            if (outcome == 0) { byte = EOF; }
        } else {
            byte = reml_io_file_getc(input);
        }
        if (byte == EOF) {
            if (callback == NULL && input != NULL && reml_io_file_error(input)) {
                result = reml_io_file_errno_error("Read", path, "read_line read failed");
                reml_io_file_clearerr(input);
                goto finish;
            }
            if (length == 0U) {
                result = reml_result_ok_payload(NULL);
                goto finish;
            }
            break;
        }
        if (byte == '\n') {
            if (length > 0U && bytes[length - 1U] == '\r') {
                length -= 1U;
            }
            break;
        }
        if (length == max_line_bytes) {
            result = reml_io_file_error_result(
                "io.limit_exceeded", "read_line", path, "read_line line exceeds 1048576 bytes");
            goto finish;
        }
        if (length == capacity) {
            size_t next_capacity = capacity > max_line_bytes / 2U
                ? max_line_bytes
                : capacity * 2U;
            char* grown = (char*)mem_alloc(next_capacity + 1U);
            memcpy(grown, bytes, length);
            reml_effect_defer_pop(&release_bytes);
            mem_free(bytes);
            bytes = grown;
            reml_effect_defer_push(&release_bytes, mem_free, bytes);
            capacity = next_capacity;
        }
        bytes[length++] = (char)byte;
    }

    size_t offset = 0U;
    while (offset < length) {
        size_t width = 0U;
        if (reml_io_utf8_sequence(
                (const unsigned char*)bytes, length, offset, &width) != REML_UTF8_VALID) {
            result = reml_io_file_error_result(
                "io.invalid_input", "read_line", path, "read_line found invalid UTF-8");
            goto finish;
        }
        offset += width;
    }
    bytes[length] = '\0';
    result = reml_result_ok_payload(reml_io_box_owned_bytes(bytes, length));
    bytes = NULL;
finish:
    reml_effect_defer_pop(&release_bytes);
    if (bytes != NULL) mem_free(bytes);
#if defined(REML_RUNTIME_RUST_EMBEDDED)
    if (read_buffer != NULL) {
        reml_effect_defer_pop(&release_buffer);
        dec_ref(read_buffer);
    }
#endif
    return result;
}

REML_WEAK void* reml_std_io_read_line(void* buffered_reader) {
    return reml_io_read_line(buffered_reader, false);
}

#if defined(REML_RUNTIME_RUST_EMBEDDED)
void* reml_std_io_read_line_v2(void* buffered_reader) {
    return reml_io_read_line(buffered_reader, true);
}
#endif

REML_WEAK void* reml_std_io_decode_stream(void* reader, void* options) {
    reml_io_file_t borrowed;
    reml_io_file_t* input = reml_io_file_payload(reader, &borrowed);
    reml_io_decode_settings_t settings;
    if (input == NULL || !reml_io_decode_options(options, &settings)) {
        return reml_io_diagnostic_result(
            "io.invalid_input", "decode_stream expects a Reader and TextDecodeOptions");
    }

    reml_io_decoded_text_t text = {0};
    reml_io_decode_status_t status = reml_io_decode_text(input, NULL, 0, settings, &text);
    int read_errno = errno;
    if (status == REML_DECODE_OK) {
        return reml_result_ok_payload(reml_io_box_owned_bytes(text.data, text.length));
    }
    mem_free(text.data);
    switch (status) {
        case REML_DECODE_MISSING_BOM:
            return reml_io_diagnostic_result(
                "text.decode.missing_bom", "decode_stream requires a UTF-8 BOM");
        case REML_DECODE_INVALID_UTF8:
            return reml_io_diagnostic_at(
                "text.decode.invalid_utf8", "decode_stream found invalid UTF-8",
                text.invalid_offset > INT64_MAX ? INT64_MAX : (int64_t)text.invalid_offset);
        case REML_DECODE_OUTPUT_LIMIT:
            return reml_io_diagnostic_result(
                "io.limit_exceeded", "decode_stream decoded output exceeds max_output_bytes");
        case REML_DECODE_OUT_OF_MEMORY:
            return reml_io_diagnostic_result("io.out_of_memory", "decode_stream allocation failed");
        default:
            if (input->memory != 0 && read_errno == ENOTSUP) {
                return reml_io_diagnostic_result(
                    "io.unsupported_platform", "decode_stream read is unavailable in the I/O fixture");
            }
            return reml_io_diagnostic_result("io.read_error", "decode_stream read failed");
    }
}

REML_WEAK void* reml_std_io_encode_stream(void* writer, reml_string_t text, void* options) {
    static const unsigned char bom[] = {0xefU, 0xbbU, 0xbfU};
    reml_io_file_t borrowed;
    reml_io_file_t* output = reml_io_file_payload(writer, &borrowed);
    int64_t requested_buffer_size = 0;
    bool include_bom = false;
    size_t total = 0;
    size_t chunk_size;

    if (output == NULL || !reml_io_encode_options(
            options, &requested_buffer_size, &include_bom) ||
        text.length < 0 || (text.length > 0 && text.data == NULL)) {
        return reml_io_diagnostic_result(
            "io.invalid_input", "encode_stream expects a Writer, text, and TextEncodeOptions");
    }

    if (include_bom) {
        if (reml_io_write_stream(output, bom, sizeof(bom)) != sizeof(bom)) {
            reml_io_file_clearerr(output);
            return reml_io_diagnostic_result("io.write_error", "encode_stream BOM write failed");
        }
        total += sizeof(bom);
    }

    chunk_size = requested_buffer_size < 256 ? 256U : (size_t)requested_buffer_size;
    while (total - (include_bom ? sizeof(bom) : 0U) < (size_t)text.length) {
        size_t text_offset = total - (include_bom ? sizeof(bom) : 0U);
        size_t remaining = (size_t)text.length - text_offset;
        size_t write_size = remaining < chunk_size ? remaining : chunk_size;
        if (reml_io_write_stream(output, text.data + text_offset, write_size) != write_size) {
            reml_io_file_clearerr(output);
            return reml_io_diagnostic_result("io.write_error", "encode_stream text write failed");
        }
        total += write_size;
    }

    if (reml_io_flush_stream(output) != 0) {
        reml_io_file_clearerr(output);
        return reml_io_diagnostic_result("io.write_error", "encode_stream flush failed");
    }
    return reml_result_ok_payload(reml_box_i64((int64_t)total));
}

static void* reml_io_log_io(
    reml_string_t event,
    void* path,
    void* duration,
    void* sink,
    bool source_layout
) {
    int64_t seconds = 0;
    int64_t nanos = 0;
    if (event.length < 0 || event.length > 511 || (event.data == NULL && event.length != 0) ||
        (path != NULL && reml_get_type_tag(path) != REML_TAG_STRING) ||
        !reml_io_try_duration(duration, &seconds, &nanos) || sink == NULL ||
        reml_get_type_tag(sink) != REML_TAG_CLOSURE) {
        return reml_io_diagnostic_with_layout(
            "io.audit.invalid_input", "log_io arguments are invalid", 0, source_layout);
    }

    char message[1600];
    reml_string_t path_text = path == NULL
        ? (reml_string_t){NULL, 0}
        : reml_unbox_string(path);
    if (path_text.length < 0 || path_text.length > 1023 ||
        (path_text.data == NULL && path_text.length != 0)) {
        return reml_io_diagnostic_with_layout(
            "io.audit.invalid_input", "log_io path is invalid", 0, source_layout);
    }
    int written = snprintf(
        message,
        sizeof(message),
        "io.log event=%.*s path=%.*s duration=%lld.%09lld",
        (int)event.length,
        event.data == NULL ? "" : event.data,
        (int)path_text.length,
        path_text.data == NULL ? "" : path_text.data,
        (long long)seconds,
        (long long)nanos
    );
    if (written < 0 || (size_t)written >= sizeof(message)) {
        return reml_io_diagnostic_with_layout(
            "io.audit.limit_exceeded", "log_io event exceeds audit limit", 0, source_layout);
    }

    static const char effect[] = REML_STANDARD_IO_PREFIX "log";
    if (source_layout && reml_io_has_effect_handler(effect)) {
        void* operation = reml_io_box_text_copy(event);
        void* detail = reml_io_box_text_copy(reml_static_string(message));
        void* level = reml_adt_new(1, NULL); /* LogLevel.Info */
        void* fields[] = {NULL, NULL, detail, operation, path, level};
        static const char schema[] =
            "bytes" "\x1f" "capability" "\x1f" "message" "\x1f"
            "operation" "\x1f" "path" "\x1f" "severity";
        void* request = reml_record_from(6, fields);
        reml_source_metadata_register_record(request, schema, (int64_t)(sizeof(schema) - 1));
        dec_ref(operation);
        dec_ref(detail);
        dec_ref(level);
        void* approval = reml_perform_standard_io_owned_v1(effect, request, 0);
        if (!reml_is_ctor_Ok(approval)) return approval;
        dec_ref(approval);
    }

    void* diagnostic_result = reml_io_diagnostic_with_layout("io.audit", message, 0, source_layout);
    void* diagnostic = reml_ctor_payload_Err(diagnostic_result);
    inc_ref(diagnostic);
    dec_ref(diagnostic_result);
    void* arguments[1] = {diagnostic};
    void* sink_result;
    bool completed = reml_call_checked_v1(sink, 1, arguments, &sink_result);
    dec_ref(diagnostic);
    if (!completed) return NULL;

    if (sink_result != NULL && reml_is_ctor_Ok(sink_result)) {
        return sink_result;
    }
    if (sink_result != NULL) {
        dec_ref(sink_result);
    }
    return reml_io_diagnostic_with_layout(
        "io.audit.delivery_failed", "log_io audit sink failed", 0, source_layout);
}

REML_WEAK void* reml_std_io_log_io(reml_string_t event, void* path, void* duration, void* sink) {
    return reml_io_log_io(event, path, duration, sink, false);
}

void* reml_std_io_log_io_source_v1(reml_string_t event, void* path, void* duration, void* sink) {
    return reml_io_log_io(event, path, duration, sink, true);
}

static void reml_io_file_release(void* payload) {
    if (payload != NULL) (void)fclose((FILE*)payload);
}

static void reml_io_owned_file_release(void* payload) {
    reml_io_owned_file_t* owned = payload;
    if (owned->file != NULL) (void)reml_io_file_close(owned->file);
    dec_ref(owned->path);
    free(owned);
}

REML_WEAK void* reml_std_io_stream_close(void* resource) {
    if (resource == NULL) {
        return reml_io_error_result("io.invalid_input", "close resource is invalid");
    }
    if (reml_get_type_tag(resource) == REML_TAG_FOREIGN_OWNER) {
        reml_foreign_owner_t* owner = (reml_foreign_owner_t*)resource;
        if (!reml_io_is_file_owner(owner)) {
            return reml_io_error_result("io.invalid_input", "close resource has no standard Close implementation");
        }
        reml_io_file_t borrowed;
        if (reml_io_file_payload(resource, &borrowed) == NULL) {
            return reml_io_file_error_result("io.closed", "Close", reml_io_resource_path(resource),
                "close resource is already closed");
        }
        if (owner->release == reml_effect_io_release) {
            reml_io_effect_handle_t* handle = owner->payload;
            return reml_io_file_effect(REML_STANDARD_IO_PREFIX "close", resource, NULL, handle->launch);
        }
        if (reml_io_close_file_owner(owner) != 0) {
            return reml_io_file_error_result(reml_io_errno_code(), "Close", reml_io_resource_path(resource),
                "close failed");
        }
        return reml_result_ok_payload(NULL);
    }
    if (reml_get_type_tag(resource) == REML_TAG_RECORD) {
        reml_string_t schema = {NULL, 0};
        bool temp_dir_shape = reml_source_metadata_record(resource, &schema) &&
            schema.length == 4 && memcmp(schema.data, "path", 4U) == 0 &&
            ((reml_record_t*)resource)->field_count == 1;
        if (!temp_dir_shape) {
            return reml_io_error_result("io.invalid_input", "close resource has no standard Close implementation");
        }
        reml_record_t* record = (reml_record_t*)resource;
        bool was_registered = false;
        int status = reml_object_run_finalizer(record->values[0], &was_registered);
        if (!was_registered) {
            return reml_io_error_result("io.closed", "close resource is already closed");
        }
        if (status != 0) {
            return reml_io_error_result(reml_io_errno_code(), "temporary directory cleanup failed");
        }
        return reml_result_ok_payload(NULL);
    }
    return reml_io_error_result("io.invalid_input", "close resource has no standard Close implementation");
}

/* Lexical scope drop ABI for a uniquely owned `std.io.File`. */
void reml_std_io_file_drop_v1(void* owner) {
    if (owner == NULL || reml_get_type_tag(owner) != REML_TAG_FOREIGN_OWNER) {
        return;
    }
    dec_ref(owner);
}

static void* reml_io_open_resource(void* path, const char* mode, const char* message) {
    char path_buffer[1024];
    const char* operation = mode[0] == 'r' ? "OpenRead" : "OpenWrite";

    if (!reml_path_has_native_style(path)) {
        return reml_io_file_error_result("io.invalid_input", operation, path, "path style does not match the host");
    }
    if (!reml_io_path_value(path, path_buffer, sizeof(path_buffer))) {
        return reml_io_file_error_result("io.invalid_input", operation, path, message);
    }

    reml_io_file_t* file = reml_io_file_open(path_buffer, mode);
    if (file == NULL) {
        return reml_io_file_errno_error(operation, path, message);
    }

    void* owner = reml_io_own_file(file, path);
    if (owner == NULL) {
        return reml_io_file_error_result("io.out_of_memory", operation, path, "I/O resource owner allocation failed");
    }
    return reml_result_ok_payload(owner);
}

REML_WEAK void* reml_std_io_open(void* path) {
    if (path == NULL || reml_get_type_tag(path) != REML_TAG_STRING) {
        return reml_io_error_result("io.invalid_input", "open expects a Path");
    }
    if (reml_io_has_effect_handler(REML_STANDARD_IO_PREFIX "open") || reml_io_fixture_active()) {
        return reml_io_file_effect(REML_STANDARD_IO_PREFIX "open", path, reml_adt_new(0, NULL), 0); /* Read */
    }
    return reml_io_open_resource(path, "rb", "file open failed");
}

static void* reml_io_create_direct(void* path, void* options) {
    char path_buffer[1024];
    bool append = false;
    bool truncate = false;
    bool has_permissions = false;
    unsigned int unix_mode = 0;
    reml_io_file_t* file = NULL;
    void* owner = NULL;

    if (!reml_path_has_native_style(path)) {
        return reml_io_file_error_result("io.invalid_input", "OpenWrite", path, "path style does not match the host");
    }
    if (!reml_io_path_value(path, path_buffer, sizeof(path_buffer)) ||
        !reml_io_try_file_options(
            options, &append, &truncate, &has_permissions, &unix_mode)) {
        return reml_io_file_error_result("io.invalid_input", "OpenWrite", path, "create expects valid Path and FileOptions");
    }

    if (has_permissions && reml_io_fixture_active()) {
        return reml_io_file_error_result("io.unsupported_platform", "OpenWrite", path,
            "file permission update is unavailable in the I/O fixture");
    }

#if defined(_WIN32)
    if (has_permissions) {
        return reml_io_file_error_result("io.invalid_input", "OpenWrite", path,
            "Unix file permissions are unavailable on Windows");
    }
#endif

    if (append) {
        file = reml_io_file_open(path_buffer, "ab");
    } else if (truncate) {
        file = reml_io_file_open(path_buffer, "wb");
    } else {
        file = reml_io_file_open(path_buffer, "r+b");
        if (file == NULL && errno == ENOENT) {
            file = reml_io_file_open(path_buffer, "w+b");
        }
    }
    if (file == NULL) {
        return reml_io_file_error_result(reml_io_errno_code(), "OpenWrite", path, "file create failed");
    }
#if !defined(_WIN32)
    if (has_permissions && chmod(path_buffer, (mode_t)unix_mode) != 0) {
        const char* code = reml_io_errno_code();
        (void)reml_io_file_close(file);
        return reml_io_file_error_result(code, "OpenWrite", path, "file permission update failed");
    }
#endif

    owner = reml_io_own_file(file, path);
    if (owner == NULL) {
        return reml_io_file_error_result("io.out_of_memory", "OpenWrite", path, "file owner allocation failed");
    }
    return reml_result_ok_payload(owner);
}

REML_WEAK void* reml_std_io_create(void* path, void* options) {
    if ((reml_io_has_effect_handler(REML_STANDARD_IO_PREFIX "open") || reml_io_fixture_active()) &&
        options != NULL && reml_get_type_tag(options) == REML_TAG_RECORD) {
        const reml_record_t* native = options;
        if (native->field_count == 3 && native->values != NULL) {
            /* Native FileOptions uses append, truncate, permissions. */
            void* fields[] = {native->values[0], native->values[2], native->values[1]};
            void* structural = reml_record_from(3, fields);
            static const char schema[] = "append" "\x1f" "permissions" "\x1f" "truncate";
            reml_source_metadata_register_record(structural, schema, (int64_t)(sizeof(schema) - 1));
            void* mode = reml_adt_new(5, structural); /* CreateWith */
            dec_ref(structural);
            return reml_io_file_effect(REML_STANDARD_IO_PREFIX "open", path, mode, 0);
        }
    }
    return reml_io_create_direct(path, options);
}

REML_WEAK void* reml_std_io_stream_open_reader(void* path) {
    return reml_std_io_open(path);
}

REML_WEAK void* reml_std_io_stream_open_writer(void* path, void* options) {
    return reml_std_io_create(path, options);
}

REML_WEAK void* reml_std_io_write_bytes(void* path, void* bytes, void* options) {
    /* Bytes is a string payload or an array of octets; the array form is copied into storage. */
    reml_string_t input;
    char* storage = NULL;
    void* failure = reml_io_bytes_view(bytes, &input, &storage);
    if (failure != NULL) return failure;
    void* open_result = reml_io_create_direct(path, options);
    if (open_result == NULL || !reml_is_ctor_Ok(open_result)) {
        if (storage != NULL) mem_free(storage);
        return open_result == NULL
            ? reml_io_error_result("io.invalid_input", "write_bytes open returned null")
            : open_result;
    }
    void* owner_ptr = reml_take_ctor_payload_Ok(open_result);
    reml_io_file_t borrowed;
    reml_io_file_t* output = reml_io_file_payload(owner_ptr, &borrowed);
    if (output == NULL) {
        if (owner_ptr != NULL) dec_ref(owner_ptr);
        if (storage != NULL) mem_free(storage);
        return reml_io_error_result("io.invalid_input", "write_bytes received a closed File");
    }
    size_t offset = 0U;
    int write_errno = 0;
    while (offset < (size_t)input.length) {
        size_t count = reml_io_file_write(input.data + offset, (size_t)input.length - offset, output);
        if (count == 0U) {
            write_errno = reml_io_file_error(output) ? errno : 0;
            break;
        }
        offset += count;
    }
    if (storage != NULL) mem_free(storage);
    int flush_errno = 0;
    if (offset == (size_t)input.length && reml_io_file_flush(output) != 0) {
        flush_errno = errno;
    }
    reml_foreign_owner_t* owner = (reml_foreign_owner_t*)owner_ptr;
    int close_status = reml_io_close_file_owner(owner);
    const char* close_code = close_status != 0 ? reml_io_errno_code() : NULL;
    dec_ref(owner_ptr);
    if (write_errno != 0 || offset != (size_t)input.length) {
        errno = write_errno;
        const char* write_code = write_errno == 0 ? "io.write_zero" : reml_io_errno_code();
        reml_string_t message = reml_static_string("write_bytes write failed");
        if (close_code != NULL) {
            message = reml_io_message_with_close_failure(message, close_code);
        }
        return reml_io_error_result_with_detail(write_code, message, "Write", path, NULL);
    }
    if (flush_errno != 0) {
        errno = flush_errno;
        const char* code = reml_io_errno_code();
        reml_string_t message = reml_static_string("write_bytes flush failed");
        if (close_code != NULL) {
            message = reml_io_message_with_close_failure(message, close_code);
        }
        return reml_io_error_result_with_detail(code, message, "Flush", path, NULL);
    }
    if (close_code) {
        return reml_io_file_error_result(close_code, "Close", path, "write_bytes close failed");
    }
    return reml_result_ok_payload(NULL);
}

REML_WEAK void* reml_std_io_write_text(void* path, reml_string_t text, void* options) {
    if (text.length < 0 || (text.length > 0 && text.data == NULL)) {
        return reml_io_file_error_result("io.invalid_input", "WriteText", path, "write_text received invalid Str");
    }
    /* Str and Bytes share the same borrowed byte carrier in the current native ABI. */
    reml_string_retain(text);
    void* bytes = reml_box_string(text);
    void* result = reml_std_io_write_bytes(path, bytes, options);
    dec_ref(bytes);
    return result;
}

static void* reml_io_sync_file(void* owner, bool data_only) {
    if (owner == NULL || reml_get_type_tag(owner) != REML_TAG_FOREIGN_OWNER) {
        return reml_io_error_result("io.invalid_input", "sync expects a File");
    }

    reml_io_file_t borrowed;
    reml_io_file_t* file = reml_io_file_payload(owner, &borrowed);
    if (file == NULL) {
        return reml_io_error_result("io.closed", "sync expects an open File");
    }
    if (file->native == NULL) {
        return reml_io_error_result("io.unsupported_platform", data_only
            ? "sync_data is unavailable in the I/O fixture"
            : "sync_all is unavailable in the I/O fixture");
    }
    if (reml_io_file_flush(file) != 0) {
        reml_io_file_clearerr(file);
        return reml_io_error_result(reml_io_errno_code(), "file buffer flush failed");
    }

#if defined(_WIN32)
    (void)data_only;
    int descriptor = _fileno(file->native);
    int status = descriptor < 0 ? -1 : _commit(descriptor);
#else
    int descriptor = fileno(file->native);
    int status = -1;
    if (descriptor >= 0) {
#if defined(__APPLE__)
        if (data_only) {
#if defined(F_BARRIERFSYNC)
            status = fcntl(descriptor, F_BARRIERFSYNC);
            if (status != 0 && (errno == EINVAL || errno == ENOTSUP)) {
                status = fsync(descriptor);
            }
#else
            status = fsync(descriptor);
#endif
        } else {
#if defined(F_FULLFSYNC)
            status = fcntl(descriptor, F_FULLFSYNC);
            if (status != 0 && (errno == EINVAL || errno == ENOTSUP)) {
                status = fsync(descriptor);
            }
#else
            status = fsync(descriptor);
#endif
        }
#elif defined(__linux__)
        status = data_only ? fdatasync(descriptor) : fsync(descriptor);
#else
        (void)data_only;
        status = fsync(descriptor);
#endif
    }
#endif

    if (status != 0) {
        return reml_io_error_result(reml_io_errno_code(), "file synchronization failed");
    }
    return reml_result_ok_payload(NULL);
}

REML_WEAK void* reml_std_io_sync_all(void* file) {
    return reml_io_sync_file(file, false);
}

REML_WEAK void* reml_std_io_sync_data(void* file) {
    return reml_io_sync_file(file, true);
}

REML_WEAK void* reml_std_io_reader_open(reml_string_t path) {
    void* value = reml_io_box_text_copy(path);
    void* result = reml_io_open_resource(value, "rb", "reader open failed");
    dec_ref(value);
    return result;
}

REML_WEAK void* reml_std_io_writer_create(reml_string_t path) {
    void* value = reml_io_box_text_copy(path);
    void* result = reml_io_open_resource(value, "wb", "writer create failed");
    dec_ref(value);
    return result;
}

REML_WEAK void* reml_std_io_decode_options_default(void) {
    void* fields[4] = {
        reml_box_i64(16 * 1024),
        reml_adt_new(0, NULL),
        reml_adt_new(0, NULL),
        NULL,
    };
    void* options = reml_record_from(4, fields);
    static const char schema[] =
        "buffer_size" "\x1f" "bom_handling" "\x1f" "invalid_sequence" "\x1f" "max_output_bytes";
    reml_source_metadata_register_record(options, schema, (int64_t)(sizeof(schema) - 1));
    dec_ref(fields[0]);
    dec_ref(fields[1]);
    dec_ref(fields[2]);
    return options;
}

REML_WEAK void* reml_std_io_encode_options_default(void) {
    void* fields[2] = {
        reml_box_i64(16 * 1024),
        reml_box_bool(0),
    };
    void* options = reml_record_from(2, fields);
    static const char schema[] = "buffer_size" "\x1f" "include_bom";
    reml_source_metadata_register_record(options, schema, (int64_t)(sizeof(schema) - 1));
    dec_ref(fields[0]);
    dec_ref(fields[1]);
    return options;
}

#if defined(REML_RUNTIME_RUST_EMBEDDED)
extern bool reml_standard_io_granted_v1(uint64_t launch, const char* id, const char* stage);
extern void reml_standard_io_audit_file_v1(
    const char* operation, const char* path, const char* capability, bool allowed, bool blocking
);
extern const char* reml_standard_io_log_v1(uint64_t launch, void* event);
#endif

static void* reml_effect_io_error(
    const char* operation, const char* code, const char* message, void* path, const char* capability
) {
    static const char schema[] =
        "capability" "\x1f" "kind" "\x1f" "message" "\x1f" "operation" "\x1f" "path" "\x1f" "read_exact_eof";
    void* fields[6] = {
        capability == NULL ? NULL : reml_box_string(reml_static_string(capability)),
        reml_adt_new(reml_io_error_kind_tag(code), NULL),
        reml_box_string(reml_static_string(message)),
        reml_box_string(reml_static_string(operation)),
        path,
        NULL,
    };
    void* error = reml_record_from(6, fields);
    reml_source_metadata_register_record(error, schema, (int64_t)(sizeof(schema) - 1));
    for (size_t index = 0; index < 4; ++index) dec_ref(fields[index]);
    return reml_result_err_payload(error);
}

static void reml_effect_io_release(void* payload) {
    reml_io_effect_handle_t* handle = payload;
    if (handle->file != NULL) (void)reml_io_file_close(handle->file);
    dec_ref(handle->path_value);
    free(handle);
}

static bool reml_effect_io_granted(
    uint64_t launch, const char* operation, const char* path, const char* capability
) {
#if defined(REML_RUNTIME_RUST_EMBEDDED)
    bool allowed = reml_standard_io_granted_v1(launch, capability, "stable");
    reml_standard_io_audit_file_v1(operation, path, capability, allowed, allowed);
    return allowed;
#else
    (void)launch;
    (void)operation;
    (void)path;
    (void)capability;
    return false;
#endif
}

static bool reml_effect_io_has_parent(const char* path) {
#if defined(_WIN32)
    const char* separators = "/\\";
#else
    const char* separators = "/";
#endif
    while (*path != '\0') {
        size_t length = strcspn(path, separators);
        if (length == 2U && path[0] == '.' && path[1] == '.') return true;
        path += length;
        if (*path != '\0') ++path;
    }
    return false;
}

/* Decodes the public IoOpenMode. Fixture modes retain their existing ABI tags. */
static int reml_effect_io_open_mode(void* mode, bool* permissions, unsigned int* unix_mode) {
    if (mode == NULL || reml_get_type_tag(mode) != REML_TAG_ADT) return -1;
    void* payload = reml_adt_payload(mode);
    if (payload == NULL) {
        if (reml_is_ctor_tag(mode, 0)) return 0; /* Read */
        if (reml_is_ctor_tag(mode, 1)) return 4; /* Write an existing file */
        if (reml_is_ctor_tag(mode, 2)) return 2; /* Append */
        if (reml_is_ctor_tag(mode, 3)) return 1; /* Create or overwrite */
        if (reml_is_ctor_tag(mode, 4)) return 3; /* Truncate */
        return -1;
    }
    if (!reml_is_ctor_tag(mode, 5) || reml_get_type_tag(payload) != REML_TAG_RECORD) return -1;
    reml_record_t* fields = payload;
    if (fields->field_count != 3 || fields->values == NULL) return -1;
    /* Reml's structural FileOptions order is append, permissions, truncate. */
    void** values = fields->values;
    if (values[0] == NULL || reml_get_type_tag(values[0]) != REML_TAG_BOOL ||
        values[2] == NULL || reml_get_type_tag(values[2]) != REML_TAG_BOOL) return -1;
    bool append = reml_unbox_bool(values[0]) != 0;
    bool truncate = reml_unbox_bool(values[2]) != 0;
    if (append && truncate) return -1;
    if (!reml_io_try_permissions(values[1], permissions, unix_mode)) return -1;
    return append ? 2 : (truncate ? 3 : 1);
}

static reml_io_file_t* reml_effect_io_open_file(
    const char* path, int mode, bool fixture, bool permissions, unsigned int unix_mode
) {
#if defined(REML_RUNTIME_RUST_EMBEDDED)
    if (fixture) return reml_io_open_fixture_file(path, mode);
#else
    (void)fixture;
#endif
    static const int flags[] = {
        O_RDONLY, O_WRONLY | O_CREAT, O_WRONLY | O_CREAT | O_APPEND,
        O_WRONLY | O_CREAT | O_TRUNC, O_WRONLY,
    };
    reml_io_file_t* file = calloc(1U, sizeof(*file));
    if (file == NULL) {
        errno = ENOMEM;
        return NULL;
    }
    const char* stream = mode == 0 ? "rb" : (mode == 2 ? "ab" : "wb");
#if defined(_WIN32)
    (void)permissions;
    (void)unix_mode;
    int fd = _open(path, flags[mode] | O_BINARY, _S_IREAD | _S_IWRITE);
    if (fd >= 0) file->native = _fdopen(fd, stream);
#else
    int fd = open(path, flags[mode], (mode_t)(permissions ? unix_mode : 0666U));
    if (fd >= 0 && (!permissions || fchmod(fd, (mode_t)unix_mode) == 0)) {
        file->native = fdopen(fd, stream);
    }
#endif
    if (file->native != NULL) return file;
    int saved = errno;
    if (fd >= 0) {
#if defined(_WIN32)
        (void)_close(fd);
#else
        (void)close(fd);
#endif
    }
    free(file);
    errno = saved;
    return NULL;
}

static void* reml_effect_io_open(void* path, void* mode_value, uint64_t launch) {
    reml_io_effect_handle_t handle = {0};
    bool permissions = false;
    unsigned int unix_mode = 0;
    int mode = reml_effect_io_open_mode(mode_value, &permissions, &unix_mode);
    if (mode < 0) return reml_effect_io_error("Open", "io.invalid_input", "Io.open mode is invalid", path, NULL);
    handle.readable = mode == 0;
    const char* operation = handle.readable ? "OpenRead" : "OpenWrite";
    if (!reml_path_has_native_style(path)) {
        return reml_effect_io_error(operation, "io.invalid_input", "path style does not match the host", path, NULL);
    }
    if (path == NULL || reml_get_type_tag(path) != REML_TAG_STRING ||
        !reml_copy_path_to_c_string(reml_unbox_string(path), handle.path, sizeof(handle.path))) {
        return reml_effect_io_error(operation, "io.invalid_input", "Io.open path is invalid", NULL, NULL);
    }
    if (reml_effect_io_has_parent(handle.path)) {
        return reml_effect_io_error(operation, "io.security_violation", "Io.open path contains a parent component", path, NULL);
    }
    handle.fixture = reml_io_fixture_active();
    handle.launch = launch;
    const char* profile = getenv("REML_STANDARD_IO_HOST_V1");
    if (!handle.fixture && profile != NULL && strcmp(profile, "restricted") == 0) {
        return reml_effect_io_error(operation, "io.security_violation", "Io.open filesystem provider is unavailable in this profile", path, NULL);
    }
#if defined(_WIN32)
    const bool supports_permissions = false;
#else
    const bool supports_permissions = !handle.fixture;
#endif
    if (permissions && !supports_permissions) {
        return reml_effect_io_error(operation, "io.unsupported_platform", "Io.open permissions are unavailable for this provider", path, NULL);
    }
    if (!handle.fixture) {
        const char* capability = handle.readable ? "io.fs.read" : "io.fs.write";
        if (permissions && !reml_effect_io_granted(launch, "open", handle.path, "fs.permissions.modify")) {
            return reml_effect_io_error(operation, "io.permission_denied", "Io.open cannot set permissions", path, "fs.permissions.modify");
        }
        if (!reml_effect_io_granted(launch, "open", handle.path, capability)) {
            return reml_effect_io_error(operation, "io.permission_denied", "Io.open permission denied", path, capability);
        }
    }
    reml_io_effect_handle_t* owner = malloc(sizeof(*owner));
    if (owner == NULL) return reml_effect_io_error(operation, "io.out_of_memory", "IoHandle allocation failed", path, NULL);
    handle.file = reml_effect_io_open_file(handle.path, mode, handle.fixture, permissions, unix_mode);
    if (handle.file == NULL) {
        const char* code = reml_io_errno_code();
        free(owner);
        return reml_effect_io_error(operation, code, "Io.open failed", path, NULL);
    }
    handle.path_value = path;
    inc_ref(path);
    *owner = handle;
    return reml_result_ok_payload(reml_foreign_owner_new(owner, (void*)reml_effect_io_release));
}

static void* reml_effect_io_read_result(const char* data, size_t length) {
#if defined(REML_RUNTIME_RUST_EMBEDDED)
    return reml_result_ok_payload(reml_standard_io_box_bytes_v1((const unsigned char*)data, length));
#else
    char* copy = mem_alloc(length + 1U);
    memcpy(copy, data, length);
    copy[length] = '\0';
    return reml_result_ok_payload(reml_io_box_owned_bytes(copy, length));
#endif
}

static void* reml_effect_io_handle(const char* operation, void* value, void* data, uint64_t launch) {
    bool reading = strcmp(operation, "read") == 0;
    bool writing = strcmp(operation, "write") == 0;
    bool closing = strcmp(operation, "close") == 0;
    const char* failed_operation = reading ? "Read" : writing ? "Write" : closing ? "Close" : "Flush";
    reml_io_effect_handle_t* handle = reml_foreign_owner_payload_for(value, (void*)reml_effect_io_release);
    if (handle == NULL) return reml_effect_io_error(failed_operation, "io.invalid_input", "IoHandle is invalid", NULL, NULL);
    if (handle->file == NULL) return reml_effect_io_error(failed_operation, "io.closed", "IoHandle is closed", handle->path_value, NULL);
    if (!closing && reading != handle->readable) {
        return reml_effect_io_error(failed_operation, "io.invalid_input", "IoHandle mode does not support this operation", handle->path_value, NULL);
    }
    int64_t limit = 0;
    if (reading) {
        if (data == NULL || reml_get_type_tag(data) != REML_TAG_INT ||
            (limit = reml_unbox_i64(data)) < 0 || (uint64_t)limit >= SIZE_MAX) {
            return reml_effect_io_error(failed_operation, "io.invalid_input", "Io.read length is invalid", handle->path_value, NULL);
        }
        if (limit == 0) return reml_effect_io_read_result("", 0);
    }
    if (!handle->fixture) {
        const char* capability = handle->readable ? "io.fs.read" : "io.fs.write";
        if (!reml_effect_io_granted(launch, operation, handle->path, capability)) {
            return reml_effect_io_error(failed_operation, "io.permission_denied", "IoHandle permission denied", handle->path_value, capability);
        }
    }
    reml_io_file_t* file = handle->file;
    if (closing) {
        handle->file = NULL;
        if (reml_io_file_close(file) == 0) return reml_result_ok_payload(NULL);
    } else if (reading) {
        char* buffer = mem_alloc((size_t)limit + 1U);
        size_t count = reml_io_file_read(buffer, (size_t)limit, file);
        if (count > 0 || !reml_io_file_error(file)) {
            void* result = reml_effect_io_read_result(buffer, count);
            mem_free(buffer);
            return result;
        }
        int saved = errno;
        mem_free(buffer);
        errno = saved;
    } else if (writing) {
#if defined(REML_RUNTIME_RUST_EMBEDDED)
        unsigned char* bytes = NULL;
        size_t length = 0;
        if (!reml_standard_io_unpack_bytes_v1(data, &bytes, &length)) {
            return reml_effect_io_error(failed_operation, "io.invalid_input", "Io.write requires Bytes", handle->path_value, NULL);
        }
        size_t count = reml_io_file_write(bytes, length, file);
        int saved = errno;
        reml_standard_io_release_bytes_v1(bytes, length);
        errno = saved;
        if (count > 0 || !reml_io_file_error(file)) return reml_result_ok_payload(reml_box_i64((int64_t)count));
#else
        return reml_effect_io_error(failed_operation, "io.unsupported_platform", "Io.write provider is unavailable", handle->path_value, NULL);
#endif
    } else if (reml_io_file_flush(file) == 0) {
        return reml_result_ok_payload(NULL);
    }
    return reml_effect_io_error(failed_operation, reml_io_errno_code(), "IoHandle operation failed", handle->path_value, NULL);
}

void* reml_std_io_effect_v1(const char* effect, void* payload, uint64_t launch) {
    const char* operation = effect;
    if (strncmp(effect, REML_STANDARD_IO_PREFIX, sizeof(REML_STANDARD_IO_PREFIX) - 1) == 0) {
        operation += sizeof(REML_STANDARD_IO_PREFIX) - 1;
    } else if (strncmp(effect, "Io::", 4) == 0) {
        operation += 4;
    }
    if (strcmp(operation, "log") == 0) {
#if defined(REML_RUNTIME_RUST_EMBEDDED)
        const char* error = reml_standard_io_log_v1(launch, payload);
        if (error == NULL) return reml_result_ok_payload(NULL);
        return reml_io_diagnostic_with_layout(error, "Io.log failed", 0, true);
#else
        return reml_io_diagnostic_with_layout("io.unsupported_platform", "Io.log is unavailable", 0, true);
#endif
    }
    if (strcmp(operation, "flush") == 0 || strcmp(operation, "close") == 0) {
        return reml_effect_io_handle(operation, payload, NULL, launch);
    }
    if (strcmp(operation, "open") == 0 || strcmp(operation, "read") == 0 || strcmp(operation, "write") == 0) {
        if (payload != NULL && reml_get_type_tag(payload) == REML_TAG_TUPLE) {
            reml_tuple_t* args = payload;
            if (args->len == 2 && args->items != NULL) {
                if (strcmp(operation, "open") == 0) return reml_effect_io_open(args->items[0], args->items[1], launch);
                return reml_effect_io_handle(operation, args->items[0], args->items[1], launch);
            }
        }
    }
    return reml_effect_io_error(operation, "io.invalid_input", "Io operation or payload is invalid", NULL, NULL);
}
