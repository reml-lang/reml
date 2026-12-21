#include "reml_runtime.h"

#include <assert.h>
#include <errno.h>
#if !defined(_WIN32)
#include <fcntl.h>
#endif
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#if !defined(_WIN32)
#include <sys/stat.h>
#include <unistd.h>
#endif

void reml_std_io_file_drop_v1(void* owner);

/* C-only fallbacks for file changes. The canonical v2 providers live in the Rust runtime, so the
 * generated header no longer declares these names. */
void* reml_std_io_fs_copy(void* source, void* destination);
void* reml_std_io_fs_move(void* source, void* destination);
void* reml_std_io_fs_atomic_replace(void* source, void* destination);

/* Legacy C providers that are kept for C-only consumers and are not in the public header. */
void* reml_std_io_buffered_with_reader_v2(void* reader, int64_t capacity, void* callback);
void* reml_std_io_read_line(void* buffered_reader);

/* Satisfies the weak Rust task scope hook reference in the C-only runtime test. */
int reml_std_concurrency_task_scope_finish_registered(
    int64_t scope_id, int cancelled, void** error_out
) {
    (void)scope_id;
    (void)cancelled;
    (void)error_out;
    return 0;
}

static int file_owner_release_count = 0;
static int audit_delivery_count = 0;
static void* retained_audit_diagnostic = NULL;

static void count_file_owner_release(void* payload) {
    file_owner_release_count += 1;
    free(payload);
}

static void write_fixture(const char* path, const unsigned char* bytes, size_t len) {
    FILE* file = fopen(path, "wb");
    assert(file != NULL);
    assert(fwrite(bytes, 1, len, file) == len);
    assert(fclose(file) == 0);
}

static void write_repeated_fixture(const char* path, unsigned char byte, size_t len) {
    FILE* file = fopen(path, "wb");
    assert(file != NULL);
    for (size_t index = 0; index < len; index += 1) {
        assert(fputc((int)byte, file) != EOF);
    }
    assert(fclose(file) == 0);
}

static void assert_string_equals(void* value, const char* expected) {
    assert(value != NULL);
    assert(reml_get_type_tag(value) == REML_TAG_STRING);
    reml_string_t actual = reml_unbox_string(value);
    assert(actual.length == (int64_t)strlen(expected));
    assert(memcmp(actual.data, expected, (size_t)actual.length) == 0);
}

static void assert_path_list(void* list_value, const char* const* expected, size_t count) {
    reml_list_node_t* node = (reml_list_node_t*)list_value;
    for (size_t index = 0; index < count; ++index) {
        assert(node != NULL);
        assert_string_equals(node->head, expected[index]);
        node = node->tail;
    }
    assert(node == NULL);
}

static void* box_path(const char* path) {
    return reml_box_string((reml_string_t){path, (int64_t)strlen(path)});
}

static void assert_io_error_kind(void* payload, int32_t expected_tag) {
    assert(payload != NULL);
    assert(reml_get_type_tag(payload) == REML_TAG_RECORD);
    reml_record_t* error = (reml_record_t*)payload;
    assert(error->field_count == 6);
    assert(reml_is_ctor_tag(error->values[0], expected_tag));
    assert(error->values[2] == NULL);
    assert(error->values[3] == NULL);
    assert(error->values[4] == NULL);
    assert(error->values[5] == NULL || expected_tag == 7);
}

static void assert_read_exact_eof(void* result, int64_t requested, const void* partial, size_t length) {
    assert(reml_is_ctor_Err(result));
    reml_record_t* error = reml_ctor_payload_Err(result);
    assert_io_error_kind(error, 7);
    reml_record_t* detail = error->values[5];
    assert(detail != NULL);
    assert(reml_get_type_tag(detail) == REML_TAG_RECORD);
    assert(detail->field_count == 2);
    assert(reml_unbox_i64(detail->values[1]) == requested);
    reml_string_t bytes = reml_unbox_string(detail->values[0]);
    assert(bytes.length == (int64_t)length);
    assert(length == 0 || memcmp(bytes.data, partial, length) == 0);
}

static void assert_io_diagnostic(
    void* payload,
    const char* expected_code,
    const char* expected_message
) {
    assert(payload != NULL);
    assert(reml_get_type_tag(payload) == REML_TAG_RECORD);
    reml_record_t* diagnostic = (reml_record_t*)payload;
    assert(diagnostic->field_count == 23);
    assert_string_equals(diagnostic->values[0], "4.0.0");
    assert_string_equals(diagnostic->values[2], expected_message);
    assert(reml_is_ctor_tag(diagnostic->values[3], 0));
    assert(reml_is_ctor_tag(diagnostic->values[5], 6));
    assert_string_equals(diagnostic->values[7], expected_code);
    assert(diagnostic->values[8] != NULL);
    assert(reml_get_type_tag(diagnostic->values[8]) == REML_TAG_LIST);
    assert_string_equals(((reml_list_node_t*)diagnostic->values[8])->head, expected_code);
    assert(reml_get_type_tag(diagnostic->values[9]) == REML_TAG_RECORD);
    assert(reml_is_ctor_tag(diagnostic->values[18], 1));
    assert(reml_get_type_tag(diagnostic->values[19]) == REML_TAG_MAP);
    assert(reml_get_type_tag(diagnostic->values[20]) == REML_TAG_MAP);
    assert(reml_get_type_tag(diagnostic->values[21]) == REML_TAG_RECORD);
    assert(reml_get_type_tag(diagnostic->values[22]) == REML_TAG_RECORD);
}

static void* audit_sink_ok(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1);
    assert(argv != NULL);
    assert_io_diagnostic(argv[0], "io.audit", "io.log event=scope.audit path=build/test_std_io_source.bin duration=17.000000023");
    audit_delivery_count += 1;
    assert(retained_audit_diagnostic == NULL);
    retained_audit_diagnostic = argv[0];
    inc_ref(retained_audit_diagnostic);
    return reml_result_ok_payload(NULL);
}

static void* audit_sink_error(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1);
    assert(argv != NULL && argv[0] != NULL);
    return reml_result_err_payload(reml_box_i64(7));
}

static void* escaped_scoped_reader = NULL;
static void* escaped_scoped_writer = NULL;
static void* escaped_scoped_buffered = NULL;
#if !defined(_WIN32)
static int scoped_reader_fd = -1;
static int scoped_writer_fd = -1;
#endif

static void* scoped_reader_callback(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1);
    assert(argv != NULL);
    assert(reml_get_type_tag(argv[0]) == REML_TAG_FOREIGN_OWNER);
    FILE* file = (FILE*)reml_foreign_owner_payload(argv[0]);
    assert(file != NULL);
#if !defined(_WIN32)
    scoped_reader_fd = fileno(file);
#endif
    escaped_scoped_reader = argv[0];
    inc_ref(escaped_scoped_reader);
    escaped_scoped_buffered = reml_std_io_buffered(argv[0], 16);
    assert(reml_is_ctor_Ok(escaped_scoped_buffered));
    return reml_result_ok_payload(reml_box_i64((int64_t)fgetc(file)));
}

static void* scoped_reader_error_callback(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1);
    assert(argv != NULL);
    FILE* file = (FILE*)reml_foreign_owner_payload(argv[0]);
    assert(file != NULL);
#if !defined(_WIN32)
    scoped_reader_fd = fileno(file);
#endif
    return reml_result_err_payload(reml_box_string((reml_string_t){"callback-error", 14}));
}

static void* scoped_reader_panic_callback(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1 && argv != NULL);
    FILE* file = (FILE*)reml_foreign_owner_payload(argv[0]);
    assert(file != NULL);
#if !defined(_WIN32)
    scoped_reader_fd = fileno(file);
#endif
    escaped_scoped_reader = argv[0];
    inc_ref(escaped_scoped_reader);
    reml_panic_raise("scoped reader panic", 19);
    return reml_result_ok_payload(reml_box_i64(1));
}

static void* scoped_writer_callback(void* env, int64_t argc, void** argv) {
    static const unsigned char output[] = {'s', 'c', 'o', 'p', 'e', 'd'};
    (void)env;
    assert(argc == 1);
    assert(argv != NULL);
    assert(reml_get_type_tag(argv[0]) == REML_TAG_FOREIGN_OWNER);
    FILE* file = (FILE*)reml_foreign_owner_payload(argv[0]);
    assert(file != NULL);
#if !defined(_WIN32)
    scoped_writer_fd = fileno(file);
#endif
    escaped_scoped_writer = argv[0];
    inc_ref(escaped_scoped_writer);
    assert(fwrite(output, 1, sizeof(output), file) == sizeof(output));
    return reml_result_ok_payload(reml_box_i64((int64_t)sizeof(output)));
}

static void* custom_reader_callback(void* env, int64_t argc, void** argv) {
    static const char content[] = "alpha\n\nomega\n";
    (void)env;
    assert(argc == 2);
    int64_t* offset = (int64_t*)argv[0];
    if (*offset == -1) { return reml_result_err_payload(reml_box_i64(99)); }
    if (*offset == -2) { return reml_result_ok_payload(reml_box_i64(2)); }
    if ((size_t)*offset >= sizeof(content) - 1) { return reml_result_ok_payload(reml_box_i64(0)); }
    // Mutably borrow the temporary Bytes passed across the native boundary only during this callback.
    *(reml_string_t*)argv[1] = (reml_string_t){content + *offset, 1};
    *offset += 1;
    return reml_result_ok_payload(reml_box_i64(1));
}

static void* owned_reader_callback(void* env, int64_t argc, void** argv) {
    assert(argc == 2);
    void* args[] = {reml_foreign_owner_payload(argv[0]), argv[1]};
    return custom_reader_callback(env, argc, args);
}

static void verify_buffered_failure_lifetime(int64_t capacity, int32_t tag, bool retry) {
    int released = file_owner_release_count;
    int64_t* offset = malloc(sizeof(*offset));
    assert(offset != NULL);
    *offset = 7;
    void* reader = reml_foreign_owner_new(offset, (void*)count_file_owner_release);
    void* callback = reml_closure_new(NULL, (void*)owned_reader_callback);
    void* result = reml_std_io_buffered_with_reader_v2(reader, capacity, callback);
    assert(reml_is_ctor_Err(result));
    reml_record_t* failure = reml_ctor_payload_Err(result);
    assert(failure->field_count == 2);
    reml_record_t* cause = failure->values[0];
    assert(cause->field_count == 6 && reml_is_ctor_tag(cause->values[1], tag));
    assert(failure->values[1] == reader);
    dec_ref(reader);
    assert(file_owner_release_count == released && *offset == 7);

    if (retry) {
        void* buffered = reml_std_io_buffered_with_reader_v2(failure->values[1], 0, callback);
        assert(reml_is_ctor_Ok(buffered));
        dec_ref(result);
        assert(file_owner_release_count == released);
        void* line = reml_std_io_read_line(reml_ctor_payload_Ok(buffered));
        assert(reml_is_ctor_Ok(line));
        assert_string_equals(reml_ctor_payload_Ok(line), "omega");
        dec_ref(line);
        dec_ref(buffered);
    } else {
        dec_ref(result);
    }
    dec_ref(callback);
    assert(file_owner_release_count == released + 1);
}

static void* file_reader_read_callback(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 2);
    return reml_std_io_file_reader_read_v1(argv[0], argv[1]);
}

static void* file_reader_exact_callback(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 2 && reml_get_type_tag(argv[1]) == REML_TAG_INT);
    return reml_std_io_file_reader_read_exact_v1(argv[0], reml_unbox_i64(argv[1]));
}

static void* file_writer_write_callback(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 2);
    return reml_std_io_file_writer_write_v1(argv[0], argv[1]);
}

static void* file_writer_flush_callback(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1);
    return reml_std_io_file_writer_flush_v1(argv[0]);
}

static void* zero_writer_callback(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 2 && argv != NULL);
    return reml_result_ok_payload(reml_box_i64(0));
}

static int partial_writer_call_count = 0;

static void* partial_writer_callback(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 2 && argv != NULL);
    reml_string_t bytes = reml_unbox_string(argv[1]);
    assert(bytes.length > 0);
    partial_writer_call_count += 1;
    return reml_result_ok_payload(reml_box_i64(bytes.length > 2 ? 2 : bytes.length));
}

int main(void) {
    static const char source_path[] = "build/test_std_io_source.bin";
    static const char destination_path[] = "build/test_std_io_destination.bin";
    static const char writer_path[] = "build/test_std_io_writer.bin";
    static const char decode_path[] = "build/test_std_io_decode.txt";
    static const char invalid_decode_path[] = "build/test_std_io_decode_invalid.txt";
    static const char encode_path[] = "build/test_std_io_encode.txt";
    static const char line_path[] = "build/test_std_io_lines.txt";
    static const char oversized_line_path[] = "build/test_std_io_oversized_line.txt";
    static const char invalid_line_path[] = "build/test_std_io_invalid_line.txt";
    static const char create_path[] = "build/test_std_io_created.bin";
    static const char invalid_permissions_path[] = "build/test_std_io_invalid_permissions.bin";
    static const char missing_path[] = "build/test_std_io_missing.bin";
    static const unsigned char fixture[] = {0x00, 0x52, 0x65, 0x6d, 0x6c, 0xff};
    static const unsigned char decode_fixture[] = {0xef, 0xbb, 0xbf, 'R', 'e', 'm', 'l'};
    static const unsigned char invalid_decode_fixture[] = {'A', 0xe3, 0x81, 'B'};
    static const unsigned char line_fixture[] = {
        'a', 'l', 'p', 'h', 'a', '\r', '\n', '\n', 'o', 'm', 'e', 'g', 'a',
    };
    static const unsigned char invalid_line_fixture[] = {'A', 0xff, '\n'};

#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif

    void* file_payload = malloc(1);
    assert(file_payload != NULL);
    void* file_owner = reml_foreign_owner_new(file_payload, (void*)count_file_owner_release);
    assert(file_owner != NULL);
    reml_std_io_file_drop_v1(NULL);
    void* not_file_owner = reml_box_i64(7);
    reml_std_io_file_drop_v1(not_file_owner);
    dec_ref(not_file_owner);
    reml_std_io_file_drop_v1(file_owner);
    assert(file_owner_release_count == 1);
    verify_buffered_failure_lifetime(-1, 3, true);
    verify_buffered_failure_lifetime(1024 * 1024 + 1, 11, false);

    remove(source_path);
    remove(destination_path);
    remove(writer_path);
    remove(decode_path);
    remove(invalid_decode_path);
    remove(encode_path);
    remove(line_path);
    remove(oversized_line_path);
    remove(invalid_line_path);
    remove(missing_path);
    remove(create_path);
    remove(invalid_permissions_path);
    write_fixture(source_path, fixture, sizeof(fixture));
    write_fixture(decode_path, decode_fixture, sizeof(decode_fixture));
    write_fixture(
        invalid_decode_path,
        invalid_decode_fixture,
        sizeof(invalid_decode_fixture));
    write_fixture(line_path, line_fixture, sizeof(line_fixture));
    write_repeated_fixture(oversized_line_path, 'x', 1024U * 1024U + 1U);
    write_fixture(invalid_line_path, invalid_line_fixture, sizeof(invalid_line_fixture));

    reml_string_t source_text = {source_path, (int64_t)(sizeof(source_path) - 1)};
    reml_string_t destination_text = {
        destination_path,
        (int64_t)(sizeof(destination_path) - 1),
    };
    void* source = reml_box_string(source_text);
    void* destination = reml_box_string(destination_text);

    char log_event_buffer[] = "scope.audit";
    reml_string_t log_event = {
        log_event_buffer,
        (int64_t)(sizeof(log_event_buffer) - 1),
    };
    void* log_path = reml_box_string(source_text);
    void* duration_fields[2] = {reml_box_i64(17), reml_box_i64(23)};
    void* log_duration = reml_record_from(2, duration_fields);
    dec_ref(duration_fields[0]);
    dec_ref(duration_fields[1]);
    void* log_sink = reml_closure_new(NULL, (void*)audit_sink_ok);
    void* log_result = reml_std_io_log_io(log_event, log_path, log_duration, log_sink);
    assert(reml_is_ctor_Ok(log_result));
    assert(audit_delivery_count == 1);
    memset(log_event_buffer, 'x', sizeof(log_event_buffer) - 1);
    void* invalid_log = reml_std_io_log_io((reml_string_t){NULL, -1}, NULL, log_duration, log_sink);
    assert(reml_is_ctor_Err(invalid_log));
    assert_io_diagnostic(
        reml_ctor_payload_Err(invalid_log),
        "io.audit.invalid_input",
        "log_io arguments are invalid");
    void* failing_sink = reml_closure_new(NULL, (void*)audit_sink_error);
    void* failed_delivery = reml_std_io_log_io(
        (reml_string_t){"scope.audit", 11}, NULL, log_duration, failing_sink);
    assert(reml_is_ctor_Err(failed_delivery));
    assert_io_diagnostic(
        reml_ctor_payload_Err(failed_delivery),
        "io.audit.delivery_failed",
        "log_io audit sink failed");
    assert_io_diagnostic(
        retained_audit_diagnostic,
        "io.audit",
        "io.log event=scope.audit path=build/test_std_io_source.bin duration=17.000000023");
    dec_ref(retained_audit_diagnostic);
    retained_audit_diagnostic = NULL;
    dec_ref(failed_delivery);
    dec_ref(failing_sink);
    dec_ref(invalid_log);
    dec_ref(log_result);
    dec_ref(log_sink);
    dec_ref(log_duration);
    dec_ref(log_path);

    void* open_result = reml_std_io_open(source);
    assert(reml_is_ctor_Ok(open_result));
    void* open_owner = reml_ctor_payload_Ok(open_result);
    assert(reml_get_type_tag(open_owner) == REML_TAG_FOREIGN_OWNER);
#if !defined(_WIN32)
    int open_fd = fileno((FILE*)reml_foreign_owner_payload(open_owner));
#endif
    dec_ref(open_result);
#if !defined(_WIN32)
    errno = 0;
    assert(fcntl(open_fd, F_GETFD) == -1);
    assert(errno == EBADF);
#endif

    void* create_path_value = reml_box_string(
        (reml_string_t){create_path, (int64_t)(sizeof(create_path) - 1)});
    void* option_fields[3] = {reml_box_bool(0), reml_box_bool(0), NULL};
    void* create_options = reml_record_from(3, option_fields);
    dec_ref(option_fields[0]);
    dec_ref(option_fields[1]);
    void* create_result = reml_std_io_create(create_path_value, create_options);
    assert(reml_is_ctor_Ok(create_result));
    void* created_owner = reml_ctor_payload_Ok(create_result);
    FILE* created_file = (FILE*)reml_foreign_owner_payload(created_owner);
    assert(created_file != NULL);
    assert(fwrite("ok", 1, 2, created_file) == 2);
    void* sync_data_result = reml_std_io_sync_data(created_owner);
    assert(reml_is_ctor_Ok(sync_data_result));
    assert(reml_ctor_payload_Ok(sync_data_result) == NULL);
    dec_ref(sync_data_result);
    assert(fwrite("!", 1, 1, created_file) == 1);
    void* sync_all_result = reml_std_io_sync_all(created_owner);
    assert(reml_is_ctor_Ok(sync_all_result));
    assert(reml_ctor_payload_Ok(sync_all_result) == NULL);
    dec_ref(sync_all_result);
    dec_ref(create_result);

    void* invalid_sync_value = reml_box_i64(1);
    void* invalid_sync_all = reml_std_io_sync_all(invalid_sync_value);
    void* invalid_sync_data = reml_std_io_sync_data(invalid_sync_value);
    assert(reml_is_ctor_Err(invalid_sync_all));
    assert(reml_is_ctor_Err(invalid_sync_data));
    assert_io_error_kind(reml_ctor_payload_Err(invalid_sync_all), 3);
    assert_io_error_kind(reml_ctor_payload_Err(invalid_sync_data), 3);
    dec_ref(invalid_sync_all);
    dec_ref(invalid_sync_data);
    dec_ref(invalid_sync_value);

    void* permission_fields[2] = {NULL, NULL};
    void* empty_permissions = reml_record_from(2, permission_fields);
    void* permission_option_fields[3] = {
        reml_box_bool(0), reml_box_bool(0), empty_permissions,
    };
    void* permission_options = reml_record_from(3, permission_option_fields);
    dec_ref(permission_option_fields[0]);
    dec_ref(permission_option_fields[1]);
    dec_ref(empty_permissions);
    void* permission_create = reml_std_io_create(create_path_value, permission_options);
    assert(reml_is_ctor_Ok(permission_create));
    dec_ref(permission_create);
    dec_ref(permission_options);

    void* invalid_permissions_path_value = reml_box_string((reml_string_t){
        invalid_permissions_path, (int64_t)(sizeof(invalid_permissions_path) - 1),
    });
    void* windows_permission_fields[2] = {NULL, reml_box_i64(1)};
    void* windows_permissions = reml_record_from(2, windows_permission_fields);
    dec_ref(windows_permission_fields[1]);
    void* windows_option_fields[3] = {
        reml_box_bool(0), reml_box_bool(0), windows_permissions,
    };
    void* windows_options = reml_record_from(3, windows_option_fields);
    dec_ref(windows_option_fields[0]);
    dec_ref(windows_option_fields[1]);
    dec_ref(windows_permissions);
    void* windows_create = reml_std_io_create(invalid_permissions_path_value, windows_options);
    assert(reml_is_ctor_Err(windows_create));
    assert_io_error_kind(reml_ctor_payload_Err(windows_create), 3);
    FILE* invalid_permissions_file = fopen(invalid_permissions_path, "rb");
    assert(invalid_permissions_file == NULL);
    dec_ref(windows_create);
    dec_ref(windows_options);

#if defined(_WIN32)
    void* unix_permission_fields[2] = {reml_box_i64(0600), NULL};
    void* unix_permissions = reml_record_from(2, unix_permission_fields);
    dec_ref(unix_permission_fields[0]);
    void* unix_option_fields[3] = {reml_box_bool(0), reml_box_bool(1), unix_permissions};
    void* unix_options = reml_record_from(3, unix_option_fields);
    dec_ref(unix_option_fields[0]);
    dec_ref(unix_option_fields[1]);
    dec_ref(unix_permissions);
    void* unix_create = reml_std_io_create(invalid_permissions_path_value, unix_options);
    assert(reml_is_ctor_Err(unix_create));
    assert_io_error_kind(reml_ctor_payload_Err(unix_create), 3);
    assert(fopen(invalid_permissions_path, "rb") == NULL);
    dec_ref(unix_create);
    dec_ref(unix_options);
#endif
    dec_ref(invalid_permissions_path_value);

    void* invalid_option_fields[3] = {reml_box_bool(1), reml_box_bool(1), NULL};
    void* invalid_options = reml_record_from(3, invalid_option_fields);
    dec_ref(invalid_option_fields[0]);
    dec_ref(invalid_option_fields[1]);
    void* invalid_create = reml_std_io_create(create_path_value, invalid_options);
    assert(reml_is_ctor_Err(invalid_create));
    assert_io_error_kind(reml_ctor_payload_Err(invalid_create), 3);
    dec_ref(invalid_create);
    dec_ref(invalid_options);
    dec_ref(create_options);
    dec_ref(create_path_value);

    void* reader_closure = reml_closure_new(NULL, (void*)scoped_reader_callback);
    void* scoped_reader_result = reml_std_io_with_reader(source, reader_closure);
    assert(reml_is_ctor_Ok(scoped_reader_result));
    assert(reml_unbox_i64(reml_ctor_payload_Ok(scoped_reader_result)) == fixture[0]);
    inc_ref(scoped_reader_result);
    dec_ref(scoped_reader_result);
    assert(escaped_scoped_reader != NULL);
    assert(reml_foreign_owner_payload(escaped_scoped_reader) == NULL);
    void* expired_line = reml_std_io_read_line(
        reml_ctor_payload_Ok(escaped_scoped_buffered));
    assert(reml_is_ctor_Err(expired_line));
    assert_io_error_kind(reml_ctor_payload_Err(expired_line), 3);
    dec_ref(expired_line);
    dec_ref(escaped_scoped_buffered);
    escaped_scoped_buffered = NULL;
#if !defined(_WIN32)
    errno = 0;
    assert(fcntl(scoped_reader_fd, F_GETFD) == -1);
    assert(errno == EBADF);
#endif

    void* error_closure = reml_closure_new(NULL, (void*)scoped_reader_error_callback);
    void* scoped_error_result = reml_io_with_reader_propagating(source, error_closure);
    assert(reml_is_ctor_Err(scoped_error_result));
    assert_string_equals(reml_ctor_payload_Err(scoped_error_result), "callback-error");
#if !defined(_WIN32)
    errno = 0;
    assert(fcntl(scoped_reader_fd, F_GETFD) == -1);
    assert(errno == EBADF);
#endif

    void* writer_closure = reml_closure_new(NULL, (void*)scoped_writer_callback);
    void* scoped_writer_result = reml_std_io_with_writer(destination, writer_closure);
    assert(reml_is_ctor_Ok(scoped_writer_result));
    assert(reml_unbox_i64(reml_ctor_payload_Ok(scoped_writer_result)) == 6);
    assert(escaped_scoped_writer != NULL);
    assert(reml_foreign_owner_payload(escaped_scoped_writer) == NULL);
    void* closed_sync_all = reml_std_io_sync_all(escaped_scoped_writer);
    void* closed_sync_data = reml_std_io_sync_data(escaped_scoped_writer);
    assert(reml_is_ctor_Err(closed_sync_all));
    assert(reml_is_ctor_Err(closed_sync_data));
    assert_io_error_kind(reml_ctor_payload_Err(closed_sync_all), 12);
    assert_io_error_kind(reml_ctor_payload_Err(closed_sync_data), 12);
    dec_ref(closed_sync_all);
    dec_ref(closed_sync_data);
    void* expired_exact = reml_std_io_reader_read_exact_v1(escaped_scoped_reader, 0);
    void* expired_flush = reml_std_io_writer_flush_v1(escaped_scoped_writer);
    void* empty_bytes = reml_box_string((reml_string_t){NULL, 0});
    void* expired_read = reml_std_io_reader_read_v1(escaped_scoped_reader, empty_bytes);
    assert(reml_is_ctor_Err(expired_read));
    assert_io_error_kind(reml_ctor_payload_Err(expired_read), 3);
    dec_ref(expired_read);
    void* expired_write = reml_std_io_writer_write_v1(escaped_scoped_writer, empty_bytes);
    assert(reml_is_ctor_Err(expired_exact));
    assert(reml_is_ctor_Err(expired_flush));
    assert(reml_is_ctor_Err(expired_write));
    assert_io_error_kind(reml_ctor_payload_Err(expired_exact), 3);
    assert_io_error_kind(reml_ctor_payload_Err(expired_flush), 3);
    assert_io_error_kind(reml_ctor_payload_Err(expired_write), 3);
    dec_ref(expired_exact);
    dec_ref(expired_flush);
    dec_ref(expired_write);
    dec_ref(empty_bytes);
#if !defined(_WIN32)
    errno = 0;
    assert(fcntl(scoped_writer_fd, F_GETFD) == -1);
    assert(errno == EBADF);
#endif

    void* invalid_scoped = reml_std_io_with_reader(source, NULL);
    assert(reml_is_ctor_Err(invalid_scoped));
    assert_io_error_kind(reml_ctor_payload_Err(invalid_scoped), 3);

    void* missing_scoped_path = reml_box_string(
        (reml_string_t){missing_path, (int64_t)(sizeof(missing_path) - 1)});
    void* missing_scoped = reml_std_io_with_reader(missing_scoped_path, reader_closure);
    assert(reml_is_ctor_Err(missing_scoped));
    assert_io_error_kind(reml_ctor_payload_Err(missing_scoped), 0);

    dec_ref(missing_scoped);
    dec_ref(missing_scoped_path);
    dec_ref(invalid_scoped);
    dec_ref(scoped_writer_result);
    dec_ref(writer_closure);
    dec_ref(scoped_error_result);
    dec_ref(error_closure);
    dec_ref(scoped_reader_result);
    dec_ref(reader_closure);
    dec_ref(escaped_scoped_writer);
    escaped_scoped_writer = NULL;
    dec_ref(escaped_scoped_reader);
    escaped_scoped_reader = NULL;

    void* copied = reml_std_io_copy(source, destination);
    assert(reml_is_ctor_Ok(copied));
    void* copied_bytes = reml_ctor_payload_Ok(copied);
    assert(reml_get_type_tag(copied_bytes) == REML_TAG_INT);
    assert(reml_unbox_i64(copied_bytes) == (int64_t)sizeof(fixture));

    void* metadata = reml_std_io_metadata(destination);
    assert(reml_is_ctor_Ok(metadata));
    void* metadata_payload = reml_ctor_payload_Ok(metadata);
    assert(reml_get_type_tag(metadata_payload) == REML_TAG_RECORD);
    reml_record_t* metadata_record = (reml_record_t*)metadata_payload;
    assert(metadata_record->field_count == 4);
    assert(metadata_record->values[1] == NULL);
    assert(metadata_record->values[2] != NULL);
    assert(reml_get_type_tag(metadata_record->values[2]) == REML_TAG_RECORD);
    assert(((reml_record_t*)metadata_record->values[2])->field_count == 3);

    void* size = reml_std_io_metadata_size(metadata_payload);
    assert(size != NULL);
    assert(reml_unbox_i64(size) == (int64_t)sizeof(fixture));
    void* permissions = reml_std_io_metadata_permissions(metadata_payload);
    assert(permissions != NULL);
    assert(reml_get_type_tag(permissions) == REML_TAG_RECORD);
    assert(((reml_record_t*)permissions)->field_count == 2);

#if defined(_WIN32)
    void* windows_attributes = reml_std_io_permissions_windows_attributes(permissions);
    assert(windows_attributes != NULL);
    dec_ref(windows_attributes);
#else
    void* unix_mode = reml_std_io_permissions_unix_mode(permissions);
    assert(unix_mode != NULL);
    assert(reml_unbox_i64(unix_mode) > 0);
#if !defined(_WIN32)
    assert((reml_unbox_i64(unix_mode) & ~07777) == 0);
#endif
    dec_ref(unix_mode);
#endif

    reml_string_t missing_text = {missing_path, (int64_t)(sizeof(missing_path) - 1)};
    void* missing = reml_box_string(missing_text);
    void* missing_result = reml_std_io_metadata(missing);
    assert(reml_is_ctor_Err(missing_result));
    void* missing_error = reml_ctor_payload_Err(missing_result);
    assert(reml_get_type_tag(missing_error) == REML_TAG_RECORD);
    assert_io_error_kind(missing_error, 0);

    char reader_path_buffer[sizeof(source_path)];
    memcpy(reader_path_buffer, source_path, sizeof(source_path));
    reml_string_t reader_path = {
        reader_path_buffer,
        (int64_t)(sizeof(reader_path_buffer) - 1),
    };
    void* reader_result = reml_std_io_reader_open(reader_path);
    assert(reml_is_ctor_Ok(reader_result));
    void* reader_owner = reml_ctor_payload_Ok(reader_result);
    assert(reml_get_type_tag(reader_owner) == REML_TAG_FOREIGN_OWNER);
    FILE* reader_file = (FILE*)reml_foreign_owner_payload(reader_owner);
    assert(reader_file != NULL);
    assert(fgetc(reader_file) == fixture[0]);
#if !defined(_WIN32)
    int reader_fd = fileno(reader_file);
#endif
    memset(reader_path_buffer, 'x', sizeof(reader_path_buffer) - 1);
    reader_path_buffer[sizeof(reader_path_buffer) - 1] = '\0';
    rewind(reader_file);
    // Keep static Bytes and an independent raw view alive while testing short reads, EOF, and empty reads.
    void* read_buffer = reml_box_string((reml_string_t){"........", 8});
    void* read_count = reml_std_io_reader_read_v1(reader_owner, read_buffer);
    assert(reml_is_ctor_Ok(read_count));
    assert(reml_unbox_i64(reml_ctor_payload_Ok(read_count)) == sizeof(fixture));
    dec_ref(read_count);
    reml_string_t first_view = reml_unbox_string(read_buffer);
    assert(first_view.length == 8);
    assert(memcmp(first_view.data, fixture, sizeof(fixture)) == 0);
    assert(first_view.data[6] == '.' && first_view.data[7] == '.');
    reml_string_retain(first_view);
    rewind(reader_file);
    assert(fgetc(reader_file) == fixture[0]);
    read_count = reml_std_io_reader_read_v1(reader_owner, read_buffer);
    assert(reml_unbox_i64(reml_ctor_payload_Ok(read_count)) == sizeof(fixture) - 1);
    dec_ref(read_count);
    assert(memcmp(first_view.data, fixture, sizeof(fixture)) == 0);
    assert(memcmp(reml_unbox_string(read_buffer).data, fixture + 1, sizeof(fixture) - 1) == 0);
    read_count = reml_std_io_reader_read_v1(reader_owner, read_buffer);
    assert(reml_unbox_i64(reml_ctor_payload_Ok(read_count)) == 0);
    dec_ref(read_count);
    dec_ref(read_buffer);
    assert(memcmp(first_view.data, fixture, sizeof(fixture)) == 0);
    reml_string_release(first_view);
    rewind(reader_file);
    void* read_empty = reml_box_string((reml_string_t){NULL, 0});
    read_count = reml_std_io_reader_read_v1(reader_owner, read_empty);
    assert(reml_unbox_i64(reml_ctor_payload_Ok(read_count)) == 0);
    assert(ftell(reader_file) == 0);
    dec_ref(read_count);
    dec_ref(read_empty);
    void* exact_negative = reml_std_io_reader_read_exact_v1(reader_owner, -1);
    assert(reml_is_ctor_Err(exact_negative));
    assert_io_error_kind(reml_ctor_payload_Err(exact_negative), 3);
    assert(ftell(reader_file) == 0);
    dec_ref(exact_negative);
    void* exact_empty = reml_std_io_reader_read_exact_v1(reader_owner, 0);
    assert(reml_is_ctor_Ok(exact_empty));
    assert_string_equals(reml_ctor_payload_Ok(exact_empty), "");
    assert(ftell(reader_file) == 0);
    dec_ref(exact_empty);
    void* exact_bytes = reml_std_io_reader_read_exact_v1(reader_owner, sizeof(fixture));
    assert(reml_is_ctor_Ok(exact_bytes));
    void* independent_bytes = reml_ctor_payload_Ok(exact_bytes);
    inc_ref(independent_bytes);
    dec_ref(exact_bytes);
    reml_string_t binary = reml_unbox_string(independent_bytes);
    assert(binary.length == sizeof(fixture));
    assert(memcmp(binary.data, fixture, sizeof(fixture)) == 0);
    void* exact_eof = reml_std_io_reader_read_exact_v1(reader_owner, 1);
    assert_read_exact_eof(exact_eof, 1, NULL, 0);
    dec_ref(exact_eof);
    rewind(reader_file);

    void* read_callback = reml_closure_new(NULL, (void*)file_reader_read_callback);
    void* stream_read = reml_std_io_stream_read_v1(reader_owner, 4, read_callback);
    assert(reml_is_ctor_Ok(stream_read));
    reml_string_t stream_prefix = reml_unbox_string(reml_ctor_payload_Ok(stream_read));
    assert(stream_prefix.length == 4);
    assert(memcmp(stream_prefix.data, fixture, 4) == 0);
    rewind(reader_file);
    void* stream_short = reml_std_io_stream_read_v1(reader_owner, 8, read_callback);
    assert(reml_is_ctor_Ok(stream_short));
    reml_string_t stream_short_bytes = reml_unbox_string(reml_ctor_payload_Ok(stream_short));
    assert(stream_short_bytes.length == (int64_t)sizeof(fixture));
    assert(memcmp(stream_short_bytes.data, fixture, sizeof(fixture)) == 0);
    dec_ref(stream_short);
    rewind(reader_file);
    void* exact_callback = reml_closure_new(NULL, (void*)file_reader_exact_callback);
    void* stream_exact = reml_std_io_stream_read_exact_v1(reader_owner, 2, exact_callback);
    assert(reml_is_ctor_Ok(stream_exact));
    assert(memcmp(reml_unbox_string(reml_ctor_payload_Ok(stream_exact)).data, fixture, 2) == 0);
    rewind(reader_file);
    void* stream_exact_eof = reml_std_io_stream_read_exact_v1(reader_owner, 7, exact_callback);
    assert_read_exact_eof(stream_exact_eof, 7, fixture, sizeof(fixture));
    assert(ftell(reader_file) == sizeof(fixture));
    dec_ref(stream_exact_eof);
    void* stream_limit = reml_std_io_stream_read_v1(reader_owner, 1024 * 1024 + 1, read_callback);
    assert(reml_is_ctor_Err(stream_limit));
    assert_io_error_kind(reml_ctor_payload_Err(stream_limit), 11);
    dec_ref(stream_limit);
    dec_ref(stream_exact);
    dec_ref(exact_callback);
    dec_ref(stream_read);
    dec_ref(read_callback);
    rewind(reader_file);

    void* custom_reader = reml_box_i64(0);
    void* custom_callback = reml_closure_new(NULL, (void*)custom_reader_callback);
    void* custom_buffered_result = reml_std_io_buffered_with_reader_v1(custom_reader, 0, custom_callback);
    assert(reml_is_ctor_Ok(custom_buffered_result));
    void* custom_buffered = reml_ctor_payload_Ok(custom_buffered_result);
    inc_ref(custom_buffered);
    dec_ref(custom_buffered_result);
    dec_ref(custom_reader);
    dec_ref(custom_callback);
    void* custom_first = reml_std_io_read_line(custom_buffered);
    void* custom_second = reml_std_io_read_line(custom_buffered);
    void* custom_third = reml_std_io_read_line(custom_buffered);
    void* custom_eof = reml_std_io_read_line(custom_buffered);
    dec_ref(custom_buffered);
    assert_string_equals(reml_ctor_payload_Ok(custom_first), "alpha");
    assert_string_equals(reml_ctor_payload_Ok(custom_second), "");
    assert_string_equals(reml_ctor_payload_Ok(custom_third), "omega");
    assert(reml_is_ctor_Ok(custom_eof) && reml_ctor_payload_Ok(custom_eof) == NULL);
    dec_ref(custom_first); dec_ref(custom_second); dec_ref(custom_third); dec_ref(custom_eof);
    for (int64_t mode = -1; mode >= -2; --mode) {
        custom_reader = reml_box_i64(mode);
        custom_callback = reml_closure_new(NULL, (void*)custom_reader_callback);
        custom_buffered_result = reml_std_io_buffered_with_reader_v1(custom_reader, 256, custom_callback);
        void* failure = reml_std_io_read_line(reml_ctor_payload_Ok(custom_buffered_result));
        assert(reml_is_ctor_Err(failure));
        if (mode == -1) { assert(reml_unbox_i64(reml_ctor_payload_Err(failure)) == 99); }
        else { assert_io_error_kind(reml_ctor_payload_Err(failure), 3); }
        dec_ref(failure); dec_ref(custom_buffered_result); dec_ref(custom_callback); dec_ref(custom_reader);
    }

    reml_string_t writer_path_text = {
        writer_path,
        (int64_t)(sizeof(writer_path) - 1),
    };
    void* writer_result = reml_std_io_writer_create(writer_path_text);
    assert(reml_is_ctor_Ok(writer_result));
    void* writer_owner = reml_ctor_payload_Ok(writer_result);
    assert(reml_get_type_tag(writer_owner) == REML_TAG_FOREIGN_OWNER);
    FILE* writer_file = (FILE*)reml_foreign_owner_payload(writer_owner);
    assert(writer_file != NULL);
    void* wrote_bytes = reml_std_io_writer_write_v1(writer_owner, independent_bytes);
    assert(reml_is_ctor_Ok(wrote_bytes));
    assert(reml_unbox_i64(reml_ctor_payload_Ok(wrote_bytes)) == sizeof(fixture));
    dec_ref(wrote_bytes);
    void* flushed = reml_std_io_writer_flush_v1(writer_owner);
    assert(reml_is_ctor_Ok(flushed));
    assert(reml_ctor_payload_Ok(flushed) == NULL);
    dec_ref(flushed);
    void* write_callback = reml_closure_new(NULL, (void*)file_writer_write_callback);
    void* stream_write = reml_std_io_stream_write_v1(writer_owner, independent_bytes, write_callback);
    assert(reml_is_ctor_Ok(stream_write));
    assert(reml_unbox_i64(reml_ctor_payload_Ok(stream_write)) == sizeof(fixture));
    void* flush_callback = reml_closure_new(NULL, (void*)file_writer_flush_callback);
    void* stream_flush = reml_std_io_stream_flush_v1(writer_owner, flush_callback);
    assert(reml_is_ctor_Ok(stream_flush));
    void* partial_callback = reml_closure_new(NULL, (void*)partial_writer_callback);
    partial_writer_call_count = 0;
    void* write_all = reml_std_io_stream_write_all_v1(writer_owner, independent_bytes, partial_callback);
    assert(reml_is_ctor_Ok(write_all));
    assert(partial_writer_call_count == 3);
    dec_ref(write_all);
    dec_ref(partial_callback);
    void* zero_callback = reml_closure_new(NULL, (void*)zero_writer_callback);
    void* write_zero = reml_std_io_stream_write_all_v1(writer_owner, independent_bytes, zero_callback);
    assert(reml_is_ctor_Err(write_zero));
    assert_io_error_kind(reml_ctor_payload_Err(write_zero), 5);
    dec_ref(write_zero);
    dec_ref(zero_callback);
    dec_ref(stream_flush);
    dec_ref(flush_callback);
    dec_ref(stream_write);
    dec_ref(write_callback);
    dec_ref(independent_bytes);
#if !defined(_WIN32)
    int writer_fd = fileno(writer_file);
#endif

    void* missing_reader = reml_std_io_reader_open(missing_text);
    assert(reml_is_ctor_Err(missing_reader));
    void* missing_reader_error = reml_ctor_payload_Err(missing_reader);
    assert(reml_get_type_tag(missing_reader_error) == REML_TAG_RECORD);
    assert_io_error_kind(missing_reader_error, 0);

    reml_string_t empty_path = {NULL, 0};
    void* invalid_writer = reml_std_io_writer_create(empty_path);
    assert(reml_is_ctor_Err(invalid_writer));
    void* invalid_writer_error = reml_ctor_payload_Err(invalid_writer);
    assert(reml_get_type_tag(invalid_writer_error) == REML_TAG_RECORD);
    assert_io_error_kind(invalid_writer_error, 3);

    void* buffered_result = reml_std_io_buffered(reader_owner, 0);
    assert(reml_is_ctor_Ok(buffered_result));
    void* buffered_payload = reml_ctor_payload_Ok(buffered_result);
    assert(reml_get_type_tag(buffered_payload) == REML_TAG_RECORD);
    reml_record_t* buffered_record = (reml_record_t*)buffered_payload;
    assert(buffered_record->field_count == 2);
    assert(buffered_record->values[0] == reader_owner);
    assert(reml_unbox_i64(buffered_record->values[1]) == 4 * 1024);
    inc_ref(buffered_result);
    dec_ref(buffered_result);

    void* max_buffered_result = reml_std_io_buffered(reader_owner, 1024 * 1024);
    assert(reml_is_ctor_Ok(max_buffered_result));
    reml_record_t* max_buffered_record =
        (reml_record_t*)reml_ctor_payload_Ok(max_buffered_result);
    assert(reml_unbox_i64(max_buffered_record->values[1]) == 1024 * 1024);
    dec_ref(max_buffered_result);

    void* oversized_buffered = reml_std_io_buffered(reader_owner, 1024 * 1024 + 1);
    assert(reml_is_ctor_Err(oversized_buffered));
    assert_io_error_kind(reml_ctor_payload_Err(oversized_buffered), 11);
    void* negative_buffered = reml_std_io_buffered(reader_owner, -1);
    assert(reml_is_ctor_Err(negative_buffered));
    assert_io_error_kind(reml_ctor_payload_Err(negative_buffered), 3);

    reml_string_t line_path_text = {
        line_path,
        (int64_t)(sizeof(line_path) - 1),
    };
    void* line_reader_result = reml_std_io_reader_open(line_path_text);
    assert(reml_is_ctor_Ok(line_reader_result));
    void* line_buffered_result =
        reml_std_io_buffered(reml_ctor_payload_Ok(line_reader_result), 16);
    assert(reml_is_ctor_Ok(line_buffered_result));
    void* line_buffered = reml_ctor_payload_Ok(line_buffered_result);
#if !defined(_WIN32)
    int line_fd = fileno((FILE*)reml_foreign_owner_payload(
        reml_ctor_payload_Ok(line_reader_result)));
#endif
    /* Retains the Result's shared owner and releases the original reader owner first. */
    inc_ref(line_buffered_result);
    dec_ref(line_reader_result);
    dec_ref(line_buffered_result);
#if !defined(_WIN32)
    assert(fcntl(line_fd, F_GETFD) != -1);
#endif

    void* first_line = reml_std_io_read_line(line_buffered);
    assert(reml_is_ctor_Ok(first_line));
    assert_string_equals(reml_ctor_payload_Ok(first_line), "alpha");
    void* second_line = reml_std_io_read_line(line_buffered);
    assert(reml_is_ctor_Ok(second_line));
    assert_string_equals(reml_ctor_payload_Ok(second_line), "");
    /* A previous result retains independent ownership and unchanged contents after later reads. */
    assert_string_equals(reml_ctor_payload_Ok(first_line), "alpha");
    void* third_line = reml_std_io_read_line(line_buffered);
    assert(reml_is_ctor_Ok(third_line));
    assert_string_equals(reml_ctor_payload_Ok(third_line), "omega");
    void* eof_line = reml_std_io_read_line(line_buffered);
    assert(reml_is_ctor_Ok(eof_line));
    assert(reml_ctor_payload_Ok(eof_line) == NULL);
    dec_ref(eof_line);
    dec_ref(third_line);
    dec_ref(second_line);
    dec_ref(first_line);
    dec_ref(line_buffered_result);
#if !defined(_WIN32)
    errno = 0;
    assert(fcntl(line_fd, F_GETFD) == -1);
    assert(errno == EBADF);
#endif

    void* malformed_line = reml_std_io_read_line(NULL);
    assert(reml_is_ctor_Err(malformed_line));
    assert_io_error_kind(reml_ctor_payload_Err(malformed_line), 3);
    dec_ref(malformed_line);

    reml_string_t oversized_line_text = {
        oversized_line_path,
        (int64_t)(sizeof(oversized_line_path) - 1),
    };
    void* oversized_line_reader = reml_std_io_reader_open(oversized_line_text);
    assert(reml_is_ctor_Ok(oversized_line_reader));
    void* oversized_line_buffered =
        reml_std_io_buffered(reml_ctor_payload_Ok(oversized_line_reader), 4096);
    assert(reml_is_ctor_Ok(oversized_line_buffered));
    void* oversized_line =
        reml_std_io_read_line(reml_ctor_payload_Ok(oversized_line_buffered));
    assert(reml_is_ctor_Err(oversized_line));
    assert_io_error_kind(reml_ctor_payload_Err(oversized_line), 11);
    dec_ref(oversized_line);
    dec_ref(oversized_line_buffered);
    dec_ref(oversized_line_reader);

    reml_string_t invalid_line_text = {
        invalid_line_path,
        (int64_t)(sizeof(invalid_line_path) - 1),
    };
    void* invalid_line_reader = reml_std_io_reader_open(invalid_line_text);
    assert(reml_is_ctor_Ok(invalid_line_reader));
    void* invalid_line_buffered =
        reml_std_io_buffered(reml_ctor_payload_Ok(invalid_line_reader), 4096);
    assert(reml_is_ctor_Ok(invalid_line_buffered));
    void* invalid_line =
        reml_std_io_read_line(reml_ctor_payload_Ok(invalid_line_buffered));
    assert(reml_is_ctor_Err(invalid_line));
    assert_io_error_kind(reml_ctor_payload_Err(invalid_line), 3);
    dec_ref(invalid_line);
    dec_ref(invalid_line_buffered);
    dec_ref(invalid_line_reader);

    void* propagated_payload = reml_box_i64(7);
    void* propagated_result = reml_result_ok_payload(propagated_payload);
    inc_ref(propagated_result);
    void* taken_payload = reml_take_ctor_payload_Ok(propagated_result);
    assert(taken_payload == propagated_payload);
    assert(reml_unbox_i64(taken_payload) == 7);
    assert(reml_is_ctor_Ok(propagated_result));
    dec_ref(propagated_result);
    assert(reml_unbox_i64(taken_payload) == 7);
    dec_ref(taken_payload);

    void* decode_options = reml_std_io_decode_options_default();
    assert(reml_get_type_tag(decode_options) == REML_TAG_RECORD);
    reml_record_t* decode_options_record = (reml_record_t*)decode_options;
    assert(decode_options_record->field_count == 4);
    assert(reml_unbox_i64(decode_options_record->values[0]) == 16 * 1024);
    assert(reml_get_type_tag(decode_options_record->values[1]) == REML_TAG_ADT);
    assert(reml_is_ctor_tag(decode_options_record->values[1], 0));
    assert(reml_adt_payload(decode_options_record->values[1]) == NULL);
    assert(reml_get_type_tag(decode_options_record->values[2]) == REML_TAG_ADT);
    assert(reml_is_ctor_tag(decode_options_record->values[2], 0));
    assert(reml_adt_payload(decode_options_record->values[2]) == NULL);
    assert(decode_options_record->values[3] == NULL);
    inc_ref(decode_options);
    dec_ref(decode_options);

    void* encode_options = reml_std_io_encode_options_default();
    assert(reml_get_type_tag(encode_options) == REML_TAG_RECORD);
    reml_record_t* encode_options_record = (reml_record_t*)encode_options;
    assert(encode_options_record->field_count == 2);
    assert(reml_unbox_i64(encode_options_record->values[0]) == 16 * 1024);
    assert(reml_unbox_bool(encode_options_record->values[1]) == 0);
    inc_ref(encode_options);
    dec_ref(encode_options);

#if !defined(_WIN32)
    int saved_stdin = dup(STDIN_FILENO);
    assert(saved_stdin >= 0);
    int stdin_pipe[2];
    assert(pipe(stdin_pipe) == 0);
    assert(write(stdin_pipe[1], "stdin", 5) == 5);
    assert(close(stdin_pipe[1]) == 0);
    assert(dup2(stdin_pipe[0], STDIN_FILENO) == STDIN_FILENO);
    assert(close(stdin_pipe[0]) == 0);
    clearerr(stdin);
    void* stdin_exact = reml_std_io_read_stdin(5);
    assert(reml_is_ctor_Ok(stdin_exact));
    assert_string_equals(reml_ctor_payload_Ok(stdin_exact), "stdin");
    assert(fcntl(STDIN_FILENO, F_GETFD) != -1);

    assert(pipe(stdin_pipe) == 0);
    assert(write(stdin_pipe[1], "over", 4) == 4);
    assert(close(stdin_pipe[1]) == 0);
    assert(dup2(stdin_pipe[0], STDIN_FILENO) == STDIN_FILENO);
    assert(close(stdin_pipe[0]) == 0);
    clearerr(stdin);
    void* stdin_limited = reml_std_io_read_stdin(3);
    assert(reml_is_ctor_Err(stdin_limited));
    assert_io_error_kind(reml_ctor_payload_Err(stdin_limited), 11);
    assert(fcntl(STDIN_FILENO, F_GETFD) != -1);

    assert(pipe(stdin_pipe) == 0);
    assert(close(stdin_pipe[1]) == 0);
    assert(dup2(stdin_pipe[0], STDIN_FILENO) == STDIN_FILENO);
    assert(close(stdin_pipe[0]) == 0);
    clearerr(stdin);
    void* stdin_empty = reml_std_io_read_stdin(0);
    assert(reml_is_ctor_Ok(stdin_empty));
    assert_string_equals(reml_ctor_payload_Ok(stdin_empty), "");
    assert(fcntl(STDIN_FILENO, F_GETFD) != -1);
    assert(dup2(saved_stdin, STDIN_FILENO) == STDIN_FILENO);
    assert(close(saved_stdin) == 0);
    clearerr(stdin);
    dec_ref(stdin_empty);
    dec_ref(stdin_limited);
    dec_ref(stdin_exact);

    int saved_stdout = dup(STDOUT_FILENO);
    assert(saved_stdout >= 0);
    int stdout_pipe[2];
    assert(pipe(stdout_pipe) == 0);
    assert(dup2(stdout_pipe[1], STDOUT_FILENO) == STDOUT_FILENO);
    assert(close(stdout_pipe[1]) == 0);
    assert(reml_print_str((reml_string_t){"raw", 3}) == NULL);
    assert(reml_println_str((reml_string_t){"line", 4}) == NULL);
    assert(fflush(stdout) == 0);
    assert(dup2(saved_stdout, STDOUT_FILENO) == STDOUT_FILENO);
    assert(close(saved_stdout) == 0);
    char stdout_bytes[9] = {0};
    assert(read(stdout_pipe[0], stdout_bytes, sizeof(stdout_bytes)) == 8);
    assert(memcmp(stdout_bytes, "rawline\n", 8) == 0);
    assert(close(stdout_pipe[0]) == 0);
#endif

    reml_string_t decode_path_text = {
        decode_path,
        (int64_t)(sizeof(decode_path) - 1),
    };
    void* decode_reader_result = reml_std_io_reader_open(decode_path_text);
    assert(reml_is_ctor_Ok(decode_reader_result));
    void* decode_reader = reml_ctor_payload_Ok(decode_reader_result);
#if !defined(_WIN32)
    int decode_reader_fd = fileno((FILE*)reml_foreign_owner_payload(decode_reader));
#endif
    void* decoded_result = reml_std_io_decode_stream(decode_reader, decode_options);
    assert(reml_is_ctor_Ok(decoded_result));
    assert_string_equals(reml_ctor_payload_Ok(decoded_result), "Reml");
    inc_ref(decoded_result);
    dec_ref(decoded_result);
#if !defined(_WIN32)
    assert(fcntl(decode_reader_fd, F_GETFD) != -1);
#endif

    reml_string_t invalid_decode_path_text = {
        invalid_decode_path,
        (int64_t)(sizeof(invalid_decode_path) - 1),
    };
    void* invalid_decode_reader_result = reml_std_io_reader_open(invalid_decode_path_text);
    assert(reml_is_ctor_Ok(invalid_decode_reader_result));
    void* invalid_decode_reader = reml_ctor_payload_Ok(invalid_decode_reader_result);
    void* invalid_decode_result =
        reml_std_io_decode_stream(invalid_decode_reader, decode_options);
    assert(reml_is_ctor_Err(invalid_decode_result));
    assert_io_diagnostic(
        reml_ctor_payload_Err(invalid_decode_result),
        "text.decode.invalid_utf8",
        "decode_stream found invalid UTF-8");
    reml_record_t* invalid_diagnostic = reml_ctor_payload_Err(invalid_decode_result);
    reml_record_t* invalid_span = invalid_diagnostic->values[9];
    reml_record_t* invalid_start = invalid_span->values[0];
    assert(reml_unbox_i64(invalid_start->values[0]) == 1);

    rewind((FILE*)reml_foreign_owner_payload(invalid_decode_reader));
    void* replace_fields[4] = {
        reml_box_i64(256),
        reml_adt_new(0, NULL),
        reml_adt_new(1, NULL),
        NULL,
    };
    void* replace_options = reml_record_from(4, replace_fields);
    dec_ref(replace_fields[0]);
    dec_ref(replace_fields[1]);
    dec_ref(replace_fields[2]);
    void* replaced_decode_result =
        reml_std_io_decode_stream(invalid_decode_reader, replace_options);
    assert(reml_is_ctor_Ok(replaced_decode_result));
    assert_string_equals(reml_ctor_payload_Ok(replaced_decode_result), "A\xef\xbf\xbd" "B");

    reml_record_t* replace_record = replace_options;
    for (int64_t cap = 4; cap <= 5; ++cap) {
        rewind((FILE*)reml_foreign_owner_payload(invalid_decode_reader));
        void* cap_value = reml_box_i64(cap);
        void* fields[4] = {
            replace_record->values[0],
            replace_record->values[1],
            replace_record->values[2],
            cap_value,
        };
        void* bounded_options = reml_record_from(4, fields);
        void* result = reml_std_io_decode_stream(invalid_decode_reader, bounded_options);
        if (cap == 4) {
            assert(reml_is_ctor_Err(result));
            assert_io_diagnostic(reml_ctor_payload_Err(result), "io.limit_exceeded",
                "decode_stream decoded output exceeds max_output_bytes");
        } else {
            assert(reml_is_ctor_Ok(result));
            assert_string_equals(reml_ctor_payload_Ok(result), "A\xef\xbf\xbd" "B");
        }
        dec_ref(result);
        dec_ref(bounded_options);
        dec_ref(cap_value);
    }

    reml_string_t large_path = {oversized_line_path, (int64_t)(sizeof(oversized_line_path) - 1)};
    void* large_reader_result = reml_std_io_reader_open(large_path);
    assert(reml_is_ctor_Ok(large_reader_result));
    void* large_reader = reml_ctor_payload_Ok(large_reader_result);
    void* limit_value = reml_box_i64(4);
    void* limited_fields[] = {
        replace_record->values[0], replace_record->values[1], replace_record->values[2], limit_value,
    };
    void* limited_options = reml_record_from(4, limited_fields);
    void* limited_result = reml_std_io_decode_stream(large_reader, limited_options);
    assert(reml_is_ctor_Err(limited_result));
    assert_io_diagnostic(reml_ctor_payload_Err(limited_result), "io.limit_exceeded",
        "decode_stream decoded output exceeds max_output_bytes");
    assert(ftell((FILE*)reml_foreign_owner_payload(large_reader)) == 256);
    dec_ref(limited_result);
    dec_ref(limited_options);
    dec_ref(limit_value);
    dec_ref(large_reader_result);

    rewind((FILE*)reml_foreign_owner_payload(invalid_decode_reader));
    void* require_fields[4] = {
        reml_box_i64(256),
        reml_adt_new(1, NULL),
        reml_adt_new(0, NULL),
        NULL,
    };
    void* require_options = reml_record_from(4, require_fields);
    dec_ref(require_fields[0]);
    dec_ref(require_fields[1]);
    dec_ref(require_fields[2]);
    void* missing_bom_result =
        reml_std_io_decode_stream(invalid_decode_reader, require_options);
    assert(reml_is_ctor_Err(missing_bom_result));
    assert_io_diagnostic(
        reml_ctor_payload_Err(missing_bom_result),
        "text.decode.missing_bom",
        "decode_stream requires a UTF-8 BOM");

    /* Rejects an invalid tag or a payload-bearing enum before reading and retains the input owner. */
    for (int variant = 0; variant < 2; ++variant) {
        rewind((FILE*)reml_foreign_owner_payload(decode_reader));
        void* payload = variant == 1 ? reml_box_i64(7) : NULL;
        void* fields[4] = { reml_box_i64(256), reml_adt_new(variant == 0 ? 3 : 0, payload), reml_adt_new(0, NULL), NULL };
        dec_ref(payload);
        void* options = reml_record_from(4, fields);
        for (int field = 0; field < 3; ++field) dec_ref(fields[field]);
        void* failure = reml_std_io_decode_stream(decode_reader, options);
        assert(reml_is_ctor_Err(failure));
        assert_io_diagnostic(
            reml_ctor_payload_Err(failure),
            "io.invalid_input",
            "decode_stream expects a Reader and TextDecodeOptions");
        assert(ftell((FILE*)reml_foreign_owner_payload(decode_reader)) == 0);
        dec_ref(failure);
        dec_ref(options);
    }

    void* malformed_decode_result = reml_std_io_decode_stream(decode_reader, NULL);
    assert(reml_is_ctor_Err(malformed_decode_result));
    assert_io_diagnostic(
        reml_ctor_payload_Err(malformed_decode_result),
        "io.invalid_input",
        "decode_stream expects a Reader and TextDecodeOptions");

    reml_string_t encode_path_text = {
        encode_path,
        (int64_t)(sizeof(encode_path) - 1),
    };
    void* encode_writer_result = reml_std_io_writer_create(encode_path_text);
    assert(reml_is_ctor_Ok(encode_writer_result));
    void* encode_writer = reml_ctor_payload_Ok(encode_writer_result);
#if !defined(_WIN32)
    int encode_writer_fd = fileno((FILE*)reml_foreign_owner_payload(encode_writer));
#endif
    reml_string_t encoded_text = {"hello", 5};
    void* encoded_result =
        reml_std_io_encode_stream(encode_writer, encoded_text, encode_options);
    assert(reml_is_ctor_Ok(encoded_result));
    assert(reml_unbox_i64(reml_ctor_payload_Ok(encoded_result)) == 5);
    inc_ref(encoded_result);
    dec_ref(encoded_result);
#if !defined(_WIN32)
    assert(fcntl(encode_writer_fd, F_GETFD) != -1);
#endif

    void* bom_fields[2] = {
        reml_box_i64(256),
        reml_box_bool(1),
    };
    void* bom_options = reml_record_from(2, bom_fields);
    dec_ref(bom_fields[0]);
    dec_ref(bom_fields[1]);
    reml_string_t bom_text = {"X", 1};
    void* bom_encoded_result =
        reml_std_io_encode_stream(encode_writer, bom_text, bom_options);
    assert(reml_is_ctor_Ok(bom_encoded_result));
    assert(reml_unbox_i64(reml_ctor_payload_Ok(bom_encoded_result)) == 4);

    void* write_failure =
        reml_std_io_encode_stream(decode_reader, encoded_text, encode_options);
    assert(reml_is_ctor_Err(write_failure));
    assert_io_diagnostic(
        reml_ctor_payload_Err(write_failure),
        "io.write_error",
        "encode_stream text write failed");
    void* read_failure = reml_std_io_decode_stream(encode_writer, decode_options);
    assert(reml_is_ctor_Err(read_failure));
    assert_io_diagnostic(
        reml_ctor_payload_Err(read_failure),
        "io.read_error",
        "decode_stream read failed");

    dec_ref(read_failure);
    dec_ref(write_failure);
    dec_ref(bom_encoded_result);
    dec_ref(bom_options);
    dec_ref(encoded_result);
    dec_ref(encode_writer_result);
    dec_ref(malformed_decode_result);
    dec_ref(missing_bom_result);
    dec_ref(require_options);
    dec_ref(replaced_decode_result);
    dec_ref(replace_options);
    dec_ref(invalid_decode_result);
    dec_ref(invalid_decode_reader_result);
    dec_ref(decoded_result);
    dec_ref(decode_reader_result);
#if !defined(_WIN32)
    errno = 0;
    assert(fcntl(encode_writer_fd, F_GETFD) == -1);
    assert(errno == EBADF);
    errno = 0;
    assert(fcntl(decode_reader_fd, F_GETFD) == -1);
    assert(errno == EBADF);
#endif
    static const unsigned char expected_encoded[] = {
        'h', 'e', 'l', 'l', 'o', 0xef, 0xbb, 0xbf, 'X',
    };
    unsigned char actual_encoded[sizeof(expected_encoded)] = {0};
    FILE* encoded_file = fopen(encode_path, "rb");
    assert(encoded_file != NULL);
    assert(fread(actual_encoded, 1, sizeof(actual_encoded), encoded_file)
           == sizeof(actual_encoded));
    assert(memcmp(actual_encoded, expected_encoded, sizeof(expected_encoded)) == 0);
    assert(fclose(encoded_file) == 0);

    dec_ref(encode_options);
    dec_ref(decode_options);

#if defined(__APPLE__)
    static const char fs_dir[] = "build/test_std_io_fs";
    static const char fs_a[] = "build/test_std_io_fs/a.txt";
    static const char fs_b[] = "build/test_std_io_fs/b.txt";
    static const char fs_c[] = "build/test_std_io_fs/c.txt";
    static const char fs_replacement[] = "build/test_std_io_fs/replacement.txt";
    static const char fs_link[] = "build/test_std_io_fs/link";
    static const char fs_sub[] = "build/test_std_io_fs/sub";
    static const char fs_nested[] = "build/test_std_io_fs/sub/nested.txt";
    static const char fs_text[] = "build/test_std_io_fs/text.txt";
    void* fs_dir_value = box_path(fs_dir);
    void* fs_a_value = box_path(fs_a);
    void* fs_b_value = box_path(fs_b);
    void* fs_c_value = box_path(fs_c);
    void* fs_replacement_value = box_path(fs_replacement);
    void* fs_text_value = box_path(fs_text);

    reml_string_t temp_prefix = {"reml-p50-", 9};
    void* temp_result = reml_std_io_fs_temp_dir(temp_prefix);
    assert(reml_is_ctor_Ok(temp_result));
    void* temp_dir = reml_ctor_payload_Ok(temp_result);
    assert(reml_get_type_tag(temp_dir) == REML_TAG_RECORD);
    reml_record_t* temp_record = (reml_record_t*)temp_dir;
    assert(temp_record->field_count == 1);
    reml_string_t temp_path_text = reml_unbox_string(temp_record->values[0]);
    char temp_path[1024];
    assert((size_t)temp_path_text.length < sizeof(temp_path));
    memcpy(temp_path, temp_path_text.data, (size_t)temp_path_text.length);
    temp_path[temp_path_text.length] = '\0';
    struct stat temp_info;
    assert(stat(temp_path, &temp_info) == 0);
    assert((temp_info.st_mode & 0777) == 0700);
    char temp_child[1100];
    assert(snprintf(temp_child, sizeof(temp_child), "%s/child.txt", temp_path) > 0);
    write_fixture(temp_child, (const unsigned char*)"owned", 5);
    void* temp_close = reml_std_io_stream_close(temp_dir);
    assert(reml_is_ctor_Ok(temp_close));
    assert(access(temp_path, F_OK) != 0);
    void* temp_double_close = reml_std_io_stream_close(temp_dir);
    assert(reml_is_ctor_Err(temp_double_close));
    assert_io_error_kind(reml_ctor_payload_Err(temp_double_close), 12);

    void* fallback_temp_result = reml_std_io_fs_temp_dir(temp_prefix);
    assert(reml_is_ctor_Ok(fallback_temp_result));
    reml_record_t* fallback_temp =
        (reml_record_t*)reml_ctor_payload_Ok(fallback_temp_result);
    reml_string_t fallback_path_text = reml_unbox_string(fallback_temp->values[0]);
    char fallback_path[1024];
    assert((size_t)fallback_path_text.length < sizeof(fallback_path));
    memcpy(fallback_path, fallback_path_text.data, (size_t)fallback_path_text.length);
    fallback_path[fallback_path_text.length] = '\0';
    dec_ref(fallback_temp_result);
    assert(access(fallback_path, F_OK) != 0);

    reml_string_t invalid_temp_prefix = {"../escape", 9};
    void* invalid_temp = reml_std_io_fs_temp_dir(invalid_temp_prefix);
    assert(reml_is_ctor_Err(invalid_temp));
    assert_io_error_kind(reml_ctor_payload_Err(invalid_temp), 3);

    void* mkdir_result = reml_std_io_fs_create_dir(fs_dir_value);
    assert(reml_is_ctor_Ok(mkdir_result));
    write_fixture(fs_a, (const unsigned char*)"alpha", 5);

    void* write_option_fields[3] = {reml_box_bool(0), reml_box_bool(1), NULL};
    void* write_options = reml_record_from(3, write_option_fields);
    dec_ref(write_option_fields[0]);
    dec_ref(write_option_fields[1]);
    reml_string_t utf8_text = {"Reml \xE2\x9C\x93", 8};
    void* write_text_result = reml_std_io_write_text(fs_text_value, utf8_text, write_options);
    assert(reml_is_ctor_Ok(write_text_result));
    assert_string_equals(fs_text_value, fs_text);
    unsigned char utf8_actual[8];
    FILE* utf8_file = fopen(fs_text, "rb");
    assert(utf8_file != NULL);
    assert(fread(utf8_actual, 1, sizeof(utf8_actual), utf8_file) == sizeof(utf8_actual));
    assert(memcmp(utf8_actual, utf8_text.data, sizeof(utf8_actual)) == 0);
    assert(fclose(utf8_file) == 0);
    void* invalid_write_text = reml_std_io_write_text(
        fs_text_value, (reml_string_t){NULL, 1}, write_options);
    assert(reml_is_ctor_Err(invalid_write_text));
    assert_io_error_kind(reml_ctor_payload_Err(invalid_write_text), 3);
    void* remove_text = reml_std_io_fs_remove(fs_text_value);
    assert(reml_is_ctor_Ok(remove_text));

    void* read_bytes_result = reml_std_io_read_bytes(fs_a_value, 5);
    assert(reml_is_ctor_Ok(read_bytes_result));
    assert_string_equals(reml_ctor_payload_Ok(read_bytes_result), "alpha");
    void* bounded_read_bytes = reml_std_io_read_bytes(fs_a_value, 4);
    assert(reml_is_ctor_Err(bounded_read_bytes));
    assert_io_error_kind(reml_ctor_payload_Err(bounded_read_bytes), 11);
    void* negative_read_bytes = reml_std_io_read_bytes(fs_a_value, -1);
    assert(reml_is_ctor_Err(negative_read_bytes));
    assert_io_error_kind(reml_ctor_payload_Err(negative_read_bytes), 3);

    void* close_reader_result =
        reml_std_io_reader_open(reml_unbox_string(fs_a_value));
    assert(reml_is_ctor_Ok(close_reader_result));
    void* close_reader = reml_ctor_payload_Ok(close_reader_result);
    int close_reader_fd = fileno((FILE*)reml_foreign_owner_payload(close_reader));
    void* close_reader_once = reml_std_io_stream_close(close_reader);
    assert(reml_is_ctor_Ok(close_reader_once));
    errno = 0;
    assert(fcntl(close_reader_fd, F_GETFD) == -1 && errno == EBADF);
    void* close_reader_twice = reml_std_io_stream_close(close_reader);
    assert(reml_is_ctor_Err(close_reader_twice));
    assert_io_error_kind(reml_ctor_payload_Err(close_reader_twice), 12);

    void* fs_decode_options = reml_std_io_decode_options_default();
    void* read_text_result = reml_std_io_read_text(fs_a_value, 5, fs_decode_options);
    assert(reml_is_ctor_Ok(read_text_result));
    assert_string_equals(reml_ctor_payload_Ok(read_text_result), "alpha");
    void* bounded_read_text = reml_std_io_read_text(fs_a_value, 4, fs_decode_options);
    assert(reml_is_ctor_Err(bounded_read_text));
    assert_io_error_kind(reml_ctor_payload_Err(bounded_read_text), 11);

    void* fs_copy = reml_std_io_fs_copy(fs_a_value, fs_b_value);
    assert(reml_is_ctor_Ok(fs_copy));
    assert(reml_unbox_i64(reml_ctor_payload_Ok(fs_copy)) == 5);
    void* self_copy = reml_std_io_fs_copy(fs_a_value, fs_a_value);
    assert(reml_is_ctor_Err(self_copy));
    assert_io_error_kind(reml_ctor_payload_Err(self_copy), 3);

    void* fs_move = reml_std_io_fs_move(fs_b_value, fs_c_value);
    assert(reml_is_ctor_Ok(fs_move));
    assert(access(fs_b, F_OK) != 0 && access(fs_c, F_OK) == 0);
    void* overwrite_move = reml_std_io_fs_move(fs_a_value, fs_c_value);
    assert(reml_is_ctor_Err(overwrite_move));
    assert(access(fs_a, F_OK) == 0 && access(fs_c, F_OK) == 0);

    write_fixture(fs_replacement, (const unsigned char*)"new", 3);
    void* replace_result = reml_std_io_fs_atomic_replace(fs_replacement_value, fs_c_value);
    assert(reml_is_ctor_Ok(replace_result));
    assert(access(fs_replacement, F_OK) != 0);
    char replacement_bytes[3];
    FILE* replacement_file = fopen(fs_c, "rb");
    assert(replacement_file != NULL);
    assert(fread(replacement_bytes, 1, sizeof(replacement_bytes), replacement_file) == 3);
    assert(memcmp(replacement_bytes, "new", 3) == 0);
    assert(fclose(replacement_file) == 0);

    void* read_dir_result = reml_std_io_fs_read_dir(fs_dir_value);
    assert(reml_is_ctor_Ok(read_dir_result));
    reml_list_node_t* entries = (reml_list_node_t*)reml_ctor_payload_Ok(read_dir_result);
    assert(entries != NULL);
    assert_string_equals(entries->head, fs_a);
    entries = entries->tail;
    assert(entries != NULL);
    assert_string_equals(entries->head, fs_c);
    assert(entries->tail == NULL);

    assert(mkdir(fs_sub, 0700) == 0);
    write_fixture(fs_nested, (const unsigned char*)"nested", 6);
    assert(symlink("sub", fs_link) == 0);
    void* walk_depth_one = reml_std_io_fs_walk(fs_dir_value, 1, 4);
    assert(reml_is_ctor_Ok(walk_depth_one));
    const char* depth_one_paths[] = {fs_a, fs_c, fs_link, fs_sub};
    assert_path_list(reml_ctor_payload_Ok(walk_depth_one), depth_one_paths, 4);
    void* walk_depth_two = reml_std_io_fs_walk(fs_dir_value, 2, 5);
    assert(reml_is_ctor_Ok(walk_depth_two));
    const char* depth_two_paths[] = {fs_a, fs_c, fs_link, fs_sub, fs_nested};
    assert_path_list(reml_ctor_payload_Ok(walk_depth_two), depth_two_paths, 5);
    void* walk_limited = reml_std_io_fs_walk(fs_dir_value, 2, 4);
    assert(reml_is_ctor_Err(walk_limited));
    assert_io_error_kind(reml_ctor_payload_Err(walk_limited), 11);
    void* walk_empty_depth = reml_std_io_fs_walk(fs_dir_value, 0, 0);
    assert(reml_is_ctor_Ok(walk_empty_depth));
    assert(reml_ctor_payload_Ok(walk_empty_depth) == NULL);

    void* fs_metadata = reml_std_io_metadata(fs_a_value);
    assert(reml_is_ctor_Ok(fs_metadata));
    void* remove_a = reml_std_io_fs_remove(fs_a_value);
    assert(reml_is_ctor_Ok(remove_a));
    void* remove_directory = reml_std_io_fs_remove(fs_dir_value);
    assert(reml_is_ctor_Err(remove_directory));
    assert_io_error_kind(reml_ctor_payload_Err(remove_directory), 3);
    void* remove_c = reml_std_io_fs_remove(fs_c_value);
    assert(reml_is_ctor_Ok(remove_c));
    assert(unlink(fs_link) == 0);
    assert(unlink(fs_nested) == 0);
    assert(rmdir(fs_sub) == 0);
    assert(rmdir(fs_dir) == 0);

    dec_ref(remove_text);
    dec_ref(remove_c);
    dec_ref(remove_directory);
    dec_ref(remove_a);
    dec_ref(fs_metadata);
    dec_ref(walk_empty_depth);
    dec_ref(walk_limited);
    dec_ref(walk_depth_two);
    dec_ref(walk_depth_one);
    dec_ref(read_dir_result);
    dec_ref(replace_result);
    dec_ref(overwrite_move);
    dec_ref(fs_move);
    dec_ref(self_copy);
    dec_ref(fs_copy);
    dec_ref(mkdir_result);
    dec_ref(invalid_write_text);
    dec_ref(write_text_result);
    dec_ref(write_options);
    dec_ref(close_reader_twice);
    dec_ref(close_reader_once);
    dec_ref(close_reader_result);
    dec_ref(bounded_read_text);
    dec_ref(read_text_result);
    dec_ref(fs_decode_options);
    dec_ref(negative_read_bytes);
    dec_ref(bounded_read_bytes);
    dec_ref(read_bytes_result);
    dec_ref(invalid_temp);
    dec_ref(temp_double_close);
    dec_ref(temp_close);
    dec_ref(temp_result);
    dec_ref(fs_replacement_value);
    dec_ref(fs_text_value);
    dec_ref(fs_c_value);
    dec_ref(fs_b_value);
    dec_ref(fs_a_value);
    dec_ref(fs_dir_value);
#endif

    dec_ref(invalid_writer);
    dec_ref(negative_buffered);
    dec_ref(oversized_buffered);
    dec_ref(missing_reader);
    dec_ref(writer_result);
    dec_ref(reader_result);
#if !defined(_WIN32)
    assert(fcntl(reader_fd, F_GETFD) != -1);
#endif
    dec_ref(buffered_result);
#if !defined(_WIN32)
    errno = 0;
    assert(fcntl(reader_fd, F_GETFD) == -1);
    assert(errno == EBADF);
    errno = 0;
    assert(fcntl(writer_fd, F_GETFD) == -1);
    assert(errno == EBADF);
#endif

    dec_ref(missing_result);
    dec_ref(missing);
    dec_ref(permissions);
    dec_ref(size);
    dec_ref(metadata);
    dec_ref(copied);
    dec_ref(destination);
    void* panic_closure = reml_closure_new(NULL, (void*)scoped_reader_panic_callback);
    uint64_t before = reml_panic_generation();
    assert(reml_io_with_reader_propagating(source, panic_closure) == NULL);
    assert(reml_panic_generation() != before);
    assert(reml_foreign_owner_payload(escaped_scoped_reader) == NULL);
#if !defined(_WIN32)
    errno = 0;
    assert(fcntl(scoped_reader_fd, F_GETFD) == -1);
    assert(errno == EBADF);
#endif
    dec_ref(escaped_scoped_reader);
    dec_ref(panic_closure);
    dec_ref(source);

    assert(remove(source_path) == 0);
    assert(remove(destination_path) == 0);
    assert(remove(writer_path) == 0);
    assert(remove(decode_path) == 0);
    assert(remove(invalid_decode_path) == 0);
    assert(remove(encode_path) == 0);
    assert(remove(line_path) == 0);
    assert(remove(oversized_line_path) == 0);
    assert(remove(invalid_line_path) == 0);
#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before
           == reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
