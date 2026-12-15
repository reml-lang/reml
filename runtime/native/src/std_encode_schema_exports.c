/*
 * Native export bridge for the current std.encode.schema reading.
 *
 * This physical path now matches the canonical std.encode.schema reading while
 * schema/quality/stats exports remain co-located.
 * Public ABI stays unchanged, and richer data/json/schema split remains out of
 * scope for this patch.
 */
#include "../include/reml_runtime.h"

#if defined(__GNUC__) || defined(__clang__)
#define REML_WEAK __attribute__((weak))
#else
#define REML_WEAK
#endif

REML_WEAK void* reml_runtime_data_schema(reml_string_t name, void* builder);

REML_WEAK void* Data_u002Eschema(reml_string_t name, void* builder) {
    if (reml_runtime_data_schema != NULL) {
        return reml_runtime_data_schema(name, builder);
    }
    return reml_box_string(name);
}

REML_WEAK void* Schema_u002Eschema(reml_string_t name, void* builder) {
    return Data_u002Eschema(name, builder);
}

REML_WEAK void* Data_u002Einfer_schema(reml_string_t input) { return reml_println_str(input); }

REML_WEAK void* Data_u002Evalidate_data_quality(reml_string_t input) {
    return reml_println_str(input);
}

REML_WEAK void* Data_u002Eauto_fix_quality_issues(reml_string_t input) {
    return reml_println_str(input);
}

REML_WEAK void* Data_u002Eupdate_stats(void* column, void* values) {
    (void)values;
    return column;
}

REML_WEAK void* Data_u002Emerge_stats(void* left, void* right) {
    (void)right;
    return left;
}

REML_WEAK void* Data_u002Eas_metric(void* points) { return points; }

REML_WEAK void* reml_std_encode_schema_schema(reml_string_t name, void* builder) {
    return Data_u002Eschema(name, builder);
}

REML_WEAK void* reml_std_encode_schema_infer_schema(reml_string_t input) {
    return Data_u002Einfer_schema(input);
}

REML_WEAK void* reml_std_encode_schema_validate_data_quality(reml_string_t input) {
    return Data_u002Evalidate_data_quality(input);
}

REML_WEAK void* reml_std_encode_schema_auto_fix_quality_issues(reml_string_t input) {
    return Data_u002Eauto_fix_quality_issues(input);
}

REML_WEAK void* reml_std_encode_schema_update_stats(void* column, void* values) {
    return Data_u002Eupdate_stats(column, values);
}

REML_WEAK void* reml_std_encode_schema_merge_stats(void* left, void* right) {
    return Data_u002Emerge_stats(left, right);
}

REML_WEAK void* reml_std_encode_schema_as_metric(void* points) { return Data_u002Eas_metric(points); }
