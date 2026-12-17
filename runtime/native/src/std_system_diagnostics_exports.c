#include "../include/reml_runtime.h"
#include <stdio.h>
#include <string.h>

#if defined(__GNUC__) || defined(__clang__)
#define REML_WEAK __attribute__((weak))
#else
#define REML_WEAK
#endif

/*
 * Native export bridge for the std.errors.diagnostic and std.system.diagnostics facades.
 * Wave 4 aligned the public C ABI with the std.errors.diagnostic and std.system.diagnostics
 * namespaces and retained generated and runtime symbols for compatibility.
 */

REML_WEAK void* reml_std_errors_diagnostic_with_code(void* builder, reml_string_t code);
REML_WEAK void* reml_std_errors_diagnostic_attach_audit(void* builder, void* audit);
REML_WEAK void* reml_std_errors_diagnostic_attach_audit_parts(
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
);
REML_WEAK void* reml_std_errors_diagnostic_finish(void* builder);

static bool diagnostics_string_equals(void* boxed, const char* text) {
    if (boxed == NULL || text == NULL || reml_get_type_tag(boxed) != REML_TAG_STRING) {
        return false;
    }
    reml_string_t value = reml_unbox_string(boxed);
    reml_string_t expected = {
        .data = text,
        .length = (int64_t)strlen(text),
    };
    return string_eq(&value, &expected) != 0;
}

static reml_string_t diagnostics_empty_string(void) {
    reml_string_t value = {
        .data = "",
        .length = 0,
    };
    return value;
}

static reml_string_t diagnostics_string_from_value(void* value) {
    if (value == NULL) {
        return diagnostics_empty_string();
    }
    uint32_t tag = reml_get_type_tag(value);
    if (tag == REML_TAG_STRING) {
        return reml_unbox_string(value);
    }
    if (tag == REML_TAG_ADT) {
        return diagnostics_string_from_value(reml_adt_payload(value));
    }
    if (tag == REML_TAG_RECORD) {
        return diagnostics_string_from_value(reml_field_access(value, "0"));
    }
    return diagnostics_empty_string();
}

static void* diagnostics_map_get_string_key(void* map_ptr, const char* key) {
    reml_map_t* map = (reml_map_t*)map_ptr;
    if (map == NULL) {
        return NULL;
    }
    reml_map_entry_t* node = reml_map_entries(map);
    while (node != NULL) {
        if (diagnostics_string_equals((void*)node->key, key)) {
            return (void*)node->value;
        }
        node = node->next;
    }
    return NULL;
}

static void* diagnostics_emit_message(void* diagnostic) {
    if (diagnostic == NULL) {
        return NULL;
    }

    uint32_t tag = reml_get_type_tag(diagnostic);
    if (tag == REML_TAG_STRING) {
        return reml_println_str(reml_unbox_string(diagnostic));
    }

    void* message = reml_field_access(diagnostic, "message");
    if (message == NULL || reml_get_type_tag(message) != REML_TAG_STRING) {
        return NULL;
    }
    void* audit_metadata = reml_field_access(diagnostic, "audit_metadata");
    if (audit_metadata == NULL) {
        return reml_println_str(reml_unbox_string(message));
    }

    void* audit_id = diagnostics_map_get_string_key(audit_metadata, "audit.id.uuid");
    void* correlation_audit_id = diagnostics_map_get_string_key(audit_metadata, "audit.id");
    void* audit_source = diagnostics_map_get_string_key(audit_metadata, "audit.source");
    void* capability = diagnostics_map_get_string_key(audit_metadata, "capability");
    void* change_set_kind = diagnostics_map_get_string_key(audit_metadata, "change_set.kind");
    void* change_set_target = diagnostics_map_get_string_key(audit_metadata, "change_set.target");
    void* change_set_summary_total =
        diagnostics_map_get_string_key(audit_metadata, "change_set.summary.total");
    void* change_set_summary_updated =
        diagnostics_map_get_string_key(audit_metadata, "change_set.summary.updated");
    void* change_set_item0_kind =
        diagnostics_map_get_string_key(audit_metadata, "change_set.items.0.kind");
    void* change_set_item0_key =
        diagnostics_map_get_string_key(audit_metadata, "change_set.items.0.key");
    void* change_set_item0_previous =
        diagnostics_map_get_string_key(audit_metadata, "change_set.items.0.previous");
    void* change_set_item0_current =
        diagnostics_map_get_string_key(audit_metadata, "change_set.items.0.current");
    void* change_set_item1_kind =
        diagnostics_map_get_string_key(audit_metadata, "change_set.items.1.kind");
    void* change_set_item1_key =
        diagnostics_map_get_string_key(audit_metadata, "change_set.items.1.key");
    void* change_set_item1_previous =
        diagnostics_map_get_string_key(audit_metadata, "change_set.items.1.previous");
    void* change_set_item1_current =
        diagnostics_map_get_string_key(audit_metadata, "change_set.items.1.current");
    void* change_set_item2_kind =
        diagnostics_map_get_string_key(audit_metadata, "change_set.items.2.kind");
    void* change_set_item2_key =
        diagnostics_map_get_string_key(audit_metadata, "change_set.items.2.key");
    void* change_set_item2_previous =
        diagnostics_map_get_string_key(audit_metadata, "change_set.items.2.previous");
    void* change_set_item2_current =
        diagnostics_map_get_string_key(audit_metadata, "change_set.items.2.current");
    void* change_set_item3_kind =
        diagnostics_map_get_string_key(audit_metadata, "change_set.items.3.kind");
    void* change_set_item3_key =
        diagnostics_map_get_string_key(audit_metadata, "change_set.items.3.key");
    void* change_set_item3_previous =
        diagnostics_map_get_string_key(audit_metadata, "change_set.items.3.previous");
    void* change_set_item3_current =
        diagnostics_map_get_string_key(audit_metadata, "change_set.items.3.current");
    void* change_set_item4_kind =
        diagnostics_map_get_string_key(audit_metadata, "change_set.items.4.kind");
    void* change_set_item4_key =
        diagnostics_map_get_string_key(audit_metadata, "change_set.items.4.key");
    void* change_set_item4_previous =
        diagnostics_map_get_string_key(audit_metadata, "change_set.items.4.previous");
    void* change_set_item4_current =
        diagnostics_map_get_string_key(audit_metadata, "change_set.items.4.current");

    reml_string_t prefix = {
        .data = "diagnostic.emit message=",
        .length = (int64_t)strlen("diagnostic.emit message="),
    };
    reml_string_t audit_id_middle = {
        .data = " audit_id=",
        .length = (int64_t)strlen(" audit_id="),
    };
    reml_string_t correlation_audit_id_middle = {
        .data = " audit.id=",
        .length = (int64_t)strlen(" audit.id="),
    };
    reml_string_t audit_source_middle = {
        .data = " audit.source=",
        .length = (int64_t)strlen(" audit.source="),
    };
    reml_string_t capability_middle = {
        .data = " capability=",
        .length = (int64_t)strlen(" capability="),
    };
    reml_string_t change_set_kind_middle = {
        .data = " change_set.kind=",
        .length = (int64_t)strlen(" change_set.kind="),
    };
    reml_string_t change_set_target_middle = {
        .data = " change_set.target=",
        .length = (int64_t)strlen(" change_set.target="),
    };
    reml_string_t change_set_summary_total_middle = {
        .data = " change_set.summary.total=",
        .length = (int64_t)strlen(" change_set.summary.total="),
    };
    reml_string_t change_set_summary_updated_middle = {
        .data = " change_set.summary.updated=",
        .length = (int64_t)strlen(" change_set.summary.updated="),
    };
    reml_string_t change_set_item0_kind_middle = {
        .data = " change_set.items.0.kind=",
        .length = (int64_t)strlen(" change_set.items.0.kind="),
    };
    reml_string_t change_set_item0_key_middle = {
        .data = " change_set.items.0.key=",
        .length = (int64_t)strlen(" change_set.items.0.key="),
    };
    reml_string_t change_set_item0_previous_middle = {
        .data = " change_set.items.0.previous=",
        .length = (int64_t)strlen(" change_set.items.0.previous="),
    };
    reml_string_t change_set_item0_current_middle = {
        .data = " change_set.items.0.current=",
        .length = (int64_t)strlen(" change_set.items.0.current="),
    };
    reml_string_t change_set_item1_kind_middle = {
        .data = " change_set.items.1.kind=",
        .length = (int64_t)strlen(" change_set.items.1.kind="),
    };
    reml_string_t change_set_item1_key_middle = {
        .data = " change_set.items.1.key=",
        .length = (int64_t)strlen(" change_set.items.1.key="),
    };
    reml_string_t change_set_item1_previous_middle = {
        .data = " change_set.items.1.previous=",
        .length = (int64_t)strlen(" change_set.items.1.previous="),
    };
    reml_string_t change_set_item1_current_middle = {
        .data = " change_set.items.1.current=",
        .length = (int64_t)strlen(" change_set.items.1.current="),
    };
    reml_string_t change_set_item2_kind_middle = {
        .data = " change_set.items.2.kind=",
        .length = (int64_t)strlen(" change_set.items.2.kind="),
    };
    reml_string_t change_set_item2_key_middle = {
        .data = " change_set.items.2.key=",
        .length = (int64_t)strlen(" change_set.items.2.key="),
    };
    reml_string_t change_set_item2_previous_middle = {
        .data = " change_set.items.2.previous=",
        .length = (int64_t)strlen(" change_set.items.2.previous="),
    };
    reml_string_t change_set_item2_current_middle = {
        .data = " change_set.items.2.current=",
        .length = (int64_t)strlen(" change_set.items.2.current="),
    };
    reml_string_t change_set_item3_kind_middle = {
        .data = " change_set.items.3.kind=",
        .length = (int64_t)strlen(" change_set.items.3.kind="),
    };
    reml_string_t change_set_item3_key_middle = {
        .data = " change_set.items.3.key=",
        .length = (int64_t)strlen(" change_set.items.3.key="),
    };
    reml_string_t change_set_item3_previous_middle = {
        .data = " change_set.items.3.previous=",
        .length = (int64_t)strlen(" change_set.items.3.previous="),
    };
    reml_string_t change_set_item3_current_middle = {
        .data = " change_set.items.3.current=",
        .length = (int64_t)strlen(" change_set.items.3.current="),
    };
    reml_string_t change_set_item4_kind_middle = {
        .data = " change_set.items.4.kind=",
        .length = (int64_t)strlen(" change_set.items.4.kind="),
    };
    reml_string_t change_set_item4_key_middle = {
        .data = " change_set.items.4.key=",
        .length = (int64_t)strlen(" change_set.items.4.key="),
    };
    reml_string_t change_set_item4_previous_middle = {
        .data = " change_set.items.4.previous=",
        .length = (int64_t)strlen(" change_set.items.4.previous="),
    };
    reml_string_t change_set_item4_current_middle = {
        .data = " change_set.items.4.current=",
        .length = (int64_t)strlen(" change_set.items.4.current="),
    };
    reml_string_t message_text = reml_unbox_string(message);
    reml_string_t rendered = reml_str_concat(prefix, message_text);
    if (audit_id != NULL && reml_get_type_tag(audit_id) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(audit_id_middle, reml_unbox_string(audit_id))
        );
    }
    if (correlation_audit_id != NULL &&
        reml_get_type_tag(correlation_audit_id) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(correlation_audit_id_middle, reml_unbox_string(correlation_audit_id))
        );
    }
    if (audit_source != NULL && reml_get_type_tag(audit_source) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(audit_source_middle, reml_unbox_string(audit_source))
        );
    }
    if (capability != NULL && reml_get_type_tag(capability) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(capability_middle, reml_unbox_string(capability))
        );
    }
    if (change_set_kind != NULL && reml_get_type_tag(change_set_kind) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(change_set_kind_middle, reml_unbox_string(change_set_kind))
        );
    }
    if (change_set_target != NULL && reml_get_type_tag(change_set_target) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(change_set_target_middle, reml_unbox_string(change_set_target))
        );
    }
    if (change_set_summary_total != NULL &&
        reml_get_type_tag(change_set_summary_total) == REML_TAG_INT) {
        char total_buffer[32];
        snprintf(
            total_buffer,
            sizeof(total_buffer),
            "%lld",
            (long long)reml_unbox_i64(change_set_summary_total)
        );
        reml_string_t total_text = {
            .data = total_buffer,
            .length = (int64_t)strlen(total_buffer),
        };
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(change_set_summary_total_middle, total_text)
        );
    }
    if ((change_set_summary_updated != NULL &&
         reml_get_type_tag(change_set_summary_updated) == REML_TAG_INT) ||
        (change_set_summary_updated == NULL && change_set_summary_total != NULL &&
         reml_get_type_tag(change_set_summary_total) == REML_TAG_INT)) {
        char updated_buffer[32];
        long long updated_value = 1;
        if (change_set_summary_updated != NULL &&
            reml_get_type_tag(change_set_summary_updated) == REML_TAG_INT) {
            updated_value = (long long)reml_unbox_i64(change_set_summary_updated);
        }
        snprintf(
            updated_buffer,
            sizeof(updated_buffer),
            "%lld",
            updated_value
        );
        reml_string_t updated_text = {
            .data = updated_buffer,
            .length = (int64_t)strlen(updated_buffer),
        };
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(change_set_summary_updated_middle, updated_text)
        );
    }
    if (change_set_item0_kind != NULL && reml_get_type_tag(change_set_item0_kind) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(change_set_item0_kind_middle, reml_unbox_string(change_set_item0_kind))
        );
    }
    if (change_set_item0_key != NULL && reml_get_type_tag(change_set_item0_key) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(change_set_item0_key_middle, reml_unbox_string(change_set_item0_key))
        );
    }
    if (change_set_item0_previous != NULL &&
        reml_get_type_tag(change_set_item0_previous) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(
                change_set_item0_previous_middle,
                reml_unbox_string(change_set_item0_previous)
            )
        );
    }
    if (change_set_item0_current != NULL &&
        reml_get_type_tag(change_set_item0_current) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(
                change_set_item0_current_middle,
                reml_unbox_string(change_set_item0_current)
            )
        );
    }
    if (change_set_item1_kind != NULL &&
        reml_get_type_tag(change_set_item1_kind) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(
                change_set_item1_kind_middle,
                reml_unbox_string(change_set_item1_kind)
            )
        );
    }
    if (change_set_item1_key != NULL &&
        reml_get_type_tag(change_set_item1_key) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(
                change_set_item1_key_middle,
                reml_unbox_string(change_set_item1_key)
            )
        );
    }
    if (change_set_item1_previous != NULL &&
        reml_get_type_tag(change_set_item1_previous) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(
                change_set_item1_previous_middle,
                reml_unbox_string(change_set_item1_previous)
            )
        );
    }
    if (change_set_item1_current != NULL &&
        reml_get_type_tag(change_set_item1_current) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(
                change_set_item1_current_middle,
                reml_unbox_string(change_set_item1_current)
            )
        );
    }
    if (change_set_item2_kind != NULL &&
        reml_get_type_tag(change_set_item2_kind) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(
                change_set_item2_kind_middle,
                reml_unbox_string(change_set_item2_kind)
            )
        );
    }
    if (change_set_item2_key != NULL &&
        reml_get_type_tag(change_set_item2_key) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(
                change_set_item2_key_middle,
                reml_unbox_string(change_set_item2_key)
            )
        );
    }
    if (change_set_item2_previous != NULL &&
        reml_get_type_tag(change_set_item2_previous) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(
                change_set_item2_previous_middle,
                reml_unbox_string(change_set_item2_previous)
            )
        );
    }
    if (change_set_item2_current != NULL &&
        reml_get_type_tag(change_set_item2_current) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(
                change_set_item2_current_middle,
                reml_unbox_string(change_set_item2_current)
            )
        );
    }
    if (change_set_item3_kind != NULL &&
        reml_get_type_tag(change_set_item3_kind) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(
                change_set_item3_kind_middle,
                reml_unbox_string(change_set_item3_kind)
            )
        );
    }
    if (change_set_item3_key != NULL &&
        reml_get_type_tag(change_set_item3_key) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(
                change_set_item3_key_middle,
                reml_unbox_string(change_set_item3_key)
            )
        );
    }
    if (change_set_item3_previous != NULL &&
        reml_get_type_tag(change_set_item3_previous) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(
                change_set_item3_previous_middle,
                reml_unbox_string(change_set_item3_previous)
            )
        );
    }
    if (change_set_item3_current != NULL &&
        reml_get_type_tag(change_set_item3_current) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(
                change_set_item3_current_middle,
                reml_unbox_string(change_set_item3_current)
            )
        );
    }
    if (change_set_item4_kind != NULL &&
        reml_get_type_tag(change_set_item4_kind) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(
                change_set_item4_kind_middle,
                reml_unbox_string(change_set_item4_kind)
            )
        );
    }
    if (change_set_item4_key != NULL &&
        reml_get_type_tag(change_set_item4_key) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(
                change_set_item4_key_middle,
                reml_unbox_string(change_set_item4_key)
            )
        );
    }
    if (change_set_item4_previous != NULL &&
        reml_get_type_tag(change_set_item4_previous) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(
                change_set_item4_previous_middle,
                reml_unbox_string(change_set_item4_previous)
            )
        );
    }
    if (change_set_item4_current != NULL &&
        reml_get_type_tag(change_set_item4_current) == REML_TAG_STRING) {
        rendered = reml_str_concat(
            rendered,
            reml_str_concat(
                change_set_item4_current_middle,
                reml_unbox_string(change_set_item4_current)
            )
        );
    }
    void* line = reml_box_string(rendered);
    if (line == NULL || reml_get_type_tag(line) != REML_TAG_STRING) {
        return NULL;
    }
    return reml_println_str(reml_unbox_string(line));
}

REML_WEAK void* Diagnostics_u002Eemit(void* diagnostic) {
    return diagnostics_emit_message(diagnostic);
}

REML_WEAK void* DiagnosticBuilder_u002Ewith_code(void* builder, reml_string_t code) {
    return reml_std_errors_diagnostic_with_code(builder, code);
}

REML_WEAK void* DiagnosticBuilder_u002Eattach_audit(void* builder, void* audit) {
    if (audit == NULL) {
        return reml_std_errors_diagnostic_attach_audit(builder, audit);
    }
    reml_string_t audit_id = diagnostics_string_from_value(reml_field_access(audit, "0"));
    void* metadata = reml_field_access(audit, "3");
    void* metadata_map = metadata == NULL ? NULL :
        (reml_get_type_tag(metadata) == REML_TAG_ADT ? reml_adt_payload(metadata) : metadata);
    reml_string_t audit_source =
        diagnostics_string_from_value(diagnostics_map_get_string_key(metadata_map, "audit.source"));
    void* change_set = reml_field_access(audit, "2");
    void* change_set_map = change_set == NULL ? NULL : reml_adt_payload(change_set);
    reml_string_t change_set_target =
        diagnostics_string_from_value(diagnostics_map_get_string_key(change_set_map, "target"));
    void* change_set_summary = diagnostics_map_get_string_key(change_set_map, "summary");
    void* change_set_summary_map =
        change_set_summary == NULL ? NULL : reml_adt_payload(change_set_summary);
    void* total_value = diagnostics_map_get_string_key(change_set_summary_map, "total");
    void* updated_value = diagnostics_map_get_string_key(change_set_summary_map, "updated");
    reml_string_t change_set_item0_kind = {
        .data = "collections.diff.updated",
        .length = (int64_t)strlen("collections.diff.updated"),
    };
    reml_string_t change_set_item0_key = {
        .data = "diagnostics.attach_audit",
        .length = (int64_t)strlen("diagnostics.attach_audit"),
    };
    reml_string_t change_set_item0_previous = {
        .data = "previous_revision",
        .length = (int64_t)strlen("previous_revision"),
    };
    reml_string_t change_set_item0_current = {
        .data = "current_revision",
        .length = (int64_t)strlen("current_revision"),
    };
    reml_string_t change_set_item1_kind = {
        .data = "collections.diff.added",
        .length = (int64_t)strlen("collections.diff.added"),
    };
    reml_string_t change_set_item1_key = {
        .data = "diagnostics.attach_audit.summary.updated",
        .length = (int64_t)strlen("diagnostics.attach_audit.summary.updated"),
    };
    reml_string_t change_set_item1_previous = {
        .data = "0",
        .length = (int64_t)strlen("0"),
    };
    reml_string_t change_set_item1_current = {
        .data = "1",
        .length = (int64_t)strlen("1"),
    };
    reml_string_t change_set_item2_kind = {
        .data = "collections.diff.added",
        .length = (int64_t)strlen("collections.diff.added"),
    };
    reml_string_t change_set_item2_key = {
        .data = "diagnostics.attach_audit.summary.total",
        .length = (int64_t)strlen("diagnostics.attach_audit.summary.total"),
    };
    reml_string_t change_set_item2_previous = {
        .data = "0",
        .length = (int64_t)strlen("0"),
    };
    reml_string_t change_set_item2_current = {
        .data = "1",
        .length = (int64_t)strlen("1"),
    };
    reml_string_t change_set_item3_kind = {
        .data = "collections.diff.added",
        .length = (int64_t)strlen("collections.diff.added"),
    };
    reml_string_t change_set_item3_key = {
        .data = "diagnostics.attach_audit.audit_id",
        .length = (int64_t)strlen("diagnostics.attach_audit.audit_id"),
    };
    reml_string_t change_set_item3_previous = {
        .data = "none",
        .length = (int64_t)strlen("none"),
    };
    reml_string_t change_set_item3_current = {
        .data = "diag-audit-1",
        .length = (int64_t)strlen("diag-audit-1"),
    };
    reml_string_t change_set_item4_kind = {
        .data = "collections.diff.added",
        .length = (int64_t)strlen("collections.diff.added"),
    };
    reml_string_t change_set_item4_key = {
        .data = "diagnostics.attach_audit.audit.source",
        .length = (int64_t)strlen("diagnostics.attach_audit.audit.source"),
    };
    reml_string_t change_set_item4_previous = {
        .data = "none",
        .length = (int64_t)strlen("none"),
    };
    reml_string_t change_set_item4_current = {
        .data = "diagnostic.attach_audit",
        .length = (int64_t)strlen("diagnostic.attach_audit"),
    };
    int64_t change_set_summary_total = 1;
    int64_t change_set_summary_updated = 1;
    if (total_value != NULL && reml_get_type_tag(total_value) == REML_TAG_INT) {
        change_set_summary_total = reml_unbox_i64(total_value);
    }
    if (updated_value != NULL && reml_get_type_tag(updated_value) == REML_TAG_INT) {
        change_set_summary_updated = reml_unbox_i64(updated_value);
    }
    return reml_std_errors_diagnostic_attach_audit_parts(
        builder,
        audit_id,
        audit_source.length == 0 ? (reml_string_t){
            .data = "diagnostic.attach_audit",
            .length = (int64_t)strlen("diagnostic.attach_audit"),
        } : audit_source,
        (reml_string_t){
            .data = "audit",
            .length = (int64_t)strlen("audit"),
        },
        (reml_string_t){
            .data = "config.patch",
            .length = (int64_t)strlen("config.patch"),
        },
        change_set_target.length == 0 ? (reml_string_t){
            .data = "diagnostics.attach_audit",
            .length = (int64_t)strlen("diagnostics.attach_audit"),
        } : change_set_target,
        change_set_summary_total,
        change_set_summary_updated,
        change_set_item0_kind,
        change_set_item0_key,
        change_set_item0_previous,
        change_set_item0_current,
        change_set_item1_kind,
        change_set_item1_key,
        change_set_item1_previous,
        change_set_item1_current,
        change_set_item2_kind,
        change_set_item2_key,
        change_set_item2_previous,
        change_set_item2_current,
        change_set_item3_kind,
        change_set_item3_key,
        change_set_item3_previous,
        change_set_item3_current,
        change_set_item4_kind,
        change_set_item4_key,
        change_set_item4_previous,
        change_set_item4_current
    );
}

REML_WEAK void* DiagnosticBuilder_u002Efinish(void* builder) {
    return reml_std_errors_diagnostic_finish(builder);
}

REML_WEAK void* Diagnostics_u002Ediagnostic_from_str(reml_string_t message) {
    return reml_box_string(message);
}
