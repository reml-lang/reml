#include "../../include/reml_runtime.h"
#include <stdlib.h>

/** Singly linked node in the runnable queue. */
typedef struct reml_sched_node {
    /** Fiber to run. */
    reml_fiber_context_t* fiber;
    /** Resume frame used when the fiber continues. */
    reml_resume_frame_t* resume;
    /** Pointer to the next node. */
    struct reml_sched_node* next;
} reml_sched_node_t;

/** Singly linked node in the parked queue. */
typedef struct reml_park_node {
    /** Parked fiber. */
    reml_fiber_context_t* fiber;
    /** Pointer to the next node. */
    struct reml_park_node* next;
} reml_park_node_t;

/** Internal cooperative scheduler state. */
struct reml_scheduler {
    /** Scheduler ID. */
    uint64_t scheduler_id;
    /** Next resume ID to assign. */
    uint64_t next_resume_id;
    /** Head of the runnable queue. */
    reml_sched_node_t* head;
    /** Tail of the runnable queue. */
    reml_sched_node_t* tail;
    /** Number of entries in the runnable queue. */
    size_t runnable_len;
    /** Head of the parked queue. */
    reml_park_node_t* parked;
    /** Number of entries in the parked queue. */
    size_t parked_len;
};

/** ID counter for newly created schedulers. */
static uint64_t g_next_scheduler_id = 1;

/**
 * @brief Creates a new scheduler.
 *
 * @return Newly created scheduler.
 * @note Calls `panic` if allocation fails.
 */
reml_scheduler_t* reml_scheduler_new(void) {
    reml_scheduler_t* sched = (reml_scheduler_t*)malloc(sizeof(reml_scheduler_t));
    if (sched == NULL) {
        panic("scheduler allocation failed");
    }
    sched->scheduler_id = g_next_scheduler_id++;
    if (sched->scheduler_id == 0) {
        sched->scheduler_id = g_next_scheduler_id++;
    }
    sched->next_resume_id = 1;
    sched->head = NULL;
    sched->tail = NULL;
    sched->runnable_len = 0;
    sched->parked = NULL;
    sched->parked_len = 0;
    return sched;
}

/**
 * @brief Frees the scheduler and its internal queue nodes.
 *
 * @param[in] sched Scheduler to free. A null pointer is a no-op.
 */
void reml_scheduler_free(reml_scheduler_t* sched) {
    if (sched == NULL) {
        return;
    }
    reml_sched_node_t* node = sched->head;
    while (node != NULL) {
        reml_sched_node_t* next = node->next;
        free(node);
        node = next;
    }
    reml_park_node_t* parked = sched->parked;
    while (parked != NULL) {
        reml_park_node_t* next = parked->next;
        free(parked);
        parked = next;
    }
    free(sched);
}

/**
 * @brief Returns the scheduler identifier.
 *
 * @param[in] sched Scheduler to query.
 * @return Scheduler identifier, or zero if `sched == NULL`.
 */
uint64_t reml_sched_id(reml_scheduler_t* sched) {
    if (sched == NULL) {
        return 0;
    }
    return sched->scheduler_id;
}

/**
 * @brief Assigns an identifier to a resume frame.
 *
 * @param[in,out] sched Scheduler that allocates the identifier.
 * @param[in,out] resume Resume frame that receives the identifier.
 * @return Assigned identifier, or zero if the input is invalid.
 */
uint64_t reml_sched_assign_resume_id(reml_scheduler_t* sched, reml_resume_frame_t* resume) {
    if (sched == NULL || resume == NULL) {
        return 0;
    }
    if (resume->resume_id == 0) {
        resume->resume_id = sched->next_resume_id++;
        if (resume->resume_id == 0) {
            resume->resume_id = sched->next_resume_id++;
        }
    }
    return resume->resume_id;
}

/**
 * @brief Appends a fiber to the runnable queue.
 *
 * @param[in,out] sched Scheduler to update. A null pointer is a no-op.
 * @param[in] fiber Fiber to append.
 * @param[in,out] resume Associated resume frame.
 * @note Calls `panic` if node allocation fails.
 */
void reml_sched_enqueue(reml_scheduler_t* sched,
                        reml_fiber_context_t* fiber,
                        reml_resume_frame_t* resume) {
    if (sched == NULL) {
        return;
    }
    reml_sched_assign_resume_id(sched, resume);
    reml_sched_node_t* node = (reml_sched_node_t*)malloc(sizeof(reml_sched_node_t));
    if (node == NULL) {
        panic("scheduler enqueue allocation failed");
    }
    node->fiber = fiber;
    node->resume = resume;
    node->next = NULL;
    if (sched->tail != NULL) {
        sched->tail->next = node;
    } else {
        sched->head = node;
    }
    sched->tail = node;
    sched->runnable_len += 1;
    reml_std_system_audit_fiber_queue_depth(sched->runnable_len, sched->scheduler_id);
}

/**
 * @brief Removes a fiber from the head of the runnable queue.
 *
 * @param[in,out] sched Scheduler to update.
 * @param[out] fiber Receives the dequeued fiber. May be NULL.
 * @param[out] resume Receives the dequeued resume frame. May be NULL.
 * @return True on success, or false if the queue is empty or the input is invalid.
 */
bool reml_sched_dequeue(reml_scheduler_t* sched,
                        reml_fiber_context_t** fiber,
                        reml_resume_frame_t** resume) {
    if (sched == NULL || sched->head == NULL) {
        return false;
    }
    reml_sched_node_t* node = sched->head;
    sched->head = node->next;
    if (sched->head == NULL) {
        sched->tail = NULL;
    }
    if (fiber != NULL) {
        *fiber = node->fiber;
    }
    if (resume != NULL) {
        *resume = node->resume;
    }
    free(node);
    if (sched->runnable_len > 0) {
        sched->runnable_len -= 1;
    }
    reml_std_system_audit_fiber_queue_depth(sched->runnable_len, sched->scheduler_id);
    return true;
}

/**
 * @brief Moves a fiber to the parked queue.
 *
 * @param[in,out] sched Scheduler to update. A null pointer is a no-op.
 * @param[in] fiber Fiber to park, which may be NULL.
 * @note Calls `panic` if node allocation fails.
 */
void reml_sched_park(reml_scheduler_t* sched, reml_fiber_context_t* fiber) {
    if (sched == NULL) {
        return;
    }
    reml_park_node_t* node = (reml_park_node_t*)malloc(sizeof(reml_park_node_t));
    if (node == NULL) {
        panic("scheduler park allocation failed");
    }
    node->fiber = fiber;
    node->next = sched->parked;
    sched->parked = node;
    sched->parked_len += 1;
    if (fiber != NULL) {
        reml_std_system_audit_fiber_parked(
            fiber->fiber_id,
            sched->scheduler_id,
            0,
            0,
            sched->runnable_len
        );
    } else {
        reml_std_system_audit_emit_effect("fiber.parked");
    }
}

/**
 * @brief Removes the given fiber from the parked queue.
 *
 * @param[in,out] sched Scheduler to update. A null pointer is a no-op.
 * @param[in] fiber Fiber to remove.
 */
void reml_sched_wake(reml_scheduler_t* sched, reml_fiber_context_t* fiber) {
    if (sched == NULL) {
        return;
    }
    reml_park_node_t* prev = NULL;
    reml_park_node_t* node = sched->parked;
    while (node != NULL) {
        if (node->fiber == fiber) {
            if (prev != NULL) {
                prev->next = node->next;
            } else {
                sched->parked = node->next;
            }
            free(node);
            if (sched->parked_len > 0) {
                sched->parked_len -= 1;
            }
            if (fiber != NULL) {
                reml_std_system_audit_fiber_woken(
                    fiber->fiber_id,
                    sched->scheduler_id,
                    0,
                    0,
                    sched->runnable_len
                );
            } else {
                reml_std_system_audit_emit_effect("fiber.woken");
            }
            return;
        }
        prev = node;
        node = node->next;
    }
}

/**
 * @brief Returns the length of the runnable queue.
 *
 * @param[in] sched Scheduler to query.
 * @return Number of runnable entries, or zero if `sched == NULL`.
 */
size_t reml_sched_queue_depth(reml_scheduler_t* sched) {
    if (sched == NULL) {
        return 0;
    }
    return sched->runnable_len;
}
