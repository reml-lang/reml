#include "reml_runtime.h"

#include <assert.h>
#include <stdbool.h>
#include <string.h>

/* The standalone C archive test uses no Rust task scope owner. */
int reml_std_concurrency_task_scope_finish_registered(
    int64_t scope_id, int cancelled, void** error_out
) {
    (void)scope_id;
    (void)cancelled;
    (void)error_out;
    return 0;
}

void* reml_std_path_normalize(void* path_value);

static reml_string_t text(char* value) {
    reml_string_t result = {value, (int64_t)strlen(value)};
    return result;
}

static void assert_string_equals(void* value, const char* expected) {
    assert(value != NULL);
    assert(reml_get_type_tag(value) == REML_TAG_STRING);
    reml_string_t actual = reml_unbox_string(value);
    assert(actual.length == (int64_t)strlen(expected));
    assert(memcmp(actual.data, expected, (size_t)actual.length) == 0);
}

static void assert_security_error(void* result, int32_t kind_tag, const char* reason) {
    assert(result != NULL);
    assert(reml_is_ctor_Err(result));
    void* payload = reml_ctor_payload_Err(result);
    assert(reml_get_type_tag(payload) == REML_TAG_RECORD);
    reml_record_t* error = (reml_record_t*)payload;
    assert(error->field_count == 4);
    assert(reml_is_ctor_tag(error->values[0], kind_tag));
    assert_string_equals(error->values[3], reason);
}

static void assert_security_error_path(void* result, const char* expected) {
    void* payload = reml_ctor_payload_Err(result);
    reml_record_t* error = (reml_record_t*)payload;
    assert_string_equals(error->values[2], expected);
}

static void assert_path_error(void* result, int32_t kind_tag, const char* message) {
    assert(result != NULL);
    assert(reml_is_ctor_Err(result));
    void* payload = reml_ctor_payload_Err(result);
    assert(reml_get_type_tag(payload) == REML_TAG_RECORD);
    reml_record_t* error = (reml_record_t*)payload;
    assert(error->field_count == 3);
    assert(reml_is_ctor_tag(error->values[0], kind_tag));
    assert_string_equals(error->values[1], message);
}

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif
    char absolute_chars[] = "/tmp/work";
    reml_string_t absolute = text(absolute_chars);

    void* path_value = reml_std_path_path(absolute);
    void* owned_path = reml_std_path_from_string(absolute);
    void* parsed_path = reml_std_path_parse(absolute);
    assert(path_value != NULL);
    assert(reml_is_ctor_Ok(path_value));
    assert(reml_is_ctor_Ok(parsed_path));
    assert(owned_path != NULL);
    assert(reml_get_type_tag(owned_path) == REML_TAG_STRING);
    absolute_chars[1] = 'X';
    assert_string_equals(reml_ctor_payload_Ok(path_value), "/tmp/work");
    assert_string_equals(reml_ctor_payload_Ok(parsed_path), "/tmp/work");
    assert_string_equals(owned_path, "/tmp/work");
    absolute_chars[1] = 't';

    void* posix = reml_adt_new(1, NULL);
    void* windows = reml_adt_new(2, NULL);
    void* posix_path = reml_std_path_parse_with_style(text("C:/Pictures/./a/.."), posix);
    void* windows_path = reml_std_path_parse_with_style(text("C:/Pictures/./a/.."), windows);
    assert(reml_is_ctor_Ok(posix_path));
    assert(reml_is_ctor_Ok(windows_path));
    assert(!reml_std_path_is_absolute(reml_ctor_payload_Ok(posix_path)));
    assert(reml_std_path_is_absolute(reml_ctor_payload_Ok(windows_path)));
    void* posix_again = reml_std_path_parse_with_style(text("C:/Pictures/./a/.."), posix);
    assert(reml_is_ctor_Ok(posix_again));
    assert(reml_path_equals(reml_ctor_payload_Ok(posix_path), reml_ctor_payload_Ok(posix_again)));
    assert(!reml_path_equals(reml_ctor_payload_Ok(posix_path), reml_ctor_payload_Ok(windows_path)));
    assert(!reml_structural_value_equals(
        (uintptr_t)reml_ctor_payload_Ok(posix_path), (uintptr_t)reml_ctor_payload_Ok(windows_path)));
    void* legacy_path = reml_box_string(absolute);
    assert(reml_path_equals(owned_path, legacy_path));
    dec_ref(legacy_path);
    dec_ref(posix_again);
    void* wrong_style = reml_std_path_resolve_under(
        reml_ctor_payload_Ok(windows_path), reml_ctor_payload_Ok(posix_path));
    assert_security_error(wrong_style, 0, "style_mismatch");
    void* foreign = reml_ctor_payload_Ok(
#if defined(_WIN32)
        posix_path
#else
        windows_path
#endif
    );
    assert(reml_path_has_native_style(owned_path));
    assert(!reml_path_has_native_style(foreign));
    void* open_error = reml_std_io_open(foreign);
    assert(reml_is_ctor_Err(open_error));
    const reml_record_t* io_error = reml_ctor_payload_Err(open_error);
    assert(reml_is_ctor_tag(io_error->values[0], 3));
    assert_string_equals(io_error->values[1], "path style does not match the host");
    dec_ref(open_error);
    dec_ref(wrong_style);
    dec_ref(windows_path);
    dec_ref(posix_path);
    void* normalized = reml_std_path_normalize_path_str(text("/tmp/./work/../logs"), posix);
    assert(reml_is_ctor_Ok(normalized));
    assert_string_equals(reml_ctor_payload_Ok(normalized), "/tmp/logs");

    void* segments[3] = {
        reml_box_string(text("/tmp")),
        reml_box_string(text("work")),
        reml_box_string(text("../logs")),
    };
    void* segment_array = reml_array_from(3, segments);
    void* joined = reml_std_path_join_paths_str(segment_array, posix);
    assert(reml_is_ctor_Ok(joined));
    assert_string_equals(reml_ctor_payload_Ok(joined), "/tmp/logs");
    void* windows_normalized =
        reml_std_path_normalize_path_str(text("c:/work/./src/../bin"), windows);
    assert(reml_is_ctor_Ok(windows_normalized));
    assert_string_equals(reml_ctor_payload_Ok(windows_normalized), "C:\\work\\bin");
    assert(reml_std_path_is_absolute_str(text("C:\\Windows"), windows));
    assert(reml_std_path_is_absolute_str(absolute, NULL));

    void* canonical_path = reml_box_string(text("/tmp/./canonical/../logs"));
    assert(reml_std_path_is_absolute(canonical_path));
    void* canonical_normalized = reml_std_path_normalize_lexically(canonical_path);
    void* compatibility_normalized = reml_std_path_normalize(canonical_path);
    dec_ref(canonical_path);
    assert(reml_is_ctor_Ok(canonical_normalized));
#if defined(_WIN32)
    const char* expected_native_normalized = "\\tmp\\logs";
#else
    const char* expected_native_normalized = "/tmp/logs";
#endif
    assert_string_equals(reml_ctor_payload_Ok(canonical_normalized), expected_native_normalized);
    assert_string_equals(compatibility_normalized, expected_native_normalized);
    assert(!reml_std_path_is_absolute(NULL));
    void* invalid_canonical_normalize = reml_std_path_normalize_lexically(NULL);
    assert_path_error(invalid_canonical_normalize, 2, "normalize_lexically requires Path");
    dec_ref(invalid_canonical_normalize);

    void* lexical_path = reml_box_string(text("/tmp/logs/archive.tar"));
    void* components = reml_std_path_components(lexical_path);
    const char* expected_components[] = {"/", "tmp", "logs", "archive.tar"};
    reml_list_node_t* component = (reml_list_node_t*)components;
    for (size_t index = 0; index < 4; ++index) {
        assert(component != NULL);
        assert_string_equals(component->head, expected_components[index]);
        component = component->tail;
    }
    assert(component == NULL);
    void* filename = reml_std_path_filename(lexical_path);
    void* extension = reml_std_path_extension(lexical_path);
    void* parent = reml_std_path_parent(lexical_path);
    assert_string_equals(filename, "archive.tar");
    assert_string_equals(extension, "tar");
    assert_string_equals(parent, "/tmp/logs");
    void* canonical_join = reml_std_path_join(lexical_path, text("child.txt"));
    assert(reml_is_ctor_Ok(canonical_join));
#if defined(_WIN32)
    const char* expected_join = "/tmp/logs/archive.tar\\child.txt";
    const char* expected_resolved = "\\tmp\\work\\logs\\output.txt";
    const char* expected_root_child = "\\logs\\output.txt";
#else
    const char* expected_join = "/tmp/logs/archive.tar/child.txt";
    const char* expected_resolved = "/tmp/work/logs/output.txt";
    const char* expected_root_child = "/logs/output.txt";
#endif
    assert_string_equals(
        reml_ctor_payload_Ok(canonical_join),
        expected_join);
    void* absolute_join = reml_std_path_join(lexical_path, text("/replace"));
    assert_path_error(absolute_join, 2, "join segment must be relative");
    assert_string_equals(lexical_path, "/tmp/logs/archive.tar");

    void* hidden = reml_box_string(text(".profile"));
    assert(reml_std_path_extension(hidden) == NULL);
    void* trailing = reml_box_string(text("/tmp/logs/"));
    assert(reml_std_path_filename(trailing) == NULL);
    void* path_root = reml_box_string(text("/"));
    assert(reml_std_path_parent(path_root) == NULL);

    dec_ref(path_root);
    dec_ref(trailing);
    dec_ref(hidden);
    dec_ref(absolute_join);
    dec_ref(canonical_join);
    dec_ref(parent);
    dec_ref(extension);
    dec_ref(filename);
    dec_ref(components);
    dec_ref(lexical_path);
    void* root = reml_box_string(text("/tmp/work"));
    void* child = reml_box_string(text("logs/./output.txt"));
    void* sandboxed = reml_std_path_sandbox_path(child, root);
    assert(sandboxed != NULL);
    assert(reml_is_ctor_Ok(sandboxed));
    assert_string_equals(reml_ctor_payload_Ok(sandboxed), expected_resolved);
    void* resolved_under = reml_std_path_resolve_under(root, child);
    assert(reml_is_ctor_Ok(resolved_under));
    assert_string_equals(reml_ctor_payload_Ok(resolved_under), expected_resolved);
    assert_string_equals(root, "/tmp/work");
    assert_string_equals(child, "logs/./output.txt");
    dec_ref(resolved_under);
    dec_ref(sandboxed);
    reml_string_t still_owned = reml_unbox_string(owned_path);
    assert(still_owned.length == absolute.length);

    reml_string_t empty = {NULL, 0};
    void* invalid_path = reml_std_path_path(empty);
    assert_path_error(invalid_path, 0, "path must not be empty");
    dec_ref(invalid_path);
    void* invalid_parse = reml_std_path_parse(empty);
    assert_path_error(invalid_parse, 0, "path must not be empty");
    dec_ref(invalid_parse);

    void* invalid_normalize = reml_std_path_normalize_path_str(empty, posix);
    assert_path_error(invalid_normalize, 0, "path must not be empty");
    dec_ref(invalid_normalize);

    char nul_chars[] = {'a', '\0', 'b'};
    reml_string_t nul_path = {nul_chars, 3};
    void* invalid_nul = reml_std_path_path(nul_path);
    assert_path_error(invalid_nul, 1, "path contains NUL");
    reml_record_t* invalid_nul_payload = (reml_record_t*)reml_ctor_payload_Err(invalid_nul);
    reml_string_t invalid_nul_snapshot = reml_unbox_string(invalid_nul_payload->values[2]);
    assert(invalid_nul_snapshot.length == 3);
    assert(memcmp(invalid_nul_snapshot.data, nul_chars, 3) == 0);
    nul_chars[0] = 'z';
    assert(reml_unbox_string(invalid_nul_payload->values[2]).data[0] == 'a');
    dec_ref(invalid_nul);

    void* empty_join = reml_std_path_join_paths_str(NULL, posix);
    assert_path_error(empty_join, 0, "join_paths requires at least one segment");
    dec_ref(empty_join);

    void* invalid_sandbox = reml_std_path_sandbox_path(NULL, root);
    assert_security_error(invalid_sandbox, 0, "invalid_input");
    dec_ref(invalid_sandbox);

    void* traversal = reml_box_string(text("../secret"));
    void* traversal_result = reml_std_path_sandbox_path(traversal, root);
    assert_security_error(traversal_result, 1, "traversal_detected");
    void* traversal_resolve = reml_std_path_resolve_under(root, traversal);
    assert_security_error(traversal_resolve, 1, "traversal_detected");

    void* relative_root = reml_box_string(text("tmp/work"));
    void* relative_root_result = reml_std_path_sandbox_path(child, relative_root);
    assert_security_error(relative_root_result, 0, "invalid_sandbox_root");
    assert_security_error_path(relative_root_result, "tmp/work");

    void* traversal_root = reml_box_string(text("/tmp/../work"));
    void* traversal_root_result = reml_std_path_sandbox_path(child, traversal_root);
    assert_security_error(traversal_root_result, 0, "traversal_detected");
    assert_security_error_path(traversal_root_result, "/tmp/../work");

    void* outside = reml_box_string(text("/tmp/other/file.txt"));
    void* outside_result = reml_std_path_sandbox_path(outside, root);
    assert_security_error(outside_result, 1, "outside_allowed_root");
    void* absolute_child_result = reml_std_path_resolve_under(root, outside);
    assert_security_error(absolute_child_result, 1, "relative_path_denied");

    void* filesystem_root = reml_box_string(text("/"));
    void* root_child_result = reml_std_path_sandbox_path(child, filesystem_root);
    assert(reml_is_ctor_Ok(root_child_result));
    assert_string_equals(reml_ctor_payload_Ok(root_child_result), expected_root_child);

    dec_ref(root_child_result);
    dec_ref(filesystem_root);
    dec_ref(outside_result);
    dec_ref(absolute_child_result);
    dec_ref(outside);
    dec_ref(relative_root_result);
    dec_ref(relative_root);
    dec_ref(traversal_root_result);
    dec_ref(traversal_root);
    dec_ref(traversal_result);
    dec_ref(traversal_resolve);
    dec_ref(traversal);
    dec_ref(child);
    dec_ref(root);

    dec_ref(windows_normalized);
    dec_ref(joined);
    dec_ref(segment_array);
    for (size_t index = 0; index < 3; index++) {
        dec_ref(segments[index]);
    }
    dec_ref(normalized);
    dec_ref(compatibility_normalized);
    dec_ref(canonical_normalized);
    dec_ref(windows);
    dec_ref(posix);

    dec_ref(owned_path);
    dec_ref(parsed_path);
    dec_ref(path_value);
#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before
           == reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
