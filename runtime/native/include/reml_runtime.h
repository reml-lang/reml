#ifndef REML_RUNTIME_H
#define REML_RUNTIME_H

/* SIC2-G10: this file is the core/runtime-internal compatibility header only.
 * Public stdlib ABI authoring lives in the reml/stdlib/v3 headers and is included by
 * reml/stdlib/v3/all.h below; declarations retained here are internal runtime
 * primitives or compatibility declarations, never the stdlib authoring source. */

#if defined(_MSC_VER) && defined(REML_RUNTIME_RUST_EMBEDDED)
/* Pull in the COFF alternatename defaults whenever this archive contributes
 * an object to a Rust-linked Windows executable. */
#pragma comment(linker, "/include:reml_windows_rust_hook_fallbacks")
#endif

#include <stddef.h>
#include <stdbool.h>
#include <stdint.h>

#include "reml_platform.h"
#include "reml_atomic.h"
#include "reml_raw_layout.h"
#include "reml_retained_callback.h"
#include "effects/stack.h"

/* ========== Version definitions ========== */
#define REML_RUNTIME_VERSION_MAJOR 0
#define REML_RUNTIME_VERSION_MINOR 1
#define REML_RUNTIME_VERSION_PATCH 0

/* ========== Heap object header ========== */

/**
 * Header for heap-allocated objects.
 *
 * Every heap object starts with this header, which stores the type information
 * and reference count used for memory management.
 *
 * Memory layout:
 *   [reml_object_header_t (8 bytes)] [payload (n bytes)]
 *
 * Alignment: 8-byte boundary.
 */
typedef struct {
    reml_atomic_u32_t refcount;  ///< Atomic reference count, initially 1.
    uint32_t type_tag;  ///< Type tag (reml_type_tag_t).
} reml_object_header_t;

/**
 * The low 16 bits of `type_tag` are the type tag (`reml_type_tag_t`). The high 16 bits belong to
 * the runtime: a record keeps its source metadata descriptor id there. Read the tag through
 * `reml_get_type_tag`, or mask with `REML_TYPE_TAG_MASK`.
 */
#define REML_TYPE_TAG_MASK 0xFFFFu
#define REML_TYPE_TAG_META_SHIFT 16

/**
 * Reference count of an object that is never freed: shared small integers and booleans, shared
 * constructors without a payload, and records on the stack. Compiled code takes such an object
 * without `inc_ref` and still drops it, so counting would wear the count down to zero. `inc_ref`
 * and `dec_ref` therefore leave a count in the range 0x40000000..0x7FFFFFFF unchanged.
 */
#define REML_PERMANENT_REFS 0x40000000u

/* ========== Type tags ========== */

/**
 * Reml runtime type tags.
 *
 * Selects the destructor when `dec_ref` drops the last reference and supports
 * type checks during debugging.
 *
 * Phase 1 defines the basic types. Later phases extend this list.
 */
typedef enum {
    REML_TAG_INT       = 1,  ///< Integral types such as i32 and i64.
    REML_TAG_FLOAT     = 2,  ///< Floating-point types (f32 and f64).
    REML_TAG_BOOL      = 3,  ///< Boolean type.
    REML_TAG_STRING    = 4,  ///< String type, represented as a fat pointer {ptr, len}.
    REML_TAG_TUPLE     = 5,  ///< Tuple type.
    REML_TAG_RECORD    = 6,  ///< Record type.
    REML_TAG_CLOSURE   = 7,  ///< Closure with an environment, entry point, and calling convention.
    REML_TAG_ADT       = 8,  ///< Algebraic data type representation {tag, payload}.
    REML_TAG_SET       = 9,  ///< Set type (Phase 3 minimal ABI).
    REML_TAG_CHAR      = 10, ///< Character type (Unicode scalar value).
    REML_TAG_ARRAY     = 11, ///< Array type.
    REML_TAG_OP_LEVEL  = 12, ///< Internal OpBuilder level.
    REML_TAG_GENERATOR = 13, ///< Generator type for yielding and iteration.
    REML_TAG_GENERATOR_FN = 14, ///< Lightweight generator for Generator.from_fn.
    REML_TAG_ITER_ADAPTER = 15, ///< Internal handle for the `std.collections.iter` adapter.
    REML_TAG_FOREIGN_OWNER = 16, ///< Internal carrier that brings an external allocation owner under Reml reference counting.
    REML_TAG_LIST = 17, ///< Persistent List node that shares ownership of its head and tail.
    REML_TAG_MAP = 18,  ///< Persistent Map that shares ownership of keys and values.
    REML_TAG_CELL = 19, ///< Interior-mutable Cell that shares ownership of the stored value.
    REML_TAG_REF = 20,  ///< Shared Ref that also shares ownership of the stored value.
    REML_TAG_TABLE = 21, ///< Mutable Table that shares ownership of keys and values.
    REML_TAG_VEC = 22,   ///< Mutable Vec that shares ownership of its items.
    REML_TAG_BOX = 23,   ///< Owned indirection holding one ownership reference to the payload.
    REML_TAG_UINT_BOX = 24, ///< Internal tag for unsigned integers. The public type tag is REML_TAG_INT.
    REML_TAG_PATH_POSIX = 25, ///< POSIX Path or PathBuf with the boxed string payload layout.
    REML_TAG_PATH_WINDOWS = 26, ///< Windows Path or PathBuf with the boxed string payload layout.
    REML_TAG_C_STRUCT = 27, ///< レコードのヘッダーに対象 C ABI の値領域が続く。
    REML_TAG_C_ADDRESS = 28, ///< `CPtr` か `CMutPtr` の番地を1つ持つ箱。番地の先は所有しない。
    REML_TAG_ATOMIC = 29, ///< `Atomic<T>` の値を1つ持つ8バイトの箱。生成した命令が直接読み書きする。
    // Planned additions in Phase 2 and later:
    // REML_TAG_SLICE, REML_TAG_CUSTOM, ...
} reml_type_tag_t;

/** Releases a foreign owner. Receives the payload exactly once. */
typedef void (*reml_foreign_release_fn)(void* payload);
typedef int (*reml_object_finalizer_fn)(void* context);

/**
 * Carrier for foreign owners that can be stored in Reml reference-counted containers.
 * The payload need not have a Reml object header.
 */
typedef struct {
    void* payload;
    reml_foreign_release_fn release;
} reml_foreign_owner_t;

/** Version 1 layout descriptor resolved for the target, for generic raw-memory operations. */
typedef struct {
    uint64_t schema_version;
    uint64_t size;
    uint64_t align;
    uint8_t copyable;
    uint8_t reserved[7];
} reml_raw_type_layout_v1_t;

enum {
    REML_RAW_TYPE_LAYOUT_SCHEMA_V1 = 1,
};

/** Fixed 32-byte provenance token v1 containing the allocation identity and generation. */
typedef struct {
    uint64_t schema_version;
    uint64_t address;
    uint64_t allocation_id;
    uint64_t generation;
} reml_raw_pointer_token_v1_t;

enum {
    REML_RAW_POINTER_TOKEN_SCHEMA_V1 = 1,
    REML_RAW_ACCESS_READ_V1 = 0,
    REML_RAW_ACCESS_WRITE_V1 = 1,
};

void* reml_foreign_owner_new(void* payload, void* release_fn);
void* reml_foreign_owner_payload(void* owner_ptr);
/** Returns the ForeignOwner payload if its release callback matches the given callback. */
void* reml_foreign_owner_payload_for(void* owner_ptr, void* release_fn);

/* Versioned Buffer carrier provided by the embedded Rust runtime. */
void* reml_buffer_from_array_v1(void* array);
void* reml_buffer_zero_bytes_v1(size_t len);
void* reml_buffer_borrow_mut_v1(void* owner);
bool reml_buffer_len_v1(void* owner, size_t* len);
/** On success, out receives one owning reference, including nullable values. */
bool reml_buffer_get_v1(void* owner, int64_t index, void** out);
/** Retains the value on success. Both input references are borrowed. */
bool reml_buffer_set_v1(void* owner, int64_t index, void* value);
bool reml_buffer_write_bytes_v1(void* loan, const uint8_t* source, size_t len);
void* reml_buffer_snapshot_bytes_v1(void* owner, size_t len);
void* reml_storage_scope_acquire_v1(size_t count, void* const* owners, const uint8_t* write_modes, void** borrowed);
void reml_storage_scope_release_v1(void* scope);
void reml_panic_raise_storage_v1(const char* reason, const char* message, int64_t length);

bool reml_object_register_finalizer(
    void* object,
    void* context,
    reml_object_finalizer_fn finalizer
);
int reml_object_run_finalizer(void* object, bool* was_registered);

/** Creates a reference-counted Reml bundle of layouts for multiple quantified variables. */
void* reml_raw_layout_bundle_new_v1(int64_t count);
/** Validates and initializes the requested bundle slot. */
bool reml_raw_layout_bundle_set_v1(
    void* bundle,
    int64_t index,
    uint64_t size,
    uint64_t align,
    bool copyable
);
/** Returns a borrowed view of the requested bundle slot. */
bool reml_raw_layout_bundle_get_v1(
    void* bundle,
    int64_t index,
    reml_raw_type_layout_v1_t* out_layout
);
/** Checks whether the registry issued the given opaque raw handle without dereferencing it. */
bool reml_raw_memory_is_handle_v1(void* handle);

/** Returns the address behind a live raw handle; other pointer values are returned unchanged. */
void* reml_raw_memory_asm_address_v1(void* value);

/**
 * Registers a memory range and returns an owned `Result<(), UnsafeError>`.
 * On success, the caller owns the scope owner. Its final `dec_ref` revokes the token.
 */
void* reml_raw_memory_register_v1(
    uint64_t base,
    uint64_t byte_len,
    uint64_t initialized_len,
    bool readable,
    bool writable,
    reml_raw_pointer_token_v1_t* out_token,
    void** out_scope_owner
);
/** Creates a derived token and returns an owned `Result<(), UnsafeError>`. */
void* reml_raw_memory_offset_v1(
    reml_raw_pointer_token_v1_t token,
    uint64_t byte_offset,
    reml_raw_pointer_token_v1_t* out_token
);
/** Validates access before dereferencing and returns an owned `Result<(), UnsafeError>`. */
void* reml_raw_memory_validate_v1(
    reml_raw_pointer_token_v1_t token,
    uint64_t byte_offset,
    uint64_t element_count,
    reml_raw_type_layout_v1_t layout,
    uint32_t access,
    bool require_copy,
    uint64_t* out_address
);
/** Revokes the token explicitly and returns an owned `Result<(), UnsafeError>`. */
void* reml_raw_memory_revoke_v1(reml_raw_pointer_token_v1_t token);

/** Registers an opaque provenance handle carried as an LLVM `ptr` without dereferencing it. */
void* reml_raw_memory_register_handle_v1(
    uint64_t base,
    uint64_t byte_len,
    uint64_t initialized_len,
    bool readable,
    bool writable,
    void** out_handle,
    void** out_scope_owner
);
/** Derives an opaque handle with the same allocation identity. */
void* reml_raw_memory_offset_handle_v1(
    void* handle,
    uint64_t byte_offset,
    void** out_handle
);
/** Resolves an opaque handle to a token with a generation and validates access before dereferencing. */
void* reml_raw_memory_validate_handle_v1(
    void* handle,
    uint64_t byte_offset,
    uint64_t element_count,
    reml_raw_type_layout_v1_t layout,
    uint32_t access,
    bool require_copy,
    uint64_t* out_address
);
/** Validates a read-only C call on the current thread. On failure, starts a panic and returns NULL. */
void* reml_raw_memory_borrow_read_handle_v1(void* handle, uint64_t size, uint64_t align);
/** Registers an initialized local value for read-only access and retains the owner in the scope. */
void* reml_raw_memory_register_call_borrow_v1(uint64_t base, uint64_t size, void** scope);
/** Transfers the owner from registration to a scope initialized with NULL. */
void reml_raw_memory_track_scope_owner_v1(void** scope, void* owner);
/** Revokes all borrows held by a scope initialized with NULL. */
void reml_raw_memory_release_call_borrows_v1(void** scope);
void reml_raw_memory_release_transient_handle_v1(void* handle, void* owner);
bool reml_raw_memory_borrow_region_v1(void* handle, uint64_t length, uint64_t element_size,
                                      uint64_t align, uint32_t unit, uint32_t empty, bool writable,
                                      void** out_address);
void* reml_raw_memory_register_c_array_handle_v2(void* array, uint64_t length,
                                                 uint32_t scalar_tag, uint64_t row_length,
                                                 uint32_t unit, bool writable, void** out_owner);
/** Copies a borrowed slice of `count` contiguous integers into a temporary C region. */
void* reml_raw_memory_register_c_slice_handle_v1(const uint8_t* data, uint64_t count,
                                                 uint64_t length, uint32_t scalar_tag,
                                                 uint32_t unit, void** out_owner);
typedef struct {
    void** slot;
    void* owner;
} reml_c_array_update_v1;
void reml_raw_memory_commit_c_arrays_v1(const reml_c_array_update_v1* updates, size_t count,
                                       bool completed);

/** Adopts an owned foreign result for reference counting and releases it on the last owning reference. */
void* reml_extern_owned_pointer_adopt_v1(void* address, void (*release)(void*),
                                        uint64_t align, const uint8_t* domain, uint64_t domain_len);
void* reml_extern_owned_pointer_adopt_v2(void* address, void (*release)(void*),
                                        uint64_t align, const uint8_t* domain, uint64_t domain_len,
                                        uint64_t mutable_access);
/** Gets the address to pass to C while retaining ownership of the ForeignPtr. */
void* reml_extern_owned_pointer_borrow_v1(void* owner, uint64_t align);
/** Checks every ForeignPtr argument and commits transfers and borrows. A prepare failure discards the state. */
void* reml_extern_pointer_call_new_v1(void);
void reml_extern_pointer_call_add_v1(void* call, void* owner, uint64_t align,
                                     void (*release)(void*), const uint8_t* domain,
                                     uint64_t domain_len, uint64_t mutable_access);
void* reml_extern_pointer_call_prepare_v1(void* call);
void* reml_extern_pointer_call_address_v1(void* call, uint64_t index);
void reml_extern_pointer_call_finish_v1(void* call);
/** Returns the opaque handle address as an owned boxed Str without dereferencing the pointee. */
void* reml_raw_memory_debug_repr_handle_v1(void* handle);
/** Checks whether the live handle meets the type layout's alignment requirement. */
bool reml_raw_memory_check_alignment_handle_v1(
    void* handle,
    uint64_t align
);
/** Validates explicit bounds and the registered allocation range and returns an owned Result. */
void* reml_raw_memory_bounds_check_handle_v1(
    void* handle,
    int64_t offset,
    uint64_t lower,
    uint64_t upper
);
/** Validates and reads a concrete Copy value, returning an owned Result. */
void* reml_raw_memory_read_handle_v1(
    void* handle,
    uint64_t size,
    uint64_t align,
    bool copyable,
    uint32_t value_kind
);
/** Reads a value with all Copy and read validation except alignment. */
void* reml_raw_memory_read_unaligned_handle_v1(
    void* handle,
    uint64_t size,
    uint64_t align,
    bool copyable,
    uint32_t value_kind
);
/** Promotes a live opaque handle to a non-null token. */
void* reml_raw_memory_require_non_null_handle_v1(void* handle);
/** Commits a spilled Copy value to the validated destination. */
void* reml_raw_memory_write_handle_v1(
    void* dst_handle,
    uint64_t value_address,
    uint64_t size,
    uint64_t align,
    bool copyable,
    bool require_alignment
);
/** Validates both handles and copies the bytes between them. */
void* reml_raw_memory_copy_handle_v1(
    void* src_handle,
    void* dst_handle,
    uint64_t count,
    uint64_t size,
    uint64_t align,
    bool copyable,
    bool allow_overlap
);
/** Fills the validated destination with copies of a spilled Copy value. */
void* reml_raw_memory_fill_handle_v1(
    void* dst_handle,
    uint64_t value_address,
    uint64_t count,
    uint64_t size,
    uint64_t align,
    bool copyable
);

/* std.io dynamic trait adapters. Inputs are borrowed and Results have independent owners. */
void* reml_std_io_buffered(void* reader, int64_t capacity);
void* reml_std_io_buffered_with_reader_v1(void* reader, int64_t capacity, void* callback);
void* reml_io_with_reader_propagating(void* path, void* closure);
void* reml_io_with_writer_propagating(void* path, void* closure);
void* reml_std_io_reader_read_v1(void* reader, void* buffer);
void* reml_std_io_reader_read_buffer_v2(void* reader, void* buffer);
void* reml_std_io_file_reader_read_buffer_v2(void* reader, void* buffer);
void* reml_std_io_stream_read_v2(void* reader, int64_t max_bytes, void* callback);
void* reml_std_io_reader_read_exact_v1(void* reader, int64_t size);
void* reml_std_io_writer_write_v1(void* writer, void* buffer);
void* reml_std_io_writer_flush_v1(void* writer);
void* reml_std_io_file_reader_read_v1(void* reader, void* buffer);
void* reml_std_io_file_reader_read_exact_v1(void* reader, int64_t size);
void* reml_std_io_file_writer_write_v1(void* writer, void* buffer);
void* reml_std_io_file_writer_flush_v1(void* writer);
void* reml_closure__reml_std_io_file_reader_read_v1(void* env, int64_t argc, void** argv);
void* reml_closure__reml_std_io_file_reader_read_exact_v1(void* env, int64_t argc, void** argv);
void* reml_closure__reml_std_io_file_writer_write_v1(void* env, int64_t argc, void** argv);
void* reml_closure__reml_std_io_file_writer_flush_v1(void* env, int64_t argc, void** argv);
void* reml_std_io_stream_flush_v1(void* writer, void* callback);
void* reml_std_io_stream_open_reader(void* path);
void* reml_std_io_stream_open_writer(void* path, void* options);
void* reml_std_io_stream_read_v1(void* reader, int64_t max_bytes, void* callback);
void* reml_std_io_stream_read_exact_v1(void* reader, int64_t size, void* callback);
void* reml_std_io_stream_write_v1(void* writer, void* bytes, void* callback);
void* reml_std_io_stream_write_all_v1(void* writer, void* bytes, void* callback);
void* reml_std_io_write_bytes(void* path, void* bytes, void* options);

/* ========== Literal ABI (Phase 2) ========== */

/**
 * Reml Char type (Unicode scalar value).
 *
 * Valid values are U+0000 through U+10FFFF, excluding surrogates.
 * The ABI represents a Char as a 32-bit scalar.
 */
typedef uint32_t reml_char_t;

/**
 * Minimal ABI for Reml Tuple.
 *
 * Memory layout:
 *   [reml_object_header_t] [reml_tuple_t payload]
 *
 * `items` points to an array of `void*` slots containing reference-counted
 * heap pointers. Non-pointer values are boxed before storage.
 * The array is allocated with malloc or calloc and freed on destruction.
 */
typedef struct {
    int64_t len;    ///< Number of elements.
    void** items;   ///< Array of element pointers.
} reml_tuple_t;

/* ========== Tuple API (Phase 3) ========== */

/**
 * Creates a tuple for a Tuple literal.
 *
 * @param len Number of elements.
 * @param items Array of element pointers, which may be NULL when len is zero.
 * @return New Tuple object as an opaque pointer.
 *
 * @note Calls `inc_ref` on each element and `dec_ref` on destruction.
 */
void* reml_tuple_from(int64_t len, void** items);

/**
 * Gets a pointer to a Tuple element.
 *
 * @param tuple_ptr Pointer to the Tuple object.
 * @param index Zero-based element index.
 * @return Pointer to the element.
 */
void* reml_tuple_get(void* tuple_ptr, int64_t index);

/**
 * Minimal ABI for Reml Record.
 *
 * Memory layout:
 *   [reml_object_header_t] [reml_record_t payload]
 *
 * The backend determines the order of `values` using canonical field names.
 * Each value slot stores a reference-counted heap pointer.
 * The array is allocated with malloc or calloc and freed on destruction.
 */
typedef struct {
    int64_t field_count; ///< Number of fields.
    void** values;       ///< Array of value pointers.
} reml_record_t;

/**
 * Minimal ABI for Reml Array.
 *
 * Memory layout:
 *   [reml_object_header_t] [reml_array_t payload]
 *
 * `items` points to an array of `void*` slots containing reference-counted elements.
 * The array is allocated with malloc or calloc and freed on destruction.
 * Phase 3 may use metadata to support non-pointer elements.
 */
typedef struct {
    int64_t len;    ///< Number of elements.
    void** items;   ///< Array of element pointers.
} reml_array_t;

/**
 * Minimal ABI for Reml Closure.
 *
 * Memory layout:
 *   [reml_object_header_t] [reml_closure_t payload]
 *
 * `env` points to the closure environment, a reference-counted heap object or NULL.
 * `code_ptr` is a function pointer. A layout-aware closure also accepts a fourth,
 * borrowed argument containing the layouts for that invocation.
 *
 * `typed_entry` is a second entry point that takes `env` and then the arguments as unboxed values,
 * and returns an unboxed value. `typed_signature` identifies its parameter and result types.
 * It is 0 when there is no such entry. Generated code reads both fields directly
 * (`codegen/typed_closure.rs` in the LLVM backend), so keep the field order in step with it.
 */
typedef struct {
    void* env;       ///< Environment pointer, which may be NULL.
    void* code_ptr;  ///< Opaque function pointer.
    bool needs_call_layouts;
    bool supports_owned_args;
    void* creator_layouts;
    void* typed_entry;
    uint64_t typed_signature;
} reml_closure_t;

/* ========== Continuation frames (Phase 2) ========== */

typedef struct reml_resume_frame reml_resume_frame_t;

typedef void* (*reml_resume_fn)(reml_resume_frame_t* frame, void* payload);

struct reml_resume_frame {
    reml_resume_fn fn;  ///< Resume function.
    void* data;         ///< Extension data for the continuation frame or trampoline.
    uint64_t resume_id; ///< Scheduler-assigned resume ID, or zero if unset.
    uint8_t resumed;    ///< One-shot status. Zero means unused, and one means consumed.
};

/* ========== Generator (Phase 2.3) ========== */

typedef struct {
    void* thunk;                       ///< Closure that implements the generator body.
    reml_resume_frame_t* resume_slot;  ///< Resume frame to run next.
    reml_resume_frame_t* resume_to_dispose; ///< Consumed frame to destroy after restoration.
    void* last_value;                  ///< Most recent yielded value.
    void* stack_high;                  ///< Stack top restored by the yield continuation.
    uint8_t done;                      ///< Completion flag, set to one when finished.
} reml_generator_t;

/**
 * Minimal implementation for Generator.from_fn.
 *
 * The closure has type `() -> Option<T>`.
 */
typedef struct {
    uint64_t magic;
    void* closure;
    uint8_t done;
} reml_generator_from_fn_t;

/** Transfers ownership of the next element to out. A NULL element also returns true. */
bool reml_generator_from_fn_pull(void* generator, bool propagating, void** out);

/** Borrows the arguments and returns ownership of the accumulated value on success. A panic generation change signals failure. */
void* reml_iter_fold_propagating(void* iter, void* init, void* closure);

/**
 * Minimal adapter for `std.collections.iter.from_generator`.
 */
typedef struct {
    uint64_t magic;
    void* generator;
    uint8_t kind; ///< 0=REML_TAG_GENERATOR, 1=REML_TAG_GENERATOR_FN
} reml_iter_adapter_t;

/* ========== Fiber / Runtime Context (Phase 2.2) ========== */

typedef enum {
    REML_FIBER_STATUS_RUNNING = 0,
    REML_FIBER_STATUS_SUSPENDED = 1,
    REML_FIBER_STATUS_DONE = 2,
} reml_fiber_status_t;

typedef struct reml_fiber_context {
    uint64_t fiber_id;
    reml_effect_stack_t* effect_stack;
    reml_fiber_status_t status;
    struct reml_effect_defer* effect_defer_top;
} reml_fiber_context_t;

/**
 * Gets the current fiber.
 *
 * @return Current fiber context, or NULL if none is set.
 */
reml_fiber_context_t* reml_fiber_current(void);

/**
 * Switches the current fiber.
 *
 * @param next Fiber to switch to. NULL selects the root stack.
 * @return Previous fiber context.
 */
reml_fiber_context_t* reml_fiber_switch(reml_fiber_context_t* next);

/**
 * Enables or disables fiber-local TLS for the single-fiber fallback.
 *
 * @param enabled Set to one to use TLS or zero to use global storage.
 */
void reml_fiber_set_tls_enabled(int enabled);

/**
 * Checks whether fiber-local TLS is enabled.
 *
 * @return One if enabled, zero if disabled.
 */
int reml_fiber_tls_enabled(void);

/* ========== Fiber scheduler (Phase 2.2) ========== */

typedef struct reml_scheduler reml_scheduler_t;

/**
 * @brief Creates a cooperative scheduler.
 *
 * @return Newly created scheduler.
 *
 * @note Calls `panic` if allocation fails.
 */
reml_scheduler_t* reml_scheduler_new(void);

/**
 * @brief Frees the scheduler and its internal queues.
 *
 * @param[in] sched Scheduler to free. A null pointer is a no-op.
 */
void reml_scheduler_free(reml_scheduler_t* sched);

/**
 * @brief Returns the scheduler identifier.
 *
 * @param[in] sched Scheduler to query.
 * @return Scheduler identifier, or zero if `sched == NULL`.
 */
uint64_t reml_sched_id(reml_scheduler_t* sched);

/**
 * @brief Assigns an identifier to a resume frame.
 *
 * @param[in,out] sched Scheduler that allocates the identifier.
 * @param[in,out] resume Resume frame that receives the identifier.
 * @return Assigned identifier, or zero if the input is invalid.
 */
uint64_t reml_sched_assign_resume_id(reml_scheduler_t* sched, reml_resume_frame_t* resume);

/**
 * @brief Appends a fiber and its resume frame to the runnable queue.
 *
 * @param[in,out] sched Scheduler to update. A null pointer is a no-op.
 * @param[in] fiber Fiber to append, which may be NULL.
 * @param[in,out] resume Associated resume frame, which may be NULL.
 *
 * @note Calls `panic` if node allocation fails.
 */
void reml_sched_enqueue(reml_scheduler_t* sched,
                        reml_fiber_context_t* fiber,
                        reml_resume_frame_t* resume);

/**
 * @brief Removes a fiber and its resume frame from the head of the runnable queue.
 *
 * @param[in,out] sched Scheduler to update.
 * @param[out] fiber Receives the dequeued fiber. May be NULL.
 * @param[out] resume Receives the dequeued resume frame. May be NULL.
 * @return True on success, or false if the queue is empty or the input is invalid.
 */
bool reml_sched_dequeue(reml_scheduler_t* sched,
                        reml_fiber_context_t** fiber,
                        reml_resume_frame_t** resume);

/**
 * @brief Moves a fiber to the parked queue.
 *
 * @param[in,out] sched Scheduler to update. A null pointer is a no-op.
 * @param[in] fiber Fiber to park, which may be NULL.
 */
void reml_sched_park(reml_scheduler_t* sched, reml_fiber_context_t* fiber);

/**
 * @brief Removes the given fiber from the parked queue.
 *
 * @param[in,out] sched Scheduler to update. A null pointer is a no-op.
 * @param[in] fiber Fiber to remove, which may be NULL.
 */
void reml_sched_wake(reml_scheduler_t* sched, reml_fiber_context_t* fiber);

/**
 * @brief Returns the length of the runnable queue.
 *
 * @param[in] sched Scheduler to query.
 * @return Number of runnable entries, or zero if `sched == NULL`.
 */
size_t reml_sched_queue_depth(reml_scheduler_t* sched);

/**
 * Records fiber.queue_depth for auditing through Rust's AuditEnvelope.
 *
 * @param[in] depth Runnable queue length.
 * @param[in] scheduler_id ID of the scheduler being audited.
 */
void reml_std_system_audit_fiber_queue_depth(size_t depth, uint64_t scheduler_id);

/**
 * @brief Records an audit event when a fiber starts for the first time.
 *
 * @param[in] fiber_id ID of the fiber that started.
 */
void reml_fiber_mark_started(uint64_t fiber_id);

/**
 * @brief Records fiber creation in the audit log.
 *
 * @param[in] fiber_id ID of the created fiber.
 * @param[in] parent_id Parent fiber ID, or zero if unknown.
 * @param[in] scheduler_id Scheduler ID.
 * @param[in] resume_id First resume ID.
 * @param[in] effect_stack Effect stack address.
 */
void reml_std_system_audit_fiber_spawned(uint64_t fiber_id, uint64_t parent_id,
                              uint64_t scheduler_id, uint64_t resume_id,
                              uint64_t effect_stack);

/**
 * @brief Records a fiber yield in the audit log.
 *
 * @param[in] fiber_id ID of the fiber that yielded.
 * @param[in] scheduler_id Scheduler ID.
 * @param[in] resume_id Pending resume ID.
 * @param[in] queue_depth Runnable queue length at the time of recording.
 */
void reml_std_system_audit_fiber_yielded(uint64_t fiber_id, uint64_t scheduler_id, uint64_t resume_id,
                              size_t queue_depth);

/**
 * @brief Records fiber completion in the audit log.
 *
 * @param[in] fiber_id ID of the completed fiber.
 * @param[in] scheduler_id Scheduler ID.
 * @param[in] resume_id Resume ID at completion.
 * @param[in] status Completion status.
 * @param[in] result_kind Return value kind code.
 */
void reml_std_system_audit_fiber_completed(uint64_t fiber_id, uint64_t scheduler_id, uint64_t resume_id,
                                reml_fiber_status_t status, uint32_t result_kind);

/**
 * @brief Records an event when a fiber is parked.
 *
 * @param[in] fiber_id ID of the parked fiber.
 * @param[in] scheduler_id Scheduler ID.
 * @param[in] resume_id Resume ID at the time of parking.
 * @param[in] join_target_id ID of the fiber being joined, or zero if unset.
 * @param[in] queue_depth Runnable queue length at the time of recording.
 */
void reml_std_system_audit_fiber_parked(uint64_t fiber_id, uint64_t scheduler_id, uint64_t resume_id,
                             uint64_t join_target_id, size_t queue_depth);

/**
 * @brief Records resumption of a parked fiber in the audit log.
 *
 * @param[in] fiber_id ID of the resumed fiber.
 * @param[in] scheduler_id Scheduler ID.
 * @param[in] resume_id Resume ID at resumption.
 * @param[in] join_target_id Associated join target fiber ID, or zero if unset.
 * @param[in] queue_depth Runnable queue length at the time of recording.
 */
void reml_std_system_audit_fiber_woken(uint64_t fiber_id, uint64_t scheduler_id, uint64_t resume_id,
                            uint64_t join_target_id, size_t queue_depth);

/**
 * Disposes of the fiber handle, reclaiming it if it has not been joined.
 *
 * @param fiber_handle Fiber handle.
 */
void reml_thread_fiber_drop(void* fiber_handle);

/**
 * @brief Records disposal of an unjoined fiber in the audit log.
 *
 * @param[in] fiber_id ID of the fiber being disposed of.
 * @param[in] scheduler_id Scheduler ID.
 * @param[in] resume_id Last resume ID.
 * @param[in] result_kind Result kind code.
 */
void reml_std_system_audit_fiber_dropped(uint64_t fiber_id, uint64_t scheduler_id, uint64_t resume_id,
                              uint32_t result_kind);

/**
 * Records a runtime.fiber stage mismatch with its audit metadata.
 *
 * @return One if recorded, zero otherwise.
 */
int reml_runtime_emit_fiber_stage_mismatch(void);

/* ========== Record API (Phase 3) ========== */

/**
 * Creates a record for a Record literal.
 *
 * @param field_count Number of fields.
 * @return New Record object as an opaque pointer.
 *
 * @note Pass reference-counted `values` slots in canonical field order.
 * @note Calls `inc_ref` for each field value and `dec_ref` on destruction.
 */
void* reml_record_from(int64_t field_count, void** values);

/** Retains the field values and appends zeroed, naturally aligned C ABI storage. */
void* reml_c_struct_record_from_v1(int64_t field_count, void** values, uint64_t size, uint64_t alignment);
/** Returns the C ABI storage of a live C structure. */
void* reml_c_struct_storage_v1(void* value);

/** Borrows the field from the canonical record slot. */
void* reml_record_get(void* record, int64_t index);
void* reml_record_from_owned(int64_t count, void** fields);
bool reml_record_get_checked(void* value, size_t index, size_t expected_fields, void** out_field);
bool reml_record_replace_field(void* record_ptr, size_t index, void* value);
bool reml_duration_decode(void* value, uint64_t* out_seconds, uint32_t* out_nanos);
void* reml_list_from_ptrs(void* const* values, size_t count);
void* reml_list_from_owned(void** values, size_t count);
void* List_u002Erange(int64_t start, int64_t end);
void* List_u002Epop_front(void* list);
void* std_u002Ecollections_u002Elist_u002Epop_front(void* list);

/* ========== Array API (Phase 3) ========== */

/**
 * Creates an array for an Array literal.
 *
 * @param len Number of elements.
 * @param items Array of element pointers, which may be NULL when len is zero.
 * @return New Array object as an opaque pointer.
 *
 * @note Calls `inc_ref` on each element and `dec_ref` on destruction.
 */
void* reml_array_from(int64_t len, void** items);
void* reml_array_from_bytes(const uint8_t* bytes, int64_t len);
void* reml_std_collections_array_map_v1(void* array, void* callback);
void reml_fixed_array_write_checked_v1(void** slot, int64_t index, void* value);
void reml_fixed_matrix_write_checked_v1(void** slot, int64_t row, int64_t column, void* value);
int64_t reml_array_length(void* value);
void* reml_array_get(void* value, int64_t index);
/** Borrows an element. A valid result may be NULL, so the caller checks the panic generation. */
void* reml_array_get_propagating(void* value, int64_t index);
void* reml_list_from_values_v1(int64_t length, void* const* values);
void* reml_list_index_v1(void* list, int64_t index);
void* reml_list_index_propagating_v1(void* list, int64_t index);
void* reml_list_slice_v1(void* list, int64_t front, int64_t back);
void* reml_array_slice(void* value, int64_t front, int64_t back);

/* ========== Closure API (Phase 4) ========== */

/**
 * Creates a closure object.
 *
 * @param env Closure environment, a reference-counted heap pointer or NULL.
 * @param code_ptr Opaque function pointer.
 * @return New Closure object as an opaque pointer.
 *
 * @note Retains a non-null `env` with `inc_ref`.
 * @note Calls `dec_ref` on `env` on destruction.
 */
void* reml_closure_new(void* env, void* code_ptr);
/** Also stores an entry point for unboxed values. `typed_signature` must not be 0. */
void* reml_closure_new_with_typed_entry_v1(
    void* env, void* code_ptr, void* typed_entry, uint64_t typed_signature);
/** Closure entry point type: `void* (*)(void* env, int64_t argc, void** argv, void* layouts)`. */
void* reml_closure_new_with_layouts_v1(void* env, void* code_ptr);
/** 生成時の表を保持し、呼び出し時に埋まった表を4番目の引数として借用する。 */
void* reml_closure_new_with_creator_layouts_v1(void* env, void* code_ptr, void* creator_layouts);
void* reml_closure_bind_creator_layouts_v1(void* value, void* invocation_layouts);

/**
 * Gets the closure's environment pointer.
 *
 * @param closure_ptr Pointer to the Closure object.
 * @return Environment pointer, which may be NULL.
 */
void* reml_closure_env(void* closure_ptr);

/**
 * Gets the closure's function pointer.
 *
 * @param closure_ptr Pointer to the Closure object.
 * @return Function pointer.
 */
void* reml_closure_code_ptr(void* closure_ptr);

/**
 * @brief Creates a generator object from its body closure.
 *
 * @param[in] thunk Non-null generator body closure.
 * @return Newly created generator object.
 *
 * @note Retains `thunk` with `inc_ref`.
 * @note Calls `panic` if `thunk == NULL`.
 */
void* reml_generator_new(void* thunk);

/**
 * @brief Transfers ownership of a yielded value to the active generator and suspends it.
 * @param[in] payload Owned value, which may be null for Unit.
 */
void reml_generator_yield_owned(void* payload);

/**
 * @brief Advances the generator by one step and returns the yielded value.
 *
 * @param[in] generator_ptr Non-null generator object.
 * @return Next yielded value, or NULL at completion.
 *
 * @note Calls `panic` if `generator_ptr == NULL`.
 */
void* reml_generator_next(void* generator_ptr);

/**
 * @brief Advances a generator, including when the yielded value is Unit.
 * @param[in] generator_ptr Non-null generator object.
 * @param[out] value Receives ownership of the yielded value when the function returns true.
 * @return True when a value was yielded, or false at completion.
 */
bool reml_generator_pull(void* generator_ptr, void** value);

/**
 * @brief Releases the references held internally by the generator.
 *
 * @param[in] generator_ptr Generator to destroy. A null pointer is a no-op.
 */
void reml_generator_drop(void* generator_ptr);

/* ========== resume API (Phase 2) ========== */

/**
 * Creates a resume frame (proof of concept for an identity continuation).
 *
 * @param fn Resume function.
 * @param data Extension data for Phase 2.5 and later.
 * @return Pointer to the resume frame.
 */
reml_resume_frame_t* reml_resume_frame_new(reml_resume_fn fn, void* data);

/**
 * Runs the resume frame, enforcing one-shot use.
 *
 * @param resume_ptr reml_resume_frame_t*
 * @param payload Argument to the resume function.
 * @return Result of resuming.
 */
void* reml_resume_invoke(void* resume_ptr, void* payload);

/**
 * @brief Destroys the resume frame and its retained continuation data.
 *
 * @param[in] frame Frame to destroy. A null pointer is a no-op.
 */
void reml_resume_frame_dispose(reml_resume_frame_t* frame);

/**
 * Initializes the stack base for effect continuations.
 *
 * @param stack_base Current upper stack address.
 */
void reml_effect_stack_set_stack_base(void* stack_base);

/** Callback that runs the handle target inside a delimited scope. */
typedef void* (*reml_effect_handle_target_fn)(void* scope_ptr, void* env_ptr);

/** Runs the handle target and returns the result of a non-resuming handler to the handle boundary. */
void* reml_effect_handle_run(reml_effect_handle_target_fn target, void* env_ptr);
/** Takes ownership of the capture tuple for the life of the delimited scope. */
void* reml_effect_handle_run_owned_v1(reml_effect_handle_target_fn target, void* env_ptr);
/** `handle` の対象の計算から、外側の関数やループへ抜ける制御。生成コードと同じ並びにする。 */
typedef struct reml_handle_escape {
    uint64_t kind;   /* 0 は通常の完了 */
    void* value;     /* 箱に入れた値。ないときは NULL */
} reml_handle_escape_t;

/** `try` の失敗を外側の関数へ伝える `kind`。ほかの種類の意味は生成コードだけが使う。 */
#define REML_HANDLE_ESCAPE_PROPAGATE 2u

/** `reml_effect_handle_run_owned_v1` と同じ。対象が外側へ抜けたら、その種類と値を `escape` に入れる。 */
void* reml_effect_handle_run_escaping_v1(
    reml_effect_handle_target_fn target, void* env_ptr, reml_handle_escape_t* escape
);
void reml_effect_handle_escape_v1(void* scope, uint64_t kind, void* value);
void reml_effect_handle_escape_scope_error_v1(void* scope);
void reml_effect_handle_take_escape(void* scope, reml_handle_escape_t* escape);
void* reml_effect_resume_return_if_needed(void* scope, void* value);

/** 呼び出し元のスタック上に置く、放棄時の後始末の登録。 */
typedef struct reml_effect_defer {
    struct reml_effect_defer* previous;
    void (*action)(void* env);
    void* env;
} reml_effect_defer_t;

void reml_effect_defer_push(reml_effect_defer_t* defer, void (*action)(void*), void* env);
void reml_effect_defer_pop(reml_effect_defer_t* defer);
/** Unregisters a specific action while leaving the remaining unwind order intact. */
void reml_effect_defer_remove_v1(reml_effect_defer_t* defer);
/** Clears and releases the owning Reml value stored in a lexical scope slot. */
void reml_effect_release_owner_slot_v1(void* env);
void reml_effect_release_string_slot_v1(void* env);

/**
 * Internal trampoline for resuming a continuation.
 *
 * @param frame Resume frame.
 * @param payload Argument to the resume function.
 * @return Result of resuming. Usually transfers control with a long jump.
 */
void* reml_resume_trampoline(reml_resume_frame_t* frame, void* payload);

/**
 * Registers a resume operation from the async scheduler.
 *
 * @param resume_ptr reml_resume_frame_t*
 * @param value Value passed to the resume operation.
 */
void reml_std_concurrency_task_schedule_resume(void* resume_ptr, void* value);

/**
 * Marks the current thread as an async scheduler thread.
 *
 * @param enabled Set to one to mark the thread or zero to clear the mark.
 */
void reml_std_concurrency_task_set_scheduler_thread(int enabled);

/* P50 canonical channel surface. Cancellation NULL denotes `none`. */
void* reml_std_concurrency_channel_bounded(int64_t capacity);
int64_t reml_std_concurrency_channel_capacity(void* sender);
void reml_std_concurrency_channel_close(void* sender);
bool reml_std_concurrency_channel_is_closed(void* receiver);
void* reml_std_concurrency_channel_receive(void* receiver, void* cancellation);
void* reml_std_concurrency_channel_send(void* sender, void* value, void* cancellation);
void* reml_std_concurrency_channel_try_receive(void* receiver);
void* reml_std_concurrency_channel_try_send(void* sender, void* value);
void* reml_std_concurrency_stream_from_receiver(void* receiver);
void* reml_std_concurrency_stream_map(void* stream, void* transform);
void* reml_std_concurrency_stream_filter(void* stream, void* predicate);
void* reml_std_concurrency_stream_buffer(void* stream, int64_t capacity, void* ordering);
void reml_std_concurrency_stream_cancel(void* stream, void* reason);
void* reml_std_concurrency_stream_collect(void* stream, int64_t limit, void* cancellation);
void* reml_std_concurrency_stream_next(void* stream, void* cancellation);
void* reml_std_concurrency_stream_pipe(void* stream, void* sender, void* cancellation);
void* reml_std_concurrency_sync_acquire(void* semaphore, int64_t permits, void* deadline);
void* reml_std_concurrency_sync_barrier(int64_t parties);
void* reml_std_concurrency_sync_lock(void* mutex, void* deadline);
void* reml_std_concurrency_sync_mutex(void* value);
void* reml_std_concurrency_sync_once(void* init);
void* reml_std_concurrency_sync_read(void* lock, void* deadline);

/* ========== Async scheduler helpers (Phase 2.1) ========== */

/**
 * Simulates timer or I/O waits on the scheduler thread.
 *
 * @param ms Wait duration in milliseconds.
 * @return Always zero. The integer return type allows future extensions.
 */
int reml_std_concurrency_task_sleep_ms(int64_t ms);

/**
 * Simulates an I/O wait using sleep-compatible behavior.
 *
 * @param ms Wait duration in milliseconds.
 * @return Always zero. The integer return type allows future extensions.
 */
int reml_std_concurrency_task_wait_io_ms(int64_t ms);

/**
 * Resets the async scheduler's environment variable cache so it can be reloaded.
 * Intended primarily for tests.
 */
void reml_std_concurrency_task_scheduler_reset_config_cache(void);

/**
 * Creates an opaque cancellation token.
 *
 * @return Pointer to the cancellation token.
 */
void* reml_std_concurrency_task_cancel_token_new(void);

/**
 * Releases a cancellation token.
 *
 * @param token_ptr Pointer created by reml_std_concurrency_task_cancel_token_new.
 * @return Always zero.
 */
int reml_std_concurrency_task_cancel_token_free(void* token_ptr);

/**
 * Marks a cancellation token as canceled.
 *
 * @param token_ptr cancel token
 * @return Always zero.
 */
int reml_std_concurrency_task_cancel_token_cancel(void* token_ptr);

/**
 * Waits while monitoring a cancellation token and returns one if canceled.
 *
 * @param ms Wait duration in milliseconds.
 * @param token_ptr cancel token
 * @return One if canceled, zero if the wait completed.
 */
int reml_std_concurrency_task_sleep_ms_cancelable(int64_t ms, void* token_ptr);

/**
 * Cancels the token after the given delay on a separate thread.
 *
 * @param ms Wait duration in milliseconds.
 * @param token_ptr cancel token
 * @return Always zero.
 */
int reml_std_concurrency_task_cancel_after_ms(int64_t ms, void* token_ptr);

/* ========== Async cancel token handle helpers ========== */

/**
 * @brief Creates a cancellation token represented as an Int handle.
 *
 * @return Boxed Int containing the token pointer.
 */
void* reml_std_concurrency_task_cancel_token_new_handle(void);

/**
 * @brief Releases a cancellation token represented as an Int handle.
 *
 * @param[in] token_handle Boxed Int containing the token pointer.
 * @return Always zero.
 */
int reml_std_concurrency_task_cancel_token_free_handle(void* token_handle);

/**
 * @brief Marks a cancellation token represented as an Int handle as canceled.
 *
 * @param[in] token_handle Boxed Int containing the token pointer.
 * @return Always zero.
 */
int reml_std_concurrency_task_cancel_token_cancel_handle(void* token_handle);

/** Returns one if the Int handle is canceled, or zero if it is NULL or not canceled. */
int reml_std_concurrency_task_cancel_token_is_cancelled_handle(void* token_handle);

/**
 * @brief Performs a cancelable sleep using a token represented as an Int handle.
 *
 * @param[in] ms Wait duration in milliseconds.
 * @param[in] token_handle Boxed Int containing the token pointer, which may be NULL.
 * @return One if canceled, zero on normal completion.
 */
int reml_std_concurrency_task_sleep_ms_cancelable_handle(int64_t ms, void* token_handle);

/**
 * @brief Schedules cancellation of the token represented as an Int handle.
 *
 * @param[in] ms Delay in milliseconds.
 * @param[in] token_handle Boxed Int containing the token pointer, which may be NULL.
 * @return Always zero.
 */
int reml_std_concurrency_task_cancel_after_ms_handle(int64_t ms, void* token_handle);

/* ========== Async TaskScope helpers (Phase 3-1 foundation) ========== */

/**
 * Registers a TaskScope and sets it as the default for the current thread.
 *
 * @param origin Origin label, which may be NULL.
 * @return ID of the created scope. Zero is invalid.
 */
uint64_t reml_std_concurrency_task_scope_begin(const char* origin);

/**
 * Registers a TaskScope and applies TaskScopeOptions.
 *
 * @param options_value TaskScopeOptions record, which may be NULL.
 * @param default_origin Default origin when options are absent. May be NULL.
 * @return ID of the created scope. Zero is invalid.
 */
uint64_t reml_std_concurrency_task_scope_begin_with_options(void* options_value,
                                                             const char* default_origin);

/** Validates TaskScopeOptions and runs the body and scope cleanup in one frame. */
void* reml_std_concurrency_task_scope_run_with_options(void* options_value,
                                                       void* body,
                                                       const char* default_origin);

/** Runs a scope with runtime-generated errors in the Reml structural field order. */
void* reml_std_concurrency_task_scope_run_structural(void* options_value,
                                                    void* body,
                                                    const char* default_origin);

/**
 * Gets the current thread's TaskScope ID, or zero if unset.
 */
uint64_t reml_std_concurrency_task_scope_current(void);

/**
 * Switches the current thread's default TaskScope.
 *
 * @param scope_id Scope ID, or zero to clear it.
 */
void reml_std_concurrency_task_scope_enter(uint64_t scope_id);

/**
 * Clears the current thread's TaskScope.
 *
 * @param scope_id Clears the current scope if the IDs match, or unconditionally if zero.
 */
void reml_std_concurrency_task_scope_leave(uint64_t scope_id);

/**
 * Associates a cancellation token with the task handle.
 * Cleanup uses the token to attempt cancellation when it times out.
 *
 * @param task_value Task handle or spawn result tuple.
 * @param token_value Cancellation token, as a boxed handle or a raw pointer.
 * @return One if the association succeeded, zero otherwise.
 */
int reml_std_concurrency_task_bind_cancel_token(void* task_value, void* token_value);

/**
 * Marks a TaskScope as finished.
 *
 * @param scope_id scope ID
 */
void reml_std_concurrency_task_scope_end(uint64_t scope_id);

/**
 * Takes a snapshot of tasks in the TaskScope that have yet to be collected.
 *
 * @param scope_id scope ID
 * @param out_total Total uncollected tasks. May be NULL.
 * @param out_completed Completed tasks that have yet to be joined. May be NULL.
 * @param out_pending Tasks still running. May be NULL.
 * @return One on success, zero for an invalid scope.
 */
int reml_std_concurrency_task_scope_snapshot(uint64_t scope_id,
                                   int64_t* out_total,
                                   int64_t* out_completed,
                                   int64_t* out_pending);

/**
 * Gets the cleanup counts for a TaskScope.
 *
 * @param scope_id scope ID
 * @param out_joined Number collected by joining. May be NULL.
 * @param out_cancelled Number collected by canceling. May be NULL.
 * @param out_leaked Number of detected leaks. May be NULL.
 * @return One on success, zero for an invalid scope.
 */
int reml_std_concurrency_task_scope_cleanup_stats(uint64_t scope_id,
                                        int64_t* out_joined,
                                        int64_t* out_cancelled,
                                        int64_t* out_leaked);

/* ========== Async tuple payload helpers ========== */

/**
 * Creates a tuple payload for the async scheduler.
 *
 * @param ms_handle Boxed Int wait duration in milliseconds.
 * @return (op, ms) tuple
 */
void* reml_std_concurrency_task_payload_sleep_ms(void* ms_handle);

/**
 * Creates a tuple payload for an I/O wait.
 *
 * @param ms_handle Boxed Int wait duration in milliseconds.
 * @return (op, ms) tuple
 */
void* reml_std_concurrency_task_payload_wait_io_ms(void* ms_handle);

/**
 * Creates a sleep payload with a cancellation token.
 *
 * @param ms_handle Boxed Int wait duration in milliseconds.
 * @param token_handle Boxed cancellation token handle.
 * @return (op, ms, token) tuple
 */
void* reml_std_concurrency_task_payload_sleep_ms_cancelable(void* ms_handle, void* token_handle);

/**
 * Creates a payload that cancels the token after the given delay.
 *
 * @param ms_handle Boxed Int delay in milliseconds.
 * @param token_handle Boxed cancellation token handle.
 * @return (op, ms, token) tuple
 */
void* reml_std_concurrency_task_payload_cancel_after_ms(void* ms_handle, void* token_handle);

/**
 * Creates a timeout payload.
 *
 * @param future_payload Future payload to monitor, as a closure or an operation tuple.
 * @param limit_ms_handle Boxed Int timeout in milliseconds.
 * @param origin_handle Boxed String timeout origin. NULL selects the default.
 * @return (op, future_payload, limit_ms, origin) tuple
 */
void* reml_std_concurrency_task_payload_timeout(
    void* future_payload,
    void* limit_ms_handle,
    void* origin_handle
);

/**
 * Returns the value from the resume operation to the handler when needed.
 *
 * @param value Final result of the resumed continuation.
 * @return The input value if control need not return to the handler.
 */
void* reml_std_concurrency_task_resume_return_if_needed(void* value);

/**
 * Minimal effect diagnostic output (proof of concept).
 *
 * @param code Diagnostic code.
 * @param message Additional message.
 */
void reml_std_system_diagnostics_emit_effect(const char* code, const char* message);

/**
 * @brief Emits an effect diagnostic with metadata.
 *
 * @param[in] code Diagnostic code.
 * @param[in] message Additional message.
 * @param[in] metadata_json JSON metadata, which may be NULL.
 */
void reml_std_system_diagnostics_emit_effect_with_metadata(
    const char* code,
    const char* message,
    const char* metadata_json
);

/**
 * Minimal effect audit event output (proof of concept).
 *
 * @param event Audit event name.
 */
void reml_std_system_audit_emit_effect(const char* event);

/**
 * @brief Emits an effect audit event with metadata.
 *
 * @param[in] event Audit event name.
 * @param[in] metadata_json JSON metadata, which may be NULL.
 */
void reml_std_system_audit_emit_effect_with_metadata(const char* event, const char* metadata_json);

/* ========== Internal std.parse precedence builder ========== */

/**
 * @brief Creates an internal object that holds a `std.parse` precedence builder.
 *
 * @param[in] builder_ptr Opaque pointer to the backend builder.
 * @return Object with type tag `REML_TAG_OP_LEVEL`.
 */
void* reml_op_level_new(void* builder_ptr);

/* ========== Reference-counted values (Phase 3) ========== */

/**
 * Values managed by reference counting.
 *
 * - Heap objects allocated by mem_alloc are reference-counted.
 * - Immediate i64, bool, float, and char values have no reference count.
 * - Primitives boxed by the box_* API are reference-counted.
 * - The items and values arrays of tuples, records, and arrays store reference-counted element pointers.
 */

/* ========== String ABI (Phase 2) ========== */

/**
 * C representation of the Reml String type.
 * LLVM IR represents the value as { ptr, i64 }.
 */
typedef struct {
    const char* data;  ///< Pointer to the string data.
    int64_t length;    ///< Length of the string in bytes.
} reml_string_t;

/** Preserves the panic reason across generated functions so cleanup can continue. */
uint64_t reml_panic_generation(void);

/** 予約済みの後始末を実行中かを返す。後始末の中の待機は取消しで打ち切らない。 */
bool reml_panic_in_cleanup(void);
bool reml_panic_task_failure_is_cancellation(void* failure);
void* reml_panic_detach_state(void);
void reml_panic_attach_state(void* state);
void reml_panic_interrupt_scope(size_t function_depth);
void reml_panic_resolve_scope(
    void* failure, void* returned, size_t function_depth, uint64_t base_generation,
    bool owner_cancelled
);
void* reml_panic_take_scope_return_v1(void);
size_t reml_panic_cleanup_depth(void);
void reml_panic_cleanup_enter(void);
void reml_panic_cleanup_leave(void);
void reml_panic_keep_returned_error_v1(void* result, uint64_t before);
void reml_panic_raise(const char* data, int64_t length);
void reml_panic_record_io_close_failure_v1(void);
void reml_panic_record_process_cleanup_incomplete_v1(void* message);
void reml_panic_record_scheduler_restore_failure_v1(void* message);
bool reml_panic_raise_task_cancellation(reml_string_t reason);
void reml_panic_record_task_cleanup_incomplete_v1(void);
void* reml_panic_take_task_failure(bool include_cancellation);
void* reml_panic_task_failure_result(void* failure, bool structural);
void reml_panic_dispose_task_failure(void* failure);
void reml_panic_restore_task_failure(void* failure);
bool reml_native_task_poll_cancellation_v1(void);
bool reml_native_task_run_job_v1(void* resume, void* payload, void* (*resolve)(void*));
void* reml_native_task_call_payload_v1(void* closure);
void reml_native_task_request_cancel_v1(void* task, void* reason);
void* reml_native_task_join_result_v1(void* task);
bool reml_native_task_workers_enabled_v1(void);
void* reml_native_task_spawn_v1(void* future, uint64_t scope_id);
void reml_native_task_scope_cancel_members_v1(uint64_t scope_id);
void* reml_native_task_scope_join_members_v1(uint64_t scope_id);
void reml_native_task_drain_spawned_v1(void);
void* reml_native_async_error_to_structural_v1(void* result);
int32_t reml_native_task_race_works_v1(
    void* const* works, size_t count, bool first_ok, size_t* winner, void** results
);
int32_t reml_native_task_race_poll_v3(
    void* const* handles, size_t count, size_t ready_rust_index,
    size_t successful_rust_index, bool prefer_success,
    bool cancelled, bool wait, bool take_winner, size_t* winner, void** result
);
bool reml_native_task_race_cancel_remaining_v1(
    void* const* handles, size_t count, uint64_t timeout_ns
);
void reml_native_task_note_race_cleanup_incomplete_v1(void);
/* 診断に渡す文字列はプログラムの実行中有効でなければならない。付与なしは actual_stage に NULL を渡す。 */
void reml_panic_raise_capability_denied_v1(const char* id, const char* required_stage, const char* actual_stage);
void reml_panic_raise_attribute_capability_denied_v1(const char* id, const char* required_stage, const char* actual_stage);
uint64_t reml_capture_launch_capabilities_v1(void);
bool reml_check_launch_capability_v1(uint64_t launch, const char* id, const char* required_stage);
void reml_release_launch_capabilities_v1(uint64_t launch);
void reml_panic_finish(void);
/* Produces either the owned callback result or the owned primary panic reason. */
bool reml_callback_call_with_panic_reason_v1(
    void* closure, int64_t argc, void** argv, void** result, void** reason
);

/* ========== Source-level value metadata ========== */

void reml_source_metadata_register_adt(
    void* value,
    const char* constructor_name,
    int64_t name_length
);
/** Registers an identity formed from the type and constructor names joined by U+001F. */
void reml_source_metadata_register_variant(
    void* value, const char* identity, int64_t length, int64_t arity
);
typedef struct {
    reml_string_t owner;
    reml_string_t name;
    int64_t arity;
} reml_source_variant_t;
/** Borrows the identity while the value's owner is alive. Excludes legacy name-only registrations. */
bool reml_source_metadata_variant(void* value, reml_source_variant_t* variant);
void reml_source_metadata_register_record(
    void* value,
    const char* field_schema,
    int64_t schema_length
);
bool reml_source_metadata_adt(void* value, reml_string_t* constructor_name);
bool reml_source_metadata_record(void* value, reml_string_t* field_schema);
void reml_source_metadata_unregister(void* value);

/** Container-owned handle for typed key comparison. A foreign owner holds the implementation. */
typedef struct reml_collection_key_layout_t {
    int32_t (*compare)(const struct reml_collection_key_layout_t*, uintptr_t, uintptr_t, bool);
} reml_collection_key_layout_t;
void reml_collection_key_layout_attach(void* collection, void* layout_owner);
void* reml_collection_key_layout_owner(const void* collection);
void reml_collection_key_layout_inherit(void* target, const void* source);
const reml_collection_key_layout_t* reml_collection_key_layout(const void* collection);
bool reml_collection_key_equals_in(const void* collection, uintptr_t lhs, uintptr_t rhs);
int reml_collection_key_order_in(const void* collection, uintptr_t lhs, uintptr_t rhs);

/** Name and field value that can be borrowed while the record is alive. */
typedef struct {
    reml_string_t name;
    void* value;
} reml_named_record_field_t;

/** Gets count pairs from the registered schema, in ascending order by name. */
bool reml_record_named_fields(void* record, int64_t count, reml_named_record_field_t* fields);

/* Excludes the diagnostic snapshot from public record fields. A lookup borrows the snapshot while its owner is alive. */
void reml_private_diagnostic_register(void* value, const char* json, int64_t length);
bool reml_private_diagnostic_lookup(void* value, reml_string_t* json);
/* Stores the AuditEvent context snapshot separately from the public sum payload. A lookup borrows it while its owner is alive. */
void reml_private_audit_context_register(void* value, const char* json, int64_t length);
bool reml_private_audit_context_lookup(void* value, reml_string_t* json);
/* Shared internal provider entry point that builds a diagnostic snapshot from the TimeError kind and message. */
void reml_time_attach_diagnostic(void* record, int32_t kind_tag, const char* message);

/** Reads a value from the explicit process environment and returns it through the Option<Str> ABI. */
void* reml_std_system_environment_get(reml_string_t key);

/* ========== Checked ABI v1 ========== */

typedef struct {
    const uint8_t* data;
    int64_t length;
} reml_abi_string_ref_t;

typedef struct {
    uint32_t abi_version;
    uint32_t status;
    void* value;
    reml_abi_string_ref_t error_code;
} reml_abi_result_t;

typedef struct {
    uint32_t abi_version;
    uint32_t status;
    double value;
    reml_abi_string_ref_t error_code;
} reml_abi_f64_result_t;

typedef struct {
    uint32_t abi_version;
    uint32_t status;
    uint32_t has_value;
    double value;
    reml_abi_string_ref_t error_code;
} reml_abi_optional_f64_result_t;

typedef struct {
    void* pointer;
    uint64_t generation;
} reml_abi_owned_handle_t;

typedef struct {
    uint32_t abi_version;
    uint32_t status;
    reml_abi_owned_handle_t handle;
    reml_abi_string_ref_t error_code;
} reml_abi_owned_handle_result_t;

typedef struct {
    uint32_t abi_version;
    uint32_t status;
    double slope;
    double intercept;
    double r_squared;
    reml_abi_string_ref_t error_code;
} reml_abi_linear_model_result_t;

reml_abi_result_t reml_runtime_diagnostics_builder_checked_v1(reml_string_t message);
reml_abi_result_t reml_runtime_diagnostics_with_code_checked_v1(
    void* builder,
    reml_string_t code
);
reml_abi_result_t reml_runtime_diagnostics_finish_checked_v1(void* builder);
reml_abi_result_t reml_runtime_diagnostics_builder_release_v1(void* builder);
reml_abi_result_t reml_runtime_diagnostics_emit_checked_v1(void* diagnostic);
reml_abi_result_t reml_runtime_diagnostics_release_v1(void* diagnostic);

/*
 * checked ABI v1 の結果は abi_version が 1 かつ status が 0 のときに使用できる。
 * 失敗時の error_code はランタイムから借用し、呼び出し側による解放は不要。
 */
/** 入力iteratorを借用し、各要素を保持する所有snapshotを返す。 */
reml_abi_owned_handle_result_t reml_runtime_collections_iter_checked_from_v1(void* iter_ptr);
/** snapshotを借用し、独立した所有Listを返す。Listはdec_refで解放する。 */
reml_abi_result_t reml_runtime_collections_iter_collect_checked_v1(
    reml_abi_owned_handle_t handle
);
/** 成功時に所有snapshotと全要素の参照を解放する。読み取り完了後に世代を再検証する。 */
reml_abi_result_t reml_runtime_collections_iter_release_v1(reml_abi_owned_handle_t handle);

/* スカラーと固定長モデルは値で返す。数値結果の解放は不要。 */
reml_abi_f64_result_t reml_runtime_std_math_round_to_checked_v1(double value, int64_t places);
reml_abi_f64_result_t reml_runtime_std_math_truncate_to_checked_v1(double value, int64_t places);
reml_abi_f64_result_t reml_runtime_std_math_clamp_checked_v1(
    double value,
    double min,
    double max
);
reml_abi_optional_f64_result_t reml_runtime_std_math_z_score_checked_v1(
    double value,
    double mean,
    double stddev
);
/*
 * 以下の数値処理は、成功時も失敗時も入力イテレータを借用する。
 * 可変長結果の所有イテレータはreml_runtime_collections_iter_release_v1で解放する。
 */
reml_abi_optional_f64_result_t reml_runtime_std_math_mean_checked_v1(
    reml_abi_owned_handle_t values
);
reml_abi_optional_f64_result_t reml_runtime_std_math_variance_checked_v1(
    reml_abi_owned_handle_t values
);
reml_abi_optional_f64_result_t reml_runtime_std_math_percentile_checked_v1(
    reml_abi_owned_handle_t values,
    double percentile
);
reml_abi_owned_handle_result_t reml_runtime_std_math_rolling_average_checked_v1(
    int64_t window,
    reml_abi_owned_handle_t values
);
reml_abi_f64_result_t reml_runtime_std_math_correlation_checked_v1(
    reml_abi_owned_handle_t x,
    reml_abi_owned_handle_t y
);
reml_abi_linear_model_result_t reml_runtime_std_math_linear_regression_checked_v1(
    reml_abi_owned_handle_t points
);
reml_abi_owned_handle_result_t reml_runtime_std_math_histogram_checked_v1(
    reml_abi_owned_handle_t values,
    reml_abi_owned_handle_t buckets
);
reml_abi_owned_handle_result_t reml_runtime_std_math_quantiles_checked_v1(
    reml_abi_owned_handle_t values,
    reml_abi_owned_handle_t points
);

/**
 * @brief Registers `reml_string_t.data` as a runtime-owned buffer.
 *
 * Call this when storing a buffer allocated by `mem_alloc` in `reml_string_t.data`
 * so `destroy_string` can release it safely.
 * Exclude static strings and externally owned pointers from registration.
 *
 * @param[in] data Pointer to the string data, which may be NULL.
 */
void reml_string_register_owned_data(const char* data);

/* ========== Memory management API ========== */

/**
 * Allocates heap memory.
 *
 * Allocates the requested size plus space for `reml_object_header_t` and returns
 * an 8-byte-aligned address. The initialized header has a reference count of one.
 *
 * @param size Requested payload size in bytes, excluding the header.
 * @return Pointer to the allocated memory immediately after the header.
 * @note Calls panic on allocation failure.
 * @note The caller uses the returned payload pointer directly. The header precedes it.
 */
void* mem_alloc(size_t size);

/**
 * Frees heap memory.
 *
 * Releases memory allocated by mem_alloc.
 * In Phase 1, dec_ref is the primary indirect caller.
 *
 * @param ptr Pointer to the memory to free, immediately after its header.
 * @note A null pointer is a no-op.
 */
void mem_free(void* ptr);

/* ========== Reference counting API ========== */

/**
 * Increments the reference count.
 *
 * Called when code acquires an additional object reference, such as through assignment or argument passing.
 *
 * @param ptr Object pointer immediately after its header.
 * @note A null pointer is a no-op.
 * @note Phase 1 used a plain increment. Phase 2 added atomic operations for concurrency.
 */
void inc_ref(void* ptr);

/**
 * Decrements the reference count.
 *
 * Called when code releases an object reference, such as at scope exit or on overwrite.
 * At zero references, the runtime dispatches to the destructor for the type tag,
 * recursively releases references to child objects, and frees the memory.
 *
 * @param ptr Object pointer immediately after its header.
 * @note A null pointer is a no-op.
 */
void dec_ref(void* ptr);

/* ========== Destructor interface (Phase 2 declarations) ========== */

/**
 * Destroys a tuple.
 *
 * @param ptr Pointer to the tuple payload immediately after its header.
 * @note The Phase 3 implementation decrements each element's reference count and frees the array.
 */
void reml_destroy_tuple(void* ptr);

/**
 * Destroys a record.
 *
 * @param ptr Pointer to the record payload immediately after its header.
 * @note The Phase 3 implementation decrements each field's reference count and frees the array.
 */
void reml_destroy_record(void* ptr);

/**
 * Destroys an array.
 *
 * @param ptr Pointer to the array payload immediately after its header.
 * @note The Phase 3 implementation decrements each element's reference count and frees the array.
 */
void reml_destroy_array(void* ptr);

/* ========== Primitive boxing API (Phase 3) ========== */

/**
 * Boxes an i64 value.
 *
 * @param value i64 value.
 * @return Pointer to the boxed heap value.
 */
void* reml_box_i64(int64_t value);

/** Boxes an integer like `reml_box_i64`, but returns a shared immortal object for 0..255. */
void* reml_box_i64_shared(int64_t value);

/** Boxes an unsigned integer so value comparison and display can interpret its signedness. */
void* reml_box_u64(uint64_t value);

/** Checks whether the boxed value is an unsigned integer. */
bool reml_boxed_int_is_unsigned(void* ptr);

/**
 * Unboxes an i64 value.
 *
 * @param ptr Heap pointer tagged REML_TAG_INT.
 * @return An i64 retaining all 64 bits of the boxed integer.
 */
int64_t reml_unbox_i64(void* ptr);

/**
 * Boxes a Bool value.
 *
 * @param value Boolean value (0 or 1).
 * @return Pointer to the boxed heap value.
 */
void* reml_box_bool(uint8_t value);

/**
 * Unboxes a Bool value.
 *
 * @param ptr Heap pointer tagged REML_TAG_BOOL.
 * @return Boolean value (0 or 1).
 */
uint8_t reml_unbox_bool(void* ptr);

/**
 * Boxes a floating-point value.
 *
 * @param value f64 value.
 * @return Pointer to the boxed heap value.
 */
void* reml_box_float(double value);

/**
 * Unboxes a floating-point value.
 *
 * @param ptr Heap pointer tagged REML_TAG_FLOAT.
 * @return f64 value.
 */
double reml_unbox_float(void* ptr);

/**
 * Boxes a Char value.
 *
 * @param value Unicode scalar value
 * @return Pointer to the boxed heap value.
 */
void* reml_box_char(reml_char_t value);

/**
 * Unboxes a Char value.
 *
 * @param ptr Heap pointer tagged REML_TAG_CHAR.
 * @return Unicode scalar value
 */
reml_char_t reml_unbox_char(void* ptr);

/**
 * Boxes a String value.
 *
 * @param value String value.
 * @return Pointer to the boxed heap value.
 */
void* reml_box_string(reml_string_t value);
/** Retains or releases the raw owner of a registered buffer. Static strings are a no-op. */
void reml_string_retain(reml_string_t value);
bool reml_string_release_checked(reml_string_t value);
void reml_string_release(reml_string_t value);

/**
 * Unboxes a String value.
 *
 * @param ptr Heap pointer tagged REML_TAG_STRING.
 * @return String value.
 */
reml_string_t reml_unbox_string(void* ptr);

/**
 * @brief Takes ownership of the string buffer from a boxed String and frees the outer carrier.
 *
 * @param[in] ptr Owner tagged `REML_TAG_STRING`.
 * @return String value whose ownership transfers to the caller.
 */
reml_string_t reml_take_unbox_string(void* ptr);

/**
 * Casts an integer value and panics when required.
 *
 * @param value Original integer value.
 * @param source_kind 0=signed int, 1=unsigned int, 2=bool, 3=char
 * @param target_kind 0=signed int, 1=unsigned int
 * @param target_bits Target bit width.
 * @return i64 representation of the cast value.
 */
int64_t reml_cast_int_checked(int64_t value, int32_t source_kind, int32_t target_kind, int32_t target_bits);

/**
 * Casts a floating-point value to an integer and panics when required.
 *
 * @param value Original floating-point value.
 * @param target_kind 0=signed int, 1=unsigned int
 * @param target_bits Target bit width.
 * @return i64 representation of the cast value.
 */
int64_t reml_cast_float_to_int_checked(double value, int32_t target_kind, int32_t target_bits);

/** Records failure so the caller can check the panic generation before using the result. */
int64_t reml_cast_int_propagating(int64_t value, int32_t source_kind, int32_t target_kind, int32_t target_bits);
int64_t reml_cast_float_to_int_propagating(double value, int32_t target_kind, int32_t target_bits);
int64_t reml_cast_int_to_char_propagating(int64_t value);

/**
 * Casts an integer value to a floating-point value.
 *
 * @param value Original integer value.
 * @param source_kind 0=signed int, 1=unsigned int, 2=bool, 3=char
 * @param target_bits Either 32 or 64.
 * @return f64 representation of the cast value.
 */
double reml_cast_int_to_float_checked(int64_t value, int32_t source_kind, int32_t target_bits);

/**
 * Casts between floating-point types.
 *
 * @param value Original floating-point value.
 * @param target_bits Either 32 or 64.
 * @return f64 representation of the cast value.
 */
double reml_cast_float_to_float_checked(double value, int32_t target_bits);

/**
 * Casts an integer or floating-point value to Bool.
 */
uint8_t reml_cast_to_bool_from_int(int64_t value);
uint8_t reml_cast_to_bool_from_float(double value);

/**
 * Casts an integer to Char and panics when required.
 */
reml_char_t reml_cast_int_to_char_checked(int64_t value);

/* ========== Error handling API ========== */

/**
 * Panics and terminates the program.
 *
 * Called on an unrecoverable error such as allocation failure or an out-of-bounds access.
 * Prints the error message to stderr and terminates the program
 * with exit(1).
 *
 * Phase 1 implementation note:
 *   LLVM IR uses the canonical panic(ptr) declaration. The C implementation
 *   expects a NUL-terminated const char*.
 *
 * @param msg NUL-terminated error message.
 * @note This function never returns (noreturn).
 */
REML_NORETURN_PREFIX void panic(const char* msg) REML_NORETURN;
REML_NORETURN_PREFIX void reml_module_initialization_cycle(const char* diagnostic) REML_NORETURN;

/* ========== Observability utilities ========== */

/**
 * Prints an i64 value to standard output for debugging.
 *
 * Provides simple output for Phase 1 verification and tests.
 * The standard library supplies the full I/O APIs from Phase 2 onward.
 *
 * @param value Integer value to print.
 * @note Automatically appends a newline.
 */
void print_i64(int64_t value);

/**
 * @brief Prints a string followed by a newline to standard output.
 *
 * @param[in] value String value to print.
 * @return Always NULL in the current implementation.
 */
void reml_stdio_record_failure(int reader_closed);
int32_t reml_stdio_exit_status(int32_t status);
void* reml_print_str(reml_string_t value);
void* reml_println_str(reml_string_t value);
void* reml_eprintln_str(reml_string_t value);

/* ========== std.io / std.system.config Public Bridge ABI (Wave 4 H-2) ========== */

/**
 * @brief Runtime bridge that extracts size from a metadata payload.
 */
void* reml_std_io_metadata_size(void* metadata);

/**
 * @brief Runtime bridge that extracts permissions from a metadata payload.
 */
void* reml_std_io_metadata_permissions(void* metadata);

/**
 * @brief Runtime bridge that extracts the Unix mode from a permissions payload.
 */
void* reml_std_io_permissions_unix_mode(void* permissions);

/**
 * @brief Runtime bridge that extracts Windows attributes from a permissions payload.
 */
void* reml_std_io_permissions_windows_attributes(void* permissions);

/**
 * @brief Runtime bridge for `std.system.config.parse_yaml_stream`.
 */
void* reml_std_system_config_parse_yaml_stream(
    void* buffered_reader,
    void* schema,
    uint64_t type_id);

/**
 * @brief Runtime bridge for `std.system.config.load`.
 */
void* reml_std_system_config_load(void* path, void* schema, uint64_t type_id);

/**
 * @brief Runtime bridge for `std.system.config.validate`.
 */
void* reml_std_system_config_validate(void* value, void* schema, uint64_t type_id);

/**
 * @brief Runtime bridge for `std.system.config.compare`.
 */
void* reml_std_system_config_compare(
    void* old_value,
    void* new_value,
    void* schema,
    uint64_t type_id
);

/**
 * @brief Runtime bridge for `std.system.config.apply_diff`.
 */
void* reml_std_system_config_apply_diff(void* value, void* patch, void* schema, uint64_t type_id);
void* reml_std_system_config_encode_patch(void* patch, void* encode);
void* reml_std_system_config_decode_patch(
    void* text, void* schema, void* decode, void* encode, uint64_t type_id
);
void* reml_std_system_config_patch_changes(void* patch, void* encode);

/* ========== Wave 4 H-3 canonical public bridge ABI ========== */

/* std.math */

/* std.interop.c.raw */
void* reml_std_interop_c_raw_addr_of(int64_t value);
void* reml_std_interop_c_raw_require_non_null(void* ptr);
void* reml_std_interop_c_raw_span_from_raw_parts(void* ptr, int64_t len);
void* reml_std_interop_c_raw_span_split_at(void* span, int64_t index);
void* reml_std_interop_c_raw_bounds_check(void* ptr, int64_t span_len, int64_t start, int64_t end);

/* std.interop.c.dsl */
void* reml_std_interop_c_dsl_double(void);
void* reml_std_interop_c_dsl_int(void);
void* reml_std_interop_c_dsl_fn_sig(void* params, void* returns, bool variadic);
void* reml_std_interop_c_dsl_ptr(void* inner);
void* reml_std_interop_c_dsl_const_ptr(void* inner);
void* reml_std_interop_c_dsl_bind_library(reml_string_t name);
void* reml_std_interop_c_bind_library(reml_string_t name);
void* reml_std_interop_c_dsl_bind_fn(void* library, void* symbol, void* signature);
void* reml_std_interop_c_call_ffi_v1(void* function, void* args);
void* reml_std_interop_c_call_with_capability_v1(void* cap, void* function, void* args);
void* reml_std_interop_c_get_function_v1(
    void* library,
    reml_string_t name,
    void* signature
);
void* reml_std_interop_c_dsl_wrap_v1(void* raw, void* spec);

/* std.text / std.text.unicode */
int64_t reml_std_text_len(reml_string_t value);
int64_t reml_std_text_byte_len(reml_string_t value);
reml_string_t reml_std_text_append(reml_string_t left, reml_string_t right);
void* reml_std_text_char_at(reml_string_t value, int64_t index);
reml_string_t reml_std_text_empty(void);
reml_string_t reml_std_text_from_char(void* value);
bool reml_std_text_starts_with(reml_string_t value, reml_string_t prefix);
void* reml_std_text_builder(void);
void* reml_std_text_push_str(void* builder_ptr, reml_string_t value);
reml_string_t reml_std_text_finish(void* builder_ptr);
void* reml_std_text_find(reml_string_t value, void* pattern);
reml_string_t reml_std_text_replace(reml_string_t value, void* pattern, reml_string_t replacement);
int64_t reml_std_text_display_width(reml_string_t value);
reml_string_t reml_std_text_slice(reml_string_t value, int64_t start, int64_t end);
reml_string_t reml_std_text_slice_from(reml_string_t value, int64_t start);
void* reml_std_text_as_bytes(void* value);
void* reml_std_text_unicode_normalize(reml_string_t value, void* form);
void* reml_std_text_unicode_prepare_identifier(reml_string_t value);
bool reml_std_text_unicode_eq_bytes(reml_string_t left, reml_string_t right);
bool reml_std_text_unicode_eq_codepoint(reml_string_t left, reml_string_t right);
reml_string_t reml_std_text_unicode_to_casefold(reml_string_t value);

/* std.collections / std.collections.iter */
void* reml_std_collections_list_empty(void);
void* reml_std_collections_list_push_front(void* list_ptr, void* value_ptr);
void* reml_std_collections_list_push_back(void* list_ptr, void* value_ptr);
void* reml_std_collections_list_map(void* list_ptr, void* closure);
void* reml_std_collections_list_pop_back(void* list_ptr);
void* reml_std_collections_list_singleton(void* value_ptr);
void* reml_std_collections_list_find_index(void* list_ptr, void* predicate);
void* reml_std_collections_list_fold(void* list_ptr, void* init, void* closure);
void* reml_std_collections_list_for_each(void* list_ptr, void* closure);
void* reml_std_collections_list_get(void* list_ptr, int64_t index);
void* reml_std_collections_list_append(void* left_ptr, void* right_ptr);
bool reml_std_collections_list_any(void* list_ptr, void* predicate);
bool reml_std_collections_list_contains(void* list_ptr, void* value);
void* reml_std_collections_list_iter(void* list_ptr);
void* reml_std_collections_map_empty_map(void);
void* reml_std_collections_map_insert(void* map_ptr, void* key, void* value);
void* reml_std_collections_map_from_pairs(void* pairs_ptr);
bool reml_std_collections_map_contains_key(void* map_ptr, void* key);
int64_t reml_std_collections_map_len(void* map_ptr);
void* reml_std_collections_map_from_list(void* entries);
void* reml_std_collections_map_get(void* map_ptr, void* key);
bool reml_std_collections_map_contains(void* map_ptr, reml_string_t key);
void* reml_std_collections_map_to_list(void* map_ptr);
void* reml_std_collections_set_empty_set(void);
void* reml_std_collections_set_insert(void* set_ptr, void* value);
bool reml_std_collections_set_contains(void* set_ptr, void* value);
int64_t reml_std_collections_set_len(void* set_ptr);

/** Native bridge container ownership helpers. Map/Set are Reml ARC owners;
 * the remaining legacy bridge containers release only their own storage. */
void reml_std_collections_native_map_dispose(void* map_ptr);
void reml_std_collections_native_set_dispose(void* set_ptr);
void reml_std_collections_native_list_dispose(void* list_ptr);
void reml_std_collections_native_list_iter_dispose(void* iter_ptr);
void* reml_std_collections_set_from_list(void* values);
void* reml_std_collections_set_difference(void* left, void* right);
void* reml_std_collections_set_to_list(void* set_ptr);
bool reml_std_collections_set_is_empty(void* set_ptr);
void* reml_std_collections_iter_map(void* iter_ptr, void* closure);
void* reml_std_collections_iter_filter(void* iter_ptr, void* closure);
void* reml_std_collections_iter_drop(void* iter_ptr, int64_t count);
void* reml_std_collections_iter_take(void* iter_ptr, int64_t count);
void* reml_std_collections_iter_zip(void* left, void* right);
void* reml_std_collections_iter_try_fold(void* iter_ptr, void* init, void* closure);
void* reml_iter_try_fold_propagating(void* iter_ptr, void* init, void* closure);
void* reml_iter_collect_list_propagating(void* iter_ptr);
void* reml_iter_collect_set_propagating(void* iter_ptr);
void* reml_iter_collect_map_propagating(void* iter_ptr);
void* reml_iter_collect_table_propagating_v2(void* iter_ptr);
void* reml_std_collections_iter_try_collect_callbacks(
    void* iter_ptr,
    void* builder,
    void* push,
    void* finish);
void* reml_iter_try_collect_propagating(
    void* iter_ptr,
    void* builder,
    void* push,
    void* finish);
void* reml_iter_try_collect_audited(
    void* iter_ptr,
    void* builder,
    void* push,
    void* finish,
    int64_t standard_error,
    int64_t propagating);
void* reml_std_collections_iter_from_generator(void* generator);
void* reml_std_collections_iter_generator_take(void* iter_ptr, int64_t count);
uint64_t reml_std_collections_iter_fold(void* iter_ptr, uint64_t init, uint32_t acc_tag, void* closure);

/* std.encode.schema */
void* reml_std_encode_schema_schema(reml_string_t name, void* builder);
void* reml_std_encode_schema_infer_schema(reml_string_t input);
void* reml_std_encode_schema_validate_data_quality(reml_string_t input);
void* reml_std_encode_schema_auto_fix_quality_issues(reml_string_t input);
void* reml_std_encode_schema_update_stats(void* column, void* values);
void* reml_std_encode_schema_merge_stats(void* left, void* right);
void* reml_std_encode_schema_as_metric(void* points);

/*
 * As of Wave 4 H-3, `std.platform.system.process` and `std.platform.system.signal`
 * are still Rust facade witness families without a dedicated C ABI.
 */

/* ========== Wave 4 H-4 helper / FFI bridge / daemon public ABI ========== */

/* std.platform.system.env */
void* reml_std_platform_system_env_platform_info(void);

/* std.system.runtime / std.system.inspect */
void* reml_std_system_runtime_capabilities(void);
void* reml_std_system_inspect_execution_scope(
    void* execution_id,
    void* pipeline_id,
    void* node_path,
    void* plan,
    void* limits
);
void* reml_std_system_inspect_execution_metrics_sub_scope(void* scope, void* path);
void* reml_std_system_inspect_execution_metrics_registry(void* scope);
void* reml_std_system_inspect_execution_metrics_resolved_limits(void* scope);
void* reml_std_system_runtime_register_bridge(void* descriptor);
void* reml_std_system_runtime_describe_bridge(void* id);
void* reml_std_system_runtime_acquire_bridge(void* id);
void* reml_std_system_runtime_verify_capability(void* id);
void* reml_std_system_runtime_verify_capability_stage(void* id, void* requirement);
void* reml_std_system_runtime_verify_requirement_set(void* contract);
int reml_std_system_runtime_capability_reentrant_resume_allowed(const char* effect);
void* reml_std_system_inspect_scope_from_execution_scope(void* scope_result);
void* reml_std_system_inspect_registry_code(void* scope);
void* reml_std_system_inspect_limits_hint(void* scope);
void* reml_std_system_inspect_audit_event(void* scope);
void* reml_std_system_inspect_payload_code(void* scope);
void* reml_std_system_inspect_payload_hint(void* scope);
void* reml_std_system_inspect_payload_audit_event(void* scope);
void* reml_std_system_inspect_capability_id(void* scope);
void* reml_std_system_inspect_stage_requirement(void* scope);
int64_t reml_std_system_inspect_contract_seed(void* scope);
void* reml_std_system_inspect_bridge_descriptor(void* scope);
void* reml_std_system_inspect_bridge_id(void* scope);
void* reml_std_system_inspect_requirement_set(void* scope);
void* reml_std_system_inspect_build_payload_diagnostic(
    void* scope,
    void* soft_result,
    void* strict_result
);
void* reml_std_system_inspect_emit_payload_audit(
    void* scope,
    void* soft_result,
    void* strict_result
);
void* reml_std_system_inspect_observed_diagnostic_code(void* scope);
void* reml_std_system_inspect_observed_guard_delta(void* scope);
void* reml_std_system_inspect_observed_audit_event(void* scope);
void* reml_std_system_inspect_last_diagnostic_code(void* scope);
void* reml_std_system_inspect_last_guard_delta(void* scope);
void* reml_std_system_inspect_last_audit_event(void* scope);
void* reml_std_system_inspect_emitted_diagnostic_code(void* scope);
void* reml_std_system_inspect_emitted_guard_delta(void* scope);
void* reml_std_system_inspect_emitted_audit_event(void* scope);

/* std.platform.system.daemon */
void* reml_std_platform_system_daemon_daemonize(
    const char* name,
    const char* pid_file,
    const char* working_dir,
    const char* reserved
);
void* std_u002Eplatform_u002Esystem_u002Edaemon_u002Edaemonize(void* options);
void* reml_std_platform_system_daemon_write_pid_file(const char* path, int64_t pid);

/* ========== Set ABI (Phase 3 minimal implementation) ========== */

/**
 * Reference-counted Reml object tagged `REML_TAG_SET`. An update returns a new set.
 *
 * Elements live in a persistent balanced tree (`root`, the same tree a Map uses with no values)
 * that versions of a set share. `items` is the same elements as an array in the common value
 * comparison order. It is built on first use by `reml_set_items`, so read it only through that
 * function. `len` is always current and `capacity` equals `len`.
 */
typedef struct {
    int64_t len;                ///< Number of elements.
    int64_t capacity;           ///< Equals `len`.
    void** items;               ///< Lazily built element array. Read through `reml_set_items`.
    struct reml_map_node* root; ///< Persistent tree of the elements.
} reml_set_t;

/** Returns the elements of the set in order, building the array on first use. Null when empty. */
void** reml_set_items(void* set);

/** Owned indirection carrier tagged `REML_TAG_BOX`. */
typedef struct {
    uintptr_t value;       ///< Scalar-compatible value or erased Reml value pointer.
    uint8_t owns_payload;  ///< One if the box holds the value as a Reml owner.
    uint8_t occupied;      ///< One before unbox or take, and zero once ownership of the payload transfers.
} reml_box_t;

/** Canonical low-level ABI that consumes an erased Reml value owner and transfers it into a Box. */
void* reml_box_from_owned(void* value);

/** Marks the Box as consumed and transfers the erased Reml value owner to the caller. */
void* reml_box_take_owned(void* box_ptr);

/** Scalar compatibility symbol for plain `Box.of`. The canonical route after D3 lowering uses a different entry point. */
void* Box_u002Eof(uintptr_t value);

/** Scalar compatibility symbol for plain `Box.unbox`. The canonical route after D3 lowering uses a different entry point. */
uintptr_t Box_u002Eunbox(void* box_ptr);

/** Existing erased scalar comparison. Key operations use their dedicated comparison. */
int reml_collection_value_compare(uintptr_t lhs, uintptr_t rhs);

/** Structural value equality. Floating-point comparisons use IEEE equality. */
bool reml_structural_value_equals(uintptr_t lhs, uintptr_t rhs);

/** Map, Set, and Table keys equate all NaNs and both signs of zero. */
bool reml_collection_key_equals(uintptr_t lhs, uintptr_t rhs);

/** Numeric key order, with one position for zero and all NaNs after positive infinity. */
int reml_collection_key_order(uintptr_t lhs, uintptr_t rhs);

static inline bool reml_collection_key_equals_with_layout(
    const reml_collection_key_layout_t* layout, uintptr_t lhs, uintptr_t rhs
) {
    return layout == NULL ? reml_collection_key_equals(lhs, rhs)
        : layout->compare(layout, lhs, rhs, true) == 0;
}

static inline int reml_collection_key_order_with_layout(
    const reml_collection_key_layout_t* layout, uintptr_t lhs, uintptr_t rhs
) {
    return layout == NULL ? reml_collection_key_order(lhs, rhs)
        : layout->compare(layout, lhs, rhs, false);
}

/**
 * Creates an empty Set.
 *
 * @return New Set object as an opaque pointer.
 */
void* reml_set_new(void);

/**
 * Adds an element and returns a new Set as a persistent data structure.
 *
 * @param set_ptr Existing Set.
 * @param value_ptr Element to add.
 * @return New Set with the element added.
 */
void* reml_set_insert(void* set_ptr, void* value_ptr);

/** Deduplication during collection preserves the signed zero that appears first in enumeration order. */
void* reml_set_insert_collected(void* set_ptr, void* value_ptr);

/**
 * Checks whether the Set contains an element.
 *
 * @param set_ptr Set
 * @param value_ptr Element to look up.
 * @return One if present, zero otherwise.
 */
int32_t reml_set_contains(void* set_ptr, void* value_ptr);

/**
 * Returns the number of elements in the Set.
 *
 * @param set_ptr Set
 * @return Element count.
 */
int64_t reml_set_len(void* set_ptr);

/* ========== Built-in type class implementations (Phase 2, weeks 22-23) ========== */

/**
 * Compares strings for byte equality.
 *
 * @param s1 First string to compare.
 * @param s2 Second string to compare.
 * @return One if equal, zero otherwise.
 */
int32_t string_eq(const reml_string_t* s1, const reml_string_t* s2);

/**
 * Compares strings in lexicographic byte order.
 *
 * @param s1 First string to compare.
 * @param s2 Second string to compare.
 * @return Negative if s1 < s2, zero if s1 == s2, and positive if s1 > s2.
 */
int32_t string_compare(const reml_string_t* s1, const reml_string_t* s2);

/**
 * Checks whether a string starts with a prefix, like starts_with.
 *
 * @param value String to check.
 * @param prefix Prefix to match.
 * @return One if value starts with prefix.
 */
bool string_starts_with(reml_string_t value, reml_string_t prefix);

/**
 * Checks whether the regular expression matches the entire string.
 *
 * @param value String to check.
 * @param pattern NUL-terminated regular expression.
 * @return One on a match.
 */
bool reml_regex_match(reml_string_t value, const char* pattern);

/**
 * Matches the entire string with an explicit pattern byte length, including embedded NULs.
 */
bool reml_regex_match_len(reml_string_t value, const char* pattern, size_t pattern_length);

/**
 * Matches an entire boxed string or byte sequence, borrowed for the duration of the call.
 */
bool reml_regex_match_boxed_len(void* value, const char* pattern, size_t pattern_length);

/**
 * Concatenates two strings.
 *
 * @param left Left string.
 * @param right Right string.
 * @return Concatenated result owned by the caller, which retains ownership of both inputs.
 */
reml_string_t reml_str_concat(reml_string_t left, reml_string_t right);

/** Concatenates two UTF-8 byte sequences for LLVM lowering. */
void* reml_str_concat_parts(
    const uint8_t* left_data,
    int64_t left_length,
    const uint8_t* right_data,
    int64_t right_length,
    int64_t* out_length
);

/** Integer division and remainder that trap on division by zero and on MIN / -1. */
int64_t reml_int_add_checked(int64_t left, int64_t right);
int64_t reml_int_sub_checked(int64_t left, int64_t right);
int64_t reml_int_mul_checked(int64_t left, int64_t right);
int64_t reml_int_div_checked(int64_t left, int64_t right);
int64_t reml_int_rem_checked(int64_t left, int64_t right);
/** Checked arithmetic for narrow signed and unsigned integers. See reml_fixed_integer.h for operation kinds. */
uint64_t reml_fixed_int_checked(
    uint64_t left, uint64_t right, int32_t operation, int32_t is_unsigned, int32_t bits
);
uint64_t reml_fixed_int_propagating(
    uint64_t left, uint64_t right, int32_t operation, int32_t is_unsigned, int32_t bits
);

/**
 * Gets the string data pointer for IR lowering.
 *
 * Corresponds to LLVM IR `@reml_str_data(Str) -> ptr` and extracts the data
 * pointer from a `reml_string_t`.
 *
 * @param value String value passed as a struct.
 * @return Pointer to the string data, assumed to be NUL-terminated.
 */
const char* reml_str_data(reml_string_t value);

/* ========== LLVM lowering intrinsic (Phase 1) ========== */

/**
 * Persistent node representation of a Reml List.
 *
 * Nil is NULL. Each reference-counted Reml node tagged `REML_TAG_LIST`
 * shares ownership of its head and tail and calls dec_ref on both when destroyed.
 */
typedef struct reml_list_node {
    void* head;                  ///< Element payload pointer.
    struct reml_list_node* tail; ///< Next node, or NULL at the end of the list.
} reml_list_node_t;

/** Persistent linked entries of a Reml Map. The map owns the entries. */
typedef struct reml_map_entry {
    uintptr_t key;
    uintptr_t value;
    struct reml_map_entry* next;
} reml_map_entry_t;

/** Node of the persistent balanced tree that backs a Map. Private to the runtime. */
typedef struct reml_map_node reml_map_node_t;

/**
 * Reference-counted Reml object tagged `REML_TAG_MAP`. An update returns a new map.
 *
 * Entries live in a persistent balanced tree (`root`) that versions of a map share, so an update
 * copies only the path to the changed key. `head` is the same entries as a key-ordered list. It is
 * built on first use by `reml_map_entries`, so read it only through that function.
 */
typedef struct {
    reml_map_entry_t* head;
    reml_map_node_t* root;
    int64_t len; ///< Number of entries. Always current.
} reml_map_t;

/** Returns the key-ordered entry list of the map, building it on first use. Null for an empty map. */
reml_map_entry_t* reml_map_entries(void* map);

/** Looks up a key in O(log n). Returns true and stores the borrowed value when the key is present. */
bool reml_map_find(void* map, uintptr_t key, uintptr_t* value_out);

/** Releases one reference to a tree node and, when it was the last, to its children. */
void reml_map_tree_release(reml_map_node_t* root);

/** Takes one more reference to a tree node. Accepts null. */
reml_map_node_t* reml_map_tree_retain(reml_map_node_t* root);

/** Returns a new tree with the key bound to the value. `root` is not consumed. */
reml_map_node_t* reml_map_tree_insert(
    const reml_map_node_t* root, uintptr_t key, uintptr_t value,
    const struct reml_collection_key_layout_t* layout);

/** Looks up a key in a tree. Returns true and stores the borrowed value when present. */
bool reml_map_tree_find(
    const reml_map_node_t* root, uintptr_t key,
    const struct reml_collection_key_layout_t* layout, uintptr_t* value_out);

/** Writes the keys in order to `out` (room for the node count) and returns how many. */
int64_t reml_map_tree_keys(const reml_map_node_t* root, uintptr_t* out);

/** Interior-mutable cell tagged `REML_TAG_CELL` that shares ownership of the stored value. */
typedef struct {
    void* value;
} reml_cell_t;

/** Reference-counted ref tagged `REML_TAG_REF` that shares ownership of the stored value. */
typedef struct {
    void* value;
} reml_ref_t;

/** Insertion-ordered linked entry owned by the table. */
typedef struct reml_table_entry {
    uintptr_t key;
    uintptr_t value;
    struct reml_table_entry* next;
    struct reml_table_entry* prev;
    struct reml_table_entry* hash_next;
    uint64_t hash;
} reml_table_entry_t;

/** Reference-counted Reml object tagged `REML_TAG_TABLE` that shares ownership of keys and values. */
typedef struct {
    reml_table_entry_t* head;
    reml_table_entry_t* tail;
    reml_table_entry_t** buckets;
    size_t bucket_count;
    size_t len;
} reml_table_t;

/** Mutable array tagged `REML_TAG_VEC` that shares ownership of its elements. */
typedef struct {
    int64_t len;
    int64_t capacity;
    void** items;
} reml_vec_t;

/**
 * @brief Returns a new list with the element appended.
 *
 * @param[in] list_ptr Existing list, with `NULL` representing Nil.
 * @param[in] value_ptr Pointer to the element to append.
 * @return New list containing the appended element.
 */
void* List_u002Epush_back(void* list_ptr, void* value_ptr);
void* List_u002Eempty(void);
void* List_u002Epush_front(void* list_ptr, void* value_ptr);

/**
 * Type adaptation intrinsic (Phase 1 identity stub).
 *
 * Temporary symbol used until LLVM IR lowers the cast or unbox operation directly.
 */
int64_t reml_value_i64(int64_t value);

/**
 * @brief Applies the identity conversion to a Bool value.
 *
 * @param[in] value Input value.
 * @return One if `value != 0`, zero otherwise.
 */
uint8_t reml_value_bool(uint8_t value);

/**
 * @brief Applies the identity conversion to a pointer.
 *
 * @param[in] value Input pointer.
 * @return Input pointer unchanged.
 */
void* reml_value_ptr(void* value);

/**
 * @brief Applies the identity conversion to a string value.
 *
 * @param[in] value Input string value.
 * @return Input string unchanged.
 */
reml_string_t reml_value_str(reml_string_t value);

/**
 * @brief Minimal implementation of the pattern match check.
 *
 * @param[in] target Value to check.
 * @return True if the value satisfies type tag and minimal structural checks, otherwise false.
 */
bool reml_match_check(void* target);

/* ========== Result/ADT constructor helpers (Phase 1) ========== */

/**
 * @brief Constructs a Result with an i64 Ok payload.
 *
 * @param[in] value Integer value for Ok.
 * @return ADT object representing `Ok(value)`.
 */
void* Ok(int64_t value);

/**
 * @brief Constructs a Result with a string Err payload.
 *
 * @param[in] value String value for Err.
 * @return ADT object representing `Err(value)`.
 */
void* Err(reml_string_t value);

/**
 * @brief Wraps an arbitrary payload in Ok.
 *
 * @param[in] payload Payload for Ok.
 * @return ADT object representing `Ok(payload)`.
 */
void* reml_result_ok_payload(void* payload);

/**
 * @brief Wraps an arbitrary payload in Err.
 *
 * @param[in] payload Payload for Err.
 * @return ADT object representing `Err(payload)`.
 */
void* reml_result_err_payload(void* payload);

/**
 * @brief Checks whether the ADT has the Ok constructor.
 *
 * @param[in] ptr ADT to check.
 * @return True for Ok, otherwise false.
 */
bool reml_is_ctor_Ok(void* ptr);

/**
 * @brief Checks whether the ADT has the Err constructor.
 *
 * @param[in] ptr ADT to check.
 * @return True for Err, otherwise false.
 */
bool reml_is_ctor_Err(void* ptr);

/**
 * @brief Gets the payload of an Ok constructor.
 *
 * @param[in] ptr `Ok` ADT.
 * @return Ok payload.
 *
 * @note Calls `panic` if `ptr` is not Ok.
 */
void* reml_ctor_payload_Ok(void* ptr);

/**
 * @brief Retains an independent owner of the Ok payload and consumes one owning Result reference.
 *
 * @param[in] ptr Ok ADT. The caller transfers one owning reference.
 * @return Retained owner of the Ok payload.
 *
 * @note Calls `panic` if `ptr` is not Ok.
 */
void* reml_take_ctor_payload_Ok(void* ptr);

/**
 * @brief Gets the payload of an Err constructor.
 *
 * @param[in] ptr `Err` ADT.
 * @return Err payload.
 *
 * @note Calls `panic` if `ptr` is not Err.
 */
void* reml_ctor_payload_Err(void* ptr);

/**
 * @brief Gets the payload of Option.Some.
 *
 * @param[in] ptr Non-null Some value.
 * @return Borrowed payload of Some. Unit and a nested None are NULL.
 *
 * @note Calls `panic` if `ptr == NULL`.
 */
void* reml_ctor_payload_Some(void* ptr);

/** Takes one owning payload reference and returns an owning reference to a non-null Some. */
void* reml_option_some(void* payload);

/** Borrows the payload of Some, accepting NULL as input. */
void* reml_option_payload(void* option);

/** Consumes one owning reference to Some and returns ownership of the payload. */
void* reml_take_ctor_payload_Some(void* ptr);

/**
 * @brief Parses a decimal integer string and returns a Result.
 *
 * @param[in] value String to parse.
 * @return `Ok(i64)` on success or `Err("parse_int failed")` on failure.
 */
void* parse_int(reml_string_t value);

/** Canonical native ABI entry point for `std.parse.parse_i64`. */
void* std_u002Eparse_u002Eparse_i64(reml_string_t value, int64_t radix);
void* std_u002Eparse_u002Eparse_i64_v1(reml_string_t value);
/** Canonical native ABI entry point for `std.parse.parse_i64` with an explicit radix. */
void* std_u002Eparse_u002Eparse_i64_v2(reml_string_t value, int64_t radix);

/**
 * @brief Entry point for prelude `parse_int`.
 *
 * @param[in] value String to parse.
 * @return The same Result as `parse_int`.
 */
void* parse_int(reml_string_t value);

/** Internal representation of an ADT constructor tag and payload. */
typedef struct {
    /** Tag identifying the constructor. */
    int32_t tag;
    /** Payload associated with the constructor. */
    void* payload;
} reml_adt_t;

/**
 * @brief Creates an ADT with the given tag and payload.
 *
 * @param[in] tag Constructor tag.
 * @param[in] payload Payload to store.
 * @return Newly created ADT object.
 *
 * @note Retains `payload` with `inc_ref`.
 */
void* reml_adt_new(int32_t tag, void* payload);

/** Returns a shared payload-less ADT for tags 0..2 (never freed), or a new one for other tags. */
void* reml_adt_nullary_shared(int32_t tag);

/** Creates the object for one nullary source constructor, publishes it in `slot`, and returns it. */
void* reml_adt_nullary_variant_init(
    void** slot, int32_t tag, const char* identity, int64_t length
);

/** Removes `key` from `map_ptr` in O(log n), returning a new Map and optional removed value. */
void* reml_map_remove(void* map_ptr, uintptr_t key, void** removed_out);

/**
 * @brief Checks whether the ADT tag matches the given tag.
 *
 * @param[in] ptr ADT to check.
 * @param[in] tag Tag to compare.
 * @return True if the tags match, otherwise false.
 */
bool reml_is_ctor_tag(void* ptr, int32_t tag);

/**
 * @brief Gets the ADT payload.
 *
 * @param[in] ptr Target ADT.
 * @return ADT payload, or NULL if `ptr == NULL`.
 *
 * @note Calls `panic` if `ptr` points to a value other than an ADT.
 */
void* reml_adt_payload(void* ptr);

/**
 * Index access intrinsic (Phase 1).
 *
 * - Expects a List or Str target in this version.
 * - Str uses byte indices and panics on an out-of-range index.
 * - List walks from the head and panics on an out-of-range index.
 */
void* reml_index_access(void* target, int64_t index);

/**
 * Field access intrinsic (Phase 1).
 *
 * - Expects a provisional handle such as a Record or Closure.
 * - The field is a UTF-8 C string.
 * - The minimal Phase 1 Record ABI interprets the field as a numeric index string.
 * - Closure uses "env" and "code_ptr" as field names.
 */
void* reml_field_access(void* target, const char* field);

/** Prefers field name metadata and uses numeric positions for legacy records. */
void* reml_record_pattern_field(void* target, const char* field, const char* legacy_index);

/**
 * Dynamic call intrinsic (Phase 1).
 *
 * - Expects a closure handle as the callee.
 * - The Closure code pointer has type `void* (*)(void* env, int64_t argc, void** argv)`.
 * - The argument vector contains boxed values. A NULL result is allowed.
 */
void* reml_call(void* callee, int64_t argc, void** argv);
/** Closure call for generated code whose caller checks for a panic. */
void* reml_call_propagating(void* callee, int64_t argc, void** argv);
/** Calls a function from an operation whose generated caller checks for a panic afterwards.
 *  Returns false with a NULL result after a panic; release the operation's values and return. */
bool reml_call_checked_v1(void* callee, int64_t argc, void** argv, void** result);
/** 呼び出し専用のレイアウトを借用する。従来のクロージャには従来の引数だけを渡す。 */
void* reml_call_with_layouts_v1(void* callee, int64_t argc, void** argv, void* layouts);
void* reml_call_with_layouts_propagating_v1(
    void* callee, int64_t argc, void** argv, void* layouts);

/** コンパイラ生成のクロージャを、引数の所有権を受けられる形で登録する。 */
void* reml_closure_new_with_owned_args_v1(
    void* env, void* code_ptr, bool needs_call_layouts, void* creator_layouts);
/** argv[argc] は各引数の所有権を表す argc 個の uint8_t へのポインタ。 */
void* reml_call_with_owned_args_v1(
    void* callee, int64_t argc, void** argv, void* layouts, bool propagating);
/** 移動元から渡された参照を取得する。借用で呼ばれた場合は参照を一つ保持する。 */
void reml_own_call_arg_v1(int64_t argc, void** argv, int64_t index);

/**
 * @brief Performs an effect using a variadic argument list.
 *
 * @param[in] effect Non-null effect name.
 * @param[in] ... First argument is the payload.
 * @return Result of the effect handler.
 */
void* reml_perform(const char* effect, ...);

/**
 * @brief Performs an effect with one payload argument.
 *
 * @param[in] effect Non-null effect name.
 * @param[in] payload Value passed to the handler.
 * @return Result of the effect handler.
 */
void* reml_perform1(const char* effect, void* payload);
void* reml_perform_standard_io_v1(const char* effect, void* payload, uint64_t launch);
/** Performs an effect and consumes the payload reference, also when the computation is abandoned. */
void* reml_perform_owned_v1(const char* effect, void* payload);
/** Runs a handler's return clause and consumes the reference to the target's value. */
void* reml_effect_handler_return_owned_v1(
    void* (*handler)(void* resume, void* payload, void* env), void* value, void* env_ptr
);
/** Takes ownership of a standard Io payload until delivery or continuation discard. */
void* reml_perform_standard_io_owned_v1(const char* effect, void* payload, uint64_t launch);

/**
 * @brief Returns the length of an array or string.
 *
 * @param[in] target Non-null array or string to measure.
 * @return Array element count or string length.
 *
 * @note Calls `panic` if `target` is NULL or has an unsupported type.
 */
int64_t len(void* target);

/* ========== Internal implementation helpers ========== */

/**
 * Gets the object header.
 *
 * Computes a pointer to the header from the payload pointer.
 * Used for reference counting and type tag access.
 *
 * @param ptr Object pointer immediately after its header.
 * @return Pointer to the header.
 * @note Use this macro only within the implementation.
 */
#define REML_GET_HEADER(ptr) \
    ((reml_object_header_t*)((char*)(ptr) - sizeof(reml_object_header_t)))

/* ========== Test utility functions ========== */

/**
 * Sets the object type tag.
 *
 * @param ptr Object pointer immediately after its header.
 * @param type_tag Type tag to set (reml_type_tag_t).
 */
void reml_set_type_tag(void* ptr, uint32_t type_tag);

/**
 * Gets the object type tag.
 *
 * @param ptr Object pointer immediately after its header.
 * @return Type tag (reml_type_tag_t).
 */
uint32_t reml_get_type_tag(void* ptr);

/** パスが実行環境の形式と一致するか、旧ABIの形式指定なしの値かを返す。 */
bool reml_path_has_native_style(void* value);

/** パスの具体的な形式を返す。無効な値は0、POSIXは1、Windowsは2。 */
uint32_t reml_path_effective_style(void* value);

/** 同じパス型の値について、保存された形式とUTF-8の表記を比較する。 */
bool reml_path_equals(void* left, void* right);

/** 所有権付きの文字列を実行環境の形式のパスとしてbox化する。 */
void* reml_path_box_native(reml_string_t text);

#ifdef DEBUG
/**
 * Prints allocation statistics in debug builds only.
 */
void reml_debug_print_alloc_stats(void);

/**
 * Gets the allocation count in debug builds only.
 */
size_t reml_debug_get_alloc_count(void);

/**
 * Gets the free count in debug builds only.
 */
size_t reml_debug_get_free_count(void);

/**
 * Prints reference count statistics in debug builds only.
 */
void reml_debug_print_refcount_stats(void);
#endif

#include "reml/stdlib/v3/all.h"

#endif // REML_RUNTIME_H
