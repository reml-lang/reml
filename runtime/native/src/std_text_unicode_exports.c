#include "../include/reml_runtime.h"
#include "../include/reml_platform.h"
#ifdef REML_PLATFORM_WINDOWS
#include <windows.h>
#else
#include <dlfcn.h>
#endif
#include <string.h>

#if defined(__GNUC__) || defined(__clang__)
#define REML_WEAK __attribute__((weak))
#else
#define REML_WEAK
#endif

/*
 * std.text.unicode native export bridge.
 *
 * This file provides the minimal entry points for eq_bytes, eq_codepoint, and
 * the to_casefold fallback of the std.text Unicode facade. text/mod.rs and unicode.rs
 * implement the full behavior. This change aligns the file path with the canonical
 * namespace while keeping the public ABI and current module boundaries.
 */

typedef reml_string_t (*reml_unicode_casefold_fn)(reml_string_t value);

static void* resolve_runtime_symbol(const char* name) {
#ifdef REML_PLATFORM_WINDOWS
    HMODULE module = NULL;
    if (GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS |
                GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            (LPCWSTR)(const void*)&resolve_runtime_symbol,
            &module
        ) && module != NULL) {
        FARPROC symbol = GetProcAddress(module, name);
        if (symbol != NULL) {
            return (void*)symbol;
        }
    }
    module = GetModuleHandleW(NULL);
    return module == NULL ? NULL : (void*)GetProcAddress(module, name);
#else
    return dlsym(RTLD_DEFAULT, name);
#endif
}

static reml_unicode_casefold_fn resolve_rust_casefold(void) {
    static int initialized = 0;
    static reml_unicode_casefold_fn callback = NULL;
    if (!initialized) {
        callback = (reml_unicode_casefold_fn)resolve_runtime_symbol(
            "reml_runtime_unicode_to_casefold"
        );
        initialized = 1;
    }
    return callback;
}

static reml_string_t make_owned_string(const char* bytes, int64_t length) {
    if (bytes == NULL || length <= 0) {
        reml_string_t empty = {NULL, 0};
        return empty;
    }
    char* buffer = (char*)mem_alloc((size_t)length + 1U);
    memcpy(buffer, bytes, (size_t)length);
    buffer[length] = '\0';
    reml_string_register_owned_data(buffer);
    reml_string_t value = {buffer, length};
    return value;
}

REML_WEAK bool Unicode_u002Eeq_bytes(reml_string_t left, reml_string_t right) {
    return string_eq(&left, &right) != 0;
}

REML_WEAK bool Unicode_u002Eeq_codepoint(reml_string_t left, reml_string_t right) {
    return string_eq(&left, &right) != 0;
}

REML_WEAK reml_string_t Unicode_u002Eto_casefold(reml_string_t value) {
    reml_unicode_casefold_fn rust_casefold = resolve_rust_casefold();
    if (rust_casefold != NULL) {
        return rust_casefold(value);
    }

    // Fallback for configurations without the Rust ABI.
    if (value.data == NULL || value.length <= 0) {
        return value;
    }

    size_t in_len = (size_t)value.length;
    size_t out_cap = in_len * 2U + 1U;
    char* out = (char*)mem_alloc(out_cap);
    size_t i = 0U;
    size_t j = 0U;
    while (i < in_len) {
        unsigned char b0 = (unsigned char)value.data[i];
        if (i + 1U < in_len && b0 == 0xC3 && (unsigned char)value.data[i + 1U] == 0x9F) {
            out[j++] = 's';
            out[j++] = 's';
            i += 2U;
            continue;
        }
        if (i + 2U < in_len && b0 == 0xE1 && (unsigned char)value.data[i + 1U] == 0xBA
            && (unsigned char)value.data[i + 2U] == 0x9E) {
            out[j++] = 's';
            out[j++] = 's';
            i += 3U;
            continue;
        }
        if (b0 >= 'A' && b0 <= 'Z') {
            out[j++] = (char)(b0 + 32U);
            i += 1U;
            continue;
        }
        out[j++] = (char)b0;
        i += 1U;
    }
    out[j] = '\0';
    if (j == in_len && memcmp(out, value.data, in_len) == 0) {
        return value;
    }
    return make_owned_string(out, (int64_t)j);
}

REML_WEAK bool reml_std_text_unicode_eq_bytes(reml_string_t left, reml_string_t right) {
    return Unicode_u002Eeq_bytes(left, right);
}

REML_WEAK bool reml_std_text_unicode_eq_codepoint(reml_string_t left, reml_string_t right) {
    return Unicode_u002Eeq_codepoint(left, right);
}

REML_WEAK reml_string_t reml_std_text_unicode_to_casefold(reml_string_t value) {
    return Unicode_u002Eto_casefold(value);
}
