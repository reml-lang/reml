#include "../include/reml_runtime.h"
#include <stdbool.h>
#include <ctype.h>
#include <stdlib.h>
#include <string.h>
#if defined(_WIN32)
#include <io.h>
#else
#include <sys/stat.h>
#include <unistd.h>
#endif

// Minimal native string and sandbox helpers for the current std.path bridge.
// The Rust implementation in runtime/src/path/mod.rs also defines the full behavior.
// The Wave 2 follow-up retained the existing
// generated and runtime symbols
// and the public header symbols. This change aligns the bridge's file name and path
// with the current std.* naming.

#if defined(__GNUC__) || defined(__clang__)
#define REML_WEAK __attribute__((weak))
#else
#define REML_WEAK
#endif

static bool reml_path_text_is_invalid(reml_string_t text) {
    if (text.length <= 0 || text.data == NULL) {
        return true;
    }
    return memchr(text.data, '\0', (size_t)text.length) != NULL;
}

static reml_string_t reml_static_string(const char* value) {
    if (value == NULL) {
        reml_string_t empty = {NULL, 0};
        return empty;
    }
    reml_string_t text = {(char*)value, (int64_t)strlen(value)};
    return text;
}

enum reml_path_style {
    REML_PATH_STYLE_NATIVE = 0,
    REML_PATH_STYLE_POSIX = 1,
    REML_PATH_STYLE_WINDOWS = 2,
};

static enum reml_path_style reml_path_decode_style(void* style) {
    if (style == NULL || reml_is_ctor_tag(style, 0)) {
#if defined(_WIN32)
        return REML_PATH_STYLE_WINDOWS;
#else
        return REML_PATH_STYLE_POSIX;
#endif
    }
    if (reml_is_ctor_tag(style, 1)) {
        return REML_PATH_STYLE_POSIX;
    }
    if (reml_is_ctor_tag(style, 2)) {
        return REML_PATH_STYLE_WINDOWS;
    }
    return REML_PATH_STYLE_NATIVE;
}

static enum reml_path_style reml_path_value_style(void* value) {
    switch (REML_GET_HEADER(value)->type_tag & REML_TYPE_TAG_MASK) {
        case REML_TAG_PATH_POSIX: return REML_PATH_STYLE_POSIX;
        case REML_TAG_PATH_WINDOWS: return REML_PATH_STYLE_WINDOWS;
        default: return reml_path_decode_style(NULL);
    }
}

uint32_t reml_path_effective_style(void* value) {
    return reml_get_type_tag(value) == REML_TAG_STRING
        ? (uint32_t)reml_path_value_style(value) : 0;
}

bool reml_path_equals(void* left, void* right) {
    if (reml_get_type_tag(left) != REML_TAG_STRING || reml_get_type_tag(right) != REML_TAG_STRING
        || reml_path_value_style(left) != reml_path_value_style(right)) {
        return false;
    }
    reml_string_t left_text = reml_unbox_string(left);
    reml_string_t right_text = reml_unbox_string(right);
    return string_eq(&left_text, &right_text) != 0;
}

static char reml_path_separator(enum reml_path_style style) {
    return style == REML_PATH_STYLE_WINDOWS ? '\\' : '/';
}

static bool reml_path_style_separator(char value, enum reml_path_style style) {
    return value == '/' || (style == REML_PATH_STYLE_WINDOWS && value == '\\');
}

static bool reml_path_has_drive(reml_string_t value, enum reml_path_style style) {
    if (style != REML_PATH_STYLE_WINDOWS || value.length < 2 || value.data[1] != ':') {
        return false;
    }
    char drive = value.data[0];
    return (drive >= 'A' && drive <= 'Z') || (drive >= 'a' && drive <= 'z');
}

static bool reml_path_style_absolute(reml_string_t value, enum reml_path_style style) {
    if (value.data == NULL || value.length == 0) {
        return false;
    }
    if (style == REML_PATH_STYLE_POSIX) {
        return value.data[0] == '/';
    }
    if (reml_path_style_separator(value.data[0], style)) {
        return true;
    }
    return value.length >= 3 && reml_path_has_drive(value, style)
        && reml_path_style_separator(value.data[2], style);
}

// Returns the end of the root or drive prefix, or -1 for an incomplete UNC root.
static int64_t reml_path_root_length(reml_string_t text, enum reml_path_style style) {
    if (reml_path_has_drive(text, style)) {
        return reml_path_style_absolute(text, style) ? 3 : 2;
    }
    if (text.length == 0 || !reml_path_style_separator(text.data[0], style)) {
        return 0;
    }
    if (style != REML_PATH_STYLE_WINDOWS || text.length < 2
        || !reml_path_style_separator(text.data[1], style)) {
        return 1;
    }
    int64_t cursor = 2;
    for (int part = 0; part < 2; part++) {
        while (cursor < text.length && reml_path_style_separator(text.data[cursor], style)) {
            cursor += 1;
        }
        int64_t start = cursor;
        while (cursor < text.length && !reml_path_style_separator(text.data[cursor], style)) {
            cursor += 1;
        }
        if (cursor == start) return -1;
    }
    return cursor;
}

static bool reml_path_has_parent_component(reml_string_t value, enum reml_path_style style) {
    // A drive prefix can immediately precede a relative parent component.
    int64_t index = reml_path_has_drive(value, style) ? 2 : 0;
    while (index < value.length) {
        while (index < value.length && reml_path_style_separator(value.data[index], style)) {
            index += 1;
        }
        int64_t start = index;
        while (index < value.length && !reml_path_style_separator(value.data[index], style)) {
            index += 1;
        }
        if (index - start == 2 && value.data[start] == '.' && value.data[start + 1] == '.') {
            return true;
        }
    }
    return false;
}

static void* reml_path_error(int32_t kind_tag, const char* message, reml_string_t input) {
    void* kind = reml_adt_new(kind_tag, NULL);
    void* message_value = reml_box_string(reml_static_string(message));
    void* path_value = NULL;
    if (input.data != NULL && input.length > 0) {
        char* owned = (char*)mem_alloc((size_t)input.length + 1);
        memcpy(owned, input.data, (size_t)input.length);
        owned[input.length] = '\0';
        reml_string_register_owned_data(owned);
        path_value = reml_box_string((reml_string_t){owned, input.length});
    }
    void* fields[3] = {kind, message_value, path_value};
    void* payload = reml_record_from(3, fields);
    dec_ref(kind);
    dec_ref(message_value);
    if (path_value != NULL) {
        dec_ref(path_value);
    }
    return reml_result_err_payload(payload);
}

static char* reml_path_normalize_style(
    reml_string_t value,
    enum reml_path_style style,
    int64_t* output_length
) {
    char* input = (char*)malloc((size_t)value.length + 1);
    char** components = (char**)calloc((size_t)value.length + 1, sizeof(char*));
    int64_t* lengths = (int64_t*)calloc((size_t)value.length + 1, sizeof(int64_t));
    char* output = (char*)malloc((size_t)value.length + 4);
    if (input == NULL || components == NULL || lengths == NULL || output == NULL) {
        free(input);
        free(components);
        free(lengths);
        free(output);
        panic("path normalization allocation failed");
    }
    memcpy(input, value.data, (size_t)value.length);
    input[value.length] = '\0';

    bool absolute = reml_path_style_absolute(value, style);
    int64_t cursor = 0;
    int64_t root_floor = 0;
    int64_t written = 0;
    if (reml_path_has_drive(value, style)) {
        output[written++] = (char)toupper((unsigned char)value.data[0]);
        output[written++] = ':';
        cursor = 2;
        if (absolute) {
            output[written++] = '\\';
        }
    } else if (style == REML_PATH_STYLE_WINDOWS && value.length >= 2
               && reml_path_style_separator(value.data[0], style)
               && reml_path_style_separator(value.data[1], style)) {
        output[written++] = '\\';
        output[written++] = '\\';
        cursor = 2;
        root_floor = 2;
    } else if (absolute) {
        output[written++] = style == REML_PATH_STYLE_WINDOWS ? '\\' : '/';
    }

    int64_t count = 0;
    while (cursor < value.length) {
        while (cursor < value.length && reml_path_style_separator(input[cursor], style)) {
            cursor += 1;
        }
        int64_t start = cursor;
        while (cursor < value.length && !reml_path_style_separator(input[cursor], style)) {
            cursor += 1;
        }
        int64_t length = cursor - start;
        if (length == 0) {
            continue;
        }
        if (count >= root_floor && length == 1 && input[start] == '.') {
            continue;
        }
        if (count >= root_floor && length == 2 && input[start] == '.' && input[start + 1] == '.') {
            if (count > root_floor
                && !(lengths[count - 1] == 2 && components[count - 1][0] == '.'
                     && components[count - 1][1] == '.')) {
                count -= 1;
            } else if (!absolute) {
                components[count] = input + start;
                lengths[count++] = length;
            }
            continue;
        }
        components[count] = input + start;
        lengths[count++] = length;
    }
    if (style == REML_PATH_STYLE_WINDOWS && root_floor == 2 && count < 2) {
        free(input);
        free(components);
        free(lengths);
        free(output);
        return NULL;
    }
    if (written == 0 && count > 0
        && reml_path_has_drive((reml_string_t){components[0], lengths[0]}, style)) {
        output[written++] = '.';
        output[written++] = '\\';
    }
    for (int64_t index = 0; index < count; index++) {
        if (index > 0) {
            output[written++] = reml_path_separator(style);
        }
        memcpy(output + written, components[index], (size_t)lengths[index]);
        written += lengths[index];
    }
    if (written == 0) {
        output[written++] = '.';
    }
    output[written] = '\0';
    *output_length = written;
    free(input);
    free(components);
    free(lengths);
    return output;
}

static bool reml_path_is_within_root(
    const char* target,
    int64_t target_length,
    const char* root,
    int64_t root_length,
    enum reml_path_style style
) {
    if (target_length < root_length || memcmp(target, root, (size_t)root_length) != 0) {
        return false;
    }
    if (target_length == root_length || (root_length == 1 && root[0] == reml_path_separator(style))) {
        return true;
    }
    char separator = reml_path_separator(style);
    return root[root_length - 1] == separator || target[root_length] == separator;
}

static void* reml_path_security_error(
    int32_t kind_tag,
    const char* message,
    void* path_value,
    const char* reason
) {
    void* kind = reml_adt_new(kind_tag, NULL);
    void* message_value = reml_box_string(reml_static_string(message));
    void* reason_value = reml_box_string(reml_static_string(reason));
    void* fields[4] = {kind, message_value, path_value, reason_value};
    void* payload = reml_record_from(4, fields);
    dec_ref(kind);
    dec_ref(message_value);
    dec_ref(reason_value);
    return reml_result_err_payload(payload);
}

static void* reml_path_owned_ok(const char* value, int64_t length) {
    char* owned = (char*)mem_alloc((size_t)length + 1);
    memcpy(owned, value, (size_t)length);
    owned[length] = '\0';
    reml_string_register_owned_data(owned);
    return reml_result_ok_payload(reml_box_string((reml_string_t){owned, length}));
}

static reml_string_t reml_path_owned_string(reml_string_t value) {
    char* owned = (char*)mem_alloc((size_t)value.length + 1);
    if (value.length > 0) {
        memcpy(owned, value.data, (size_t)value.length);
    }
    owned[value.length] = '\0';
    reml_string_register_owned_data(owned);
    return (reml_string_t){owned, value.length};
}

static void* reml_path_owned_value(reml_string_t value) {
    return reml_box_string(reml_path_owned_string(value));
}

static void* reml_path_box(reml_string_t text, enum reml_path_style style) {
    void* value = reml_box_string(text);
    reml_set_type_tag(value, style == REML_PATH_STYLE_WINDOWS
        ? REML_TAG_PATH_WINDOWS : REML_TAG_PATH_POSIX);
    return value;
}

void* reml_path_box_native(reml_string_t text) {
    return reml_path_box(text, reml_path_decode_style(NULL));
}

static void* reml_path_parse_style(reml_string_t text, enum reml_path_style style) {
    if (reml_path_text_is_invalid(text)) {
        int32_t kind = text.length <= 0 || text.data == NULL ? 0 : 1;
        return reml_path_error(kind, kind == 0 ? "path must not be empty" : "path contains NUL", text);
    }
    if (style == REML_PATH_STYLE_NATIVE) {
        return reml_path_error(4, "unsupported path style", text);
    }
    if (reml_path_root_length(text, style) < 0) {
        return reml_path_error(2, "UNC path is missing server/share", text);
    }
    return reml_result_ok_payload(reml_path_box(reml_path_owned_string(text), style));
}

REML_WEAK void* path(reml_string_t text) {
    return reml_path_parse_style(text, reml_path_decode_style(NULL));
}

REML_WEAK void* Path_u002Epath(reml_string_t text) {
    return path(text);
}

REML_WEAK void* Path_u002Efrom_string(reml_string_t text) {
    return reml_path_box_native(reml_path_owned_string(text));
}

REML_WEAK void* Path_u002Enormalize_path_str(reml_string_t text, void* style) {
    if (reml_path_text_is_invalid(text)) {
        int32_t kind = text.length <= 0 || text.data == NULL ? 0 : 1;
        return reml_path_error(kind, kind == 0 ? "path must not be empty" : "path contains NUL", text);
    }
    int64_t length = 0;
    char* normalized = reml_path_normalize_style(text, reml_path_decode_style(style), &length);
    if (normalized == NULL) {
        return reml_path_error(2, "UNC path is missing server/share", text);
    }
    void* result = reml_path_owned_ok(normalized, length);
    free(normalized);
    return result;
}

REML_WEAK void* Path_u002Ejoin_paths_str(void* parts, void* style) {
    enum reml_path_style decoded = reml_path_decode_style(style);
    char separator = decoded == REML_PATH_STYLE_WINDOWS ? '\\' : '/';
    size_t capacity = 1;
    int64_t count = 0;
    if (parts != NULL && reml_get_type_tag(parts) == REML_TAG_ARRAY) {
        reml_array_t* array = (reml_array_t*)parts;
        count = array->len;
        for (int64_t index = 0; index < count; index++) {
            if (array->items[index] == NULL || reml_get_type_tag(array->items[index]) != REML_TAG_STRING) {
                return reml_path_error(2, "path segment must be Str", (reml_string_t){NULL, 0});
            }
            capacity += (size_t)reml_unbox_string(array->items[index]).length + 1;
        }
    } else if (parts != NULL && reml_get_type_tag(parts) == REML_TAG_LIST) {
        for (reml_list_node_t* node = (reml_list_node_t*)parts; node != NULL; node = node->tail) {
            if (node->head == NULL || reml_get_type_tag(node->head) != REML_TAG_STRING) {
                return reml_path_error(2, "path segment must be Str", (reml_string_t){NULL, 0});
            }
            capacity += (size_t)reml_unbox_string(node->head).length + 1;
            count += 1;
        }
    } else {
        return reml_path_error(0, "join_paths requires at least one segment", (reml_string_t){NULL, 0});
    }
    if (count == 0) {
        return reml_path_error(0, "join_paths requires at least one segment", (reml_string_t){NULL, 0});
    }
    char* joined = (char*)malloc(capacity);
    if (joined == NULL) {
        panic("path join allocation failed");
    }
    int64_t written = 0;
#define REML_APPEND_PATH_PART(part_value) do { \
        reml_string_t part = reml_unbox_string(part_value); \
        if (part.length == 0) break; \
        if (memchr(part.data, '\0', (size_t)part.length) != NULL) { \
            free(joined); \
            return reml_path_error(1, "path contains NUL", part); \
        } \
        if (reml_path_style_absolute(part, decoded)) written = 0; \
        if (written > 0 && !reml_path_style_separator(joined[written - 1], decoded)) \
            joined[written++] = separator; \
        int64_t start = 0; \
        while (start < part.length && written > 0 \
               && reml_path_style_separator(part.data[start], decoded)) start += 1; \
        memcpy(joined + written, part.data + start, (size_t)(part.length - start)); \
        written += part.length - start; \
    } while (0)
    if (reml_get_type_tag(parts) == REML_TAG_ARRAY) {
        reml_array_t* array = (reml_array_t*)parts;
        for (int64_t index = 0; index < array->len; index++) {
            REML_APPEND_PATH_PART(array->items[index]);
        }
    } else {
        for (reml_list_node_t* node = (reml_list_node_t*)parts; node != NULL; node = node->tail) {
            REML_APPEND_PATH_PART(node->head);
        }
    }
#undef REML_APPEND_PATH_PART
    if (written == 0) {
        free(joined);
        return reml_path_error(0, "join_paths requires at least one non-empty segment", (reml_string_t){NULL, 0});
    }
    reml_string_t joined_text = {joined, written};
    int64_t normalized_length = 0;
    char* normalized = reml_path_normalize_style(joined_text, decoded, &normalized_length);
    if (normalized == NULL) {
        void* error = reml_path_error(2, "UNC path is missing server/share", joined_text);
        free(joined);
        return error;
    }
    free(joined);
    void* result = reml_path_owned_ok(normalized, normalized_length);
    free(normalized);
    return result;
}

REML_WEAK bool Path_u002Eis_absolute_str(reml_string_t text, void* style) {
    return reml_path_style_absolute(text, reml_path_decode_style(style));
}

REML_WEAK void* Path_u002Esandbox_path(void* path_value, void* root) {
    if (path_value == NULL || root == NULL
        || reml_get_type_tag(path_value) != REML_TAG_STRING
        || reml_get_type_tag(root) != REML_TAG_STRING) {
        return reml_path_security_error(
            0, "sandbox path and root must be PathBuf values", path_value, "invalid_input"
        );
    }
    enum reml_path_style style = reml_path_value_style(root);
    if (reml_path_value_style(path_value) != style) {
        return reml_path_security_error(
            0, "path styles must match", path_value, "style_mismatch"
        );
    }
    reml_string_t path_text = reml_unbox_string(path_value);
    reml_string_t root_text = reml_unbox_string(root);
    if (reml_path_text_is_invalid(path_text) || reml_path_text_is_invalid(root_text)) {
        return reml_path_security_error(
            0, "sandbox path and root must be non-empty and contain no NUL", path_value,
            "invalid_input"
        );
    }
    if (!reml_path_style_absolute(root_text, style)
        || reml_path_root_length(root_text, style) < 0) {
        return reml_path_security_error(
            0, "sandbox root must be absolute", root,
            "invalid_sandbox_root"
        );
    }
    if (reml_path_has_parent_component(root_text, style)) {
        return reml_path_security_error(
            0, "sandbox root must contain no parent components", root,
            "traversal_detected"
        );
    }
    if (reml_path_has_parent_component(path_text, style)) {
        return reml_path_security_error(
            1, "path contains a parent component", path_value, "traversal_detected"
        );
    }

    if (reml_path_root_length(path_text, style) < 0
        || (reml_path_has_drive(path_text, style)
            && !reml_path_style_absolute(path_text, style))) {
        return reml_path_security_error(
            0, "sandbox path has an invalid root", path_value, "invalid_input"
        );
    }
    int64_t root_length = 0;
    int64_t path_length = 0;
    char* normalized_root = reml_path_normalize_style(root_text, style, &root_length);
    char* normalized_path = reml_path_normalize_style(path_text, style, &path_length);
    char* resolved = normalized_path;
    int64_t resolved_length = path_length;
    if (!reml_path_style_absolute(path_text, style)) {
        bool dot = path_length == 1 && normalized_path[0] == '.';
        bool root_has_separator = root_length > 0 && normalized_root[root_length - 1] == reml_path_separator(style);
        int64_t separator_length = root_has_separator ? 0 : 1;
        resolved_length = root_length + (dot ? 0 : separator_length + path_length);
        resolved = (char*)malloc((size_t)resolved_length + 1);
        if (resolved == NULL) {
            free(normalized_path);
            free(normalized_root);
            panic("sandbox path allocation failed");
        }
        memcpy(resolved, normalized_root, (size_t)root_length);
        if (!dot) {
            if (!root_has_separator) {
                resolved[root_length] = reml_path_separator(style);
            }
            memcpy(
                resolved + root_length + separator_length,
                normalized_path,
                (size_t)path_length
            );
        }
        resolved[resolved_length] = '\0';
        free(normalized_path);
    }

    if (!reml_path_is_within_root(
            resolved, resolved_length, normalized_root, root_length, style)) {
        free(resolved);
        free(normalized_root);
        return reml_path_security_error(
            1, "resolved path is outside the sandbox root", path_value, "outside_allowed_root"
        );
    }
    void* result = reml_result_ok_payload(reml_path_box(
        reml_path_owned_string((reml_string_t){resolved, resolved_length}), style));
    free(resolved);
    free(normalized_root);
    return result;
}

REML_WEAK void* reml_std_path_path(reml_string_t text) { return Path_u002Epath(text); }

REML_WEAK void* reml_std_path_from_string(reml_string_t text) { return Path_u002Efrom_string(text); }

REML_WEAK void* reml_std_path_native(void) { return reml_adt_new(0, NULL); }

REML_WEAK void* reml_std_path_posix(void) { return reml_adt_new(1, NULL); }

REML_WEAK void* reml_std_path_windows(void) { return reml_adt_new(2, NULL); }

REML_WEAK void* reml_std_path_parse(reml_string_t text) { return Path_u002Epath(text); }

REML_WEAK void* reml_std_path_parse_with_style(reml_string_t text, void* style) {
    return reml_path_parse_style(text, reml_path_decode_style(style));
}

REML_WEAK void* reml_std_path_path_with_style(reml_string_t text, void* style) {
    return reml_path_parse_style(text, reml_path_decode_style(style));
}

REML_WEAK void* reml_std_path_normalize_path_str(reml_string_t text, void* style) {
    return Path_u002Enormalize_path_str(text, style);
}

REML_WEAK void* reml_std_path_join_paths_str(void* parts, void* style) {
    return Path_u002Ejoin_paths_str(parts, style);
}

REML_WEAK bool reml_std_path_is_absolute_str(reml_string_t text, void* style) {
    return Path_u002Eis_absolute_str(text, style);
}

REML_WEAK bool reml_std_path_is_absolute(void* path_value) {
    if (path_value == NULL || reml_get_type_tag(path_value) != REML_TAG_STRING) {
        return false;
    }
    return reml_path_style_absolute(
        reml_unbox_string(path_value),
        reml_path_value_style(path_value)
    );
}

REML_WEAK void* reml_std_path_normalize_lexically(void* path_value) {
    if (path_value == NULL || reml_get_type_tag(path_value) != REML_TAG_STRING) {
        return reml_path_error(2, "normalize_lexically requires Path", (reml_string_t){NULL, 0});
    }
    reml_string_t text = reml_unbox_string(path_value);
    enum reml_path_style style = reml_path_value_style(path_value);
    if (reml_path_text_is_invalid(text)) {
        int32_t kind = text.length <= 0 || text.data == NULL ? 0 : 1;
        return reml_path_error(kind, kind == 0 ? "path must not be empty" : "path contains NUL", text);
    }
    int64_t length = 0;
    char* normalized = reml_path_normalize_style(text, style, &length);
    if (normalized == NULL) {
        return reml_path_error(2, "UNC path is missing server/share", text);
    }
    void* result = reml_result_ok_payload(reml_path_box(
        reml_path_owned_string((reml_string_t){normalized, length}), style));
    free(normalized);
    return result;
}

static bool reml_path_value_text(void* path_value, reml_string_t* text) {
    if (path_value == NULL || reml_get_type_tag(path_value) != REML_TAG_STRING) {
        return false;
    }
    *text = reml_unbox_string(path_value);
    return text->length >= 0 && (text->length == 0 || text->data != NULL);
}

static char* reml_path_copy_c_string(reml_string_t text) {
    if (text.length <= 0 || text.data == NULL
        || memchr(text.data, '\0', (size_t)text.length) != NULL) {
        return NULL;
    }
    char* value = (char*)malloc((size_t)text.length + 1U);
    if (value == NULL) {
        panic("path filesystem query allocation failed");
    }
    memcpy(value, text.data, (size_t)text.length);
    value[text.length] = '\0';
    return value;
}

REML_WEAK reml_string_t reml_std_path_to_string(void* path_value) {
    reml_string_t text = {NULL, 0};
    if (!reml_path_value_text(path_value, &text)) {
        panic("std.path.to_string requires Path");
    }
    return reml_path_owned_string(text);
}

REML_WEAK bool reml_std_path_exists(void* path_value) {
    reml_string_t text = {NULL, 0};
    if (!reml_path_value_text(path_value, &text) || !reml_path_has_native_style(path_value)) {
        return false;
    }
    char* path = reml_path_copy_c_string(text);
    if (path == NULL) {
        return false;
    }
#if defined(_WIN32)
    bool exists = _access(path, 0) == 0;
#else
    bool exists = access(path, F_OK) == 0;
#endif
    free(path);
    return exists;
}

REML_WEAK void* reml_std_path_is_safe_symlink(void* path_value) {
    reml_string_t text = {NULL, 0};
    if (!reml_path_value_text(path_value, &text)) {
        return reml_path_security_error(
            0, "is_safe_symlink requires PathBuf", path_value, "invalid_input"
        );
    }
    if (!reml_path_has_native_style(path_value)) {
        return reml_path_security_error(
            0, "path style does not match the host", path_value, "style_mismatch"
        );
    }
    char* path = reml_path_copy_c_string(text);
    if (path == NULL) {
        return reml_path_security_error(
            0, "is_safe_symlink requires a non-empty path without NUL",
            path_value,
            "invalid_input"
        );
    }
#if defined(_WIN32)
    free(path);
    return reml_path_security_error(
        3,
        "symlink inspection is unavailable on this native provider",
        path_value,
        "capability_denied"
    );
#else
    struct stat metadata;
    if (lstat(path, &metadata) != 0) {
        free(path);
        return reml_path_security_error(
            4, "failed to inspect symlink metadata", path_value, "io_error"
        );
    }
    if (!S_ISLNK(metadata.st_mode)) {
        free(path);
        return reml_result_ok_payload(reml_box_bool(false));
    }

    size_t capacity = metadata.st_size > 0 ? (size_t)metadata.st_size + 1U : 256U;
    char* target = NULL;
    ssize_t length = -1;
    while (true) {
        target = (char*)malloc(capacity);
        if (target == NULL) {
            free(path);
            panic("symlink target allocation failed");
        }
        length = readlink(path, target, capacity);
        if (length < 0) {
            free(target);
            free(path);
            return reml_path_security_error(
                2, "failed to read symlink target", path_value, "symlink_inspection_failed"
            );
        }
        if ((size_t)length < capacity) {
            break;
        }
        free(target);
        target = NULL;
        capacity *= 2U;
    }
    free(path);
    reml_string_t target_text = {target, (int64_t)length};
    if (reml_path_style_absolute(target_text, REML_PATH_STYLE_POSIX)) {
        free(target);
        return reml_path_security_error(
            2, "symlink target is absolute", path_value, "symlink_absolute_target"
        );
    }
    if (reml_path_has_parent_component(target_text, REML_PATH_STYLE_POSIX)) {
        free(target);
        return reml_path_security_error(
            2, "symlink target traverses outside its parent", path_value, "symlink_traversal"
        );
    }
    free(target);
    return reml_result_ok_payload(reml_box_bool(true));
#endif
}

static void* reml_path_prepend_component(void* list, reml_string_t component) {
    void* value = reml_path_owned_value(component);
    void* next = reml_std_collections_list_push_front(list, value);
    dec_ref(value);
    dec_ref(list);
    return next;
}

REML_WEAK void* reml_std_path_components(void* path_value) {
    reml_string_t text;
    if (!reml_path_value_text(path_value, &text) || text.length == 0) return NULL;
    enum reml_path_style style = reml_path_value_style(path_value);
    int64_t root_length = reml_path_root_length(text, style);
    if (root_length < 0) return NULL;
    int64_t cursor = text.length;
    void* list = NULL;
    while (cursor > root_length) {
        int64_t end = cursor;
        while (end > root_length && reml_path_style_separator(text.data[end - 1], style)) end -= 1;
        if (end == root_length) break;
        int64_t start = end;
        while (start > root_length && !reml_path_style_separator(text.data[start - 1], style)) start -= 1;
        list = reml_path_prepend_component(
            list, (reml_string_t){text.data + start, end - start});
        cursor = start;
    }
    if (root_length > 0) {
        list = reml_path_prepend_component(
            list, (reml_string_t){text.data, root_length});
    }
    return list;
}

static bool reml_path_filename_span(
    reml_string_t text,
    enum reml_path_style style,
    int64_t* start,
    int64_t* length
) {
    int64_t root_length = reml_path_root_length(text, style);
    if (root_length < 0 || text.length <= root_length
        || reml_path_style_separator(text.data[text.length - 1], style)) return false;
    int64_t cursor = text.length;
    while (cursor > root_length && !reml_path_style_separator(text.data[cursor - 1], style)) cursor -= 1;
    *start = cursor;
    *length = text.length - cursor;
    return true;
}

REML_WEAK void* reml_std_path_filename(void* path_value) {
    reml_string_t text;
    int64_t start = 0;
    int64_t length = 0;
    if (!reml_path_value_text(path_value, &text)
        || !reml_path_filename_span(text, reml_path_value_style(path_value), &start, &length)) return NULL;
    return reml_path_owned_value((reml_string_t){text.data + start, length});
}

REML_WEAK void* reml_std_path_extension(void* path_value) {
    reml_string_t text;
    int64_t start = 0;
    int64_t length = 0;
    if (!reml_path_value_text(path_value, &text)
        || !reml_path_filename_span(text, reml_path_value_style(path_value), &start, &length)) return NULL;
    int64_t dot = start + length;
    while (dot > start && text.data[dot - 1] != '.') dot -= 1;
    if (dot == start || dot == start + 1 || dot == start + length) return NULL;
    return reml_path_owned_value(
        (reml_string_t){text.data + dot, start + length - dot});
}

REML_WEAK void* reml_std_path_parent(void* path_value) {
    reml_string_t text;
    if (!reml_path_value_text(path_value, &text) || text.length == 0) return NULL;
    enum reml_path_style style = reml_path_value_style(path_value);
    int64_t root_length = reml_path_root_length(text, style);
    if (root_length < 0) return NULL;
    int64_t end = text.length;
    while (end > root_length && reml_path_style_separator(text.data[end - 1], style)) end -= 1;
    if (end == root_length) return NULL;
    while (end > root_length && !reml_path_style_separator(text.data[end - 1], style)) end -= 1;
    while (end > root_length && reml_path_style_separator(text.data[end - 1], style)) end -= 1;
    if (end == 0) return NULL;
    return reml_path_box(reml_path_owned_string((reml_string_t){text.data, end}), style);
}

REML_WEAK void* reml_std_path_join(void* base_value, reml_string_t segment) {
    reml_string_t base = {NULL, 0};
    if (!reml_path_value_text(base_value, &base) || base.length == 0) {
        return reml_path_error(0, "join base must not be empty", base);
    }
    if (segment.length <= 0 || segment.data == NULL) {
        return reml_path_error(0, "join segment must not be empty", segment);
    }
    for (int64_t index = 0; index < segment.length; ++index) {
        if (segment.data[index] == '\0') {
            return reml_path_error(1, "join segment contains NUL", segment);
        }
    }
    enum reml_path_style style = reml_path_value_style(base_value);
    if (reml_path_style_absolute(segment, style) || reml_path_has_drive(segment, style)) {
        return reml_path_error(2, "join segment must be relative", segment);
    }
    bool separator = !reml_path_style_separator(base.data[base.length - 1], style)
        && !(base.length == 2 && reml_path_has_drive(base, style));
    int64_t length = base.length + (separator ? 1 : 0) + segment.length;
    char* joined = (char*)mem_alloc((size_t)length + 1U);
    memcpy(joined, base.data, (size_t)base.length);
    int64_t offset = base.length;
    if (separator) joined[offset++] = reml_path_separator(style);
    memcpy(joined + offset, segment.data, (size_t)segment.length);
    joined[length] = '\0';
    reml_string_register_owned_data(joined);
    void* result = reml_result_ok_payload(
        reml_path_box((reml_string_t){joined, length}, style));
    return result;
}

REML_WEAK void* reml_std_path_normalize(void* path_value) {
    if (path_value == NULL || reml_get_type_tag(path_value) != REML_TAG_STRING) {
        panic("std.path.normalize requires PathBuf");
    }
    reml_string_t text = reml_unbox_string(path_value);
    if (reml_path_text_is_invalid(text)) {
        panic("std.path.normalize received invalid PathBuf");
    }
    int64_t length = 0;
    enum reml_path_style style = reml_path_value_style(path_value);
    char* normalized = reml_path_normalize_style(text, style, &length);
    if (normalized == NULL) {
        panic("std.path.normalize failed for valid PathBuf");
    }
    void* result = reml_path_box(reml_path_owned_string((reml_string_t){normalized, length}), style);
    free(normalized);
    return result;
}

REML_WEAK void* reml_std_path_sandbox_path(void* path_value, void* root) {
    return Path_u002Esandbox_path(path_value, root);
}

REML_WEAK void* reml_std_path_validate_path(void* path_value, void* policy_value) {
    reml_string_t path_text = {NULL, 0};
    if (!reml_path_value_text(path_value, &path_text)
        || (path_text.length > 0
            && memchr(path_text.data, '\0', (size_t)path_text.length) != NULL)) {
        return reml_path_security_error(
            0, "validate_path requires a PathBuf without NUL", path_value, "invalid_input"
        );
    }
    enum reml_path_style style = reml_path_value_style(path_value);
    if (policy_value == NULL || reml_get_type_tag(policy_value) != REML_TAG_RECORD) {
        return reml_path_security_error(
            0, "validate_path requires SecurityPolicy", path_value, "invalid_input"
        );
    }
    reml_record_t* policy = (reml_record_t*)policy_value;
    if (policy->field_count != 3 || policy->values == NULL
        || policy->values[1] == NULL || policy->values[2] == NULL
        || reml_get_type_tag(policy->values[1]) != REML_TAG_BOOL
        || reml_get_type_tag(policy->values[2]) != REML_TAG_BOOL) {
        return reml_path_security_error(
            0, "SecurityPolicy has an invalid physical shape", path_value, "invalid_input"
        );
    }
    void* roots_value = policy->values[0];
    if (roots_value != NULL && reml_get_type_tag(roots_value) != REML_TAG_LIST) {
        return reml_path_security_error(
            0, "SecurityPolicy allowed_roots must be a List", path_value, "invalid_input"
        );
    }
    bool allow_relative = reml_unbox_bool(policy->values[1]);
    bool allow_symlinks = reml_unbox_bool(policy->values[2]);
    /* validate_path performs lexical checks. is_safe_symlink checks the actual symlink target. */
    (void)allow_symlinks;

    for (reml_list_node_t* node = (reml_list_node_t*)roots_value;
         node != NULL;
         node = node->tail) {
        reml_string_t root_text = {NULL, 0};
        if (reml_get_type_tag(node) != REML_TAG_LIST
            || !reml_path_value_text(node->head, &root_text)
            || root_text.length <= 0
            || memchr(root_text.data, '\0', (size_t)root_text.length) != NULL
            || !reml_path_style_absolute(root_text, style)
            || reml_path_root_length(root_text, style) < 0
            || reml_path_has_parent_component(root_text, style)) {
            return reml_path_security_error(
                0,
                "allowed roots must be non-empty absolute paths without parent components",
                node->head,
                "invalid_allowed_root"
            );
        }
        if (reml_path_value_style(node->head) != style) {
            return reml_path_security_error(
                0, "path styles must match", node->head, "style_mismatch"
            );
        }
    }
    if (reml_path_has_parent_component(path_text, style)) {
        return reml_path_security_error(
            1, "path contains traversal components", path_value, "traversal_detected"
        );
    }

    if (reml_path_root_length(path_text, style) < 0) {
        return reml_path_security_error(0, "path has an invalid root", path_value, "invalid_input");
    }
    if (path_text.length == 0) path_text = reml_static_string(".");
    int64_t normalized_length = 0;
    char* normalized = reml_path_normalize_style(path_text, style, &normalized_length);
    bool absolute = reml_path_style_absolute(
        (reml_string_t){normalized, normalized_length}, style
    );
    if (!allow_relative && !absolute) {
        free(normalized);
        return reml_path_security_error(
            0,
            "relative paths are not permitted by the active security policy",
            path_value,
            "relative_path_denied"
        );
    }
    if (roots_value != NULL && !absolute) {
        free(normalized);
        return reml_path_security_error(
            1,
            "policy enforces absolute paths within allowed roots",
            path_value,
            "relative_path_denied"
        );
    }
    if (roots_value != NULL) {
        bool found = false;
        for (reml_list_node_t* node = (reml_list_node_t*)roots_value;
             node != NULL && !found;
             node = node->tail) {
            reml_string_t root_text = reml_unbox_string(node->head);
            int64_t root_length = 0;
            char* root = reml_path_normalize_style(root_text, style, &root_length);
            found = reml_path_is_within_root(
                normalized, normalized_length, root, root_length, style
            );
            free(root);
        }
        if (!found) {
            free(normalized);
            return reml_path_security_error(
                1, "path is outside of the allowed roots", path_value, "outside_allowed_root"
            );
        }
    }

    void* result = reml_result_ok_payload(reml_path_box(
        reml_path_owned_string((reml_string_t){normalized, normalized_length}), style));
    free(normalized);
    return result;
}

REML_WEAK void* reml_std_path_resolve_under(void* root, void* child) {
    reml_string_t root_text = {NULL, 0};
    reml_string_t child_text = {NULL, 0};
    if (!reml_path_value_text(root, &root_text)
        || !reml_path_value_text(child, &child_text)) {
        return reml_path_security_error(
            0, "resolve_under requires Path root and child", child, "invalid_input"
        );
    }
    enum reml_path_style style = reml_path_value_style(root);
    if (reml_path_value_style(child) != style) {
        return reml_path_security_error(
            0, "path styles must match", child, "style_mismatch"
        );
    }
    if (reml_path_style_absolute(child_text, style) || reml_path_has_drive(child_text, style)) {
        return reml_path_security_error(
            1, "resolve_under child must be relative", child, "relative_path_denied"
        );
    }
    return Path_u002Esandbox_path(child, root);
}

REML_WEAK void* reml_std_path_resolve_under_lexically(void* root, void* child) {
    return reml_std_path_resolve_under(root, child);
}
