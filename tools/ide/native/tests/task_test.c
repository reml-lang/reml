#ifdef _WIN32
#include "platform_win32.h"
#include <windows.h>
/* One step of the loop the application runs: due timers, then a short wait. */
#define libcocoa_run_loop_step(seconds) (platform_run_due(), Sleep((DWORD)((seconds) * 1000)))
#else
#include <libcocoa/native.h>
#endif

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "output.h"
#include "task.h"

#define CHECK(expression) do { \
    if (!(expression)) { \
        fprintf(stderr, "line %d: %s\n", __LINE__, #expression); \
        exit(EXIT_FAILURE); \
    } \
} while (0)

typedef struct {
    char text[8192];
    size_t length;
    int finished;
    pb_status status;
    task *destroy_when_done;
} record;

static void collect(void *context, const char *bytes, size_t length)
{
    record *seen = context;
    if (seen->length + length >= sizeof(seen->text)) return;
    memcpy(seen->text + seen->length, bytes, length);
    seen->length += length;
}

static void done(void *context, pb_status status)
{
    record *seen = context;
    ++seen->finished;
    seen->status = status;
    task_destroy(seen->destroy_when_done);
}

static task *shell(const char *script, record *seen)
{
    memset(seen, 0, sizeof(*seen));
#ifdef _WIN32
    const char *const argv[] = {"cmd.exe", "/d", "/c", script, NULL};
    const char *const where = "C:/";
#else
    const char *const argv[] = {"/bin/sh", "-c", script, NULL};
    const char *const where = "/";
#endif
    const task_callbacks callbacks = {collect, done, seen};
    task *job = task_start(argv, where, &callbacks, NULL);
    CHECK(job && task_running(job));
    return job;
}

static void wait_for(const record *seen)
{
    for (int i = 0; i < 500 && !seen->finished; ++i) libcocoa_run_loop_step(0.01);
    CHECK(seen->finished == 1);
}

#ifdef _WIN32
#define ECHO_BOTH "echo one& echo two 1>&2& exit 2"
#define BACKGROUND "start /b ping -n 20 127.0.0.1 & echo started"
#define SLOW "ping -n 20 127.0.0.1 >nul"
#define QUICK "exit 0"
#else
#define ECHO_BOTH "echo one; echo two >&2; exit 2"
#define BACKGROUND "sleep 20 & echo started"
#define SLOW "sleep 20"
#define QUICK "exit 0"
#endif

static void running_commands(void)
{
    static record seen;
    task *job = shell(ECHO_BOTH, &seen);
    wait_for(&seen);
    CHECK(!task_running(job) && seen.status.code == 2);
    CHECK(strstr(seen.text, "one") && strstr(seen.text, "two"));
    task_destroy(job);

    /* A leftover background process must not delay completion. */
    job = shell(BACKGROUND, &seen);
    wait_for(&seen);
    CHECK(seen.status.code == 0 && strstr(seen.text, "started"));
    task_destroy(job);

    job = shell(SLOW, &seen);
    task_stop(job);
    wait_for(&seen);
    CHECK(seen.status.signaled);
    task_destroy(job);

    /* Destroying from the completion callback, or while running. */
    job = shell(QUICK, &seen);
    seen.destroy_when_done = job;
    wait_for(&seen);
    job = shell(SLOW, &seen);
    task_destroy(job);
    for (int i = 0; i < 20; ++i) libcocoa_run_loop_step(0.01);
    CHECK(!seen.finished);
}

static void filtering(void)
{
    output_filter filter = {0};
    static char out[3 * 8192 + 256];
    /* A character split between reads, control sequences and invalid bytes. */
    size_t used = output_filter_feed(&filter, "\x1b[31mred\x1b[0m\r\n\xe6\x97", 16, out);
    used += output_filter_feed(&filter, "\xa5\xff\xe6x", 4, out + used);
    out[used] = '\0';
    CHECK(!strcmp(out, "red\n\xe6\x97\xa5\xef\xbf\xbd\xef\xbf\xbdx"));
    static char long_line[5000];
    memset(long_line, 'a', sizeof(long_line));
    filter = (output_filter){0};
    CHECK(output_filter_feed(&filter, long_line, sizeof(long_line), out) == sizeof(long_line) + 2);

    char path[256];
    size_t line, column;
    CHECK(output_location("  --> /tmp/a b.reml:2:27", path, sizeof(path), &line, &column));
    CHECK(!strcmp(path, "/tmp/a b.reml") && line == 2 && column == 27);
    CHECK(output_location("type.mismatch: /tmp/x.reml:3:11: 型が一致しません", path, sizeof(path), &line, &column));
    CHECK(!strcmp(path, "/tmp/x.reml") && line == 3 && column == 11);
    CHECK(!output_location("error: 型が一致しません", path, sizeof(path), &line, &column));
    CHECK(!output_location("see: /tmp/x.reml", path, sizeof(path), &line, &column));
    CHECK(!output_location("$ reml run /tmp/x.reml", path, sizeof(path), &line, &column));
#ifdef _WIN32
    CHECK(output_location("  --> C:\\Users\\日本\\a b.reml:2:27", path, sizeof(path), &line, &column));
    CHECK(!strcmp(path, "C:\\Users\\日本\\a b.reml") && line == 2 && column == 27);
    CHECK(output_location("type.mismatch: D:/x/y.reml:3:11: 型が一致しません", path, sizeof(path), &line, &column));
    CHECK(!strcmp(path, "D:/x/y.reml") && line == 3 && column == 11);
    CHECK(!output_location("note: C:foo.reml:3:11:", path, sizeof(path), &line, &column));
#endif
}

int main(void)
{
    filtering();
    running_commands();
    return EXIT_SUCCESS;
}
