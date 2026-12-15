#ifndef PROCESSBRIDGE_PROCESSBRIDGE_H
#define PROCESSBRIDGE_PROCESSBRIDGE_H

#include <stdbool.h>
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

/* A child process with non-blocking pipes. Nothing here blocks, starts a
 * thread or runs an event loop: the host watches the descriptors and the
 * process id with its own loop. Keep calls for one process on one thread.
 * The child leads its own process group, so stopping it also stops the
 * processes it started. The current backend is POSIX. */

typedef struct pb_process pb_process;

typedef enum {
    PB_OK,
    PB_AGAIN,             /* No data or no room yet. */
    PB_END,               /* The stream is closed. */
    PB_INVALID_ARGUMENT,
    PB_FAILED             /* os_error describes why. */
} pb_result;

typedef enum { PB_STDOUT, PB_STDERR } pb_stream;

typedef struct {
    const char *const *argv;   /* NULL terminated. argv[0] is a path or a PATH name. */
    const char *directory;     /* Working directory, or NULL to inherit. */
    bool open_input;           /* Otherwise standard input is empty. */
} pb_options;

typedef struct {
    bool signaled;
    int code;                  /* Exit code, or the signal number. */
} pb_status;

/* os_error may be NULL. */
pb_result pb_start(const pb_options *options, pb_process **out, int *os_error);
long pb_id(const pb_process *process);
/* The descriptor to watch for a stream, or -1 once it has ended. */
int pb_descriptor(const pb_process *process, pb_stream stream);
/* The input descriptor, or -1 without one, for waiting until it is writable. */
int pb_input_descriptor(const pb_process *process);
pb_result pb_read(pb_process *process, pb_stream stream, void *buffer, size_t size, size_t *count);
/* Writes as much as fits. */
pb_result pb_write(pb_process *process, const void *bytes, size_t size, size_t *count);
void pb_close_input(pb_process *process);
/* PB_AGAIN while the process runs. Later calls repeat the same status. */
pb_result pb_poll(pb_process *process, pb_status *status);
/* Asks the process group to stop, or kills it when force is set. */
void pb_stop(pb_process *process, bool force);
/* Kills a running process group and releases everything. */
void pb_destroy(pb_process *process);

#ifdef __cplusplus
}
#endif
#endif
