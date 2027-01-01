#include "../include/reml_runtime.h"

#if defined(__GNUC__) || defined(__clang__)
#define REML_WEAK __attribute__((weak))
#else
#define REML_WEAK
#endif

/* Native provider for std.time clocks and normalized Duration records.
 * The Rust facade provides zone and formatting support.
 */

REML_WEAK void* Time_u002Enow(void) {
    return reml_perform("std::time::now", NULL);
}

REML_WEAK void* Time_u002Einstant_now(void) {
    return reml_perform("std::time::instant_now", NULL);
}

REML_WEAK void* reml_std_time_now(void) { return Time_u002Enow(); }

REML_WEAK void* reml_std_time_instant_now_v1(void) { return Time_u002Einstant_now(); }

/* The canonical Duration record is [seconds, nanos]. Construction transfers ownership of both children to the record. */
static void* duration_record(int64_t seconds, int64_t nanos) {
    void* fields[2] = {reml_box_i64(seconds), reml_box_i64(nanos)};
    void* record = reml_record_from(2, fields);
    dec_ref(fields[0]);
    dec_ref(fields[1]);
    return record;
}

/* Splits a count of units into whole seconds and a non-negative remainder. */
static void* duration_from_units(int64_t value, int64_t units_per_second) {
    int64_t seconds = value / units_per_second;
    int64_t remainder = value % units_per_second;
    if (remainder < 0) {
        seconds -= 1;
        remainder += units_per_second;
    }
    return duration_record(seconds, remainder * (1000000000 / units_per_second));
}

REML_WEAK void* reml_std_time_duration_from_seconds(int64_t value) {
    return duration_record(value, 0);
}

REML_WEAK void* reml_std_time_duration_from_millis(int64_t value) {
    return duration_from_units(value, 1000);
}

REML_WEAK void* reml_std_time_duration_from_micros(int64_t value) {
    return duration_from_units(value, 1000000);
}

REML_WEAK void* reml_std_time_duration_from_nanos(int64_t value) {
    return duration_from_units(value, 1000000000);
}
