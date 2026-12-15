#include "reml_runtime.h"

#include <assert.h>
#include <stdint.h>
#include <string.h>

extern void *reml_profile_web_clone_v1(void *value, void *limits);

int main(void) {
    /* Record slots follow the canonical field-name order:
       max_bytes, max_depth, max_items. */
    void *fields[] = {
        reml_box_i64(64),
        reml_box_i64(4),
        reml_box_i64(8),
    };
    void *limits = reml_record_from(3, fields);
    static const char schema[] = "max_bytes\x1fmax_depth\x1fmax_items";
    reml_source_metadata_register_record(limits, schema, (int64_t)(sizeof(schema) - 1));
    for (size_t index = 0; index < 3; ++index) {
        dec_ref(fields[index]);
    }

    void *result = reml_profile_web_clone_v1(reml_box_i64(42), limits);
    assert(result != NULL);
    assert(reml_is_ctor_tag(result, 0));
    assert(reml_unbox_i64(reml_adt_payload(result)) == 42);

    dec_ref(limits);
    dec_ref(result);

    return 0;
}
