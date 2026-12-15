#ifndef REML_WINDOWS_COMPAT_H
#define REML_WINDOWS_COMPAT_H

/*
 * Win32 implementation of the small POSIX-shaped surface historically used
 * by intrinsics.c. New runtime code should use reml_os.h directly; this
 * compatibility boundary keeps the legacy async implementation isolated from
 * pthread, clock_gettime, nanosleep, and sysconf dependencies on Windows.
 */

#include "reml_platform.h"

#ifdef REML_PLATFORM_WINDOWS

#include <errno.h>
#include <limits.h>
#include <process.h>
#include <stdint.h>
#include <stdlib.h>
#include <time.h>
#include <windows.h>

/* Rust updates the Win32 process environment directly, while the MSVC CRT
 * keeps a separate getenv cache. Read through Win32 so Rust and C observe the
 * same configuration during embedded-runtime execution. */
static char* reml_windows_getenv(const char* name) {
    static __declspec(thread) char value[32767];
    if (name == NULL || name[0] == '\0') {
        return NULL;
    }
    DWORD length = GetEnvironmentVariableA(name, value, (DWORD)sizeof(value));
    if (length == 0 || length >= (DWORD)sizeof(value)) {
        return NULL;
    }
    return value;
}

#define getenv reml_windows_getenv

typedef SRWLOCK pthread_mutex_t;
typedef CONDITION_VARIABLE pthread_cond_t;
typedef HANDLE pthread_t;

#define PTHREAD_MUTEX_INITIALIZER SRWLOCK_INIT
#define PTHREAD_COND_INITIALIZER CONDITION_VARIABLE_INIT

typedef struct {
    void* (*entry)(void*);
    void* context;
} reml_windows_thread_start_t;

static unsigned __stdcall reml_windows_thread_trampoline(void* raw) {
    reml_windows_thread_start_t* start = (reml_windows_thread_start_t*)raw;
    void* (*entry)(void*) = start->entry;
    void* context = start->context;
    free(start);
    entry(context);
    return 0;
}

static int pthread_create(
    pthread_t* thread,
    const void* attributes,
    void* (*entry)(void*),
    void* context
) {
    (void)attributes;
    if (thread == NULL || entry == NULL) {
        return EINVAL;
    }
    reml_windows_thread_start_t* start =
        (reml_windows_thread_start_t*)malloc(sizeof(reml_windows_thread_start_t));
    if (start == NULL) {
        return ENOMEM;
    }
    start->entry = entry;
    start->context = context;
    uintptr_t handle = _beginthreadex(
        NULL, 0, reml_windows_thread_trampoline, start, 0, NULL
    );
    if (handle == 0) {
        int error = errno != 0 ? errno : EAGAIN;
        free(start);
        return error;
    }
    *thread = (HANDLE)handle;
    return 0;
}

static int pthread_detach(pthread_t thread) {
    return CloseHandle(thread) ? 0 : EINVAL;
}

static int pthread_mutex_init(pthread_mutex_t* mutex, const void* attributes) {
    (void)attributes;
    if (mutex == NULL) {
        return EINVAL;
    }
    InitializeSRWLock(mutex);
    return 0;
}

static int pthread_mutex_destroy(pthread_mutex_t* mutex) {
    return mutex == NULL ? EINVAL : 0;
}

static int pthread_mutex_lock(pthread_mutex_t* mutex) {
    if (mutex == NULL) {
        return EINVAL;
    }
    AcquireSRWLockExclusive(mutex);
    return 0;
}

static int pthread_mutex_unlock(pthread_mutex_t* mutex) {
    if (mutex == NULL) {
        return EINVAL;
    }
    ReleaseSRWLockExclusive(mutex);
    return 0;
}

static int pthread_cond_wait(pthread_cond_t* condition, pthread_mutex_t* mutex) {
    if (condition == NULL || mutex == NULL) {
        return EINVAL;
    }
    return SleepConditionVariableSRW(condition, mutex, INFINITE, 0) ? 0 : EINVAL;
}

static int pthread_cond_signal(pthread_cond_t* condition) {
    if (condition == NULL) {
        return EINVAL;
    }
    WakeConditionVariable(condition);
    return 0;
}

static inline int pthread_cond_broadcast(pthread_cond_t* condition) {
    if (condition == NULL) {
        return EINVAL;
    }
    WakeAllConditionVariable(condition);
    return 0;
}

typedef int clockid_t;
#define CLOCK_REALTIME 0
#define CLOCK_MONOTONIC 1

static int clock_gettime(clockid_t clock_id, struct timespec* value) {
    if (value == NULL) {
        errno = EINVAL;
        return -1;
    }
    if (clock_id == CLOCK_REALTIME) {
        FILETIME file_time;
        ULARGE_INTEGER ticks;
        GetSystemTimePreciseAsFileTime(&file_time);
        ticks.LowPart = file_time.dwLowDateTime;
        ticks.HighPart = file_time.dwHighDateTime;
        const uint64_t unix_epoch_ticks = 116444736000000000ULL;
        uint64_t unix_ticks = ticks.QuadPart - unix_epoch_ticks;
        value->tv_sec = (time_t)(unix_ticks / 10000000ULL);
        value->tv_nsec = (long)((unix_ticks % 10000000ULL) * 100ULL);
        return 0;
    }
    if (clock_id == CLOCK_MONOTONIC) {
        LARGE_INTEGER counter;
        LARGE_INTEGER frequency;
        if (!QueryPerformanceCounter(&counter) || !QueryPerformanceFrequency(&frequency)) {
            errno = EIO;
            return -1;
        }
        value->tv_sec = (time_t)(counter.QuadPart / frequency.QuadPart);
        value->tv_nsec = (long)(
            ((counter.QuadPart % frequency.QuadPart) * 1000000000LL) /
            frequency.QuadPart
        );
        return 0;
    }
    errno = EINVAL;
    return -1;
}

static int nanosleep(const struct timespec* request, struct timespec* remaining) {
    (void)remaining;
    if (request == NULL || request->tv_sec < 0 || request->tv_nsec < 0 ||
        request->tv_nsec >= 1000000000L) {
        errno = EINVAL;
        return -1;
    }
    HANDLE timer = CreateWaitableTimerW(NULL, TRUE, NULL);
    if (timer == NULL) {
        errno = EIO;
        return -1;
    }
    uint64_t nanoseconds =
        (uint64_t)request->tv_sec * 1000000000ULL + (uint64_t)request->tv_nsec;
    LARGE_INTEGER due_time;
    due_time.QuadPart = -(LONGLONG)((nanoseconds + 99ULL) / 100ULL);
    if (!SetWaitableTimer(timer, &due_time, 0, NULL, NULL, FALSE)) {
        CloseHandle(timer);
        errno = EIO;
        return -1;
    }
    DWORD result = WaitForSingleObject(timer, INFINITE);
    CloseHandle(timer);
    if (result != WAIT_OBJECT_0) {
        errno = EIO;
        return -1;
    }
    return 0;
}

#define _SC_NPROCESSORS_ONLN 1
static long sysconf(int name) {
    if (name != _SC_NPROCESSORS_ONLN) {
        errno = EINVAL;
        return -1;
    }
    DWORD count = GetActiveProcessorCount(ALL_PROCESSOR_GROUPS);
    return count == 0 ? 1L : (long)count;
}

#endif /* REML_PLATFORM_WINDOWS */

#endif /* REML_WINDOWS_COMPAT_H */
