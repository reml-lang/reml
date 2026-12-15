/**
 * @file std_interop_platform_exports.c
 * @brief High-level native ABI for `std.interop.ffi` and `std.interop.resource`.
 */

#include "../include/reml_runtime.h"

#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#if defined(_WIN32)
#include "../include/reml_os.h"
#include "../include/reml_windows_compat.h"
#else
#include <dlfcn.h>
#include <pthread.h>
#endif

enum {
    REML_FFI_ERROR_LIBRARY_NOT_FOUND = 0,
    REML_FFI_ERROR_SYMBOL_NOT_FOUND = 1,
    REML_FFI_ERROR_INVALID_SIGNATURE = 2,
    REML_FFI_ERROR_INVALID_ARGUMENT = 3,
    REML_FFI_ERROR_OWNERSHIP_VIOLATION = 5,
    REML_FFI_ERROR_CALL_FAILED = 7,
};

typedef struct {
    uint64_t magic;
    size_t limit;
    atomic_size_t used;
} reml_foreign_arena_v1_t;

typedef struct {
    uint64_t magic;
    uintptr_t handle;
    atomic_size_t closed;
} reml_dynamic_library_v1_t;

typedef struct {
    uint64_t magic;
    void* library_owner;
    void* address;
    reml_raw_type_layout_v2_t arguments_layout;
    reml_raw_type_layout_v2_t return_layout;
} reml_foreign_function_v1_t;

typedef struct {
    uint64_t magic;
    void* arena_owner;
    size_t size;
    reml_raw_type_layout_v2_t layout;
    unsigned char bytes[sizeof(double)];
} reml_foreign_value_v1_t;

typedef struct {
    uint64_t magic;
    void* value;
    void* release;
    pthread_mutex_t lock;
    size_t next_generation;
    size_t active_borrows;
    size_t max_active_borrows;
    bool allow_transfer;
    unsigned state;
} reml_resource_owner_v1_t;

typedef struct {
    uint64_t magic;
    void* resource_owner;
    size_t generation;
    atomic_size_t active;
} reml_resource_borrow_v1_t;

static const uint64_t REML_FOREIGN_ARENA_MAGIC_V1 = UINT64_C(0x524D4C4152454E41);
static const uint64_t REML_DYNAMIC_LIBRARY_MAGIC_V1 = UINT64_C(0x524D4C4C49425231);
static const uint64_t REML_FOREIGN_FUNCTION_MAGIC_V1 = UINT64_C(0x524D4C46554E4331);
static const uint64_t REML_FOREIGN_VALUE_MAGIC_V1 = UINT64_C(0x524D4C56414C5531);
static const uint64_t REML_RESOURCE_OWNER_MAGIC_V1 = UINT64_C(0x524D4C524F574E31);
static const uint64_t REML_RESOURCE_BORROW_MAGIC_V1 = UINT64_C(0x524D4C52424F5231);

enum {
    REML_RESOURCE_OPEN_V1 = 0,
    REML_RESOURCE_CLOSING_V1 = 1,
    REML_RESOURCE_CLOSED_V1 = 2,
    REML_RESOURCE_TRANSFERRED_V1 = 3,
};

static reml_string_t reml_interop_static_string(const char* value) {
    return (reml_string_t){value, (int64_t)strlen(value)};
}

static void* reml_interop_owned_string(reml_string_t value) {
    if (value.length < 0 || (value.length > 0 && value.data == NULL)) {
        return NULL;
    }
    size_t length = (size_t)value.length;
    if (length == SIZE_MAX) {
        return NULL;
    }
    char* owned = (char*)mem_alloc(length + 1);
    if (length > 0) {
        memcpy(owned, value.data, length);
    }
    owned[length] = '\0';
    reml_string_register_owned_data(owned);
    return reml_box_string((reml_string_t){owned, value.length});
}

static char* reml_interop_c_string(reml_string_t value) {
    if (value.length <= 0 || value.data == NULL) {
        return NULL;
    }
    size_t length = (size_t)value.length;
    if (length == SIZE_MAX || memchr(value.data, '\0', length) != NULL) {
        return NULL;
    }
    char* owned = (char*)malloc(length + 1);
    if (owned == NULL) {
        return NULL;
    }
    memcpy(owned, value.data, length);
    owned[length] = '\0';
    return owned;
}

static void* reml_interop_error_with_library(
    int32_t kind_tag,
    const char* message,
    const reml_string_t* library
) {
    void* kind = reml_adt_new(kind_tag, NULL);
    void* boxed_message = reml_box_string(reml_interop_static_string(message));
    void* boxed_library = library == NULL ? NULL : reml_interop_owned_string(*library);
    void* fields[4] = {kind, boxed_message, boxed_library, NULL};
    void* error = reml_record_from(4, fields);
    dec_ref(kind);
    dec_ref(boxed_message);
    dec_ref(boxed_library);
    return reml_result_err_payload(error);
}

static void* reml_interop_error_with_symbol(
    int32_t kind_tag,
    const char* message,
    const reml_string_t* symbol
) {
    void* kind = reml_adt_new(kind_tag, NULL);
    void* boxed_message = reml_box_string(reml_interop_static_string(message));
    void* boxed_symbol = symbol == NULL ? NULL : reml_interop_owned_string(*symbol);
    void* fields[4] = {kind, boxed_message, NULL, boxed_symbol};
    void* error = reml_record_from(4, fields);
    dec_ref(kind);
    dec_ref(boxed_message);
    dec_ref(boxed_symbol);
    return reml_result_err_payload(error);
}

static void* reml_interop_error(int32_t kind_tag, const char* message) {
    return reml_interop_error_with_library(kind_tag, message, NULL);
}

static void* reml_interop_error_payload(int32_t kind_tag, const char* message) {
    void* kind = reml_adt_new(kind_tag, NULL);
    void* boxed_message = reml_box_string(reml_interop_static_string(message));
    void* fields[4] = {kind, boxed_message, NULL, NULL};
    void* error = reml_record_from(4, fields);
    dec_ref(kind);
    dec_ref(boxed_message);
    return error;
}

static void* reml_resource_recovering_error(void* owner, const char* message) {
    void* error = reml_interop_error_payload(REML_FFI_ERROR_OWNERSHIP_VIOLATION, message);
    void* fields[2] = {owner, error};
    void* recovery = reml_tuple_from(2, fields);
    dec_ref(owner);
    dec_ref(error);
    return reml_result_err_payload(recovery);
}

static void reml_foreign_arena_release(void* payload) {
    free(payload);
}

static uintptr_t reml_interop_open_library(const char* path) {
#if defined(_WIN32)
    return (uintptr_t)reml_os_library_open(path);
#else
    return (uintptr_t)dlopen(path, RTLD_NOW | RTLD_LOCAL);
#endif
}

static void* reml_interop_lookup_symbol(uintptr_t handle, const char* name) {
#if defined(_WIN32)
    return (void*)GetProcAddress((HMODULE)handle, name);
#else
    (void)dlerror();
    return dlsym((void*)handle, name);
#endif
}

static void reml_dynamic_library_release(void* payload) {
    reml_dynamic_library_v1_t* library = (reml_dynamic_library_v1_t*)payload;
    if (library == NULL) {
        return;
    }
#if defined(_WIN32)
    reml_os_library_close((HMODULE)library->handle);
#else
    (void)dlclose((void*)library->handle);
#endif
    library->handle = 0;
    free(library);
}

static void reml_foreign_function_release(void* payload) {
    reml_foreign_function_v1_t* function = (reml_foreign_function_v1_t*)payload;
    if (function == NULL) {
        return;
    }
    dec_ref(function->library_owner);
    function->library_owner = NULL;
    function->address = NULL;
    free(function);
}

static reml_foreign_arena_v1_t* reml_foreign_arena_payload(void* owner) {
    if (owner == NULL || reml_get_type_tag(owner) != REML_TAG_FOREIGN_OWNER) {
        return NULL;
    }
    reml_foreign_arena_v1_t* arena =
        (reml_foreign_arena_v1_t*)reml_foreign_owner_payload(owner);
    if (arena == NULL || arena->magic != REML_FOREIGN_ARENA_MAGIC_V1
        || arena->limit == 0) {
        return NULL;
    }
    return arena;
}

static void reml_foreign_value_release(void* payload) {
    reml_foreign_value_v1_t* value = (reml_foreign_value_v1_t*)payload;
    if (value == NULL) {
        return;
    }
    reml_foreign_arena_v1_t* arena = reml_foreign_arena_payload(value->arena_owner);
    if (arena != NULL) {
        (void)atomic_fetch_sub(&arena->used, value->size);
    }
    dec_ref(value->arena_owner);
    value->arena_owner = NULL;
    free(value);
}

static reml_foreign_value_v1_t* reml_foreign_value_payload(void* owner) {
    if (owner == NULL || reml_get_type_tag(owner) != REML_TAG_FOREIGN_OWNER) {
        return NULL;
    }
    reml_foreign_value_v1_t* value =
        (reml_foreign_value_v1_t*)reml_foreign_owner_payload(owner);
    if (value == NULL || value->magic != REML_FOREIGN_VALUE_MAGIC_V1
        || value->arena_owner == NULL || value->size > sizeof(value->bytes)) {
        return NULL;
    }
    return value;
}

static void reml_resource_finalize(reml_resource_owner_v1_t* resource) {
    reml_panic_cleanup_enter();
    if (resource->release != NULL) {
        void* args[1] = {resource->value};
        void* callback_result = reml_call_propagating(resource->release, 1, args);
        dec_ref(callback_result);
    }
    dec_ref(resource->release);
    resource->release = NULL;
    dec_ref(resource->value);
    resource->value = NULL;
    reml_panic_cleanup_leave();
}

static void reml_resource_owner_release(void* payload) {
    reml_resource_owner_v1_t* resource = (reml_resource_owner_v1_t*)payload;
    if (resource == NULL) {
        return;
    }
    if (resource->state != REML_RESOURCE_CLOSED_V1) {
        resource->state = REML_RESOURCE_CLOSED_V1;
        reml_resource_finalize(resource);
    }
    pthread_mutex_destroy(&resource->lock);
    free(resource);
}

static reml_resource_owner_v1_t* reml_resource_owner_payload(void* owner) {
    if (owner == NULL || reml_get_type_tag(owner) != REML_TAG_FOREIGN_OWNER) {
        return NULL;
    }
    reml_resource_owner_v1_t* resource =
        (reml_resource_owner_v1_t*)reml_foreign_owner_payload(owner);
    if (resource == NULL || resource->magic != REML_RESOURCE_OWNER_MAGIC_V1) {
        return NULL;
    }
    return resource;
}

static void reml_resource_borrow_release(void* payload) {
    reml_resource_borrow_v1_t* borrowed = (reml_resource_borrow_v1_t*)payload;
    if (borrowed == NULL) {
        return;
    }
    dec_ref(borrowed->resource_owner);
    borrowed->resource_owner = NULL;
    free(borrowed);
}

static reml_resource_borrow_v1_t* reml_resource_borrow_payload(void* owner) {
    if (owner == NULL || reml_get_type_tag(owner) != REML_TAG_FOREIGN_OWNER) {
        return NULL;
    }
    reml_resource_borrow_v1_t* borrowed =
        (reml_resource_borrow_v1_t*)reml_foreign_owner_payload(owner);
    if (borrowed == NULL || borrowed->magic != REML_RESOURCE_BORROW_MAGIC_V1
        || reml_resource_owner_payload(borrowed->resource_owner) == NULL) {
        return NULL;
    }
    return borrowed;
}

static void* reml_resource_owner_new(void* value, void* release) {
    if (value == NULL) {
        return NULL;
    }
    reml_resource_owner_v1_t* resource =
        (reml_resource_owner_v1_t*)calloc(1, sizeof(*resource));
    if (resource == NULL) {
        return NULL;
    }
    if (pthread_mutex_init(&resource->lock, NULL) != 0) {
        free(resource);
        return NULL;
    }
    resource->magic = REML_RESOURCE_OWNER_MAGIC_V1;
    resource->value = value;
    resource->release = release;
    resource->next_generation = 1;
    resource->max_active_borrows = SIZE_MAX;
    resource->allow_transfer = true;
    resource->state = REML_RESOURCE_OPEN_V1;
    inc_ref(value);
    inc_ref(release);
    void* owner = reml_foreign_owner_new(resource, (void*)reml_resource_owner_release);
    if (owner == NULL) {
        dec_ref(release);
        dec_ref(value);
        pthread_mutex_destroy(&resource->lock);
        free(resource);
    }
    return owner;
}

/* Internal owner registry constructor shared with the downstream resource APIs. */
void* reml_interop_resource_owned_from_value_v1(void* value) {
    return reml_resource_owner_new(value, NULL);
}

/* Typed fixture bridge that prepares the registry owner for the public authoring smoke test. */
void* reml_interop_resource_test_owned_i64_v1(int64_t value) {
    void* boxed = reml_box_i64(value);
    void* owner = reml_interop_resource_owned_from_value_v1(boxed);
    dec_ref(boxed);
    return owner;
}

/* Fixture bridge that observes generation invalidation inside and outside a callback. */
bool reml_interop_resource_borrow_is_active_v1(void* handle) {
    reml_resource_borrow_v1_t* borrowed = reml_resource_borrow_payload(handle);
    return borrowed != NULL && atomic_load(&borrowed->active) != 0;
}

static bool reml_interop_f64_layout(const reml_raw_type_layout_v2_t* layout) {
    return layout != NULL
        && layout->schema_version == REML_RAW_TYPE_LAYOUT_SCHEMA_V2
        && layout->size == sizeof(double)
        && layout->align == _Alignof(double)
        && layout->copyable != 0
        && layout->carrier_kind == REML_RAW_CARRIER_F64_V2;
}

static bool reml_interop_same_layout(
    const reml_raw_type_layout_v2_t* left,
    const reml_raw_type_layout_v2_t* right
) {
    return left->schema_version == right->schema_version
        && left->size == right->size
        && left->align == right->align
        && left->copyable == right->copyable
        && left->carrier_kind == right->carrier_kind;
}

static reml_dynamic_library_v1_t* reml_dynamic_library_payload(void* owner) {
    if (owner == NULL || reml_get_type_tag(owner) != REML_TAG_FOREIGN_OWNER) {
        return NULL;
    }
    reml_dynamic_library_v1_t* library =
        (reml_dynamic_library_v1_t*)reml_foreign_owner_payload(owner);
    if (library == NULL || library->magic != REML_DYNAMIC_LIBRARY_MAGIC_V1
        || library->handle == 0) {
        return NULL;
    }
    return library;
}

static reml_foreign_function_v1_t* reml_foreign_function_payload(void* owner) {
    if (owner == NULL || reml_get_type_tag(owner) != REML_TAG_FOREIGN_OWNER) {
        return NULL;
    }
    reml_foreign_function_v1_t* function =
        (reml_foreign_function_v1_t*)reml_foreign_owner_payload(owner);
    if (function == NULL || function->magic != REML_FOREIGN_FUNCTION_MAGIC_V1
        || function->library_owner == NULL || function->address == NULL) {
        return NULL;
    }
    return function;
}

/** Creates an arena owner with a finite budget. The contract rejects a zero limit. */
void* reml_std_interop_ffi_arena_v1(size_t limit) {
    if (limit == 0) {
        return reml_interop_error(
            REML_FFI_ERROR_INVALID_ARGUMENT,
            "ffi.arena.invalid_limit"
        );
    }
    reml_foreign_arena_v1_t* arena =
        (reml_foreign_arena_v1_t*)calloc(1, sizeof(reml_foreign_arena_v1_t));
    if (arena == NULL) {
        return reml_interop_error(
            REML_FFI_ERROR_CALL_FAILED,
            "ffi.arena.allocation_failed"
        );
    }
    arena->magic = REML_FOREIGN_ARENA_MAGIC_V1;
    arena->limit = limit;
    atomic_store(&arena->used, 0);
    void* owner = reml_foreign_owner_new(arena, (void*)reml_foreign_arena_release);
    if (owner == NULL) {
        free(arena);
        return reml_interop_error(
            REML_FFI_ERROR_CALL_FAILED,
            "ffi.arena.owner_failed"
        );
    }
    return reml_result_ok_payload(owner);
}

/** Opens a native dynamic library with the Local option and returns a shared loader owner. */
void* reml_std_interop_ffi_load_v1(void* path, void* options) {
    if (path == NULL || reml_get_type_tag(path) != REML_TAG_STRING) {
        return reml_interop_error(
            REML_FFI_ERROR_INVALID_ARGUMENT,
            "ffi.library.invalid_path"
        );
    }
    if (!reml_path_has_native_style(path)) {
        return reml_interop_error(
            REML_FFI_ERROR_INVALID_ARGUMENT,
            "ffi.library.path_style_mismatch"
        );
    }
    if (options == NULL || !reml_is_ctor_tag(options, 0)) {
        return reml_interop_error(
            REML_FFI_ERROR_INVALID_ARGUMENT,
            "ffi.library.invalid_options"
        );
    }

    reml_string_t path_text = reml_unbox_string(path);
    char* path_c_string = reml_interop_c_string(path_text);
    if (path_c_string == NULL) {
        return reml_interop_error_with_library(
            REML_FFI_ERROR_INVALID_ARGUMENT,
            "ffi.library.invalid_path",
            &path_text
        );
    }
    uintptr_t handle = reml_interop_open_library(path_c_string);
    free(path_c_string);
    if (handle == 0) {
#if !defined(_WIN32)
        (void)dlerror();
#endif
        return reml_interop_error_with_library(
            REML_FFI_ERROR_LIBRARY_NOT_FOUND,
            "ffi.library.not_found",
            &path_text
        );
    }

    reml_dynamic_library_v1_t* library =
        (reml_dynamic_library_v1_t*)calloc(1, sizeof(*library));
    if (library == NULL) {
#if defined(_WIN32)
        reml_os_library_close((HMODULE)handle);
#else
        (void)dlclose((void*)handle);
#endif
        return reml_interop_error_with_library(
            REML_FFI_ERROR_CALL_FAILED,
            "ffi.library.owner_allocation_failed",
            &path_text
        );
    }
    library->magic = REML_DYNAMIC_LIBRARY_MAGIC_V1;
    library->handle = handle;
    atomic_store(&library->closed, 0);
    void* owner = reml_foreign_owner_new(library, (void*)reml_dynamic_library_release);
    if (owner == NULL) {
        reml_dynamic_library_release(library);
        return reml_interop_error_with_library(
            REML_FFI_ERROR_CALL_FAILED,
            "ffi.library.owner_allocation_failed",
            &path_text
        );
    }
    return reml_result_ok_payload(owner);
}

/** Logically closes symbol lookup. The OS handle is released when the last loader owner drops. */
void* reml_std_interop_ffi_close_v1(void* library) {
    reml_dynamic_library_v1_t* state = reml_dynamic_library_payload(library);
    if (state == NULL) {
        return reml_interop_error(
            REML_FFI_ERROR_INVALID_ARGUMENT,
            "ffi.library.invalid_owner"
        );
    }
    if (atomic_exchange(&state->closed, 1) != 0) {
        void* result = reml_interop_error(
            REML_FFI_ERROR_OWNERSHIP_VIOLATION,
            "ffi.library.already_closed"
        );
        dec_ref(library);
        return result;
    }
    void* result = reml_result_ok_payload(NULL);
    dec_ref(library);
    return result;
}

/** Validates the symbol and Args and Ret layouts, then returns a typed function that retains a library lease. */
void* reml_std_interop_ffi_symbol_v1(void* library, void* name, void* layouts) {
    reml_dynamic_library_v1_t* state = reml_dynamic_library_payload(library);
    if (state == NULL) {
        return reml_interop_error(
            REML_FFI_ERROR_INVALID_ARGUMENT,
            "ffi.symbol.invalid_library"
        );
    }
    if (atomic_load(&state->closed) != 0) {
        return reml_interop_error(
            REML_FFI_ERROR_OWNERSHIP_VIOLATION,
            "ffi.library.closed"
        );
    }
    if (name == NULL || reml_get_type_tag(name) != REML_TAG_STRING) {
        return reml_interop_error(
            REML_FFI_ERROR_INVALID_ARGUMENT,
            "ffi.symbol.invalid_name"
        );
    }
    reml_raw_type_layout_v2_t arguments_layout;
    reml_raw_type_layout_v2_t return_layout;
    if (!reml_raw_layout_bundle_get_v2(layouts, 0, &arguments_layout)
        || !reml_raw_layout_bundle_get_v2(layouts, 1, &return_layout)
        || !reml_interop_f64_layout(&arguments_layout)
        || !reml_interop_f64_layout(&return_layout)) {
        return reml_interop_error(
            REML_FFI_ERROR_INVALID_SIGNATURE,
            "ffi.symbol.signature_unsupported"
        );
    }
    reml_string_t symbol_text = reml_unbox_string(name);
    char* symbol_name = reml_interop_c_string(symbol_text);
    if (symbol_name == NULL) {
        return reml_interop_error_with_symbol(
            REML_FFI_ERROR_INVALID_ARGUMENT,
            "ffi.symbol.invalid_name",
            &symbol_text
        );
    }
    void* address = reml_interop_lookup_symbol(state->handle, symbol_name);
    free(symbol_name);
    if (address == NULL) {
        return reml_interop_error_with_symbol(
            REML_FFI_ERROR_SYMBOL_NOT_FOUND,
            "ffi.symbol.not_found",
            &symbol_text
        );
    }
    reml_foreign_function_v1_t* function =
        (reml_foreign_function_v1_t*)calloc(1, sizeof(*function));
    if (function == NULL) {
        return reml_interop_error_with_symbol(
            REML_FFI_ERROR_CALL_FAILED,
            "ffi.symbol.owner_allocation_failed",
            &symbol_text
        );
    }
    function->magic = REML_FOREIGN_FUNCTION_MAGIC_V1;
    function->library_owner = library;
    function->address = address;
    function->arguments_layout = arguments_layout;
    function->return_layout = return_layout;
    inc_ref(library);
    void* owner = reml_foreign_owner_new(function, (void*)reml_foreign_function_release);
    if (owner == NULL) {
        reml_foreign_function_release(function);
        return reml_interop_error_with_symbol(
            REML_FFI_ERROR_CALL_FAILED,
            "ffi.symbol.owner_allocation_failed",
            &symbol_text
        );
    }
    return reml_result_ok_payload(owner);
}

/** The initial provider accepts only the audited F64 -> F64 carrier. */
void* reml_std_interop_ffi_call_v1(void* function, void* arguments) {
    reml_foreign_function_v1_t* state = reml_foreign_function_payload(function);
    if (state == NULL) {
        return reml_interop_error(
            REML_FFI_ERROR_INVALID_ARGUMENT,
            "ffi.call.invalid_function"
        );
    }
    if (state->arguments_layout.schema_version != REML_RAW_TYPE_LAYOUT_SCHEMA_V2
        || state->return_layout.schema_version != REML_RAW_TYPE_LAYOUT_SCHEMA_V2
        || state->arguments_layout.size != sizeof(double)
        || state->return_layout.size != sizeof(double)
        || state->arguments_layout.align != _Alignof(double)
        || state->return_layout.align != _Alignof(double)
        || state->arguments_layout.carrier_kind != REML_RAW_CARRIER_F64_V2
        || state->return_layout.carrier_kind != REML_RAW_CARRIER_F64_V2) {
        return reml_interop_error(
            REML_FFI_ERROR_INVALID_SIGNATURE,
            "ffi.call.signature_unsupported"
        );
    }
    if (arguments == NULL || reml_get_type_tag(arguments) != REML_TAG_FLOAT) {
        return reml_interop_error(
            REML_FFI_ERROR_INVALID_ARGUMENT,
            "ffi.call.arguments_mismatch"
        );
    }
    typedef double (*reml_f64_to_f64_fn)(double);
    reml_f64_to_f64_fn target = NULL;
    memcpy(&target, &state->address, sizeof(target));
    if (target == NULL) {
        return reml_interop_error(
            REML_FFI_ERROR_CALL_FAILED,
            "ffi.call.null_target"
        );
    }
    // 外部コードの実行中は、呼び出し側の参照とは独立して関数とライブラリを保持する。
    inc_ref(function);
    const double value = target(reml_unbox_float(arguments));
    dec_ref(function);
    return reml_result_ok_payload(reml_box_float(value));
}

/** Validates the layout and reserves budget up front, rolling back the reservation on failure. */
void* reml_std_interop_ffi_marshal_v1(void* value, void* arena, void* layouts) {
    reml_foreign_arena_v1_t* arena_state = reml_foreign_arena_payload(arena);
    if (arena_state == NULL) {
        return reml_interop_error(
            REML_FFI_ERROR_INVALID_ARGUMENT,
            "ffi.marshal.invalid_arena"
        );
    }
    reml_raw_type_layout_v2_t layout;
    if (!reml_raw_layout_bundle_get_v2(layouts, 0, &layout)
        || !reml_interop_f64_layout(&layout)) {
        return reml_interop_error(
            REML_FFI_ERROR_INVALID_SIGNATURE,
            "ffi.marshal.layout_unsupported"
        );
    }
    if (value == NULL || reml_get_type_tag(value) != REML_TAG_FLOAT) {
        return reml_interop_error(
            REML_FFI_ERROR_INVALID_ARGUMENT,
            "ffi.marshal.value_mismatch"
        );
    }
    size_t used = atomic_load(&arena_state->used);
    for (;;) {
        if (used > arena_state->limit || layout.size > arena_state->limit - used) {
            return reml_interop_error(
                REML_FFI_ERROR_INVALID_ARGUMENT,
                "ffi.arena.limit_exceeded"
            );
        }
        if (atomic_compare_exchange_weak(
            &arena_state->used,
            &used,
            used + (size_t)layout.size
        )) {
            break;
        }
    }

    reml_foreign_value_v1_t* foreign =
        (reml_foreign_value_v1_t*)calloc(1, sizeof(*foreign));
    if (foreign == NULL) {
        (void)atomic_fetch_sub(&arena_state->used, (size_t)layout.size);
        return reml_interop_error(
            REML_FFI_ERROR_CALL_FAILED,
            "ffi.marshal.allocation_failed"
        );
    }
    foreign->magic = REML_FOREIGN_VALUE_MAGIC_V1;
    foreign->arena_owner = arena;
    foreign->size = (size_t)layout.size;
    foreign->layout = layout;
    double decoded = reml_unbox_float(value);
    memcpy(foreign->bytes, &decoded, sizeof(decoded));
    inc_ref(arena);
    void* owner = reml_foreign_owner_new(foreign, (void*)reml_foreign_value_release);
    if (owner == NULL) {
        reml_foreign_value_release(foreign);
        return reml_interop_error(
            REML_FFI_ERROR_CALL_FAILED,
            "ffi.marshal.owner_failed"
        );
    }
    return reml_result_ok_payload(owner);
}

/** Compares stored and requested layouts before constructing the typed value. */
void* reml_std_interop_ffi_unmarshal_v1(void* value, void* layouts) {
    reml_foreign_value_v1_t* foreign = reml_foreign_value_payload(value);
    if (foreign == NULL || reml_foreign_arena_payload(foreign->arena_owner) == NULL) {
        return reml_interop_error(
            REML_FFI_ERROR_INVALID_ARGUMENT,
            "ffi.unmarshal.invalid_value"
        );
    }
    reml_raw_type_layout_v2_t requested;
    if (!reml_raw_layout_bundle_get_v2(layouts, 0, &requested)
        || !reml_interop_f64_layout(&requested)
        || !reml_interop_same_layout(&foreign->layout, &requested)
        || foreign->size != sizeof(double)) {
        return reml_interop_error(
            REML_FFI_ERROR_INVALID_SIGNATURE,
            "ffi.unmarshal.layout_mismatch"
        );
    }
    double decoded = 0.0;
    memcpy(&decoded, foreign->bytes, sizeof(decoded));
    return reml_result_ok_payload(reml_box_float(decoded));
}

/** Issues a scoped borrow and revokes it before propagating a callback failure. */
void* reml_std_interop_resource_borrow_v1(void* handle, void* use_handle, void* layouts) {
    reml_resource_owner_v1_t* resource = reml_resource_owner_payload(handle);
    if (resource == NULL) {
        return reml_interop_error(
            REML_FFI_ERROR_OWNERSHIP_VIOLATION,
            "resource.borrow.invalid_owner"
        );
    }
    if (use_handle == NULL || reml_get_type_tag(use_handle) != REML_TAG_CLOSURE) {
        return reml_interop_error(
            REML_FFI_ERROR_INVALID_ARGUMENT,
            "resource.borrow.invalid_callback"
        );
    }
    reml_raw_type_layout_v2_t value_layout;
    reml_raw_type_layout_v2_t result_layout;
    if (!reml_raw_layout_bundle_get_v2(layouts, 0, &value_layout)
        || !reml_raw_layout_bundle_get_v2(layouts, 1, &result_layout)) {
        return reml_interop_error(
            REML_FFI_ERROR_INVALID_SIGNATURE,
            "resource.borrow.invalid_layouts"
        );
    }

    reml_resource_borrow_v1_t* borrowed =
        (reml_resource_borrow_v1_t*)calloc(1, sizeof(*borrowed));
    if (borrowed == NULL) {
        return reml_interop_error(
            REML_FFI_ERROR_CALL_FAILED,
            "resource.borrow.allocation_failed"
        );
    }
    borrowed->magic = REML_RESOURCE_BORROW_MAGIC_V1;
    borrowed->resource_owner = handle;
    inc_ref(handle);
    void* borrowed_owner =
        reml_foreign_owner_new(borrowed, (void*)reml_resource_borrow_release);
    if (borrowed_owner == NULL) {
        reml_resource_borrow_release(borrowed);
        return reml_interop_error(
            REML_FFI_ERROR_CALL_FAILED,
            "resource.borrow.owner_failed"
        );
    }

    const char* denied = NULL;
    pthread_mutex_lock(&resource->lock);
    if (resource->state != REML_RESOURCE_OPEN_V1) {
        denied = "resource.borrow.invalid_owner";
    } else if (resource->active_borrows >= resource->max_active_borrows) {
        denied = "resource.borrow.limit_exceeded";
    } else {
        ++resource->active_borrows;
        borrowed->generation = resource->next_generation++;
    }
    pthread_mutex_unlock(&resource->lock);
    if (denied != NULL) {
        dec_ref(borrowed_owner);
        return reml_interop_error(REML_FFI_ERROR_OWNERSHIP_VIOLATION, denied);
    }

    atomic_store(&borrowed->active, 1);
    void* args[1] = {borrowed_owner};
    uint64_t before = reml_panic_generation();
    void* callback_result = reml_call_propagating(use_handle, 1, args);
    uint64_t cleanup_before = reml_panic_generation();
    atomic_store(&borrowed->active, 0);
    pthread_mutex_lock(&resource->lock);
    bool finalize = --resource->active_borrows == 0 && resource->state == REML_RESOURCE_CLOSING_V1;
    if (finalize) {
        resource->state = REML_RESOURCE_CLOSED_V1;
    }
    pthread_mutex_unlock(&resource->lock);
    if (finalize) {
        reml_resource_finalize(resource);
    }
    dec_ref(borrowed_owner);

    if (reml_panic_generation() != before) {
        if (cleanup_before == before) {
            reml_panic_keep_returned_error_v1(callback_result, cleanup_before);
        }
        dec_ref(callback_result);
        return NULL;
    }

    if (callback_result == NULL) {
        return reml_interop_error(
            REML_FFI_ERROR_CALL_FAILED,
            "resource.borrow.callback_returned_null"
        );
    }
    if (!reml_is_ctor_Ok(callback_result) && !reml_is_ctor_Err(callback_result)) {
        dec_ref(callback_result);
        return reml_interop_error(
            REML_FFI_ERROR_INVALID_ARGUMENT,
            "resource.borrow.callback_result_mismatch"
        );
    }
    return callback_result;
}

/** Marks the owner as closing and commits release if no borrows remain active. */
void* reml_std_interop_resource_close_v1(void* handle, void* layouts) {
    (void)layouts;
    reml_resource_owner_v1_t* resource = reml_resource_owner_payload(handle);
    if (resource == NULL) {
        dec_ref(handle);
        return reml_interop_error(
            REML_FFI_ERROR_OWNERSHIP_VIOLATION,
            "resource.close.invalid_owner"
        );
    }
    pthread_mutex_lock(&resource->lock);
    if (resource->state != REML_RESOURCE_OPEN_V1) {
        pthread_mutex_unlock(&resource->lock);
        dec_ref(handle);
        return reml_interop_error(
            REML_FFI_ERROR_OWNERSHIP_VIOLATION,
            "resource.close.already_closed"
        );
    }
    bool finalize = resource->active_borrows == 0;
    resource->state = finalize ? REML_RESOURCE_CLOSED_V1 : REML_RESOURCE_CLOSING_V1;
    pthread_mutex_unlock(&resource->lock);
    uint64_t before = reml_panic_generation();
    if (finalize) {
        reml_resource_finalize(resource);
    }
    dec_ref(handle);
    return reml_panic_generation() == before ? reml_result_ok_payload(NULL) : NULL;
}

/** Returns true for all closing and terminal states. */
void* reml_std_interop_resource_is_closed_v1(void* handle, void* layouts) {
    (void)layouts;
    reml_resource_owner_v1_t* resource = reml_resource_owner_payload(handle);
    if (resource == NULL) {
        return NULL;
    }
    pthread_mutex_lock(&resource->lock);
    bool closed = resource->state != REML_RESOURCE_OPEN_V1;
    pthread_mutex_unlock(&resource->lock);
    return reml_box_bool(closed);
}

/** Sets the borrow limit and transfer policy on the same unique owner and returns it. */
void* reml_std_interop_resource_limit_v1(void* handle, void* policy, void* layouts) {
    (void)layouts;
    reml_resource_owner_v1_t* resource = reml_resource_owner_payload(handle);
    if (resource == NULL || policy == NULL || reml_get_type_tag(policy) != REML_TAG_RECORD) {
        dec_ref(handle);
        return NULL;
    }
    reml_record_t* record = (reml_record_t*)policy;
    if (record->field_count != 2 || record->values == NULL
        || record->values[0] == NULL || record->values[1] == NULL
        || reml_get_type_tag(record->values[0]) != REML_TAG_INT
        || reml_get_type_tag(record->values[1]) != REML_TAG_BOOL) {
        dec_ref(handle);
        return NULL;
    }
    void* limit = record->values[0];
    size_t max_active_borrows;
    if (reml_boxed_int_is_unsigned(limit)) {
        uint64_t value;
        memcpy(&value, limit, sizeof(value));
        if (value > SIZE_MAX) {
            dec_ref(handle);
            return NULL;
        }
        max_active_borrows = (size_t)value;
    } else {
        int64_t value = reml_unbox_i64(limit);
        if (value < 0 || (uint64_t)value > SIZE_MAX) {
            dec_ref(handle);
            return NULL;
        }
        max_active_borrows = (size_t)value;
    }
    pthread_mutex_lock(&resource->lock);
    bool open = resource->state == REML_RESOURCE_OPEN_V1;
    if (open) {
        resource->max_active_borrows = max_active_borrows;
        resource->allow_transfer = reml_unbox_bool(record->values[1]);
    }
    pthread_mutex_unlock(&resource->lock);
    if (!open) {
        dec_ref(handle);
        return NULL;
    }
    return handle;
}

/** Registers the ForeignPtr and release closure with an owner that releases them exactly once. */
void* reml_std_interop_resource_owned_v1(void* raw, void* release, void* layouts) {
    reml_raw_type_layout_v2_t value_layout;
    bool layout_valid = reml_raw_layout_bundle_get_v2(layouts, 0, &value_layout);
    bool raw_valid = raw != NULL && reml_get_type_tag(raw) == REML_TAG_RECORD;
    if (raw_valid) {
        reml_record_t* record = (reml_record_t*)raw;
        raw_valid = record->field_count == 3 && record->values != NULL
            && record->values[0] != NULL;
    }
#if defined(REML_RUNTIME_RUST_EMBEDDED)
    extern bool reml_extern_owned_pointer_is_live_v1(void* owner);
    raw_valid = raw_valid || reml_extern_owned_pointer_is_live_v1(raw);
#endif
    if (!layout_valid || !raw_valid || release == NULL
        || reml_get_type_tag(release) != REML_TAG_CLOSURE) {
        return reml_resource_recovering_error(raw, "resource.owned.invalid_descriptor");
    }
    void* owner = reml_resource_owner_new(raw, release);
    if (owner == NULL) {
        return reml_resource_recovering_error(raw, "resource.owned.allocation_failed");
    }
    dec_ref(raw);
    return reml_result_ok_payload(owner);
}

/** Commits transfer to a token only if NativeHost can accept it. */
void* reml_std_interop_resource_transfer_v1(void* handle, void* target, void* layouts) {
    (void)layouts;
    reml_resource_owner_v1_t* resource = reml_resource_owner_payload(handle);
    if (resource == NULL || target == NULL || !reml_is_ctor_tag(target, 0)) {
        return reml_resource_recovering_error(handle, "resource.transfer.invalid_target");
    }
    const char* denied = NULL;
    pthread_mutex_lock(&resource->lock);
    if (resource->state != REML_RESOURCE_OPEN_V1) {
        denied = "resource.transfer.closed";
    } else if (!resource->allow_transfer) {
        denied = "resource.transfer.denied";
    } else if (resource->active_borrows != 0) {
        denied = "resource.transfer.active_borrow";
    } else {
        resource->state = REML_RESOURCE_TRANSFERRED_V1;
    }
    pthread_mutex_unlock(&resource->lock);
    return denied != NULL ? reml_resource_recovering_error(handle, denied)
                          : reml_result_ok_payload(handle);
}
