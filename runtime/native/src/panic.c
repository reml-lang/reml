/**
 * @file panic.c
 * @brief Runtime panic reporting and abnormal exit.
 *
 * Records audit information, prints a diagnostic to stderr, and exits on an unrecoverable error.
 */

#include <stddef.h>
#include "../include/reml_runtime.h"
#include "../include/reml_os.h"
#include "../include/reml_platform.h"
#include <errno.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

extern void* List_u002Eempty(void);
extern void* Map_u002Eempty_map(void);

#ifdef REML_PLATFORM_WINDOWS
#include <windows.h>
#else
#include <sys/types.h>
#include <unistd.h>
#endif

/**
 * @brief Formats the current time in the local time zone.
 *
 * @param[out] buffer Receives the formatted time.
 * @param[in] buffer_size Buffer capacity in bytes.
 */
static void reml_format_timestamp(char* buffer, size_t buffer_size) {
    time_t now = time(NULL);
    struct tm tm_info;
#ifdef REML_PLATFORM_WINDOWS
    if (localtime_s(&tm_info, &now) != 0) {
        memset(&tm_info, 0, sizeof(tm_info));
    }
#else
    struct tm* tmp = localtime(&now);
    if (tmp == NULL) {
        memset(&tm_info, 0, sizeof(tm_info));
    } else {
        tm_info = *tmp;
    }
#endif
    if (strftime(buffer, buffer_size, "%Y-%m-%d %H:%M:%S", &tm_info) == 0) {
        snprintf(buffer, buffer_size, "unknown");
    }
}

/** @brief Gets the current process ID. */
static unsigned long reml_get_process_id(void) {
#ifdef REML_PLATFORM_WINDOWS
    return (unsigned long)GetCurrentProcessId();
#else
    return (unsigned long)getpid();
#endif
}

/** @brief Emits a panic completion audit event if a fiber is running. */
static void reml_emit_fiber_panic_audit(void) {
    reml_fiber_context_t* ctx = reml_fiber_current();
    if (ctx == NULL) {
        return;
    }
    if (ctx->fiber_id == 0) {
        return;
    }
    reml_std_system_audit_fiber_completed(
        ctx->fiber_id,
        0,
        0,
        REML_FIBER_STATUS_DONE,
        2u
    );
}

static void reml_report_panic(const char* msg, size_t message_size) {
    reml_emit_fiber_panic_audit();
    // Get the timestamp.
    char time_buf[64];
    reml_format_timestamp(time_buf, sizeof(time_buf));

    // Get the process ID.
    unsigned long pid = reml_get_process_id();

    // Print the diagnostic to stderr.
    reml_os_file_t stderr_file = reml_os_stderr();

    const char* banner_top = "\n===============================================\n";
    const char* banner_mid = "PANIC: Runtime Error\n===============================================\n";
    const char* banner_bottom = "===============================================\n\n";

    reml_os_file_write_all(&stderr_file, banner_top, strlen(banner_top));
    reml_os_file_write_all(&stderr_file, banner_mid, strlen(banner_mid));

    char line_buffer[256];
    int length = snprintf(line_buffer, sizeof(line_buffer), "Time:    %s\n", time_buf);
    if (length > 0) {
        reml_os_file_write_all(&stderr_file, line_buffer, (size_t)length);
    }
    length = snprintf(line_buffer, sizeof(line_buffer), "PID:     %lu\n", pid);
    if (length > 0) {
        reml_os_file_write_all(&stderr_file, line_buffer, (size_t)length);
    }
    const char prefix[] = "Message: ";
    reml_os_file_write_all(&stderr_file, prefix, sizeof(prefix) - 1);
    reml_os_file_write_all(&stderr_file, msg, message_size);
    reml_os_file_write_all(&stderr_file, "\n", 1);

    reml_os_file_write_all(&stderr_file, banner_bottom, strlen(banner_bottom));
}

/** Legacy C runtime entry point that takes a NUL-terminated message and exits with failure. */
void panic(const char* msg) {
    const char* message = msg ? msg : "(null)";
    reml_report_panic(message, strlen(message));
    exit(1);
}

typedef struct reml_capability_denial {
    const char* id;
    const char* required_stage;
    const char* actual_stage;
    bool attribute_requirement;
} reml_capability_denial_t;

typedef struct reml_returned_error {
    void* result;
    struct reml_returned_error* next;
} reml_returned_error_t;

typedef struct reml_cleanup_failure {
    reml_string_t message;
    const char* code;
    reml_capability_denial_t denial;
    uint64_t generation;
    int32_t async_error_kind;
    reml_returned_error_t* returned_errors;
    struct reml_cleanup_failure* next;
} reml_cleanup_failure_t;

/**
 * `scope` の子の失敗による退出。`panic` と同じ経路で後始末をし、`generation` を進めて表す。
 * 別の `panic` の後始末の中でも起きるので、元の `generation` を覚えておく。
 */
typedef struct reml_scope_exit {
    void* returned;              /* 関数の戻り値にする `Err`。`scope` が閉じるまでは NULL */
    size_t function_depth;       /* 関数が動いている後始末の深さ */
    uint64_t base_generation;
    reml_cleanup_failure_t* previous_failure;   /* 退出を始める前の、最後の後始末の失敗 */
    void* handle;                /* 対象の計算から抜ける `handle` の範囲。`scope` の退出では NULL */
    uint64_t escape_kind;        /* `handle` の外で行う制御 */
    struct reml_scope_exit* outer;
} reml_scope_exit_t;

typedef struct reml_panic_state {
    uint64_t generation;
    reml_string_t message;
    reml_capability_denial_t denial;
    const char* storage_reason;
    size_t cleanup_depth;
    bool task_cancellation;
    bool primary_cleanup_failure;
    reml_returned_error_t* returned_errors;
    reml_cleanup_failure_t* failures;
    reml_cleanup_failure_t* failures_tail;
    bool failures_truncated;
    reml_scope_exit_t* scope_exits;   /* `scope` の子の失敗で抜けている途中の関数。内側が先頭 */
} reml_panic_state_t;

/*
 * The panic state is thread-local. Generated code on Mach-O and ELF targets reads
 * `generation` directly through `reml_panic_state_tls` (see `read_generation` in
 * compiler/backend/llvm/src/codegen/panic_flow.rs), so the symbol must stay exported
 * and `generation` must stay the first field.
 */
REML_THREAD_LOCAL reml_panic_state_t reml_panic_state_tls;
#define g_panic reml_panic_state_tls
_Static_assert(offsetof(reml_panic_state_t, generation) == 0,
               "generated code reads generation at offset 0");

bool reml_panic_in_cleanup(void) {
    return g_panic.cleanup_depth != 0;
}

size_t reml_panic_cleanup_depth(void) {
    return g_panic.cleanup_depth;
}

uint64_t reml_panic_generation(void) {
    return g_panic.generation;
}

void reml_panic_cleanup_enter(void) {
    ++g_panic.cleanup_depth;
}

void reml_panic_cleanup_leave(void) {
    if (g_panic.cleanup_depth != 0) {
        --g_panic.cleanup_depth;
    }
}

void reml_panic_keep_returned_error_v1(void* result, uint64_t before) {
    if (g_panic.generation <= before || !reml_is_ctor_Err(result)) {
        return;
    }
    reml_returned_error_t** returned_errors = NULL;
    if (before == 0 && g_panic.primary_cleanup_failure) {
        returned_errors = &g_panic.returned_errors;
    } else {
        for (reml_cleanup_failure_t* failure = g_panic.failures; failure; failure = failure->next) {
            if (failure->generation == before + 1) {
                returned_errors = &failure->returned_errors;
                break;
            }
        }
    }
    if (!returned_errors || (*returned_errors && (*returned_errors)->result == result)) {
        return;
    }
    reml_returned_error_t* error = malloc(sizeof(*error));
    if (!error) {
        g_panic.failures_truncated = true;
        return;
    }
    inc_ref(result);
    *error = (reml_returned_error_t){ result, *returned_errors };
    *returned_errors = error;
}

static void reml_panic_record_kind(
    reml_string_t message, reml_capability_denial_t denial, int32_t async_error_kind,
    const char* cleanup_code
) {
    if (g_panic.generation == 0) {
        reml_string_retain(message);
        g_panic.message = message;
        g_panic.denial = denial;
        g_panic.primary_cleanup_failure = g_panic.cleanup_depth != 0;
    } else {
        reml_cleanup_failure_t* failure = malloc(sizeof(*failure));
        if (failure) {
            reml_string_retain(message);
            *failure = (reml_cleanup_failure_t){
                .message = message,
                .code = cleanup_code,
                .denial = denial,
                .generation = g_panic.generation + 1,
                .async_error_kind = async_error_kind,
            };
            if (g_panic.failures_tail) {
                g_panic.failures_tail->next = failure;
            } else {
                g_panic.failures = failure;
            }
            g_panic.failures_tail = failure;
        } else {
            g_panic.failures_truncated = true;
        }
    }
    // Cleanup calls also distinguish a panic already in progress from one caused by the call.
    ++g_panic.generation;
}

static void reml_panic_record(reml_string_t message, reml_capability_denial_t denial) {
    reml_panic_record_kind(message, denial, 0, NULL); /* TaskFailure */
}

void reml_panic_record_task_cleanup_incomplete_v1(void) {
    if (g_panic.task_cancellation) {
        const char* message = "task race cleanup did not complete";
        reml_panic_record_kind(
            (reml_string_t){message, (int64_t)strlen(message)},
            (reml_capability_denial_t){0}, 13 /* CleanupIncomplete */, NULL
        );
    }
}

void reml_panic_raise(const char* data, int64_t length) {
    reml_string_t message = data && length >= 0 ? (reml_string_t){ data, length }
                                                : (reml_string_t){ "panic", 5 };
    reml_panic_record(message, (reml_capability_denial_t){0});
}

void reml_panic_raise_storage_v1(const char* reason, const char* data, int64_t length) {
    const char* code = reason && *reason ? reason : NULL;
    if (g_panic.generation == 0) {
        g_panic.storage_reason = code;
    }
    reml_panic_record_kind((reml_string_t){data, length}, (reml_capability_denial_t){0}, 0, code);
}

void reml_panic_record_io_close_failure_v1(void) {
    if (g_panic.generation == 0) {
        return;
    }
    static const char message[] = "close failed (Io.close)";
    reml_panic_record_kind(
        (reml_string_t){ message, sizeof(message) - 1 }, (reml_capability_denial_t){0},
        0 /* TaskFailure */, "io.close_failed"
    );
}

void reml_panic_record_process_cleanup_incomplete_v1(void* message) {
    if (g_panic.generation != 0) {
        reml_panic_record_kind(
            reml_unbox_string(message), (reml_capability_denial_t){0},
            13 /* CleanupIncomplete */, "process.cleanup_incomplete"
        );
    }
}

void reml_panic_record_scheduler_restore_failure_v1(void* message) {
    if (g_panic.generation != 0) {
        reml_panic_record_kind(
            reml_unbox_string(message), (reml_capability_denial_t){0},
            13 /* CleanupIncomplete */, "runtime.realtime.scheduler.restore_failed"
        );
    }
}

bool reml_panic_raise_task_cancellation(reml_string_t reason) {
    if (g_panic.generation != 0 || g_panic.cleanup_depth != 0) {
        return false;
    }
    if (!reason.data) {
        reason = (reml_string_t){ "task is cancelled", sizeof("task is cancelled") - 1 };
    }
    reml_panic_record(reason, (reml_capability_denial_t){0});
    g_panic.task_cancellation = true;
    return true;
}

static void reml_panic_raise_capability_denial(
    const char* id, const char* required_stage, const char* actual_stage, bool attribute_requirement
) {
    const char* message = actual_stage ? "実行時権限のStageが不足しています"
                                       : "必要な実行時権限が付与されていません";
    reml_panic_record((reml_string_t){ message, (int64_t)strlen(message) },
                      (reml_capability_denial_t){ id, required_stage, actual_stage, attribute_requirement });
}

void reml_panic_raise_capability_denied_v1(
    const char* id, const char* required_stage, const char* actual_stage
) {
    reml_panic_raise_capability_denial(id, required_stage, actual_stage, false);
}

void reml_panic_raise_attribute_capability_denied_v1(
    const char* id, const char* required_stage, const char* actual_stage
) {
    reml_panic_raise_capability_denial(id, required_stage, actual_stage, true);
}

static const char* capability_denial_code(reml_capability_denial_t denial) {
    return denial.attribute_requirement && denial.actual_stage
        ? "execution.capability.stage_insufficient"
        : "execution.capability.denied";
}

static void write_panic_text(reml_os_file_t* stream, const char* text) {
    reml_os_file_write_all(stream, text, strlen(text));
}

static void write_panic_json_string(reml_os_file_t* stream, reml_string_t message) {
    write_panic_text(stream, "\"");
    size_t start = 0;
    size_t length = (size_t)message.length;
    for (size_t index = 0; index < length; index++) {
        unsigned char byte = (unsigned char)message.data[index];
        if (byte >= 32 && byte != '"' && byte != '\\') {
            continue;
        }
        if (index > start) {
            reml_os_file_write_all(stream, message.data + start, index - start);
        }
        char escaped[7];
        snprintf(escaped, sizeof(escaped), "\\u%04x", (unsigned int)byte);
        write_panic_text(stream, escaped);
        start = index + 1;
    }
    if (length > start) {
        reml_os_file_write_all(stream, message.data + start, length - start);
    }
    write_panic_text(stream, "\"");
}

static void write_denial_details(reml_os_file_t* stream, reml_capability_denial_t denial) {
    if (!denial.id) {
        return;
    }
    write_panic_text(stream, ",\"required_capability\":");
    write_panic_json_string(stream, (reml_string_t){ denial.id, (int64_t)strlen(denial.id) });
    write_panic_text(stream, ",\"required_stage\":");
    write_panic_json_string(stream, (reml_string_t){ denial.required_stage,
                                                     (int64_t)strlen(denial.required_stage) });
    if (denial.actual_stage) {
        write_panic_text(stream, ",\"reason\":\"stage_mismatch\",\"actual_stage\":");
        write_panic_json_string(stream, (reml_string_t){ denial.actual_stage,
                                                         (int64_t)strlen(denial.actual_stage) });
    } else {
        write_panic_text(stream, ",\"reason\":\"grant_missing\"");
    }
}

#define REML_PANIC_VALUE_BYTES 1024
#define REML_PANIC_MESSAGE_BYTES (REML_PANIC_VALUE_BYTES + sizeof("Err(…)"))

typedef struct {
    char data[REML_PANIC_VALUE_BYTES];
    size_t length;
    bool truncated;
} reml_panic_value_t;

static void append_panic_value(reml_panic_value_t* output, const char* data, size_t length) {
    const size_t remaining = sizeof(output->data) - output->length;
    if (length > remaining) {
        length = remaining;
        while (length && ((unsigned char)data[length] & 0xc0) == 0x80) {
            --length;
        }
        output->truncated = true;
    }
    if (length) {
        memcpy(output->data + output->length, data, length);
        output->length += length;
    }
}

static void append_panic_literal(reml_panic_value_t* output, const char* data) {
    append_panic_value(output, data, strlen(data));
}

static void render_panic_value(reml_panic_value_t* output, void* value, unsigned depth);

static void render_panic_items(reml_panic_value_t* output, void** items, int64_t count,
                               const char* open, const char* close, unsigned depth) {
    append_panic_literal(output, open);
    for (int64_t index = 0; index < count && !output->truncated; ++index) {
        if (index) append_panic_literal(output, ", ");
        render_panic_value(output, items[index], depth + 1);
    }
    append_panic_literal(output, close);
}

static void render_panic_value(reml_panic_value_t* output, void* value, unsigned depth) {
    if (output->truncated) return;
    if (depth == 32) {
        output->truncated = true;
        return;
    }
    if (!value) {
        append_panic_literal(output, "()");
        return;
    }
    char number[64];
    switch (reml_get_type_tag(value)) {
        case REML_TAG_STRING: {
            reml_string_t string = reml_unbox_string(value);
            append_panic_value(output, string.data, (size_t)string.length);
            return;
        }
        case REML_TAG_INT: {
            int64_t integer = reml_unbox_i64(value);
            if (reml_boxed_int_is_unsigned(value)) {
                snprintf(number, sizeof(number), "%" PRIu64, (uint64_t)integer);
            } else {
                snprintf(number, sizeof(number), "%" PRId64, integer);
            }
            break;
        }
        case REML_TAG_FLOAT:
            snprintf(number, sizeof(number), "%.17g", reml_unbox_float(value));
            break;
        case REML_TAG_BOOL:
            append_panic_literal(output, reml_unbox_bool(value) ? "true" : "false");
            return;
        case REML_TAG_CHAR:
            snprintf(number, sizeof(number), "U+%04" PRIX32, reml_unbox_char(value));
            break;
        case REML_TAG_ADT: {
            void* payload = reml_adt_payload(value);
            reml_string_t name;
            if (reml_source_metadata_adt(value, &name)) {
                append_panic_value(output, name.data, (size_t)name.length);
            } else {
                append_panic_literal(output, "<variant>");
            }
            if (payload) {
                append_panic_literal(output, "(");
                render_panic_value(output, payload, depth + 1);
                append_panic_literal(output, ")");
            }
            return;
        }
        case REML_TAG_RECORD: {
            reml_record_t* record = value;
            reml_string_t schema = {0};
            reml_source_metadata_record(value, &schema);
            append_panic_literal(output, "{");
            for (int64_t index = 0; index < record->field_count && !output->truncated; ++index) {
                if (index) append_panic_literal(output, ", ");
                if (schema.length > 0) {
                    const char* separator = memchr(schema.data, '\x1f', (size_t)schema.length);
                    const size_t length = separator ? (size_t)(separator - schema.data) : (size_t)schema.length;
                    append_panic_value(output, schema.data, length);
                    append_panic_literal(output, ": ");
                    schema.length -= (int64_t)length + (separator != NULL);
                    schema.data = separator ? separator + 1 : NULL;
                }
                render_panic_value(output, record->values[index], depth + 1);
            }
            append_panic_literal(output, "}");
            return;
        }
        case REML_TAG_TUPLE: {
            reml_tuple_t* tuple = value;
            render_panic_items(output, tuple->items, tuple->len, "(", ")", depth);
            return;
        }
        case REML_TAG_ARRAY: {
            reml_array_t* array = value;
            render_panic_items(output, array->items, array->len, "[", "]", depth);
            return;
        }
        case REML_TAG_LIST: {
            append_panic_literal(output, "[");
            for (reml_list_node_t* node = value; node && !output->truncated; node = node->tail) {
                if (node != value) append_panic_literal(output, ", ");
                render_panic_value(output, node->head, depth + 1);
            }
            append_panic_literal(output, "]");
            return;
        }
        default:
            snprintf(number, sizeof(number), "<runtime value tag %u>", (unsigned)reml_get_type_tag(value));
            break;
    }
    append_panic_literal(output, number);
}

static void write_cleanup_failure(reml_os_file_t* stream, reml_string_t message,
                                  reml_capability_denial_t denial, const char* code) {
    write_panic_text(stream, "{\"code\":\"");
    if (denial.id) {
        code = capability_denial_code(denial);
    }
    write_panic_text(stream, code ? code : "execution.program.panic");
    write_panic_text(stream, "\",\"message\":");
    write_panic_json_string(stream, message);
    write_denial_details(stream, denial);
    write_panic_text(stream, "}");
}

static reml_string_t render_returned_error(void* result, reml_panic_value_t* payload,
                                           char buffer[REML_PANIC_MESSAGE_BYTES]) {
    render_panic_value(payload, reml_adt_payload(result), 0);
    memcpy(buffer, "Err(", 4);
    memcpy(buffer + 4, payload->data, payload->length);
    const char* end = payload->truncated ? "…)" : ")";
    const size_t end_length = strlen(end);
    memcpy(buffer + 4 + payload->length, end, end_length);
    return (reml_string_t){buffer, (int64_t)(4 + payload->length + end_length)};
}

static void write_returned_cleanup_errors(reml_os_file_t* stream, const reml_returned_error_t* error,
                                          const char** separator) {
    for (; error; error = error->next) {
        reml_panic_value_t payload = {0};
        char buffer[REML_PANIC_MESSAGE_BYTES];
        reml_string_t message = render_returned_error(error->result, &payload, buffer);
        write_panic_text(stream, *separator);
        write_cleanup_failure(stream, message, (reml_capability_denial_t){0}, NULL);
        *separator = ",";
    }
}

static void report_panic_details(reml_string_t primary, const reml_panic_value_t* returned_error) {
    reml_os_file_t stream = reml_os_stderr();
    if (returned_error) {
        write_panic_text(&stream, "Cleanup failure: ");
        reml_os_file_write_all(&stream, g_panic.message.data, (size_t)g_panic.message.length);
        write_panic_text(&stream, "\n");
    }
    for (reml_cleanup_failure_t* failure = g_panic.failures; failure; failure = failure->next) {
        write_panic_text(&stream, "Cleanup failure: ");
        reml_os_file_write_all(&stream, failure->message.data, (size_t)failure->message.length);
        write_panic_text(&stream, "\n");
    }

    write_panic_text(&stream, "REML_PANIC_DIAGNOSTIC_V1 {\"message\":");
    write_panic_json_string(&stream, primary);
    if (returned_error) {
        write_panic_text(&stream, ",\"failure_origin\":\"body\",\"body_error\":");
        write_panic_json_string(&stream, (reml_string_t){returned_error->data, (int64_t)returned_error->length});
        if (returned_error->truncated) {
            write_panic_text(&stream, ",\"body_error_truncated\":true");
        }
    } else if (g_panic.denial.id) {
        write_panic_text(&stream, ",\"code\":\"");
        write_panic_text(&stream, capability_denial_code(g_panic.denial));
        write_panic_text(&stream, "\"");
        write_denial_details(&stream, g_panic.denial);
    } else if (g_panic.storage_reason) {
        write_panic_text(&stream, ",\"reason\":");
        write_panic_json_string(&stream, (reml_string_t){g_panic.storage_reason,
                                                       (int64_t)strlen(g_panic.storage_reason)});
    }
    if (g_panic.primary_cleanup_failure && !returned_error) {
        write_panic_text(&stream, ",\"failure_origin\":\"cleanup\"");
    }
    if (g_panic.failures || returned_error) {
        write_panic_text(&stream, ",\"cleanup_failures\":[");
        const char* separator = "";
        if (returned_error) {
            write_returned_cleanup_errors(&stream, g_panic.returned_errors->next, &separator);
            write_panic_text(&stream, separator);
            write_cleanup_failure(&stream, g_panic.message, g_panic.denial, NULL);
            separator = ",";
        }
        for (reml_cleanup_failure_t* failure = g_panic.failures; failure; failure = failure->next) {
            write_returned_cleanup_errors(&stream, failure->returned_errors, &separator);
            write_panic_text(&stream, separator);
            write_cleanup_failure(&stream, failure->message, failure->denial, failure->code);
            separator = ",";
        }
        write_panic_text(&stream, "]");
    }
    if (g_panic.failures_truncated) {
        write_panic_text(&stream, ",\"cleanup_failures_truncated\":true");
    }
    write_panic_text(&stream, "}\n");
}

static void release_returned_errors(reml_returned_error_t* error) {
    while (error) {
        reml_returned_error_t* next = error->next;
        dec_ref(error->result);
        free(error);
        error = next;
    }
}

static void reml_panic_state_release(reml_panic_state_t* state) {
    while (state->scope_exits) {
        reml_scope_exit_t* exit = state->scope_exits;
        state->scope_exits = exit->outer;
        dec_ref(exit->returned);
        free(exit);
    }
    release_returned_errors(state->returned_errors);
    if (state->generation != 0) {
        reml_string_release(state->message);
    }
    while (state->failures) {
        reml_cleanup_failure_t* failure = state->failures;
        state->failures = failure->next;
        reml_string_release(failure->message);
        release_returned_errors(failure->returned_errors);
        free(failure);
    }
}

void* reml_panic_take_task_failure(bool include_cancellation) {
    if (g_panic.generation == 0 || (!include_cancellation && g_panic.task_cancellation)) {
        return NULL;
    }
    reml_panic_state_t* failure = malloc(sizeof(*failure));
    if (!failure) {
        reml_panic_finish();
        return NULL;
    }
    *failure = g_panic;
    g_panic = (reml_panic_state_t){.cleanup_depth = failure->cleanup_depth};
    return failure;
}

void reml_panic_restore_task_failure(void* value) {
    reml_panic_state_t* cancellation = value;
    if (g_panic.generation == 0) {
        size_t cleanup_depth = g_panic.cleanup_depth;
        g_panic = *cancellation;
        g_panic.cleanup_depth = cleanup_depth;
        g_panic.primary_cleanup_failure = cleanup_depth != 0;
    } else {
        reml_panic_record(cancellation->message, cancellation->denial);
        for (reml_cleanup_failure_t* failure = cancellation->failures; failure; failure = failure->next) {
            reml_panic_record_kind(failure->message, failure->denial, failure->async_error_kind,
                                   failure->code);
        }
        reml_panic_state_release(cancellation);
    }
    free(cancellation);
}

void reml_panic_dispose_task_failure(void* value) {
    reml_panic_state_t* cancellation = value;
    if (cancellation) {
        reml_panic_state_release(cancellation);
        free(cancellation);
    }
}

bool reml_panic_task_failure_is_cancellation(void* value) {
    return ((reml_panic_state_t*)value)->task_cancellation;
}

/** 別のタスクをこのスレッドで動かす間、進行中の `panic` と後始末の状態を外しておく。 */
void* reml_panic_detach_state(void) {
    if (g_panic.generation == 0 && g_panic.cleanup_depth == 0) {
        return NULL;
    }
    reml_panic_state_t* state = malloc(sizeof(*state));
    if (!state) {
        panic("panic state allocation failed");
    }
    *state = g_panic;
    g_panic = (reml_panic_state_t){0};
    return state;
}

void reml_panic_attach_state(void* state) {
    if (state) {
        reml_panic_state_release(&g_panic);
        g_panic = *(reml_panic_state_t*)state;
        free(state);
    }
}

static void reml_panic_push_scope_exit(void* returned, size_t function_depth) {
    reml_scope_exit_t* exit = malloc(sizeof(*exit));
    if (!exit) {
        panic("scope exit allocation failed");
    }
    *exit = (reml_scope_exit_t){
        .returned = returned,
        .function_depth = function_depth,
        .base_generation = g_panic.generation,
        .previous_failure = g_panic.failures_tail,
        .outer = g_panic.scope_exits,
    };
    g_panic.scope_exits = exit;
    ++g_panic.generation;
}

/** 子が失敗した `scope` の本体を中断する。`reml_panic_resolve_scope` が、子の失敗へ置き換える。 */
void reml_panic_interrupt_scope(size_t function_depth) {
    if (g_panic.generation == 0) {
        static const char message[] = "a task in the scope failed";
        g_panic.message = (reml_string_t){message, sizeof(message) - 1};
        reml_string_retain(g_panic.message);
        g_panic.task_cancellation = true;
    }
    reml_panic_push_scope_exit(NULL, function_depth);
}

/** `scope` の中断なら、その記録を外して true を返す。 */
static bool reml_panic_pop_interruption(uint64_t base_generation) {
    reml_scope_exit_t* exit = g_panic.scope_exits;
    if (!exit || exit->handle || exit->returned || exit->base_generation != base_generation) {
        return false;
    }
    g_panic.scope_exits = exit->outer;
    free(exit);
    return true;
}

/** `failure` を、進行中の `panic` の代わりか、その後始末の失敗として加える。 */
static void reml_panic_raise_scope_failure(reml_panic_state_t* failure, size_t function_depth, uint64_t base) {
    if (base != 0) {
        reml_panic_restore_task_failure(failure);
        return;
    }
    reml_panic_state_t next = *failure;
    free(failure);
    next.cleanup_depth = g_panic.cleanup_depth;
    next.primary_cleanup_failure = function_depth != 0;
    next.generation += g_panic.generation;
    if (next.failures_tail) {
        next.failures_tail->next = g_panic.failures;
    } else {
        next.failures = g_panic.failures;
    }
    if (g_panic.failures_tail) {
        next.failures_tail = g_panic.failures_tail;
    }
    g_panic.failures = NULL;
    reml_panic_state_release(&g_panic);
    g_panic = next;
}

/**
 * 閉じた `scope` の子の失敗を、呼び出し元へ伝える。`failure` と `returned` の所有権を受け取る。
 *
 * 本体が自分で `panic` したときと、`scope` を持つタスク自身が取り消されたときは、そちらを残す。
 * `base_generation` は `scope` を始めたときの値で、その後に `panic` が起きたかを見分ける。
 */
void reml_panic_resolve_scope(
    void* failure, void* returned, size_t function_depth, uint64_t base_generation,
    bool owner_cancelled
) {
    reml_scope_exit_t* exit = g_panic.scope_exits;
    reml_cleanup_failure_t* previous_failure =
        exit && !exit->returned ? exit->previous_failure : g_panic.failures_tail;
    bool interrupted = reml_panic_pop_interruption(base_generation);
    if (owner_cancelled || (g_panic.generation != base_generation && !interrupted)) {
        reml_panic_dispose_task_failure(failure);
        dec_ref(returned);
        return;
    }
    if (failure) {
        dec_ref(returned);
        reml_panic_raise_scope_failure(failure, function_depth, base_generation);
        return;
    }
    if (g_panic.generation == 0) {
        static const char message[] = "scope returned an error";
        g_panic.message = (reml_string_t){message, sizeof(message) - 1};
        reml_string_retain(g_panic.message);
    }
    reml_panic_push_scope_exit(returned, function_depth);
    g_panic.scope_exits->base_generation = base_generation;
    g_panic.scope_exits->previous_failure = previous_failure;
}

/**
 * 先頭の退出を外し、`panic` の状態を退出の前へ戻す。退出が完了したら true を返す。
 *
 * 途中の `defer` が失敗していたら、`returned` を手放し、その失敗を `panic` として続ける。
 */
static bool reml_panic_finish_exit(void) {
    reml_scope_exit_t* exit = g_panic.scope_exits;
    void* returned = exit->returned;
    uint64_t base_generation = exit->base_generation;
    reml_cleanup_failure_t* previous = exit->previous_failure;
    bool is_error = !exit->handle || exit->escape_kind == REML_HANDLE_ESCAPE_PROPAGATE;
    g_panic.scope_exits = exit->outer;
    free(exit);
    reml_cleanup_failure_t* failure = previous ? previous->next : g_panic.failures;
    if (!failure) {
        if (base_generation == 0) {
            size_t cleanup_depth = g_panic.cleanup_depth;
            reml_panic_state_release(&g_panic);
            g_panic = (reml_panic_state_t){ .cleanup_depth = cleanup_depth };
        } else {
            g_panic.generation = base_generation;
        }
        return true;
    }
    if (base_generation != 0) {
        dec_ref(returned);
        return false;
    }
    /* 戻る途中の `defer` が失敗した。通常の `return` と同じく、その失敗を主とする。 */
    g_panic.failures = failure->next;
    if (!g_panic.failures) {
        g_panic.failures_tail = NULL;
    }
    g_panic.message = failure->message;
    g_panic.denial = failure->denial;
    g_panic.task_cancellation = false;
    g_panic.primary_cleanup_failure = true;
    reml_returned_error_t* error = is_error && returned ? malloc(sizeof(*error)) : NULL;
    if (error) {
        *error = (reml_returned_error_t){ returned, failure->returned_errors };
        g_panic.returned_errors = error;
    } else {
        g_panic.returned_errors = failure->returned_errors;
        dec_ref(returned);
        g_panic.failures_truncated |= is_error && returned;
    }
    free(failure);
    return false;
}

/** 関数の出口で、`scope` が返す `Err` を取り出す。なければ NULL を返し、`panic` を続ける。 */
void* reml_panic_take_scope_return_v1(void) {
    reml_scope_exit_t* exit = g_panic.scope_exits;
    if (!exit || exit->handle || !exit->returned || exit->function_depth != g_panic.cleanup_depth) {
        return NULL;
    }
    void* returned = exit->returned;
    return reml_panic_finish_exit() ? returned : NULL;
}

/** `handle` の対象の計算から抜け始める。`value` の所有権を受け取る。 */
void reml_effect_handle_escape_v1(void* scope, uint64_t kind, void* value) {
    if (g_panic.generation == 0) {
        static const char message[] = "a handled computation left its handler";
        g_panic.message = (reml_string_t){message, sizeof(message) - 1};
        reml_string_retain(g_panic.message);
    }
    reml_panic_push_scope_exit(value, g_panic.cleanup_depth);
    g_panic.scope_exits->handle = scope;
    g_panic.scope_exits->escape_kind = kind;
}

/** 対象の計算の出口で、中の `scope` が返す `Err` を、`handle` の外の関数の戻り値にする。 */
void reml_effect_handle_escape_scope_error_v1(void* scope) {
    void* returned = reml_panic_take_scope_return_v1();
    if (returned) {
        reml_effect_handle_escape_v1(scope, REML_HANDLE_ESCAPE_PROPAGATE, returned);
    }
}

/** `scope` から抜けてきた制御を受け取る。通常の完了と `panic` の途中では、種類は 0 になる。 */
void reml_effect_handle_take_escape(void* scope, reml_handle_escape_t* escape) {
    *escape = (reml_handle_escape_t){0};
    reml_scope_exit_t* exit = g_panic.scope_exits;
    if (!exit || exit->handle != scope) {
        return;
    }
    reml_handle_escape_t taken = {exit->escape_kind, exit->returned};
    if (reml_panic_finish_exit()) {
        *escape = taken;
    }
}

/** Clears a failure at a C library boundary without unwinding C frames. */
bool reml_c_export_clear_panic_v1(void) {
    if (g_panic.generation == 0) {
        return false;
    }
    size_t cleanup_depth = g_panic.cleanup_depth;
    reml_panic_state_release(&g_panic);
    g_panic = (reml_panic_state_t){ .cleanup_depth = cleanup_depth };
    return true;
}

void* reml_panic_task_failure_result(void* value, bool structural) {
    reml_panic_state_t* cancellation = value;
    void* cause = List_u002Eempty();
    void* metadata = Map_u002Eempty_map();
    for (reml_cleanup_failure_t* failure = cancellation->failures; failure; failure = failure->next) {
        void* kind = reml_adt_new(failure->async_error_kind, NULL);
        reml_string_retain(failure->message);
        void* message = reml_box_string(failure->message);
        void* origin = reml_adt_new(0, NULL); /* Task */
        void* native_fields[] = {kind, message, origin, NULL, metadata};
        void* structural_fields[] = {kind, message, metadata, origin, NULL};
        void* link = reml_record_from(5, structural ? structural_fields : native_fields);
        void* appended = List_u002Epush_back(cause, link);
        dec_ref(cause);
        dec_ref(link);
        dec_ref(kind);
        dec_ref(message);
        dec_ref(origin);
        cause = appended;
    }
    void* kind = reml_adt_new(cancellation->task_cancellation ? 1 : 0, NULL);
    reml_string_retain(cancellation->message);
    void* message = reml_box_string(cancellation->message);
    void* native_fields[] = {kind, message, NULL, cause, metadata};
    void* structural_fields[] = {cause, kind, message, metadata, NULL};
    void* error = reml_record_from(5, structural ? structural_fields : native_fields);
    dec_ref(kind);
    dec_ref(message);
    dec_ref(cause);
    dec_ref(metadata);
    reml_panic_dispose_task_failure(cancellation);
    return reml_result_err_payload(error);
}

static bool callback_call_isolated(
    void* closure, int64_t argc, void** argv, void** result, void** reason
) {
    reml_panic_state_t outer = g_panic;
    g_panic = (reml_panic_state_t){0};
    void* returned = reml_call_propagating(closure, argc, argv);
    reml_panic_state_t inner = g_panic;
    g_panic = outer;
    if (reason != NULL) {
        *reason = NULL;
        if (inner.generation != 0) {
            reml_string_retain(inner.message);
            *reason = reml_box_string(inner.message);
        }
    }
    reml_panic_state_release(&inner);
    *result = inner.generation == 0 ? returned : NULL;
    return inner.generation == 0;
}

/** Isolates a panic raised in a C callback from the outer Reml panic state. */
bool reml_callback_call_isolated_v1(void* closure, int64_t argc, void** argv, void** result) {
    return callback_call_isolated(closure, argc, argv, result, NULL);
}

bool reml_callback_call_with_panic_reason_v1(
    void* closure, int64_t argc, void** argv, void** result, void** reason
) {
    return callback_call_isolated(closure, argc, argv, result, reason);
}

void reml_panic_finish(void) {
    if (g_panic.generation == 0) {
        reml_native_task_drain_spawned_v1();
        return;
    }
    reml_string_t message = g_panic.message;
    reml_panic_value_t returned_error = {0};
    char body_message[REML_PANIC_MESSAGE_BYTES];
    if (g_panic.returned_errors) {
        message = render_returned_error(g_panic.returned_errors->result, &returned_error, body_message);
    }
    reml_report_panic(message.data, (size_t)message.length);
    if (g_panic.task_cancellation || g_panic.denial.id || g_panic.storage_reason || g_panic.primary_cleanup_failure
        || g_panic.failures || g_panic.failures_truncated) {
        report_panic_details(message, g_panic.returned_errors ? &returned_error : NULL);
    }
    reml_panic_state_release(&g_panic);
    exit(1);
}

/** Prints the compiler-generated initialization cycle diagnostic on one line. */
void reml_module_initialization_cycle(const char* diagnostic) {
    reml_os_file_t stderr_file = reml_os_stderr();
    reml_os_file_write_all(&stderr_file, diagnostic, strlen(diagnostic));
    reml_os_file_write_all(&stderr_file, "\n", 1);
    exit(1);
}

/**
 * @brief Emits a panic diagnostic with a source location and exits with failure.
 *
 * Adds the compiler-provided source location to the diagnostic.
 *
 * @param[in] msg Error message, which may be NULL.
 * @param[in] file Source file name, which may be NULL.
 * @param[in] line Source line number.
 *
 * @note Writes the timestamp, PID, and location to stderr and calls `exit(1)`.
 */
void panic_at(const char* msg, const char* file, int line) {
    reml_emit_fiber_panic_audit();
    // Get the timestamp.
    char time_buf[64];
    reml_format_timestamp(time_buf, sizeof(time_buf));

    // Get the process ID.
    unsigned long pid = reml_get_process_id();

    // Print the diagnostic to stderr.
    reml_os_file_t stderr_file = reml_os_stderr();

    const char* banner_top = "\n===============================================\n";
    const char* banner_mid = "PANIC: Runtime Error\n===============================================\n";
    const char* banner_bottom = "===============================================\n\n";

    reml_os_file_write_all(&stderr_file, banner_top, strlen(banner_top));
    reml_os_file_write_all(&stderr_file, banner_mid, strlen(banner_mid));

    char line_buffer[256];
    int length = snprintf(line_buffer, sizeof(line_buffer), "Time:     %s\n", time_buf);
    if (length > 0) {
        reml_os_file_write_all(&stderr_file, line_buffer, (size_t)length);
    }
    length = snprintf(line_buffer, sizeof(line_buffer), "PID:      %lu\n", pid);
    if (length > 0) {
        reml_os_file_write_all(&stderr_file, line_buffer, (size_t)length);
    }
    length = snprintf(line_buffer, sizeof(line_buffer), "Location: %s:%d\n", file ? file : "(unknown)", line);
    if (length > 0) {
        reml_os_file_write_all(&stderr_file, line_buffer, (size_t)length);
    }
    length = snprintf(line_buffer, sizeof(line_buffer), "Message:  %s\n", msg ? msg : "(null)");
    if (length > 0) {
        reml_os_file_write_all(&stderr_file, line_buffer, (size_t)length);
    }

    reml_os_file_write_all(&stderr_file, banner_bottom, strlen(banner_bottom));

    // Exit with status one.
    exit(1);
}
