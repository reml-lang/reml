#include "reml_runtime.h"

#include <assert.h>
#include <string.h>

static void assert_feature_unavailable(reml_abi_result_t result) {
    static const char expected[] = "runtime.feature.unavailable";
    assert(result.abi_version == 1);
    assert(result.status == 1);
    assert(result.value == NULL);
    assert(result.error_code.length == (int64_t)(sizeof(expected) - 1));
    assert(memcmp(result.error_code.data, expected, sizeof(expected) - 1) == 0);
}

static void assert_handle_feature_unavailable(reml_abi_owned_handle_result_t result) {
    static const char expected[] = "runtime.feature.unavailable";
    assert(result.abi_version == 1);
    assert(result.status == 1);
    assert(result.handle.pointer == NULL);
    assert(result.handle.generation == 0);
    assert(result.error_code.length == (int64_t)(sizeof(expected) - 1));
    assert(memcmp(result.error_code.data, expected, sizeof(expected) - 1) == 0);
}

int main(void) {
    reml_string_t empty = { .data = "", .length = 0 };
    reml_abi_owned_handle_t no_handle = { .pointer = NULL, .generation = 0 };

    assert_feature_unavailable(reml_runtime_diagnostics_builder_checked_v1(empty));
    assert_feature_unavailable(reml_runtime_diagnostics_with_code_checked_v1(NULL, empty));
    assert_feature_unavailable(reml_runtime_diagnostics_finish_checked_v1(NULL));
    assert_feature_unavailable(reml_runtime_diagnostics_builder_release_v1(NULL));
    assert_feature_unavailable(reml_runtime_diagnostics_emit_checked_v1(NULL));
    assert_feature_unavailable(reml_runtime_diagnostics_release_v1(NULL));

    assert_handle_feature_unavailable(reml_runtime_collections_iter_checked_from_v1(NULL));
    assert_feature_unavailable(reml_runtime_collections_iter_collect_checked_v1(no_handle));
    assert_feature_unavailable(reml_runtime_collections_iter_release_v1(no_handle));
    return 0;
}
