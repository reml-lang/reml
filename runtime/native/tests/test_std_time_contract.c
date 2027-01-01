#include "reml_runtime.h"
#include "reml/stdlib/v3/time.h"

#include <assert.h>
#include <stdlib.h>
#include <string.h>

static int set_test_env(const char* key, const char* value) {
#if defined(_WIN32)
    return _putenv_s(key, value);
#else
    return setenv(key, value, 1);
#endif
}

#ifdef DEBUG
static int unset_test_env(const char* key) {
#if defined(_WIN32)
    return _putenv_s(key, "");
#else
    return unsetenv(key);
#endif
}

#endif

static void assert_timestamp(void* result, int64_t seconds, int64_t nanos, int64_t domain) {
    assert(reml_is_ctor_Ok(result));
    void* payload = reml_ctor_payload_Ok(result);
    assert(payload != NULL);
    assert(reml_get_type_tag(payload) == REML_TAG_RECORD);
    reml_record_t* timestamp = (reml_record_t*)payload;
    assert(timestamp->field_count == 3);
    /* Internal carrier order is not a public Reml field/layout contract. */
    assert(reml_unbox_i64(timestamp->values[0]) == seconds);
    assert(reml_unbox_i64(timestamp->values[1]) == nanos);
    assert(reml_unbox_i64(timestamp->values[2]) == domain);
}

static void assert_instant(void* result, int64_t seconds, int64_t nanos) {
    assert(reml_is_ctor_Ok(result));
    reml_record_t* point = reml_ctor_payload_Ok(result);
    assert(reml_get_type_tag(point) == REML_TAG_RECORD);
    assert(point->field_count == 2);
    assert(reml_unbox_i64(point->values[0]) == seconds);
    assert(reml_unbox_i64(point->values[1]) == nanos);
}

#ifdef DEBUG
/* An independently retained public record and message stay readable after dropping the Result. */
static void assert_clock_error_lifecycle(void* result) {
    assert(reml_is_ctor_Err(result));
    void* payload = reml_ctor_payload_Err(result);
    assert(reml_get_type_tag(payload) == REML_TAG_RECORD);
    reml_record_t* error = (reml_record_t*)payload;
    assert(error->field_count == 6);
    assert(reml_is_ctor_tag(error->values[0], 0));
    for (size_t index = 2; index < 6; ++index) {
        assert(error->values[index] == NULL);
    }
    inc_ref(payload);
    dec_ref(result);
    reml_string_t snapshot = {0};
    assert(reml_private_diagnostic_lookup(payload, &snapshot));
    char* json = calloc((size_t)snapshot.length + 1, 1);
    assert(json != NULL);
    memcpy(json, snapshot.data, (size_t)snapshot.length);
    assert(strstr(json, "time.system_clock_unavailable") != NULL);
    assert(strstr(json, "time.platform") != NULL);
    free(json);
    void* message = error->values[1];
    inc_ref(message);
    dec_ref(payload);
    assert(!reml_private_diagnostic_lookup(payload, &snapshot));
    reml_string_t text = reml_unbox_string(message);
    const char* expected = "system clock unavailable";
    assert(text.length == (int64_t)strlen(expected));
    assert(memcmp(text.data, expected, (size_t)text.length) == 0);
    dec_ref(message);
}

#endif

int main(void) {
#ifdef DEBUG
    size_t alloc_before = reml_debug_get_alloc_count();
    size_t free_before = reml_debug_get_free_count();
#endif
    assert(set_test_env("REML_E2E_TIME_MODE", "virtual") == 0);
    assert(set_test_env("REML_E2E_TIME_START_EPOCH", "1700000000") == 0);
    assert(set_test_env("REML_E2E_TIME_MONOTONIC_EPOCH", "42") == 0);

    const int64_t millis_cases[] = {INT64_MIN, -1001, -1, 0, 1, 1001, INT64_MAX};
    for (size_t i = 0; i < sizeof(millis_cases) / sizeof(millis_cases[0]); ++i) {
        int64_t millis = millis_cases[i];
        reml_record_t* duration = reml_std_time_duration_from_millis(millis);
        assert(duration->field_count == 2);
        int64_t seconds = reml_unbox_i64(duration->values[0]);
        int64_t nanos = reml_unbox_i64(duration->values[1]);
        assert(nanos >= 0 && nanos < 1000000000);
        assert((__int128)seconds * 1000 + nanos / 1000000 == millis);
        dec_ref(duration);
    }
    reml_record_t* max_duration = reml_std_time_duration_from_seconds(INT64_MAX);
    assert(reml_unbox_i64(max_duration->values[0]) == INT64_MAX);
    assert(reml_unbox_i64(max_duration->values[1]) == 0);
    dec_ref(max_duration);

    void* (*wall_now)(void) = reml_std_time_now;
    void* (*instant_now)(void) = reml_std_time_instant_now_v1;
    assert(wall_now != NULL);
    assert(instant_now != NULL);

    void* wall = wall_now();
    assert_timestamp(wall, 1700000000, 0, 0);
    inc_ref(wall);
    dec_ref(wall);
    assert_timestamp(wall, 1700000000, 0, 0);
    dec_ref(wall);

    /* A bare duration or an integer pair is not a cancellable sleep payload. */
    void* parts[2] = {reml_box_i64(2), reml_box_i64(500000000)};
    void* duration = reml_record_from(2, parts);
    void* legacy = reml_tuple_from(2, parts);
    dec_ref(parts[0]);
    dec_ref(parts[1]);
    void* rejected = reml_perform("Time.sleep", duration);
    assert(reml_is_ctor_Err(rejected));
    reml_record_t* error = reml_ctor_payload_Err(rejected);
    assert(reml_is_ctor_tag(error->values[1], 4));
    dec_ref(rejected);
    void* rejected_pair = reml_perform("std::time::sleep", legacy);
    assert(reml_is_ctor_Err(rejected_pair));
    dec_ref(rejected_pair);
    dec_ref(duration);
    dec_ref(legacy);

    void* monotonic = instant_now();
    assert_instant(monotonic, 42, 0);
    dec_ref(monotonic);

    void* unchanged_wall = wall_now();
    assert_timestamp(unchanged_wall, 1700000000, 0, 0);
    dec_ref(unchanged_wall);

    /* Effect fallback shares the provider and the canonical carrier layouts. */
    void* effect_now = reml_perform("Time.instant_now", NULL);
    assert_instant(effect_now, 42, 0);
    dec_ref(effect_now);
    void* effect_wall = reml_perform("Time.now", NULL);
    assert_timestamp(effect_wall, 1700000000, 0, 0);
    dec_ref(effect_wall);

#ifdef DEBUG
    assert(set_test_env("REML_E2E_TIME_FORCE_CLOCK_FAILURE", "1") == 0);
    void* wall_error = wall_now();
    void* monotonic_error = instant_now();
    assert(reml_is_ctor_Err(wall_error));
    assert(reml_is_ctor_Err(monotonic_error));
    assert_clock_error_lifecycle(wall_error);
    assert_clock_error_lifecycle(monotonic_error);
    assert(unset_test_env("REML_E2E_TIME_FORCE_CLOCK_FAILURE") == 0);
#endif

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - alloc_before ==
           reml_debug_get_free_count() - free_before);
#endif
    return 0;
}
