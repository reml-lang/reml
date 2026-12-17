/**
 * @file os.c
 * @brief Runtime OS abstraction for file I/O, threads, and error reporting.
 */

#include "../include/reml_os.h"
#include "../include/reml_platform.h"
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef REML_PLATFORM_WINDOWS
#include <bcrypt.h>
#include <wchar.h>
#pragma comment(lib, "bcrypt.lib")
#else
#include <fcntl.h>
#include <signal.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>
#ifdef __linux__
#include <sys/random.h>
#endif
#endif

typedef struct {
#ifdef REML_PLATFORM_WINDOWS
    DWORD win32_error;
#else
    int posix_errno;
#endif
} reml_os_error_state_t;

static REML_THREAD_LOCAL reml_os_error_state_t g_last_error = {0};

/** @brief Clears the most recent OS error stored for this thread. */
void reml_os_clear_last_error(void) {
#ifdef REML_PLATFORM_WINDOWS
    g_last_error.win32_error = 0;
#else
    g_last_error.posix_errno = 0;
#endif
}

/** @brief Saves the current system error from GetLastError or errno. */
static void reml_os_set_system_error(void) {
#ifdef REML_PLATFORM_WINDOWS
    g_last_error.win32_error = GetLastError();
#else
    g_last_error.posix_errno = errno;
#endif
}

/**
 * @brief Writes a readable message for the most recent OS error to a buffer.
 *
 * @param[out] buffer Receives the message.
 * @param[in] buffer_size Size of `buffer` in bytes.
 * @return Number of characters written, excluding the terminating NUL.
 */
size_t reml_os_last_error_message(char* buffer, size_t buffer_size) {
    if (buffer == NULL || buffer_size == 0) {
        return 0;
    }

#ifdef REML_PLATFORM_WINDOWS
    DWORD code = g_last_error.win32_error;
    if (code == 0) {
        buffer[0] = '\0';
        return 0;
    }

    DWORD length = FormatMessageA(
        FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS,
        NULL,
        code,
        MAKELANGID(LANG_NEUTRAL, SUBLANG_DEFAULT),
        buffer,
        (DWORD)buffer_size,
        NULL);

    if (length == 0) {
        snprintf(buffer, buffer_size, "Win32 error %lu", code);
        return strnlen(buffer, buffer_size);
    }

    // Strip trailing line endings that FormatMessageA may append.
    while (length > 0 &&
           (buffer[length - 1] == '\r' || buffer[length - 1] == '\n')) {
        buffer[--length] = '\0';
    }
    return (size_t)length;
#else
    int code = g_last_error.posix_errno;
    if (code == 0) {
        buffer[0] = '\0';
        return 0;
    }

    const char* msg = strerror(code);
    if (msg == NULL) {
        snprintf(buffer, buffer_size, "POSIX error %d", code);
    } else {
        strncpy(buffer, msg, buffer_size);
        buffer[buffer_size - 1] = '\0';
    }
    return strnlen(buffer, buffer_size);
#endif
}

#ifdef REML_PLATFORM_WINDOWS
/**
 * @brief Converts a UTF-8 path to UTF-16 for Win32 APIs.
 *
 * @param[in] utf8_path Source UTF-8 path, which may be NULL.
 * @return Converted buffer, or NULL on failure.
 */
static wchar_t* reml_os_utf8_to_wide(const char* utf8_path) {
    if (utf8_path == NULL) {
        return NULL;
    }

    int required = MultiByteToWideChar(CP_UTF8,
                                       MB_ERR_INVALID_CHARS,
                                       utf8_path,
                                       -1,
                                       NULL,
                                       0);
    if (required <= 0) {
        reml_os_set_system_error();
        return NULL;
    }

    wchar_t* buffer =
        (wchar_t*)malloc((size_t)required * sizeof(wchar_t));
    if (buffer == NULL) {
        return NULL;
    }

    int converted = MultiByteToWideChar(CP_UTF8,
                                        MB_ERR_INVALID_CHARS,
                                        utf8_path,
                                        -1,
                                        buffer,
                                        required);
    if (converted == 0) {
        reml_os_set_system_error();
        free(buffer);
        return NULL;
    }

    return buffer;
}

HMODULE reml_os_library_open(const char* utf8_path) {
    wchar_t* wide_path = reml_os_utf8_to_wide(utf8_path);
    if (wide_path == NULL) {
        return NULL;
    }

    HMODULE library = LoadLibraryW(wide_path);
    if (library == NULL) {
        reml_os_set_system_error();
    }
    free(wide_path);
    return library;
}

void reml_os_library_close(HMODULE library) {
    (void)FreeLibrary(library);
}
#endif

/** @brief Checks that the path is non-null and nonempty. */
static reml_os_result_t reml_os_validate_path(const char* path) {
    if (path == NULL || path[0] == '\0') {
        return REML_OS_ERROR_INVALID_ARGUMENT;
    }
    return REML_OS_SUCCESS;
}

/**
 * @brief Opens a file for reading.
 *
 * @param[in] utf8_path UTF-8 path.
 * @param[out] out_file Receives the open file handle.
 * @return Result code for the operation.
 */
reml_os_result_t reml_os_file_open_read(const char* utf8_path,
                                        reml_os_file_t* out_file) {
    if (out_file == NULL) {
        return REML_OS_ERROR_INVALID_ARGUMENT;
    }

    reml_os_result_t validation = reml_os_validate_path(utf8_path);
    if (validation != REML_OS_SUCCESS) {
        return validation;
    }

#ifdef REML_PLATFORM_WINDOWS
    wchar_t* wide_path = reml_os_utf8_to_wide(utf8_path);
    if (wide_path == NULL) {
        return REML_OS_ERROR_SYSTEM_FAILURE;
    }

    HANDLE handle = CreateFileW(wide_path,
                                GENERIC_READ,
                                FILE_SHARE_READ | FILE_SHARE_WRITE,
                                NULL,
                                OPEN_EXISTING,
                                FILE_ATTRIBUTE_NORMAL,
                                NULL);
    free(wide_path);

    if (handle == INVALID_HANDLE_VALUE) {
        reml_os_set_system_error();
        return REML_OS_ERROR_SYSTEM_FAILURE;
    }

    out_file->handle = handle;
#else
    int fd = open(utf8_path, O_RDONLY);
    if (fd == -1) {
        reml_os_set_system_error();
        return REML_OS_ERROR_SYSTEM_FAILURE;
    }
    out_file->fd = fd;
#endif

    reml_os_clear_last_error();
    return REML_OS_SUCCESS;
}

/**
 * @brief Opens a file for writing.
 *
 * @param[in] utf8_path UTF-8 path.
 * @param[in] truncate Truncates existing contents when nonzero.
 * @param[out] out_file Receives the open file handle.
 * @return Result code for the operation.
 */
reml_os_result_t reml_os_file_open_write(const char* utf8_path,
                                         int truncate,
                                         reml_os_file_t* out_file) {
    if (out_file == NULL) {
        return REML_OS_ERROR_INVALID_ARGUMENT;
    }

    reml_os_result_t validation = reml_os_validate_path(utf8_path);
    if (validation != REML_OS_SUCCESS) {
        return validation;
    }

#ifdef REML_PLATFORM_WINDOWS
    wchar_t* wide_path = reml_os_utf8_to_wide(utf8_path);
    if (wide_path == NULL) {
        return REML_OS_ERROR_SYSTEM_FAILURE;
    }

    DWORD creation = truncate ? CREATE_ALWAYS : OPEN_ALWAYS;
    HANDLE handle = CreateFileW(wide_path,
                                GENERIC_WRITE,
                                FILE_SHARE_READ,
                                NULL,
                                creation,
                                FILE_ATTRIBUTE_NORMAL,
                                NULL);
    free(wide_path);

    if (handle == INVALID_HANDLE_VALUE) {
        reml_os_set_system_error();
        return REML_OS_ERROR_SYSTEM_FAILURE;
    }

    if (!truncate) {
        SetFilePointer(handle, 0, NULL, FILE_END);
    }

    out_file->handle = handle;
#else
    int flags = O_WRONLY | O_CREAT;
    if (truncate) {
        flags |= O_TRUNC;
    } else {
        flags |= O_APPEND;
    }

    int fd = open(utf8_path, flags, 0666);
    if (fd == -1) {
        reml_os_set_system_error();
        return REML_OS_ERROR_SYSTEM_FAILURE;
    }
    out_file->fd = fd;
#endif

    reml_os_clear_last_error();
    return REML_OS_SUCCESS;
}

/**
 * @brief Reads up to `buffer_size` bytes from a file.
 *
 * @param[in] file File to read.
 * @param[out] buffer Buffer that receives the bytes.
 * @param[in] buffer_size Maximum bytes to read.
 * @param[out] bytes_read Actual number of bytes read.
 * @return Result code for the operation.
 */
reml_os_result_t reml_os_file_read(reml_os_file_t* file,
                                   void* buffer,
                                   size_t buffer_size,
                                   size_t* bytes_read) {
    if (file == NULL || buffer == NULL || bytes_read == NULL) {
        return REML_OS_ERROR_INVALID_ARGUMENT;
    }

#ifdef REML_PLATFORM_WINDOWS
    DWORD read_bytes = 0;
    if (!ReadFile(file->handle, buffer, (DWORD)buffer_size, &read_bytes, NULL)) {
        reml_os_set_system_error();
        *bytes_read = 0;
        return REML_OS_ERROR_SYSTEM_FAILURE;
    }
    *bytes_read = (size_t)read_bytes;
#else
    ssize_t result = read(file->fd, buffer, buffer_size);
    if (result < 0) {
        reml_os_set_system_error();
        *bytes_read = 0;
        return REML_OS_ERROR_SYSTEM_FAILURE;
    }
    *bytes_read = (size_t)result;
#endif

    reml_os_clear_last_error();
    return REML_OS_SUCCESS;
}

/**
 * @brief Writes up to `buffer_size` bytes to a file.
 *
 * @param[in] file File to write.
 * @param[in] buffer Data to write.
 * @param[in] buffer_size Requested byte count.
 * @param[out] bytes_written Actual number of bytes written.
 * @return Result code for the operation.
 */
reml_os_result_t reml_os_file_write(reml_os_file_t* file,
                                    const void* buffer,
                                    size_t buffer_size,
                                    size_t* bytes_written) {
    if (file == NULL || buffer == NULL || bytes_written == NULL) {
        return REML_OS_ERROR_INVALID_ARGUMENT;
    }

#ifdef REML_PLATFORM_WINDOWS
    DWORD written = 0;
    if (!WriteFile(file->handle,
                   buffer,
                   (DWORD)buffer_size,
                   &written,
                   NULL)) {
        reml_os_set_system_error();
        *bytes_written = 0;
        return REML_OS_ERROR_SYSTEM_FAILURE;
    }
    *bytes_written = (size_t)written;
#else
    ssize_t result = write(file->fd, buffer, buffer_size);
    if (result < 0) {
        reml_os_set_system_error();
        *bytes_written = 0;
        return REML_OS_ERROR_SYSTEM_FAILURE;
    }
    *bytes_written = (size_t)result;
#endif

    reml_os_clear_last_error();
    return REML_OS_SUCCESS;
}

/**
 * @brief Repeats file writes until the entire buffer is written.
 *
 * @param[in] file File to write.
 * @param[in] buffer Data to write.
 * @param[in] buffer_size Total byte count.
 * @return Result code for the operation.
 */
reml_os_result_t reml_os_file_write_all(reml_os_file_t* file,
                                        const void* buffer,
                                        size_t buffer_size) {
    if (file == NULL || buffer == NULL) {
        return REML_OS_ERROR_INVALID_ARGUMENT;
    }

    const uint8_t* bytes = (const uint8_t*)buffer;
    size_t total_written = 0;

    while (total_written < buffer_size) {
        size_t chunk_written = 0;
        reml_os_result_t result = reml_os_file_write(
            file, bytes + total_written, buffer_size - total_written,
            &chunk_written);
        if (result != REML_OS_SUCCESS) {
            return result;
        }
        if (chunk_written == 0) {
            return REML_OS_ERROR_SYSTEM_FAILURE;
        }
        total_written += chunk_written;
    }

    return REML_OS_SUCCESS;
}

/** @brief Returns the reml_os_file_t for standard output. */
reml_os_file_t reml_os_stdout(void) {
    reml_os_file_t file;
#ifdef REML_PLATFORM_WINDOWS
    file.handle = GetStdHandle(STD_OUTPUT_HANDLE);
#else
    file.fd = STDOUT_FILENO;
#endif
    return file;
}

/** @brief Returns the reml_os_file_t for standard error. */
reml_os_file_t reml_os_stderr(void) {
    reml_os_file_t file;
#ifdef REML_PLATFORM_WINDOWS
    file.handle = GetStdHandle(STD_ERROR_HANDLE);
#else
    file.fd = STDERR_FILENO;
#endif
    return file;
}

/**
 * @brief Closes a file handle and marks it invalid.
 *
 * @param[in,out] file Handle to close.
 */
void reml_os_file_close(reml_os_file_t* file) {
    if (file == NULL) {
        return;
    }

#ifdef REML_PLATFORM_WINDOWS
    if (file->handle != NULL && file->handle != INVALID_HANDLE_VALUE) {
        CloseHandle(file->handle);
        file->handle = INVALID_HANDLE_VALUE;
    }
#else
    if (file->fd >= 0) {
        close(file->fd);
        file->fd = -1;
    }
#endif
}

#ifdef REML_PLATFORM_WINDOWS
/** @brief Internal payload holding the thread entry function and context. */
typedef struct {
    reml_os_thread_entry_t entry;
    void* context;
} reml_thread_payload_t;

/** @brief Win32 thread start routine that invokes the user entry function. */
static DWORD WINAPI reml_thread_start(LPVOID param) {
    reml_thread_payload_t* payload = (reml_thread_payload_t*)param;
    if (payload != NULL && payload->entry != NULL) {
        payload->entry(payload->context);
    }
    free(payload);
    return 0;
}
#else
/** @brief Internal payload holding the thread entry function and context. */
typedef struct {
    reml_os_thread_entry_t entry;
    void* context;
} reml_thread_payload_t;

/** @brief pthread start routine that invokes the user entry function. */
static void* reml_thread_start(void* param) {
    reml_thread_payload_t* payload = (reml_thread_payload_t*)param;
    if (payload != NULL && payload->entry != NULL) {
        payload->entry(payload->context);
    }
    free(payload);
    return NULL;
}
#endif

/**
 * @brief Starts a new OS thread.
 *
 * @param[out] thread Receives information about the started thread.
 * @param[in] entry Function to run when the thread starts.
 * @param[in] context Context passed to `entry`.
 * @return Result code for the operation.
 */
reml_os_result_t reml_os_thread_start(reml_os_thread_t* thread,
                                      reml_os_thread_entry_t entry,
                                      void* context) {
    if (thread == NULL || entry == NULL) {
        return REML_OS_ERROR_INVALID_ARGUMENT;
    }

    reml_thread_payload_t* payload =
        (reml_thread_payload_t*)malloc(sizeof(reml_thread_payload_t));
    if (payload == NULL) {
        return REML_OS_ERROR_SYSTEM_FAILURE;
    }

    payload->entry = entry;
    payload->context = context;

#ifdef REML_PLATFORM_WINDOWS
    HANDLE handle = CreateThread(NULL,
                                 0,
                                 reml_thread_start,
                                 payload,
                                 0,
                                 NULL);
    if (handle == NULL) {
        free(payload);
        reml_os_set_system_error();
        return REML_OS_ERROR_SYSTEM_FAILURE;
    }
    thread->handle = handle;
#else
    pthread_t tid;
    int result = pthread_create(&tid, NULL, reml_thread_start, payload);
    if (result != 0) {
        free(payload);
        g_last_error.posix_errno = result;
        return REML_OS_ERROR_SYSTEM_FAILURE;
    }
    thread->thread = tid;
#endif

    thread->active = 1;
    reml_os_clear_last_error();
    return REML_OS_SUCCESS;
}

/**
 * @brief Waits for a started thread to finish.
 *
 * @param[in,out] thread Thread to join.
 * @return Result code for the operation.
 */
reml_os_result_t reml_os_thread_join(reml_os_thread_t* thread) {
    if (thread == NULL || !thread->active) {
        return REML_OS_ERROR_INVALID_ARGUMENT;
    }

#ifdef REML_PLATFORM_WINDOWS
    DWORD wait_result = WaitForSingleObject(thread->handle, INFINITE);
    if (wait_result != WAIT_OBJECT_0) {
        reml_os_set_system_error();
        return REML_OS_ERROR_SYSTEM_FAILURE;
    }
    CloseHandle(thread->handle);
    thread->handle = NULL;
#else
    int result = pthread_join(thread->thread, NULL);
    if (result != 0) {
        g_last_error.posix_errno = result;
        return REML_OS_ERROR_SYSTEM_FAILURE;
    }
#endif

    thread->active = 0;
    reml_os_clear_last_error();
    return REML_OS_SUCCESS;
}

int32_t reml_os_random_bytes(uint8_t* buffer, size_t len) {
    if (len == 0) {
        return 0;
    }
    if (buffer == NULL) {
        return -1;
    }
#ifdef REML_PLATFORM_WINDOWS
    size_t offset = 0;
    while (offset < len) {
        size_t chunk = len - offset;
        ULONG batch = chunk > (size_t)UINT32_MAX ? (ULONG)UINT32_MAX : (ULONG)chunk;
        NTSTATUS status = BCryptGenRandom(
            NULL,
            (PUCHAR)(buffer + offset),
            batch,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG
        );
        if (status != 0) {
            return (int32_t)status;
        }
        offset += (size_t)batch;
    }
    return 0;
#elif defined(__APPLE__)
    arc4random_buf(buffer, len);
    return 0;
#else
    size_t offset = 0;
    while (offset < len) {
#ifdef __linux__
        ssize_t n = getrandom(buffer + offset, len - offset, 0);
        if (n < 0) {
            int err = errno;
            if (err == EINTR) {
                continue;
            }
            return err != 0 ? (int32_t)err : (int32_t)EIO;
        }
        if (n == 0) {
            return (int32_t)EIO;
        }
        offset += (size_t)n;
#else
        int fd = open("/dev/urandom", O_RDONLY);
        if (fd < 0) {
            return errno != 0 ? (int32_t)errno : (int32_t)EIO;
        }
        while (offset < len) {
            ssize_t n = read(fd, buffer + offset, len - offset);
            if (n < 0) {
                int err = errno;
                if (err == EINTR) {
                    continue;
                }
                close(fd);
                return err != 0 ? (int32_t)err : (int32_t)EIO;
            }
            if (n == 0) {
                close(fd);
                return (int32_t)EIO;
            }
            offset += (size_t)n;
        }
        close(fd);
#endif
    }
    return 0;
#endif
}

int32_t reml_os_unix_millis(int64_t* out_millis) {
    if (out_millis == NULL) {
        return -1;
    }
#ifdef REML_PLATFORM_WINDOWS
    FILETIME ft;
    GetSystemTimeAsFileTime(&ft);
    ULARGE_INTEGER uli;
    uli.LowPart = ft.dwLowDateTime;
    uli.HighPart = ft.dwHighDateTime;
    const uint64_t epoch_diff = UINT64_C(116444736000000000);
    if (uli.QuadPart >= epoch_diff) {
        *out_millis = (int64_t)((uli.QuadPart - epoch_diff) / UINT64_C(10000));
    } else {
        uint64_t before = epoch_diff - uli.QuadPart;
        *out_millis = -(int64_t)((before + UINT64_C(9999)) / UINT64_C(10000));
    }
    return 0;
#else
    struct timespec ts;
    if (clock_gettime(CLOCK_REALTIME, &ts) != 0) {
        return errno != 0 ? (int32_t)errno : (int32_t)EIO;
    }
    *out_millis = (int64_t)ts.tv_sec * INT64_C(1000) + (int64_t)(ts.tv_nsec / 1000000L);
    return 0;
#endif
}

uint32_t reml_os_process_id(void) {
#ifdef REML_PLATFORM_WINDOWS
    return (uint32_t)GetCurrentProcessId();
#else
    return (uint32_t)getpid();
#endif
}

#ifndef REML_PLATFORM_WINDOWS
static int32_t reml_os_posix_errno_or_eio(void) {
    int err = errno;
    return err != 0 ? (int32_t)err : (int32_t)EIO;
}

int32_t reml_os_posix_signal_send(uint32_t pid, int32_t sig) {
    if (kill((pid_t)pid, sig) == 0) {
        return 0;
    }
    return reml_os_posix_errno_or_eio();
}

int32_t reml_os_posix_map(
    size_t len,
    int32_t protection,
    int32_t flags,
    int fd,
    int64_t offset,
    void** mapped
) {
    off_t native_offset = (off_t)offset;
    if ((int64_t)native_offset != offset) {
        return (int32_t)EOVERFLOW;
    }
    void* address = mmap(NULL, len, protection, flags, fd, native_offset);
    if (address == MAP_FAILED) {
        return reml_os_posix_errno_or_eio();
    }
    *mapped = address;
    return 0;
}

int32_t reml_os_posix_protect(void* address, size_t len, int32_t protection) {
    return mprotect(address, len, protection) == 0 ? 0 : reml_os_posix_errno_or_eio();
}

int32_t reml_os_posix_unmap(void* address, size_t len) {
    return munmap(address, len) == 0 ? 0 : reml_os_posix_errno_or_eio();
}

int32_t reml_os_posix_open_shared(const char* name, int32_t flags, int32_t* fd) {
    int new_fd = shm_open(name, flags, (mode_t)0600);
    if (new_fd < 0) {
        return reml_os_posix_errno_or_eio();
    }
    *fd = (int32_t)new_fd;
    return 0;
}

int32_t reml_os_posix_unlink_shared(const char* name) {
    return shm_unlink(name) == 0 ? 0 : reml_os_posix_errno_or_eio();
}

int32_t reml_os_posix_close(int fd) {
    return close(fd) == 0 ? 0 : reml_os_posix_errno_or_eio();
}

int32_t reml_os_posix_pipe_set_nonblocking(int fd) {
    int flags;
    for (;;) {
        flags = fcntl(fd, F_GETFL);
        if (flags >= 0) {
            break;
        }
        int32_t err = reml_os_posix_errno_or_eio();
        if (err != EINTR) {
            return err;
        }
    }
    for (;;) {
        if (fcntl(fd, F_SETFL, flags | O_NONBLOCK) >= 0) {
            return 0;
        }
        int32_t err = reml_os_posix_errno_or_eio();
        if (err != EINTR) {
            return err;
        }
    }
}

int32_t reml_os_posix_pipe_read(int fd, uint8_t* buffer, size_t len, size_t* out_read) {
    ssize_t result = read(fd, buffer, len);
    if (result < 0) {
        return reml_os_posix_errno_or_eio();
    }
    *out_read = (size_t)result;
    return 0;
}
#endif
