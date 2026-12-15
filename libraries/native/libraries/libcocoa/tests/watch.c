#include <libcocoa/native.h>
#include <libcocoa/watch.h>

#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/wait.h>
#include <unistd.h>

#define CHECK(expression) do { \
    if (!(expression)) { \
        fprintf(stderr, "line %d: %s\n", __LINE__, #expression); \
        exit(EXIT_FAILURE); \
    } \
} while (0)

extern char **environ;

typedef struct { int descriptor, calls, bytes; libcocoa_watch *watch; } reader;

static void count(void *context) { ++*(int *)context; }

static void consume(void *context)
{
    reader *state = context;
    char buffer[16];
    const ssize_t size = read(state->descriptor, buffer, sizeof(buffer));
    ++state->calls;
    if (size > 0) state->bytes += (int)size;
    else {
        libcocoa_watch_cancel(state->watch); /* From within the callback. */
        state->watch = NULL;
    }
}

static void spin(void)
{
    for (int i = 0; i < 10; ++i) libcocoa_run_loop_step(0.01);
}

int main(void)
{
    int ends[2];
    CHECK(!pipe(ends));
    reader state = {.descriptor = ends[0]};
    state.watch = libcocoa_watch_readable(ends[0], consume, &state);
    CHECK(state.watch);
    spin();
    CHECK(state.calls == 0);
    CHECK(write(ends[1], "hello", 5) == 5);
    spin();
    CHECK(state.bytes == 5);
    close(ends[1]);
    spin();
    CHECK(!state.watch); /* The end was reported and the watch cancelled. */
    const int calls = state.calls;
    spin();
    CHECK(state.calls == calls);
    close(ends[0]);

    pid_t child;
    char *const argv[] = {"/bin/sleep", "0.05", NULL};
    CHECK(!posix_spawn(&child, argv[0], NULL, NULL, argv, environ));
    int exits = 0;
    libcocoa_watch *watch = libcocoa_watch_exit(child, count, &exits);
    CHECK(watch);
    for (int i = 0; i < 200 && !exits; ++i) libcocoa_run_loop_step(0.01);
    CHECK(exits == 1);
    libcocoa_watch_cancel(watch);
    spin();
    CHECK(exits == 1 && waitpid(child, NULL, 0) == child);

    int writable = 0, fired = 0, cancelled = 0;
    CHECK(!pipe(ends));
    watch = libcocoa_watch_writable(ends[1], count, &writable);
    CHECK(watch);
    spin();
    CHECK(writable > 0);
    libcocoa_watch_cancel(watch);
    close(ends[0]);
    close(ends[1]);

    watch = libcocoa_watch_after(0.02, count, &fired);
    libcocoa_watch *never = libcocoa_watch_after(0.02, count, &cancelled);
    CHECK(watch && never);
    libcocoa_watch_cancel(never);
    for (int i = 0; i < 200 && !fired; ++i) libcocoa_run_loop_step(0.01);
    spin();
    CHECK(fired == 1 && cancelled == 0); /* Once only. */
    libcocoa_watch_cancel(watch);
    CHECK(!libcocoa_watch_after(-1, count, &fired));

    CHECK(!libcocoa_watch_readable(-1, count, &exits));
    CHECK(!libcocoa_watch_readable(0, NULL, NULL));
    libcocoa_watch_cancel(NULL);
    return EXIT_SUCCESS;
}
