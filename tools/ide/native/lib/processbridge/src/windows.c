#define WIN32_LEAN_AND_MEAN
#include <processbridge/processbridge.h>

#include <windows.h>

#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* The Windows backend. The pipes are named pipes opened for overlapped I/O on
 * this side, so that a read or a write never blocks and PB_AGAIN is honest.
 * Nothing can be watched through a descriptor here: the host asks again after a
 * short time, and pb_descriptor only says whether a stream is still open. The
 * child and what it starts belong to a job object, so that stopping it stops
 * them too. There is no polite stop without a console, so stopping always
 * ends the job. */

enum { BUFFER = 64 * 1024 };

typedef struct {
    HANDLE handle;            /* NULL once ended. */
    OVERLAPPED overlapped;
    bool pending;
    char data[BUFFER];
    size_t have, taken;
} reader;

struct pb_process {
    HANDLE process, job;
    DWORD id;
    reader readers[2];
    HANDLE input;             /* NULL without one. */
    OVERLAPPED write;
    bool writing;
    char *outgoing;
    bool exited, forced;
    pb_status status;
};

static int report(int *os_error, DWORD error)
{
    if (os_error) *os_error = (int)error;
    return PB_FAILED;
}

static wchar_t *widen(const char *text)
{
    const int size = MultiByteToWideChar(CP_UTF8, 0, text, -1, NULL, 0);
    wchar_t *wide = size > 0 ? malloc((size_t)size * sizeof(*wide)) : NULL;
    if (wide) MultiByteToWideChar(CP_UTF8, 0, text, -1, wide, size);
    return wide;
}

/* The command line the way CommandLineToArgvW reads it back. */
static wchar_t *command_line(const char *const *argv)
{
    size_t size = 1;
    wchar_t **parts = NULL;
    size_t count = 0;
    while (argv[count]) ++count;
    parts = calloc(count ? count : 1, sizeof(*parts));
    if (!parts) return NULL;
    for (size_t i = 0; i < count; ++i) {
        parts[i] = widen(argv[i]);
        if (!parts[i]) goto fail;
        size += 2 * wcslen(parts[i]) + 3;
    }
    wchar_t *line = malloc(size * sizeof(*line));
    if (!line) goto fail;
    wchar_t *at = line;
    for (size_t i = 0; i < count; ++i) {
        if (i) *at++ = L' ';
        const wchar_t *text = parts[i];
        const bool plain = *text && !wcspbrk(text, L" \t\n\v\"");
        if (plain) {
            while (*text) *at++ = *text++;
            continue;
        }
        *at++ = L'"';
        for (;; ++text) {
            size_t slashes = 0;
            while (*text == L'\\') {
                ++slashes;
                ++text;
            }
            if (!*text) {
                for (size_t s = 0; s < slashes * 2; ++s) *at++ = L'\\';
                break;
            }
            if (*text == L'"') {
                for (size_t s = 0; s < slashes * 2 + 1; ++s) *at++ = L'\\';
            } else {
                for (size_t s = 0; s < slashes; ++s) *at++ = L'\\';
            }
            *at++ = *text;
        }
        *at++ = L'"';
    }
    *at = L'\0';
    for (size_t i = 0; i < count; ++i) free(parts[i]);
    free(parts);
    return line;
fail:
    for (size_t i = 0; i < count; ++i) free(parts[i]);
    free(parts);
    return NULL;
}

/* One pipe: this side overlapped, the child's side an ordinary inheritable handle. */
static bool make_pipe(HANDLE *mine, HANDLE *theirs, bool mine_reads)
{
    static volatile LONG counter;
    wchar_t name[96];
    swprintf(name, 96, L"\\\\.\\pipe\\processbridge-%lu-%ld", GetCurrentProcessId(), InterlockedIncrement(&counter));
    *mine = CreateNamedPipeW(name,
                             (mine_reads ? PIPE_ACCESS_INBOUND : PIPE_ACCESS_OUTBOUND) | FILE_FLAG_OVERLAPPED |
                                 FILE_FLAG_FIRST_PIPE_INSTANCE,
                             PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, 1,
                             BUFFER, BUFFER, 0, NULL);
    if (*mine == INVALID_HANDLE_VALUE) return false;
    SECURITY_ATTRIBUTES inherit = {sizeof(inherit), NULL, TRUE};
    *theirs = CreateFileW(name, mine_reads ? GENERIC_WRITE : GENERIC_READ, 0, &inherit, OPEN_EXISTING,
                          FILE_ATTRIBUTE_NORMAL, NULL);
    if (*theirs == INVALID_HANDLE_VALUE) {
        CloseHandle(*mine);
        return false;
    }
    return true;
}

static void close_reader(reader *source)
{
    if (source->handle) {
        if (source->pending) {
            CancelIoEx(source->handle, &source->overlapped);
            DWORD ignored;
            GetOverlappedResult(source->handle, &source->overlapped, &ignored, TRUE);
        }
        CloseHandle(source->handle);
        source->handle = NULL;
    }
    if (source->overlapped.hEvent) CloseHandle(source->overlapped.hEvent);
    source->overlapped.hEvent = NULL;
    source->pending = false;
}

static void close_writer(pb_process *process)
{
    if (process->input) {
        if (process->writing) {
            /* What was handed over still goes out, for a moment. */
            DWORD ignored;
            if (WaitForSingleObject(process->write.hEvent, 1000) != WAIT_OBJECT_0) {
                CancelIoEx(process->input, &process->write);
            }
            GetOverlappedResult(process->input, &process->write, &ignored, TRUE);
            process->writing = false;
        }
        CloseHandle(process->input);
        process->input = NULL;
    }
    if (process->write.hEvent) CloseHandle(process->write.hEvent);
    process->write.hEvent = NULL;
    free(process->outgoing);
    process->outgoing = NULL;
}

pb_result pb_start(const pb_options *options, pb_process **out, int *os_error)
{
    if (!options || !options->argv || !options->argv[0] || !out) return PB_INVALID_ARGUMENT;
    *out = NULL;
    pb_process *process = calloc(1, sizeof(*process));
    if (!process) return (pb_result)report(os_error, ERROR_OUTOFMEMORY);
    HANDLE theirs[3] = {NULL, NULL, NULL}; /* standard input, output, error of the child */
    DWORD error = ERROR_SUCCESS;
    wchar_t *line = command_line(options->argv), *directory = options->directory ? widen(options->directory) : NULL;
    LPPROC_THREAD_ATTRIBUTE_LIST attributes = NULL;
    PROCESS_INFORMATION info = {0};
    bool started = false;

    if (!line || (options->directory && !directory)) {
        error = ERROR_OUTOFMEMORY;
        goto done;
    }
    for (int stream = 0; stream < 2; ++stream) {
        process->readers[stream].overlapped.hEvent = CreateEventW(NULL, TRUE, FALSE, NULL);
        if (!process->readers[stream].overlapped.hEvent ||
            !make_pipe(&process->readers[stream].handle, &theirs[stream + 1], true)) {
            error = GetLastError();
            goto done;
        }
    }
    if (options->open_input) {
        process->write.hEvent = CreateEventW(NULL, TRUE, FALSE, NULL);
        if (!process->write.hEvent || !make_pipe(&process->input, &theirs[0], false)) {
            error = GetLastError();
            goto done;
        }
    } else {
        SECURITY_ATTRIBUTES inherit = {sizeof(inherit), NULL, TRUE};
        theirs[0] = CreateFileW(L"NUL", GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, &inherit, OPEN_EXISTING,
                                FILE_ATTRIBUTE_NORMAL, NULL);
        if (theirs[0] == INVALID_HANDLE_VALUE) {
            theirs[0] = NULL;
            error = GetLastError();
            goto done;
        }
    }

    /* Only these three handles go to the child. */
    SIZE_T size = 0;
    InitializeProcThreadAttributeList(NULL, 1, 0, &size);
    attributes = malloc(size);
    if (!attributes || !InitializeProcThreadAttributeList(attributes, 1, 0, &size) ||
        !UpdateProcThreadAttribute(attributes, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, theirs, sizeof(theirs), NULL,
                                   NULL)) {
        error = GetLastError();
        goto done;
    }
    STARTUPINFOEXW startup = {0};
    startup.StartupInfo.cb = sizeof(startup);
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdInput = theirs[0];
    startup.StartupInfo.hStdOutput = theirs[1];
    startup.StartupInfo.hStdError = theirs[2];
    startup.lpAttributeList = attributes;

    process->job = CreateJobObjectW(NULL, NULL);
    if (process->job) {
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION limits = {0};
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(process->job, JobObjectExtendedLimitInformation, &limits, sizeof(limits));
    }
    if (!CreateProcessW(NULL, line, NULL, NULL, TRUE,
                        CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT |
                            CREATE_SUSPENDED,
                        NULL, directory, &startup.StartupInfo, &info)) {
        error = GetLastError();
        goto done;
    }
    if (process->job) AssignProcessToJobObject(process->job, info.hProcess);
    ResumeThread(info.hThread);
    CloseHandle(info.hThread);
    process->process = info.hProcess;
    process->id = info.dwProcessId;
    started = true;

done:
    for (int i = 0; i < 3; ++i) {
        if (theirs[i]) CloseHandle(theirs[i]);
    }
    if (attributes) {
        DeleteProcThreadAttributeList(attributes);
        free(attributes);
    }
    free(line);
    free(directory);
    if (!started) {
        for (int i = 0; i < 2; ++i) close_reader(&process->readers[i]);
        close_writer(process);
        if (process->job) CloseHandle(process->job);
        free(process);
        return (pb_result)report(os_error, error);
    }
    *out = process;
    return PB_OK;
}

long pb_id(const pb_process *process) { return process ? (long)process->id : -1; }

int pb_descriptor(const pb_process *process, pb_stream stream)
{
    return process && (stream == PB_STDOUT || stream == PB_STDERR) && process->readers[stream].handle ? 1 : -1;
}

int pb_input_descriptor(const pb_process *process) { return process && process->input ? 1 : -1; }

pb_result pb_read(pb_process *process, pb_stream stream, void *buffer, size_t size, size_t *count)
{
    if (!process || !buffer || !size || !count || (stream != PB_STDOUT && stream != PB_STDERR))
        return PB_INVALID_ARGUMENT;
    *count = 0;
    reader *source = &process->readers[stream];
    if (!source->handle) return PB_END;
    if (source->taken == source->have) {
        source->taken = source->have = 0;
        DWORD got = 0;
        if (!source->pending) {
            ResetEvent(source->overlapped.hEvent);
            if (!ReadFile(source->handle, source->data, BUFFER, &got, &source->overlapped)) {
                const DWORD error = GetLastError();
                if (error == ERROR_IO_PENDING) {
                    source->pending = true;
                } else {
                    close_reader(source);
                    return error == ERROR_BROKEN_PIPE ? PB_END : PB_FAILED;
                }
            }
        }
        if (source->pending) {
            if (!GetOverlappedResult(source->handle, &source->overlapped, &got, FALSE)) {
                const DWORD error = GetLastError();
                if (error == ERROR_IO_INCOMPLETE) return PB_AGAIN;
                source->pending = false;
                close_reader(source);
                return error == ERROR_BROKEN_PIPE ? PB_END : PB_FAILED;
            }
            source->pending = false;
        }
        if (!got) return PB_AGAIN;
        source->have = got;
    }
    const size_t take = source->have - source->taken < size ? source->have - source->taken : size;
    memcpy(buffer, source->data + source->taken, take);
    source->taken += take;
    *count = take;
    return PB_OK;
}

pb_result pb_write(pb_process *process, const void *bytes, size_t size, size_t *count)
{
    if (!process || (!bytes && size) || !count) return PB_INVALID_ARGUMENT;
    *count = 0;
    if (!process->input) return PB_END;
    if (process->writing) {
        DWORD done;
        if (!GetOverlappedResult(process->input, &process->write, &done, FALSE)) {
            if (GetLastError() == ERROR_IO_INCOMPLETE) return PB_AGAIN;
            process->writing = false;
            return PB_END; /* The reader is gone. */
        }
        process->writing = false;
    }
    if (!size) return PB_OK;
    if (!process->outgoing) process->outgoing = malloc(BUFFER);
    if (!process->outgoing) return PB_FAILED;
    const size_t take = size < BUFFER ? size : BUFFER;
    memcpy(process->outgoing, bytes, take);
    ResetEvent(process->write.hEvent);
    DWORD done = 0;
    if (!WriteFile(process->input, process->outgoing, (DWORD)take, &done, &process->write)) {
        if (GetLastError() != ERROR_IO_PENDING) return GetLastError() == ERROR_BROKEN_PIPE ||
                                                      GetLastError() == ERROR_NO_DATA ? PB_END : PB_FAILED;
        process->writing = true;
    }
    *count = take; /* Accepted, whether or not it has gone through yet. */
    return PB_OK;
}

void pb_close_input(pb_process *process)
{
    if (process) close_writer(process);
}

pb_result pb_poll(pb_process *process, pb_status *status)
{
    if (!process || !status) return PB_INVALID_ARGUMENT;
    if (!process->exited) {
        if (WaitForSingleObject(process->process, 0) != WAIT_OBJECT_0) return PB_AGAIN;
        DWORD code = 0;
        GetExitCodeProcess(process->process, &code);
        process->exited = true;
        process->status.signaled = process->forced;
        process->status.code = (int)code;
    }
    *status = process->status;
    return PB_OK;
}

void pb_stop(pb_process *process, bool force)
{
    (void)force; /* Without a console there is nothing gentler to send. */
    if (!process || process->exited) return;
    process->forced = true;
    if (process->job) TerminateJobObject(process->job, 1);
    else TerminateProcess(process->process, 1);
}

void pb_destroy(pb_process *process)
{
    if (!process) return;
    if (!process->exited && WaitForSingleObject(process->process, 0) != WAIT_OBJECT_0) {
        if (process->job) TerminateJobObject(process->job, 1);
        else TerminateProcess(process->process, 1);
    }
    for (int i = 0; i < 2; ++i) close_reader(&process->readers[i]);
    close_writer(process);
    if (process->job) CloseHandle(process->job);
    CloseHandle(process->process);
    free(process);
}
