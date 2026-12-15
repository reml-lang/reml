#include "reml_runtime.h"

#include <stddef.h>
#include <stdint.h>

#ifdef _MSC_VER
#define REML_JOIN_INNER(left, right) left##right
#define REML_JOIN(left, right) REML_JOIN_INNER(left, right)
#define _Static_assert(condition, message) \
    typedef char REML_JOIN(reml_static_assert_, __LINE__)[(condition) ? 1 : -1]
#endif

#if UINTPTR_MAX == UINT64_MAX
_Static_assert(sizeof(reml_abi_string_ref_t) == 16, "reml_abi_string_ref_t size");
_Static_assert(sizeof(reml_abi_result_t) == 32, "reml_abi_result_t size");
_Static_assert(sizeof(reml_abi_f64_result_t) == 32, "reml_abi_f64_result_t size");
_Static_assert(
    sizeof(reml_abi_optional_f64_result_t) == 40,
    "reml_abi_optional_f64_result_t size"
);
_Static_assert(sizeof(reml_abi_owned_handle_t) == 16, "reml_abi_owned_handle_t size");
_Static_assert(
    sizeof(reml_abi_owned_handle_result_t) == 40,
    "reml_abi_owned_handle_result_t size"
);
_Static_assert(
    sizeof(reml_abi_linear_model_result_t) == 48,
    "reml_abi_linear_model_result_t size"
);
_Static_assert(
    offsetof(reml_abi_owned_handle_result_t, handle) == 8,
    "reml_abi_owned_handle_result_t.handle offset"
);
_Static_assert(
    offsetof(reml_abi_owned_handle_result_t, error_code) == 24,
    "reml_abi_owned_handle_result_t.error_code offset"
);
_Static_assert(
    offsetof(reml_abi_linear_model_result_t, slope) == 8,
    "reml_abi_linear_model_result_t.slope offset"
);
_Static_assert(
    offsetof(reml_abi_linear_model_result_t, error_code) == 32,
    "reml_abi_linear_model_result_t.error_code offset"
);
#endif

int main(void) {
    return 0;
}
