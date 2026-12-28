#include "../../include/effects/stack.h"
#include "../../include/reml_runtime.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef REML_PLATFORM_WINDOWS
#include <intrin.h>
#endif

/** Global effect stack used when thread-local storage is unavailable. */
static reml_effect_stack_t g_effect_stack = {NULL, 0, 0};
/** Tracks whether the global effect stack has been initialized. */
static int g_effect_stack_ready = 0;
/** Cached debug logging flag, or -1 if it has yet to be read. */
static int g_effect_stack_log_enabled = -1;

/** TLS slot for the currently running fiber. */
static REML_THREAD_LOCAL reml_fiber_context_t* g_current_fiber = NULL;
/** TLS slot for the effect stack of the currently running fiber. */
static REML_THREAD_LOCAL reml_effect_stack_t* g_current_effect_stack = NULL;
/** Controls whether fiber contexts use TLS. */
static int g_fiber_tls_enabled = 1;
/** Current fiber storage used when TLS is disabled. */
static reml_fiber_context_t* g_fallback_fiber = NULL;
/** Current effect stack storage used when TLS is disabled. */
static reml_effect_stack_t* g_fallback_stack = NULL;
static REML_THREAD_LOCAL reml_effect_stack_mask_t* g_effect_stack_masks = NULL;
/** 非同期ワーカーは、他のスレッドと共有しないハンドラの積み場所を使う。 */
static REML_THREAD_LOCAL int g_use_thread_effect_stack = 0;
static REML_THREAD_LOCAL reml_effect_stack_t g_thread_effect_stack;

void reml_effect_stack_use_thread_local(int enabled) {
    g_use_thread_effect_stack = enabled != 0;
}

reml_effect_stack_mask_t** reml_effect_stack_mask_slot(void) {
    return &g_effect_stack_masks;
}

/**
 * @brief Initializes an empty effect stack.
 *
 * @param[out] stack Stack to initialize.
 */
static void init_stack(reml_effect_stack_t* stack) {
    stack->frames = NULL;
    stack->len = 0;
    stack->cap = 0;
}

/**
 * @brief Expands the stack array to hold the requested number of frames.
 *
 * @param[in,out] stack Stack to expand.
 * @param[in] next_len Required minimum frame count.
 * @note Calls `panic` if allocation fails.
 */
static void ensure_capacity(reml_effect_stack_t* stack, size_t next_len) {
    if (stack->cap >= next_len) {
        return;
    }
    size_t next_cap = stack->cap == 0 ? 4 : stack->cap * 2;
    while (next_cap < next_len) {
        next_cap *= 2;
    }
    reml_effect_frame_t* next = (reml_effect_frame_t*)realloc(
        stack->frames, next_cap * sizeof(reml_effect_frame_t));
    if (next == NULL) {
        panic("EffectStack allocation failed");
    }
    stack->frames = next;
    stack->cap = next_cap;
}

/**
 * @brief Checks whether effect stack debug logging is enabled.
 *
 * @return One if enabled, zero if disabled.
 */
static int reml_effect_stack_log_on(void) {
    if (g_effect_stack_log_enabled >= 0) {
        return g_effect_stack_log_enabled;
    }
    const char* flag = getenv("REML_EFFECT_STACK_LOG");
    if (flag == NULL || flag[0] == '\0') {
        g_effect_stack_log_enabled = 0;
        return 0;
    }
    if (strcmp(flag, "1") == 0 || strcmp(flag, "true") == 0 || strcmp(flag, "TRUE") == 0) {
        g_effect_stack_log_enabled = 1;
        return 1;
    }
    g_effect_stack_log_enabled = 0;
    return 0;
}

/**
 * @brief Returns the current fiber context.
 *
 * @return Current fiber, or NULL if unset.
 */
reml_fiber_context_t* reml_fiber_current(void) {
    if (!g_fiber_tls_enabled) {
        return g_fallback_fiber;
    }
    return g_current_fiber;
}

/**
 * @brief Switches the current fiber and returns the previous one.
 *
 * @param[in] next Fiber to switch to, which may be NULL.
 * @return Previous fiber.
 */
reml_fiber_context_t* reml_fiber_switch(reml_fiber_context_t* next) {
    if (!g_fiber_tls_enabled) {
        reml_fiber_context_t* prev = g_fallback_fiber;
        g_fallback_fiber = next;
        if (next != NULL && next->effect_stack != NULL) {
            g_fallback_stack = next->effect_stack;
        } else {
            g_fallback_stack = NULL;
        }
        return prev;
    }
    reml_fiber_context_t* prev = g_current_fiber;
    g_current_fiber = next;
    if (next != NULL && next->effect_stack != NULL) {
        g_current_effect_stack = next->effect_stack;
    } else {
        g_current_effect_stack = NULL;
    }
    return prev;
}

/**
 * @brief Controls whether fiber management uses TLS.
 *
 * @param[in] enabled A nonzero value enables TLS, and zero disables it.
 */
void reml_fiber_set_tls_enabled(int enabled) {
    int next = enabled != 0 ? 1 : 0;
    if (g_fiber_tls_enabled == next) {
        return;
    }
    g_fiber_tls_enabled = next;
    if (!g_fiber_tls_enabled) {
        g_fallback_fiber = g_current_fiber;
        g_fallback_stack = g_current_effect_stack;
        g_current_fiber = NULL;
        g_current_effect_stack = NULL;
    } else {
        g_current_fiber = g_fallback_fiber;
        g_current_effect_stack = g_fallback_stack;
        g_fallback_fiber = NULL;
        g_fallback_stack = NULL;
    }
}

/**
 * @brief Checks whether fibers use TLS.
 *
 * @return One if enabled, zero if disabled.
 */
int reml_fiber_tls_enabled(void) {
    return g_fiber_tls_enabled ? 1 : 0;
}

/**
 * @brief Returns the effect stack for the current execution context.
 *
 * @return Current effect stack, or the global stack if unset.
 */
reml_effect_stack_t* reml_effect_stack_current(void) {
    if (!g_fiber_tls_enabled) {
        if (g_fallback_stack != NULL) {
            return g_fallback_stack;
        }
        if (g_fallback_fiber != NULL && g_fallback_fiber->effect_stack != NULL) {
            return g_fallback_fiber->effect_stack;
        }
        return reml_effect_stack_global();
    }
    if (g_current_effect_stack != NULL) {
        return g_current_effect_stack;
    }
    if (g_current_fiber != NULL && g_current_fiber->effect_stack != NULL) {
        return g_current_fiber->effect_stack;
    }
    if (g_use_thread_effect_stack) {
        return &g_thread_effect_stack;
    }
    return reml_effect_stack_global();
}

/**
 * @brief Gets the global effect stack.
 *
 * @return Global effect stack.
 */
reml_effect_stack_t* reml_effect_stack_global(void) {
    if (!g_effect_stack_ready) {
        init_stack(&g_effect_stack);
        g_effect_stack_ready = 1;
    }
    return &g_effect_stack;
}

/**
 * @brief Resets the global effect stack to empty.
 */
void reml_effect_stack_reset_global(void) {
    if (g_effect_stack.frames != NULL) {
        free(g_effect_stack.frames);
    }
    init_stack(&g_effect_stack);
    g_effect_stack_ready = 1;
}

/**
 * @brief Creates a new effect stack on the heap.
 *
 * @return Newly created effect stack.
 * @note Calls `panic` if allocation fails.
 */
reml_effect_stack_t* reml_effect_stack_new(void) {
    reml_effect_stack_t* stack = (reml_effect_stack_t*)malloc(sizeof(reml_effect_stack_t));
    if (stack == NULL) {
        panic("EffectStack allocation failed");
    }
    init_stack(stack);
    return stack;
}

/**
 * @brief Frees a heap-allocated effect stack.
 *
 * @param[in] stack Stack to free. A null pointer is a no-op.
 */
void reml_effect_stack_free(reml_effect_stack_t* stack) {
    if (stack == NULL) {
        return;
    }
    if (stack->frames != NULL) {
        free(stack->frames);
    }
    free(stack);
}

/**
 * @brief Clones an effect stack.
 *
 * @param[in] stack Source stack.
 * @return Cloned stack, or NULL if `stack == NULL`.
 * @note Calls `panic` if allocating the frame array fails while cloning.
 */
reml_effect_stack_t* reml_effect_stack_clone(reml_effect_stack_t* stack) {
    if (stack == NULL) {
        return NULL;
    }
    reml_effect_stack_t* clone = reml_effect_stack_new();
    if (stack->len == 0) {
        return clone;
    }
    clone->frames =
        (reml_effect_frame_t*)malloc(stack->len * sizeof(reml_effect_frame_t));
    if (clone->frames == NULL) {
        panic("EffectStack clone allocation failed");
    }
    memcpy(clone->frames, stack->frames, stack->len * sizeof(reml_effect_frame_t));
    clone->len = stack->len;
    clone->cap = stack->len;
    return clone;
}

/**
 * @brief Pushes an effect handler frame onto the current stack.
 *
 * @param[in] effect_name Effect name.
 * @param[in] handler_ptr Handler function pointer.
 * @param[in] resume_fn_ptr Resume function pointer.
 * @param[in] handler_env_ptr Handler environment pointer.
 * @return Always one.
 */
int reml_effect_stack_push(const char* effect_name,
                           void* handler_ptr,
                           void* resume_fn_ptr,
                           void* handler_env_ptr,
                           void* handle_scope_ptr) {
    reml_effect_stack_t* stack = reml_effect_stack_current();
    if (reml_effect_stack_log_on()) {
        fprintf(stderr,
                "[EFFECT_STACK] push name=%s handler=%p resume=%p env=%p len=%zu\n",
                effect_name ? effect_name : "(null)",
                handler_ptr,
                resume_fn_ptr,
                handler_env_ptr,
                stack ? stack->len : 0);
    }
    ensure_capacity(stack, stack->len + 1);
    reml_effect_frame_t frame;
    frame.effect_name = effect_name;
    frame.handler_ptr = handler_ptr;
    frame.resume_fn_ptr = resume_fn_ptr;
    frame.handler_env_ptr = handler_env_ptr;
    frame.handle_scope_ptr = handle_scope_ptr;
    frame.resumed = 0;
    stack->frames[stack->len] = frame;
    stack->len += 1;
    return 1;
}

size_t reml_effect_stack_depth(void) {
    reml_effect_stack_t* stack = reml_effect_stack_current();
    return stack != NULL ? stack->len : 0;
}

void reml_effect_stack_unwind_to(size_t depth) {
    reml_effect_stack_t* stack = reml_effect_stack_current();
    if (stack == NULL) {
        return;
    }
    if (depth > stack->len) {
        panic("EffectStack unwind depth exceeds current depth");
    }
    stack->len = depth;
}

/**
 * @brief Pops the top frame from the current stack.
 *
 * @param[out] out_frame Receives the popped frame. May be NULL.
 * @return One on success, or zero if the stack is empty.
 */
int reml_effect_stack_pop(reml_effect_frame_t* out_frame) {
    reml_effect_stack_t* stack = reml_effect_stack_current();
    if (stack->len == 0) {
        return 0;
    }
    stack->len -= 1;
    if (out_frame != NULL) {
        *out_frame = stack->frames[stack->len];
    }
    if (reml_effect_stack_log_on()) {
#ifdef REML_PLATFORM_WINDOWS
        void* ret_addr = _ReturnAddress();
#else
        void* ret_addr = __builtin_return_address(0);
#endif
        fprintf(stderr,
                "[EFFECT_STACK] pop name=%s len=%zu ret=%p self=%p\n",
                stack->frames[stack->len].effect_name
                    ? stack->frames[stack->len].effect_name
                    : "(null)",
                stack->len,
                ret_addr,
                (void*)&reml_effect_stack_pop);
    }
    return 1;
}

static bool reml_effect_stack_masked(reml_effect_stack_t* stack, size_t index) {
    for (reml_effect_stack_mask_t* mask = g_effect_stack_masks; mask != NULL; mask = mask->previous) {
        if (mask->stack == stack && index >= mask->first && index < mask->end) {
            return true;
        }
    }
    return false;
}

/**
 * @brief Finds the most recent frame for the given effect.
 *
 * @param[in] effect_name Effect to find. A null name skips the search.
 * @return Pointer to the matching frame, or NULL if none matches.
 */
reml_effect_frame_t* reml_effect_stack_find(const char* effect_name) {
    reml_effect_stack_t* stack = reml_effect_stack_current();
    if (effect_name == NULL) {
        return NULL;
    }
    if (reml_effect_stack_log_on()) {
        fprintf(stderr,
                "[EFFECT_STACK] find name=%s len=%zu\n",
                effect_name,
                stack ? stack->len : 0);
    }
    for (size_t idx = stack->len; idx > 0; idx--) {
        if (reml_effect_stack_masked(stack, idx - 1)) {
            continue;
        }
        reml_effect_frame_t* frame = &stack->frames[idx - 1];
        if (reml_effect_stack_log_on()) {
            fprintf(stderr,
                    "[EFFECT_STACK]   scan idx=%zu name=%s\n",
                    idx - 1,
                    frame->effect_name ? frame->effect_name : "(null)");
        }
        if (frame->effect_name != NULL
            && strcmp(frame->effect_name, effect_name) == 0) {
            if (reml_effect_stack_log_on()) {
                fprintf(stderr, "[EFFECT_STACK]   hit idx=%zu\n", idx - 1);
            }
            return frame;
        }
    }
    if (reml_effect_stack_log_on()) {
        fprintf(stderr, "[EFFECT_STACK]   miss\n");
    }
    return NULL;
}
