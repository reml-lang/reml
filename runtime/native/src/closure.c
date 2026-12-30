/**
 * closure.c - Support for closures as function values.
 *
 * Stores the environment and the entry point's calling convention.
 * The environment is a reference-counted heap object or NULL.
 * Creating a closure retains the environment with inc_ref, and destruction releases it with dec_ref.
 */

#include <stddef.h>

#include "../include/reml_runtime.h"

// The LLVM backend reads these fields without a call.
#if UINTPTR_MAX == UINT64_MAX
_Static_assert(offsetof(reml_closure_t, env) == 0, "closure environment offset");
_Static_assert(offsetof(reml_closure_t, typed_entry) == 32, "closure typed entry offset");
_Static_assert(offsetof(reml_closure_t, typed_signature) == 40, "closure typed signature offset");
#endif

static void* new_closure(
    void* env, void* code_ptr, bool needs_call_layouts, void* creator_layouts, bool supports_owned_args
) {
    reml_closure_t* closure = (reml_closure_t*)mem_alloc(sizeof(reml_closure_t));
    reml_set_type_tag(closure, REML_TAG_CLOSURE);
    closure->env = env;
    closure->code_ptr = code_ptr;
    closure->needs_call_layouts = needs_call_layouts;
    closure->supports_owned_args = supports_owned_args;
    closure->creator_layouts = creator_layouts;
    closure->typed_entry = NULL;
    closure->typed_signature = 0;
    if (env != NULL) {
        inc_ref(env);
    }
    if (creator_layouts != NULL) {
        inc_ref(creator_layouts);
    }
    return closure;
}

void* reml_closure_new(void* env, void* code_ptr) {
    return new_closure(env, code_ptr, false, NULL, false);
}

void* reml_closure_new_with_typed_entry_v1(
    void* env, void* code_ptr, void* typed_entry, uint64_t typed_signature
) {
    reml_closure_t* closure = (reml_closure_t*)new_closure(env, code_ptr, false, NULL, false);
    closure->typed_entry = typed_entry;
    closure->typed_signature = typed_signature;
    return closure;
}

void* reml_closure_new_with_layouts_v1(void* env, void* code_ptr) {
    return new_closure(env, code_ptr, true, NULL, false);
}

void* reml_closure_new_with_creator_layouts_v1(void* env, void* code_ptr, void* creator_layouts) {
    if (creator_layouts == NULL) {
        panic("closure creator layouts are null");
    }
    return new_closure(env, code_ptr, true, creator_layouts, false);
}

void* reml_closure_new_with_owned_args_v1(
    void* env, void* code_ptr, bool needs_call_layouts, void* creator_layouts
) {
    return new_closure(env, code_ptr, needs_call_layouts, creator_layouts, true);
}

void* reml_closure_bind_creator_layouts_v1(void* value, void* invocation_layouts) {
    if (value == NULL || reml_get_type_tag(value) != REML_TAG_CLOSURE) {
        panic("creator layout binding requires a closure");
        return NULL;
    }
    const reml_closure_t* closure = (const reml_closure_t*)value;
    if (!closure->needs_call_layouts) {
        inc_ref(value);
        return value;
    }
    void* resolved = reml_raw_layout_bundle_resolve_v2(closure->creator_layouts, invocation_layouts);
    if (resolved == NULL) {
        panic("closure layouts have an undefined or duplicate entry");
        return NULL;
    }
    void* bound = new_closure(closure->env, closure->code_ptr, true, resolved, closure->supports_owned_args);
    dec_ref(resolved);
    return bound;
}

/**
 * @brief Gets a closure's environment pointer.
 *
 * @param[in] closure_ptr Non-null closure object.
 * @return Closure's stored environment pointer.
 * @note Calls `panic` if `closure_ptr` is NULL or has the wrong type tag.
 */
void* reml_closure_env(void* closure_ptr) {
    if (closure_ptr == NULL) {
        panic("closure env target is null");
    }
    if (reml_get_type_tag(closure_ptr) != REML_TAG_CLOSURE) {
        panic("closure env type tag mismatch");
    }
    return ((reml_closure_t*)closure_ptr)->env;
}

/**
 * @brief Gets a closure's code pointer.
 *
 * @param[in] closure_ptr Non-null closure object.
 * @return Closure's stored code pointer.
 * @note Calls `panic` if `closure_ptr` is NULL or has the wrong type tag.
 */
void* reml_closure_code_ptr(void* closure_ptr) {
    if (closure_ptr == NULL) {
        panic("closure code_ptr target is null");
    }
    if (reml_get_type_tag(closure_ptr) != REML_TAG_CLOSURE) {
        panic("closure code_ptr type tag mismatch");
    }
    return ((reml_closure_t*)closure_ptr)->code_ptr;
}
