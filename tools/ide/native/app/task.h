#ifndef IDE_TASK_H
#define IDE_TASK_H

#include <processbridge/processbridge.h>

/* Runs one command and delivers its output on the main thread's loop. */

typedef struct task task;

typedef struct {
    void (*output)(void *context, const char *bytes, size_t length);
    /* Called once, after the last output. The task may be destroyed here. */
    void (*done)(void *context, pb_status status);
    void *context;
} task_callbacks;

/* Returns NULL and sets os_error when the command cannot start. */
task *task_start(const char *const *argv, const char *directory, const task_callbacks *callbacks,
                 int *os_error);
bool task_running(const task *job);
/* Asks the command to stop, and kills it if asked again. done still follows. */
void task_stop(task *job);
/* Kills a running command without calling back. */
void task_destroy(task *job);

#endif
