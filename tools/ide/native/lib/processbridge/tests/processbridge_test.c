#define _DEFAULT_SOURCE
#define _DARWIN_C_SOURCE
#include <processbridge/processbridge.h>

#include <errno.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#define CHECK(expression) do { \
    if (!(expression)) { \
        fprintf(stderr, "line %d: %s\n", __LINE__, #expression); \
        exit(EXIT_FAILURE); \
    } \
} while (0)

typedef struct { char out[256 * 1024], err[1024]; size_t out_size, err_size; pb_status status; } outcome;

static void drain(pb_process *process, outcome *result)
{
    size_t count;
    while (pb_read(process, PB_STDOUT, result->out + result->out_size,
                   sizeof(result->out) - 1 - result->out_size, &count) == PB_OK) result->out_size += count;
    while (pb_read(process, PB_STDERR, result->err + result->err_size,
                   sizeof(result->err) - 1 - result->err_size, &count) == PB_OK) result->err_size += count;
}

static void finish(pb_process *process, outcome *result)
{
    while (pb_poll(process, &result->status) == PB_AGAIN) {
        drain(process, result);
        usleep(1000);
    }
    while (pb_descriptor(process, PB_STDOUT) >= 0 || pb_descriptor(process, PB_STDERR) >= 0) {
        drain(process, result);
        usleep(1000);
    }
    result->out[result->out_size] = result->err[result->err_size] = '\0';
}

static pb_process *shell(const char *script, const char *directory, bool input)
{
    const char *const argv[] = {"/bin/sh", "-c", script, NULL};
    const pb_options options = {.argv = argv, .directory = directory, .open_input = input};
    pb_process *process;
    CHECK(pb_start(&options, &process, NULL) == PB_OK && pb_id(process) > 0);
    return process;
}

int main(void)
{
    static outcome result;
    pb_process *process = shell("pwd; echo problem >&2; cat; exit 3", "/", false);
    finish(process, &result);
    CHECK(!strcmp(result.out, "/\n") && !strcmp(result.err, "problem\n"));
    CHECK(!result.status.signaled && result.status.code == 3);
    CHECK(pb_poll(process, &result.status) == PB_OK && result.status.code == 3);
    pb_destroy(process);

    /* Input reaches the child and closing it ends the child. */
    memset(&result, 0, sizeof(result));
    process = shell("cat", NULL, true);
    size_t count;
    CHECK(pb_write(process, "ping\n", 5, &count) == PB_OK && count == 5);
    pb_close_input(process);
    CHECK(pb_write(process, "x", 1, &count) == PB_END);
    finish(process, &result);
    CHECK(!strcmp(result.out, "ping\n") && result.status.code == 0);
    pb_destroy(process);

    /* Writing to a child that has gone must not raise SIGPIPE. */
    process = shell("exit 0", NULL, true);
    while (pb_poll(process, NULL) == PB_AGAIN) usleep(1000);
    CHECK(pb_write(process, "x", 1, &count) == PB_END);
    pb_destroy(process);

    /* More output than a pipe holds. */
    memset(&result, 0, sizeof(result));
    process = shell("i=0; while [ $i -lt 4000 ]; do echo 0123456789012345678901234567890; i=$((i+1)); done",
                    NULL, false);
    finish(process, &result);
    CHECK(result.out_size == 4000 * 32 && result.status.code == 0);
    pb_destroy(process);

    /* Stopping reaches grandchildren, which share the group. */
    memset(&result, 0, sizeof(result));
    process = shell("sleep 20 & echo ready; wait", NULL, false);
    while (!result.out_size) {
        drain(process, &result);
        usleep(1000);
    }
    pb_stop(process, false);
    finish(process, &result); /* Ends only once sleep releases the pipe. */
    CHECK(result.status.signaled && result.status.code == SIGTERM);
    pb_destroy(process);

    /* Destroying a running process leaves nothing behind. */
    process = shell("sleep 20", NULL, false);
    const long id = pb_id(process);
    pb_destroy(process);
    CHECK(kill((pid_t)id, 0) < 0 && errno == ESRCH);

    const char *const missing[] = {"/nonexistent/program", NULL};
    const pb_options options = {.argv = missing};
    int error = 0;
    CHECK(pb_start(&options, &process, &error) == PB_FAILED && !process && error == ENOENT);
    CHECK(pb_start(NULL, &process, &error) == PB_INVALID_ARGUMENT);
    return EXIT_SUCCESS;
}
