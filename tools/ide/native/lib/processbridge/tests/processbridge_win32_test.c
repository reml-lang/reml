#define WIN32_LEAN_AND_MEAN
#include <processbridge/processbridge.h>

#include <windows.h>
#include <shellapi.h>
#include <io.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(expression) do { \
    if (!(expression)) { \
        fprintf(stderr, "line %d: %s\n", __LINE__, #expression); \
        exit(EXIT_FAILURE); \
    } \
} while (0)

/* The program starts itself as the children these tests talk to. */

static void put_utf8(FILE *to, const wchar_t *wide)
{
    char bytes[1024];
    const int size = WideCharToMultiByte(CP_UTF8, 0, wide, -1, bytes, sizeof(bytes), NULL, NULL);
    if (size > 1) fwrite(bytes, 1, (size_t)size - 1, to);
}

static int child(int argc, wchar_t **argv)
{
    _setmode(_fileno(stdout), 0x8000);
    _setmode(_fileno(stderr), 0x8000);
    _setmode(_fileno(stdin), 0x8000);
    const wchar_t *mode = argv[2];
    if (!wcscmp(mode, L"talk")) {
        fputs("hello ", stdout);
        put_utf8(stdout, L"日本語\n");
        fputs("problem\n", stderr);
        return 3;
    }
    if (!wcscmp(mode, L"cat")) {
        char buffer[512];
        size_t count;
        while ((count = fread(buffer, 1, sizeof(buffer), stdin)) > 0) fwrite(buffer, 1, count, stdout);
        return 0;
    }
    if (!wcscmp(mode, L"flood")) {
        char block[4096];
        memset(block, 'x', sizeof(block));
        for (int i = 0; i < 512; ++i) fwrite(block, 1, sizeof(block), stdout);
        return 0;
    }
    if (!wcscmp(mode, L"args")) {
        for (int i = 3; i < argc; ++i) {
            put_utf8(stdout, argv[i]);
            fputs("|", stdout);
        }
        return 0;
    }
    if (!wcscmp(mode, L"where")) {
        wchar_t folder[MAX_PATH];
        GetCurrentDirectoryW(MAX_PATH, folder);
        put_utf8(stdout, folder);
        return 0;
    }
    if (!wcscmp(mode, L"sleep")) {
        fputs("started\n", stdout);
        fflush(stdout);
        Sleep(60000);
        return 0;
    }
    if (!wcscmp(mode, L"grandchild")) {
        /* Starts a sleeper of its own, which should go when this one is stopped. */
        wchar_t program[MAX_PATH], line[MAX_PATH + 32];
        GetModuleFileNameW(NULL, program, MAX_PATH);
        swprintf(line, MAX_PATH + 32, L"\"%ls\" --child sleep", program);
        STARTUPINFOW startup = {sizeof(startup)};
        PROCESS_INFORMATION info;
        if (CreateProcessW(NULL, line, NULL, NULL, FALSE, CREATE_NO_WINDOW, NULL, NULL, &startup, &info))
            printf("%lu\n", info.dwProcessId);
        fflush(stdout);
        Sleep(60000);
        return 0;
    }
    return 99;
}

typedef struct { char out[3 * 1024 * 1024], err[1024]; size_t out_size, err_size; pb_status status; } outcome;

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
    for (int i = 0; i < 5000; ++i) {
        drain(process, result);
        if (pb_poll(process, &result->status) == PB_OK && pb_descriptor(process, PB_STDOUT) < 0 &&
            pb_descriptor(process, PB_STDERR) < 0) break;
        Sleep(2);
    }
    result->out[result->out_size] = result->err[result->err_size] = '\0';
}

static const char *program;

static pb_process *spawn(const char *mode, const char *directory, bool input, const char *extra)
{
    const char *const argv[] = {program, "--child", mode, extra, NULL};
    const char *const bare[] = {program, "--child", mode, NULL};
    const pb_options options = {.argv = extra ? argv : bare, .directory = directory, .open_input = input};
    pb_process *process;
    CHECK(pb_start(&options, &process, NULL) == PB_OK && pb_id(process) > 0);
    return process;
}

int main(void)
{
    int argc;
    wchar_t **wide = CommandLineToArgvW(GetCommandLineW(), &argc);
    CHECK(wide);
    if (argc >= 3 && !wcscmp(wide[1], L"--child")) return child(argc, wide);
    char path[MAX_PATH];
    GetModuleFileNameA(NULL, path, MAX_PATH);
    program = path;

    static outcome result;
    pb_process *process = spawn("talk", NULL, false, NULL);
    finish(process, &result);
    CHECK(!strcmp(result.out, "hello 日本語\n") && !strcmp(result.err, "problem\n"));
    CHECK(!result.status.signaled && result.status.code == 3);
    CHECK(pb_poll(process, &result.status) == PB_OK && result.status.code == 3);
    pb_destroy(process);

    /* Input goes in, and closing it ends the child. */
    memset(&result, 0, sizeof(result));
    process = spawn("cat", NULL, true, NULL);
    size_t count;
    CHECK(pb_input_descriptor(process) >= 0);
    CHECK(pb_write(process, "ping 日本\n", strlen("ping 日本\n"), &count) == PB_OK && count == strlen("ping 日本\n"));
    pb_close_input(process);
    CHECK(pb_input_descriptor(process) < 0);
    finish(process, &result);
    CHECK(!strcmp(result.out, "ping 日本\n") && result.status.code == 0);
    pb_destroy(process);

    /* Standard input is empty without an input. */
    memset(&result, 0, sizeof(result));
    process = spawn("cat", NULL, false, NULL);
    finish(process, &result);
    CHECK(result.out_size == 0 && result.status.code == 0);
    pb_destroy(process);

    /* A lot of output, more than a pipe holds. */
    memset(&result, 0, sizeof(result));
    process = spawn("flood", NULL, false, NULL);
    finish(process, &result);
    CHECK(result.out_size == 512 * 4096 && result.status.code == 0);
    pb_destroy(process);

    /* Arguments with spaces, quotes and Japanese come through as they went. */
    memset(&result, 0, sizeof(result));
    process = spawn("args", NULL, false, "a b \"c\" 日本語 \\ end\\");
    finish(process, &result);
    CHECK(!strcmp(result.out, "a b \"c\" 日本語 \\ end\\|"));
    pb_destroy(process);

    /* The working directory. */
    memset(&result, 0, sizeof(result));
    char folder[MAX_PATH];
    GetTempPathA(MAX_PATH, folder);
    size_t length = strlen(folder);
    if (length > 3 && folder[length - 1] == '\\') folder[length - 1] = '\0';
    process = spawn("where", folder, false, NULL);
    finish(process, &result);
    CHECK(!_stricmp(result.out, folder));
    pb_destroy(process);

    /* A command that does not exist. */
    const char *const missing[] = {"definitely-not-a-program.exe", NULL};
    const pb_options options = {.argv = missing};
    int error = 0;
    pb_process *none = (pb_process *)1;
    CHECK(pb_start(&options, &none, &error) == PB_FAILED && !none && error == ERROR_FILE_NOT_FOUND);

    /* Stopping ends it, and what it started goes too. */
    memset(&result, 0, sizeof(result));
    process = spawn("grandchild", NULL, false, NULL);
    for (int i = 0; i < 2000 && !strchr(result.out, '\n'); ++i) {
        drain(process, &result);
        Sleep(5);
    }
    const DWORD grandchild = (DWORD)strtoul(result.out, NULL, 10);
    CHECK(grandchild);
    HANDLE other = OpenProcess(SYNCHRONIZE, FALSE, grandchild);
    CHECK(other && WaitForSingleObject(other, 0) == WAIT_TIMEOUT);
    pb_status status;
    CHECK(pb_poll(process, &status) == PB_AGAIN);
    pb_stop(process, false);
    for (int i = 0; i < 2000 && pb_poll(process, &status) == PB_AGAIN; ++i) Sleep(5);
    CHECK(pb_poll(process, &status) == PB_OK && status.signaled);
    CHECK(WaitForSingleObject(other, 5000) == WAIT_OBJECT_0);
    CloseHandle(other);
    pb_destroy(process);

    /* Destroying a running process kills it. */
    process = spawn("sleep", NULL, true, NULL);
    pb_destroy(process);

    puts("processbridge windows tests passed");
    return 0;
}
