#if defined(__APPLE__)
#define _DARWIN_C_SOURCE
#else
#define _GNU_SOURCE
#endif
#include <processbridge/processbridge.h>

#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <spawn.h>
#include <stdlib.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <unistd.h>

extern char **environ;

struct pb_process {
    pid_t id;
    int input, output[2];
    bool reaped;
    pb_status status;
};

static void close_once(int *descriptor)
{
    if (*descriptor >= 0) close(*descriptor);
    *descriptor = -1;
}

/* Close-on-exec on both ends, non-blocking on the end the host keeps. */
static int make_pipe(int ends[2], int ours)
{
    if (pipe(ends)) return errno;
    for (int i = 0; i < 2; ++i) {
        if (fcntl(ends[i], F_SETFD, FD_CLOEXEC) < 0) return errno;
    }
    if (fcntl(ends[ours], F_SETFL, O_NONBLOCK) < 0) return errno;
    return 0;
}

pb_result pb_start(const pb_options *options, pb_process **out, int *os_error)
{
    if (out) *out = NULL;
    if (os_error) *os_error = 0;
    if (!options || !options->argv || !options->argv[0] || !out) return PB_INVALID_ARGUMENT;
    pb_process *process = malloc(sizeof(*process));
    if (!process) {
        if (os_error) *os_error = ENOMEM;
        return PB_FAILED;
    }
    *process = (pb_process){.id = -1, .input = -1, .output = {-1, -1}};
    int in[2] = {-1, -1}, outs[2] = {-1, -1}, errs[2] = {-1, -1};
    int error = make_pipe(outs, 0);
    if (!error) error = make_pipe(errs, 0);
    if (!error && options->open_input) error = make_pipe(in, 1);
#ifdef F_SETNOSIGPIPE
    if (!error && options->open_input && fcntl(in[1], F_SETNOSIGPIPE, 1) < 0) error = errno;
#endif

    posix_spawn_file_actions_t actions;
    posix_spawnattr_t attributes;
    bool have_actions = false, have_attributes = false;
    if (!error) error = posix_spawn_file_actions_init(&actions);
    have_actions = !error;
    if (!error) error = posix_spawnattr_init(&attributes);
    have_attributes = !error && have_actions;
    if (!error) {
        error = options->open_input
            ? posix_spawn_file_actions_adddup2(&actions, in[0], 0)
            : posix_spawn_file_actions_addopen(&actions, 0, "/dev/null", O_RDONLY, 0);
    }
    if (!error) error = posix_spawn_file_actions_adddup2(&actions, outs[1], 1);
    if (!error) error = posix_spawn_file_actions_adddup2(&actions, errs[1], 2);
    if (!error && options->directory) {
        error = posix_spawn_file_actions_addchdir_np(&actions, options->directory);
    }
    if (!error) {
        short flags = POSIX_SPAWN_SETPGROUP | POSIX_SPAWN_SETSIGDEF;
#ifdef POSIX_SPAWN_CLOEXEC_DEFAULT
        flags |= POSIX_SPAWN_CLOEXEC_DEFAULT; /* Inherit only what is listed. */
#endif
        sigset_t defaults;
        sigemptyset(&defaults);
        sigaddset(&defaults, SIGPIPE);
        posix_spawnattr_setsigdefault(&attributes, &defaults);
        posix_spawnattr_setpgroup(&attributes, 0);
        error = posix_spawnattr_setflags(&attributes, flags);
    }
    if (!error) {
        error = posix_spawnp(&process->id, options->argv[0], &actions, &attributes,
                             (char *const *)options->argv, environ);
    }
    if (have_attributes) posix_spawnattr_destroy(&attributes);
    if (have_actions) posix_spawn_file_actions_destroy(&actions);

    close_once(&in[0]);
    close_once(&outs[1]);
    close_once(&errs[1]);
    if (error) {
        close_once(&in[1]);
        close_once(&outs[0]);
        close_once(&errs[0]);
        free(process);
        if (os_error) *os_error = error;
        return PB_FAILED;
    }
    process->input = in[1];
    process->output[PB_STDOUT] = outs[0];
    process->output[PB_STDERR] = errs[0];
    *out = process;
    return PB_OK;
}

long pb_id(const pb_process *process) { return (long)process->id; }

int pb_descriptor(const pb_process *process, pb_stream stream) { return process->output[stream]; }
int pb_input_descriptor(const pb_process *process) { return process->input; }

pb_result pb_read(pb_process *process, pb_stream stream, void *buffer, size_t size, size_t *count)
{
    *count = 0;
    if (process->output[stream] < 0) return PB_END;
    if (!size) return PB_INVALID_ARGUMENT;
    ssize_t result;
    do {
        result = read(process->output[stream], buffer, size);
    } while (result < 0 && errno == EINTR);
    if (result > 0) {
        *count = (size_t)result;
        return PB_OK;
    }
    if (result < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) return PB_AGAIN;
    close_once(&process->output[stream]);
    return result ? PB_FAILED : PB_END;
}

pb_result pb_write(pb_process *process, const void *bytes, size_t size, size_t *count)
{
    *count = 0;
    if (process->input < 0) return PB_END;
    ssize_t result;
    do {
        result = write(process->input, bytes, size);
    } while (result < 0 && errno == EINTR);
    if (result >= 0) {
        *count = (size_t)result;
        return PB_OK;
    }
    if (errno == EAGAIN || errno == EWOULDBLOCK) return PB_AGAIN;
    close_once(&process->input);
    return errno == EPIPE ? PB_END : PB_FAILED;
}

void pb_close_input(pb_process *process) { close_once(&process->input); }

pb_result pb_poll(pb_process *process, pb_status *status)
{
    if (!process->reaped) {
        int value = 0;
        pid_t result;
        do {
            result = waitpid(process->id, &value, WNOHANG);
        } while (result < 0 && errno == EINTR);
        if (!result) return PB_AGAIN;
        if (result < 0) return PB_FAILED;
        process->reaped = true;
        process->status = WIFSIGNALED(value) ? (pb_status){true, WTERMSIG(value)}
                                             : (pb_status){false, WEXITSTATUS(value)};
    }
    if (status) *status = process->status;
    return PB_OK;
}

void pb_stop(pb_process *process, bool force)
{
    /* The group outlives its leader while any member remains. */
    kill(-process->id, force ? SIGKILL : SIGTERM);
}

void pb_destroy(pb_process *process)
{
    if (!process) return;
    pb_stop(process, true);
    if (!process->reaped) {
        int value;
        while (waitpid(process->id, &value, 0) < 0 && errno == EINTR) {}
    }
    close_once(&process->input);
    close_once(&process->output[PB_STDOUT]);
    close_once(&process->output[PB_STDERR]);
    free(process);
}
