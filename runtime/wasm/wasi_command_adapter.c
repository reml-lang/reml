/*
 * Reml WASI command shim.
 *
 * The command entry, numeric exit and standard output use the WASI 0.2
 * Canonical ABI. Preview 1 imports remain internal to the optional file
 * transform and launch grant adapters.
 */

typedef unsigned char u8;
typedef unsigned int u32;
typedef unsigned long usize;
typedef unsigned long long u64;
typedef long long i64;

typedef struct {
    const void *base;
    usize length;
} const_iovec;

typedef struct {
    void *base;
    usize length;
} iovec;

typedef struct {
    const u8 *data;
    int length;
} reml_string;

#define WASI_IMPORT(name) \
    __attribute__((import_module("wasi_snapshot_preview1"), import_name(name)))

extern u32 wasi_args_sizes_get(u32 *argc, u32 *argv_bytes) WASI_IMPORT("args_sizes_get");
extern u32 wasi_args_get(u8 **argv, u8 *argv_bytes) WASI_IMPORT("args_get");
extern u32 wasi_environ_sizes_get(u32 *count, u32 *bytes) WASI_IMPORT("environ_sizes_get");
extern u32 wasi_environ_get(u8 **environment, u8 *environment_bytes) WASI_IMPORT("environ_get");
extern u32 wasi_fd_read(u32 fd, const iovec *iovs, u32 count, u32 *read) WASI_IMPORT("fd_read");
extern u32 wasi_fd_write(u32 fd, const const_iovec *iovs, u32 count, u32 *written) WASI_IMPORT("fd_write");
extern u32 wasi_fd_close(u32 fd) WASI_IMPORT("fd_close");
extern u32 wasi_path_open(u32 fd, u32 dirflags, const u8 *path, usize path_length,
                          u32 oflags, u64 rights_base, u64 rights_inheriting,
                          u32 fdflags, u32 *opened_fd) WASI_IMPORT("path_open");
extern __attribute__((noreturn, import_module("cm32p2|wasi:cli/exit@0.2"),
                      import_name("exit-with-code")))
void wasi_exit_with_code(u8 status);

extern int reml_core_entry_v1(void);
extern u64 reml_wasm_panic_report_v1(void);
#ifdef REML_WASM_LAUNCH_CAPABILITIES
extern u8 *reml_wasm_prepare_launch_grants_v1(usize length);
#endif
#ifdef REML_WASI_REPORT_PANICS
extern u64 reml_panic_generation(void);
extern int reml_wasm_panic_finish_v1(void);
#endif

extern void *mem_alloc(usize size);
extern void mem_free(void *pointer);
extern void dec_ref(void *pointer);
extern void *reml_box_string(reml_string value);
extern reml_string reml_unbox_string(void *value);
extern void *reml_wasm_box_bytes(const u8 *bytes, usize length);
extern void *reml_adt_new(int tag, void *payload);
extern void *reml_record_from(int length, void **fields);

extern u32 wasi_get_stdin(void)
    __attribute__((import_module("cm32p2|wasi:cli/stdin@0.2"), import_name("get-stdin")));
extern void wasi_stream_read(u32 stream, u64 length, u32 *result)
    __attribute__((import_module("cm32p2|wasi:io/streams@0.2"),
                   import_name("[method]input-stream.blocking-read")));
extern void wasi_input_stream_drop(u32 stream)
    __attribute__((import_module("cm32p2|wasi:io/streams@0.2"), import_name("input-stream_drop")));
extern void wasi_error_drop(u32 error)
    __attribute__((import_module("cm32p2|wasi:io/error@0.2"), import_name("error_drop")));
extern u32 wasi_get_stdout(void)
    __attribute__((import_module("cm32p2|wasi:cli/stdout@0.2"), import_name("get-stdout")));
extern u32 wasi_get_stderr(void)
    __attribute__((import_module("cm32p2|wasi:cli/stderr@0.2"), import_name("get-stderr")));
extern void wasi_stream_write(u32 stream, const u8 *bytes, usize length, u32 *result)
    __attribute__((import_module("cm32p2|wasi:io/streams@0.2"),
                   import_name("[method]output-stream.blocking-write-and-flush")));
extern void wasi_stream_drop(u32 stream)
    __attribute__((import_module("cm32p2|wasi:io/streams@0.2"), import_name("output-stream_drop")));

#ifdef REML_WASI_FILE_TRANSFORM
extern i64 transform_byte(i64 value);
enum {
    WASI_PREOPEN_ROOT = 3,
    WASI_OFLAGS_CREAT = 1,
    WASI_OFLAGS_TRUNC = 8,
    WASI_RIGHT_FD_READ = 1 << 1,
    WASI_RIGHT_FD_WRITE = 1 << 6,
};
#endif

static __attribute__((noinline, noreturn)) void reml_wasi_command_failed(void) {
    __builtin_trap();
}

enum { WASI_STREAM_ERROR = 1, WASI_STREAM_CLOSED = 2 };

static u32 write_stream(u32 stream, const u8 *bytes, usize length) {
    while (length != 0) {
        usize chunk = length < 4096 ? length : 4096;
        u32 result[3];
        wasi_stream_write(stream, bytes, chunk, result);
        if ((result[0] & 0xffu) != 0) {
            if ((result[1] & 0xffu) != 0) return WASI_STREAM_CLOSED;
            wasi_error_drop(result[2]);
            return WASI_STREAM_ERROR;
        }
        bytes += chunk;
        length -= chunk;
    }
    return 0;
}

#ifdef REML_WASI_FILE_TRANSFORM
static u32 write_file(u32 fd, const u8 *bytes, usize length) {
    while (length != 0) {
        const_iovec chunk = {bytes, length};
        u32 written = 0;
        u32 error = wasi_fd_write(fd, &chunk, 1, &written);
        if (error != 0 || written == 0) return error == 0 ? 1 : error;
        bytes += written;
        length -= written;
    }
    return 0;
}

#endif

#ifdef REML_WASI_REPORT_PANICS
static __attribute__((noinline, noreturn)) void reml_wasi_reported_panic(u64 location) {
    u32 stream = wasi_get_stderr();
    const u8 *report = (const u8 *)(usize)(u32)location;
    usize size = (usize)(location >> 32);
    static const u8 prefix[] = "\nREML_WASM_PANIC_V1 ";
    static const u8 digits[] = "0123456789abcdef";
    if (write_stream(stream, prefix, sizeof(prefix) - 1) != 0) __builtin_trap();
    u8 buffer[256];
    while (size != 0) {
        usize count = size < sizeof(buffer) / 2 ? size : sizeof(buffer) / 2;
        for (usize index = 0; index < count; ++index) {
            buffer[2 * index] = digits[report[index] >> 4];
            buffer[2 * index + 1] = digits[report[index] & 15u];
        }
        if (write_stream(stream, buffer, 2 * count) != 0) __builtin_trap();
        report += count;
        size -= count;
    }
    (void)write_stream(stream, (const u8 *)"\n", 1);
    wasi_stream_drop(stream);
    __builtin_trap();
}
#endif

static void *print(u32 stream, const u8 *data, int length, int newline) {
    static const u8 line_feed = '\n';
    int error = length < 0 || write_stream(stream, data, (usize)length) != 0
        || (newline && write_stream(stream, &line_feed, 1) != 0);
    wasi_stream_drop(stream);
    if (error) reml_wasi_command_failed();
    return (void *)0;
}

void *reml_wasi_print_str(const u8 *data, int length) {
    return print(wasi_get_stdout(), data, length, 0);
}

void *reml_wasi_println_str(const u8 *data, int length) {
    return print(wasi_get_stdout(), data, length, 1);
}

void *reml_wasi_eprintln_str(const u8 *data, int length) {
    return print(wasi_get_stderr(), data, length, 1);
}

__attribute__((export_name("cm32p2_realloc")))
u8 *reml_wasi_realloc(u8 *old, usize old_size, usize alignment, usize size) {
    if (alignment > 8 || size > 0x7fffffffu) __builtin_trap();
    if (size == 0) {
        mem_free(old);
        return (u8 *)0;
    }
    u8 *bytes = (u8 *)mem_alloc(size);
    usize copied = old_size < size ? old_size : size;
    for (usize index = 0; index < copied; ++index) bytes[index] = old[index];
    mem_free(old);
    return bytes;
}

static void *wrap_result(int tag, void *payload) {
    void *result = reml_adt_new(tag, payload);
    dec_ref(payload);
    return result;
}

static void *stdio_error(int kind, const u8 *message, int length) {
    void *kind_value = reml_adt_new(kind, (void *)0);
    void *message_value = reml_box_string((reml_string){message, length});
    void *fields[] = {kind_value, message_value, (void *)0, (void *)0, (void *)0, (void *)0};
    void *error = reml_record_from(6, fields);
    dec_ref(kind_value);
    dec_ref(message_value);
    return wrap_result(1, error);
}

static void *print_result(void *text, u32 stream, int newline, const u8 *message, int message_length) {
    static const u8 invalid[] = "print received an invalid Str";
    static const u8 line_feed = '\n';
    reml_string value = text == (void *)0 ? (reml_string){(void *)0, -1} : reml_unbox_string(text);
    if (value.length < 0 || (value.length > 0 && value.data == (void *)0)) {
        wasi_stream_drop(stream);
        return stdio_error(3, invalid, sizeof(invalid) - 1);
    }
    u32 error = write_stream(stream, value.data, (usize)value.length);
    if (error == 0 && newline) error = write_stream(stream, &line_feed, 1);
    wasi_stream_drop(stream);
    if (error == 0) return wrap_result(0, (void *)0);
    return stdio_error(error == WASI_STREAM_CLOSED ? 13 : 3, message, message_length);
}

void *reml_std_io_print(void *text) {
    static const u8 message[] = "could not write to standard output";
    return print_result(text, wasi_get_stdout(), 0, message, sizeof(message) - 1);
}

void *reml_std_io_println(void *text) {
    static const u8 message[] = "could not write to standard output";
    return print_result(text, wasi_get_stdout(), 1, message, sizeof(message) - 1);
}

void *reml_std_io_eprintln(void *text) {
    static const u8 message[] = "could not write to standard error";
    return print_result(text, wasi_get_stderr(), 1, message, sizeof(message) - 1);
}

void *reml_std_io_read_stdin(i64 limit) {
    if (limit < 0) {
        static const u8 message[] = "read_stdin limit is invalid";
        return stdio_error(3, message, sizeof(message) - 1);
    }
    u32 stream = wasi_get_stdin();
    u8 *bytes = (u8 *)0;
    usize length = 0;
    usize capacity = 0;
    int error = 0;
    for (;;) {
        u64 remaining = (u64)limit - length;
        u64 request = remaining < 4096 ? remaining + 1 : 4096;
        u32 result[3];
        wasi_stream_read(stream, request, result);
        if ((result[0] & 0xffu) != 0) {
            if ((result[1] & 0xffu) == 0) {
                wasi_error_drop(result[2]);
                error = 3;
            }
            break;
        }
        u8 *chunk = (u8 *)(usize)result[1];
        usize count = result[2];
        if (count > remaining || count > 0x7ffffff0u - length) {
            mem_free(chunk);
            error = 11;
            break;
        }
        if (count == 0) break;
        if (length + count > capacity) {
            usize grown = capacity < 4096 ? 4096 : capacity * 2;
            if (grown > 0x7ffffff0u) grown = 0x7ffffff0u;
            if ((u64)grown > (u64)limit) grown = (usize)limit;
            if (grown < length + count) grown = length + count;
            bytes = reml_wasi_realloc(bytes, length, 1, grown);
            capacity = grown;
        }
        for (usize index = 0; index < count; ++index) bytes[length + index] = chunk[index];
        length += count;
        mem_free(chunk);
    }
    wasi_input_stream_drop(stream);
    if (error != 0) {
        static const u8 message[] = "read_stdin failed";
        mem_free(bytes);
        return stdio_error(error, message, sizeof(message) - 1);
    }
    void *boxed = reml_wasm_box_bytes(bytes, length);
    mem_free(bytes);
    return wrap_result(0, boxed);
}

#if defined(REML_WASI_FILE_TRANSFORM) || defined(REML_WASM_LAUNCH_CAPABILITIES)
static usize string_length(const u8 *value) {
    usize length = 0;
    while (value[length] != 0) length += 1;
    return length;
}
#endif

#ifdef REML_WASM_LAUNCH_CAPABILITIES
static void prepare_launch_grants(u8 *const *environment, u32 count) {
    static const char name[] = "REML_LAUNCH_CAPABILITIES=";
    for (u32 index = 0; index < count; ++index) {
        const u8 *entry = environment[index];
        usize prefix = 0;
        while (name[prefix] && entry[prefix] == (u8)name[prefix]) ++prefix;
        if (name[prefix]) continue;
        const u8 *encoded = entry + prefix;
        usize length = string_length(encoded);
        u8 *destination = reml_wasm_prepare_launch_grants_v1(length);
        if (destination) {
            for (usize offset = 0; offset < length; ++offset)
                destination[offset] = encoded[offset];
        }
        return;
    }
}
#endif

#ifdef REML_WASI_FILE_TRANSFORM
static u32 open_input(const u8 *path, u32 *fd) {
    return wasi_path_open(WASI_PREOPEN_ROOT, 0, path, string_length(path), 0,
                          WASI_RIGHT_FD_READ, 0, 0, fd);
}

static u32 open_output(const u8 *path, u32 *fd) {
    return wasi_path_open(WASI_PREOPEN_ROOT, 0, path, string_length(path),
                          WASI_OFLAGS_CREAT | WASI_OFLAGS_TRUNC,
                          WASI_RIGHT_FD_WRITE, 0, 0, fd);
}

static u32 transform_file(const u8 *input_path, const u8 *output_path) {
    u32 input = 0;
    u32 output = 0;
    u32 error = open_input(input_path, &input);
    if (error != 0) return error;
    error = open_output(output_path, &output);
    if (error != 0) {
        wasi_fd_close(input);
        return error;
    }

    u8 buffer[256];
    for (;;) {
        iovec chunk = {buffer, sizeof(buffer)};
        u32 count = 0;
        error = wasi_fd_read(input, &chunk, 1, &count);
        if (error != 0 || count == 0) break;
        for (u32 index = 0; index < count; index += 1) {
            buffer[index] = (u8)transform_byte((i64)buffer[index]);
#ifdef REML_WASI_REPORT_PANICS
            if (reml_panic_generation() != 0) break;
#endif
        }
#ifdef REML_WASI_REPORT_PANICS
        if (reml_panic_generation() != 0) break;
#endif
        error = write_file(output, buffer, count);
        if (error != 0) break;
    }
    wasi_fd_close(output);
    wasi_fd_close(input);
    return error;
}

#endif

__attribute__((export_name("cm32p2|wasi:cli/run@0.2|run")))
int reml_wasi_run(void) {
#ifdef REML_WASM_LAUNCH_CAPABILITIES
    u32 environment_count = 0;
    u32 environment_bytes = 0;
    if (wasi_environ_sizes_get(&environment_count, &environment_bytes) != 0 ||
        environment_count > 32 || environment_bytes > 4096)
        reml_wasi_command_failed();
    u8 *environment[32];
    u8 environment_storage[4096];
    if (wasi_environ_get(environment, environment_storage) != 0)
        reml_wasi_command_failed();
    prepare_launch_grants(environment, environment_count);
#endif

    int status = reml_core_entry_v1();
    if (status != 0) {
#ifdef REML_WASI_REPORT_PANICS
        u64 report = reml_wasm_panic_report_v1();
        if (report >> 32 != 0) reml_wasi_reported_panic(report);
#endif
        wasi_exit_with_code((u8)status);
    }

#ifdef REML_WASI_FILE_TRANSFORM
    u32 argc = 0;
    u32 argv_bytes = 0;
    if (wasi_args_sizes_get(&argc, &argv_bytes) != 0 ||
        argc > 32 || argv_bytes > 4096)
        reml_wasi_command_failed();
    if (argc >= 3) {
        u8 *argv[32];
        u8 bytes[4096];
        if (wasi_args_get(argv, bytes) != 0) reml_wasi_command_failed();
        u32 error = transform_file(argv[1], argv[2]);
#ifdef REML_WASI_REPORT_PANICS
        if (reml_wasm_panic_finish_v1() != 0)
            reml_wasi_reported_panic(reml_wasm_panic_report_v1());
#endif
        if (error != 0) reml_wasi_command_failed();
    }
#endif
    return 0;
}
