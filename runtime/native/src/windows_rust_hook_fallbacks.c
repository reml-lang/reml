#include "../include/reml_runtime.h"

#ifdef _MSC_VER

extern void* Set_u002Eempty_set(void);

/*
 * Rust rlibs are selected using Rust-level reachability before link.exe sees
 * references originating in this native archive. MSVC alternatename entries
 * provide defaults without competing with a strong Rust export when one is
 * present in the final program.
 */
#pragma comment(linker, "/alternatename:reml_fiber_mark_started=reml_windows_fallback_fiber_mark_started")
#pragma comment(linker, "/alternatename:reml_std_system_audit_fiber_spawned=reml_windows_fallback_audit_fiber_spawned")
#pragma comment(linker, "/alternatename:reml_std_system_audit_fiber_yielded=reml_windows_fallback_audit_fiber_yielded")
#pragma comment(linker, "/alternatename:reml_std_system_audit_fiber_completed=reml_windows_fallback_audit_fiber_completed")
#pragma comment(linker, "/alternatename:reml_std_system_audit_fiber_parked=reml_windows_fallback_audit_fiber_parked")
#pragma comment(linker, "/alternatename:reml_std_system_audit_fiber_woken=reml_windows_fallback_audit_fiber_woken")
#pragma comment(linker, "/alternatename:reml_std_system_audit_fiber_dropped=reml_windows_fallback_audit_fiber_dropped")
#pragma comment(linker, "/alternatename:reml_std_system_audit_fiber_queue_depth=reml_windows_fallback_audit_fiber_queue_depth")
#pragma comment(linker, "/alternatename:reml_runtime_emit_fiber_stage_mismatch=reml_windows_fallback_emit_fiber_stage_mismatch")
#pragma comment(linker, "/alternatename:reml_op_level_add_prefix=reml_windows_fallback_op_level_add_prefix")
#pragma comment(linker, "/alternatename:reml_op_level_add_postfix=reml_windows_fallback_op_level_add_postfix")
#pragma comment(linker, "/alternatename:reml_op_level_add_infixl=reml_windows_fallback_op_level_add_infixl")
#pragma comment(linker, "/alternatename:reml_op_level_add_infixr=reml_windows_fallback_op_level_add_infixr")
#pragma comment(linker, "/alternatename:reml_op_level_add_infixn=reml_windows_fallback_op_level_add_infixn")
#pragma comment(linker, "/alternatename:reml_op_level_add_ternary=reml_windows_fallback_op_level_add_ternary")
#pragma comment(linker, "/alternatename:Set_u002Efrom_list=reml_windows_fallback_set_from_list")
#pragma comment(linker, "/alternatename:reml_async_scheduler_enqueue=reml_windows_fallback_async_scheduler_enqueue")
#pragma comment(linker, "/alternatename:reml_runtime_io_perform=reml_windows_fallback_runtime_io_perform")
#pragma comment(linker, "/alternatename:reml_std_errors_diagnostic_with_code=reml_windows_fallback_diagnostic_with_code")
#pragma comment(linker, "/alternatename:reml_std_errors_diagnostic_attach_audit=reml_windows_fallback_diagnostic_attach_audit")
#pragma comment(linker, "/alternatename:reml_std_errors_diagnostic_attach_audit_parts=reml_windows_fallback_diagnostic_attach_audit_parts")
#pragma comment(linker, "/alternatename:reml_std_errors_diagnostic_finish=reml_windows_fallback_diagnostic_finish")

void reml_windows_rust_hook_fallbacks(void) {}

void reml_windows_fallback_fiber_mark_started(uint64_t fiber_id) { (void)fiber_id; }

void reml_windows_fallback_audit_fiber_spawned(
    uint64_t fiber_id, uint64_t parent_id, uint64_t scheduler_id,
    uint64_t resume_id, uint64_t effect_stack
) {
    (void)fiber_id; (void)parent_id; (void)scheduler_id;
    (void)resume_id; (void)effect_stack;
}

void reml_windows_fallback_audit_fiber_yielded(
    uint64_t fiber_id, uint64_t scheduler_id, uint64_t resume_id, size_t queue_depth
) {
    (void)fiber_id; (void)scheduler_id; (void)resume_id; (void)queue_depth;
}

void reml_windows_fallback_audit_fiber_completed(
    uint64_t fiber_id, uint64_t scheduler_id, uint64_t resume_id,
    int32_t status, uint32_t result_kind
) {
    (void)fiber_id; (void)scheduler_id; (void)resume_id;
    (void)status; (void)result_kind;
}

void reml_windows_fallback_audit_fiber_parked(
    uint64_t fiber_id, uint64_t scheduler_id, uint64_t resume_id,
    uint64_t join_target_id, size_t queue_depth
) {
    (void)fiber_id; (void)scheduler_id; (void)resume_id;
    (void)join_target_id; (void)queue_depth;
}

void reml_windows_fallback_audit_fiber_woken(
    uint64_t fiber_id, uint64_t scheduler_id, uint64_t resume_id,
    uint64_t join_target_id, size_t queue_depth
) {
    (void)fiber_id; (void)scheduler_id; (void)resume_id;
    (void)join_target_id; (void)queue_depth;
}

void reml_windows_fallback_audit_fiber_dropped(
    uint64_t fiber_id, uint64_t scheduler_id, uint64_t resume_id, uint32_t result_kind
) {
    (void)fiber_id; (void)scheduler_id; (void)resume_id; (void)result_kind;
}

void reml_windows_fallback_audit_fiber_queue_depth(size_t depth, uint64_t scheduler_id) {
    (void)depth; (void)scheduler_id;
}

int reml_windows_fallback_emit_fiber_stage_mismatch(void) { return 0; }

void reml_windows_fallback_op_level_add_prefix(void* builder, void* parser) {
    (void)builder; (void)parser;
}
void reml_windows_fallback_op_level_add_postfix(void* builder, void* parser) {
    (void)builder; (void)parser;
}
void reml_windows_fallback_op_level_add_infixl(void* builder, void* parser) {
    (void)builder; (void)parser;
}
void reml_windows_fallback_op_level_add_infixr(void* builder, void* parser) {
    (void)builder; (void)parser;
}
void reml_windows_fallback_op_level_add_infixn(void* builder, void* parser) {
    (void)builder; (void)parser;
}
void reml_windows_fallback_op_level_add_ternary(void* builder, void* record) {
    (void)builder; (void)record;
}

void* reml_windows_fallback_set_from_list(void* values) {
    (void)values;
    return Set_u002Eempty_set();
}

void* reml_windows_fallback_runtime_io_perform(const char* effect, void* payload) {
    (void)effect; (void)payload;
    return NULL;
}

void* reml_windows_fallback_diagnostic_with_code(void* builder, reml_string_t code) {
    (void)code;
    return builder;
}

void* reml_windows_fallback_diagnostic_attach_audit(void* builder, void* audit) {
    (void)audit;
    return builder;
}

void* reml_windows_fallback_diagnostic_attach_audit_parts(
    void* builder,
    reml_string_t audit_id,
    reml_string_t audit_source,
    reml_string_t capability,
    reml_string_t change_set_kind,
    reml_string_t change_set_target,
    int64_t change_set_summary_total,
    int64_t change_set_summary_updated,
    reml_string_t change_set_item0_kind,
    reml_string_t change_set_item0_key,
    reml_string_t change_set_item0_previous,
    reml_string_t change_set_item0_current,
    reml_string_t change_set_item1_kind,
    reml_string_t change_set_item1_key,
    reml_string_t change_set_item1_previous,
    reml_string_t change_set_item1_current,
    reml_string_t change_set_item2_kind,
    reml_string_t change_set_item2_key,
    reml_string_t change_set_item2_previous,
    reml_string_t change_set_item2_current,
    reml_string_t change_set_item3_kind,
    reml_string_t change_set_item3_key,
    reml_string_t change_set_item3_previous,
    reml_string_t change_set_item3_current,
    reml_string_t change_set_item4_kind,
    reml_string_t change_set_item4_key,
    reml_string_t change_set_item4_previous,
    reml_string_t change_set_item4_current
) {
    (void)audit_id; (void)audit_source; (void)capability;
    (void)change_set_kind; (void)change_set_target;
    (void)change_set_summary_total; (void)change_set_summary_updated;
    (void)change_set_item0_kind; (void)change_set_item0_key;
    (void)change_set_item0_previous; (void)change_set_item0_current;
    (void)change_set_item1_kind; (void)change_set_item1_key;
    (void)change_set_item1_previous; (void)change_set_item1_current;
    (void)change_set_item2_kind; (void)change_set_item2_key;
    (void)change_set_item2_previous; (void)change_set_item2_current;
    (void)change_set_item3_kind; (void)change_set_item3_key;
    (void)change_set_item3_previous; (void)change_set_item3_current;
    (void)change_set_item4_kind; (void)change_set_item4_key;
    (void)change_set_item4_previous; (void)change_set_item4_current;
    return builder;
}

void* reml_windows_fallback_diagnostic_finish(void* builder) { return builder; }

#endif
