#ifndef REML_OS_H
#define REML_OS_H

/**
 * @file reml_os.h
 * @brief Runtime OS abstraction for file I/O, threads, and error reporting.
 */

#include "reml_platform.h"
#include <stddef.h>
#include <stdint.h>

#ifdef REML_PLATFORM_WINDOWS
#include <windows.h>
#else
#include <pthread.h>
#endif

/**
 * @brief Common result codes for OS abstraction calls.
 */
typedef enum {
    /** Successful completion. */
    REML_OS_SUCCESS = 0,
    /** Invalid argument, such as NULL or an uninitialized handle. */
    REML_OS_ERROR_INVALID_ARGUMENT = 1,
    /** System API call failed. */
    REML_OS_ERROR_SYSTEM_FAILURE = 2,
    /** Unsupported in the current environment. */
    REML_OS_ERROR_NOT_SUPPORTED = 3
} reml_os_result_t;

/**
 * @brief Opaque wrapper for an OS file handle.
 */
typedef struct {
#ifdef REML_PLATFORM_WINDOWS
    /** Win32 file handle. */
    HANDLE handle;
#else
    /** POSIX file descriptor. */
    int fd;
#endif
} reml_os_file_t;

/**
 * @brief Opaque wrapper for an OS thread handle.
 */
typedef struct {
#ifdef REML_PLATFORM_WINDOWS
    /** Win32 thread handle. */
    HANDLE handle;
#else
    /** POSIX thread ID. */
    pthread_t thread;
#endif
    /** One while the thread is valid and has yet to be joined. */
    int active;
} reml_os_thread_t;

/**
 * @brief Type of the entry function called when a thread starts.
 *
 * @param[in] context Arbitrary caller-supplied context.
 */
typedef void (*reml_os_thread_entry_t)(void* context);

/**
 * @brief Opens a file for reading.
 *
 * @param[in] utf8_path Non-null, nonempty UTF-8 path.
 * @param[out] out_file Receives the opened handle.
 * @return Result code for the operation.
 */
reml_os_result_t reml_os_file_open_read(const char* utf8_path,
                                        reml_os_file_t* out_file);
/**
 * @brief Opens a file for writing.
 *
 * @param[in] utf8_path Non-null, nonempty UTF-8 path.
 * @param[in] truncate Truncates existing contents when nonzero.
 * @param[out] out_file Receives the opened handle.
 * @return Result code for the operation.
 */
reml_os_result_t reml_os_file_open_write(const char* utf8_path,
                                         int truncate,
                                         reml_os_file_t* out_file);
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
                                   size_t* bytes_read);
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
                                    size_t* bytes_written);
/**
 * @brief Closes a file handle.
 *
 * @param[in,out] file Handle to close. A null pointer is a no-op.
 */
void reml_os_file_close(reml_os_file_t* file);

/**
 * @brief Repeats writes until the entire buffer is written.
 *
 * @param[in] file File to write.
 * @param[in] buffer Data to write.
 * @param[in] buffer_size Total byte count.
 * @return Result code for the operation.
 */
reml_os_result_t reml_os_file_write_all(reml_os_file_t* file,
                                        const void* buffer,
                                        size_t buffer_size);

/**
 * @brief Returns the standard output file handle.
 *
 * @return Standard output handle.
 */
reml_os_file_t reml_os_stdout(void);
/**
 * @brief Returns the standard error file handle.
 *
 * @return Standard error handle.
 */
reml_os_file_t reml_os_stderr(void);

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
                                      void* context);
/**
 * @brief Waits for a started thread to finish.
 *
 * @param[in,out] thread Thread to join.
 * @return Result code for the operation.
 */
reml_os_result_t reml_os_thread_join(reml_os_thread_t* thread);

/**
 * @brief Returns a description of the most recent OS error.
 *
 * @param[out] buffer Buffer that receives the description.
 * @param[in] buffer_size Buffer capacity in bytes.
 * @return Number of characters written, excluding the terminating NUL.
 */
size_t reml_os_last_error_message(char* buffer, size_t buffer_size);
/**
 * @brief Clears the most recent OS error stored for this thread.
 */
void reml_os_clear_last_error(void);

/** @brief Fills `buffer` with `len` cryptographically secure random bytes. Returns 0 on success, or OS error code on failure. */
int32_t reml_os_random_bytes(uint8_t* buffer, size_t len);

/** @brief Reads the current Unix timestamp in milliseconds. Returns 0 on success, or OS error code on failure. */
int32_t reml_os_unix_millis(int64_t* out_millis);

/** @brief Returns the current OS process identifier. */
uint32_t reml_os_process_id(void);

#ifdef REML_PLATFORM_WINDOWS
/** @brief Opens a Win32 loader reference from a NUL-terminated UTF-8 path. */
HMODULE reml_os_library_open(const char* utf8_path);

/** @brief Releases an owned Win32 loader reference. */
void reml_os_library_close(HMODULE library);
#else
/** @brief Sends a POSIX signal to the target process. Returns 0 on success, or errno on failure. */
int32_t reml_os_posix_signal_send(uint32_t pid, int32_t sig);

/** @brief Maps memory with mmap(2). Returns 0 on success, or errno on failure. */
int32_t reml_os_posix_map(size_t len,
                            int32_t protection,
                            int32_t flags,
                            int fd,
                            int64_t offset,
                            void** mapped);

/** @brief Updates memory protection with mprotect(2). Returns 0 on success, or errno on failure. */
int32_t reml_os_posix_protect(void* address, size_t len, int32_t protection);

/** @brief Unmaps memory with munmap(2). Returns 0 on success, or errno on failure. */
int32_t reml_os_posix_unmap(void* address, size_t len);

/** @brief Opens a POSIX shared memory object with shm_open(3). Returns 0 on success, or errno on failure. */
int32_t reml_os_posix_open_shared(const char* name, int32_t flags, int32_t* fd);

/** @brief Unlinks a POSIX shared memory object with shm_unlink(3). Returns 0 on success, or errno on failure. */
int32_t reml_os_posix_unlink_shared(const char* name);

/** @brief Closes a POSIX file descriptor with close(2). Returns 0 on success, or errno on failure. */
int32_t reml_os_posix_close(int fd);

/** @brief Configures a POSIX pipe descriptor as non-blocking. Returns 0 on success, or errno on failure. */
int32_t reml_os_posix_pipe_set_nonblocking(int fd);

/** @brief Reads from a POSIX pipe descriptor. Returns 0 on success, or errno on failure. */
int32_t reml_os_posix_pipe_read(int fd, uint8_t* buffer, size_t len, size_t* out_read);
#endif

#endif /* REML_OS_H */
