#define _POSIX_C_SOURCE 200809L

#include "reml_runtime.h"
#include "reml/stdlib/v3/system.h"

#include <assert.h>
#include <stdlib.h>
#include <string.h>

static reml_string_t text(const char* value) {
    reml_string_t result = {value, (int64_t)strlen(value)};
    return result;
}

static int set_test_env(const char* key, const char* value) {
#if defined(_WIN32)
    return _putenv_s(key, value == NULL ? "" : value);
#else
    return value == NULL ? unsetenv(key) : setenv(key, value, 1);
#endif
}

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif
    const char* key = "REML_STDLIB_SYSTEM_ENVIRONMENT_CONTRACT";
    assert(set_test_env(key, "contract-value") == 0);
    void* value = reml_std_system_environment_get(text(key));
    assert(value != NULL);
    reml_string_t unboxed = reml_unbox_string(value);
    assert(unboxed.length == 14);
    assert(memcmp(unboxed.data, "contract-value", 14) == 0);

    assert(set_test_env(key, "changed") == 0);
    assert(unboxed.length == 14);
    assert(memcmp(unboxed.data, "contract-value", 14) == 0);

    assert(set_test_env(key, NULL) == 0);
    assert(reml_std_system_environment_get(text(key)) == NULL);
    dec_ref(value);
#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before
           == reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
