#include "../include/reml_runtime.h"
#include <math.h>
#include <stdint.h>

#if defined(__GNUC__) || defined(__clang__)
#define REML_WEAK __attribute__((weak))
#else
#define REML_WEAK
#endif

static reml_abi_string_ref_t checked_empty_code(void) {
    reml_abi_string_ref_t code = { .data = (const uint8_t*)"", .length = 0 };
    return code;
}

static reml_abi_string_ref_t checked_feature_unavailable_code(void) {
    static const char code_text[] = "runtime.feature.unavailable";
    reml_abi_string_ref_t code = {
        .data = (const uint8_t*)code_text,
        .length = (int64_t)(sizeof(code_text) - 1),
    };
    return code;
}

static reml_abi_optional_f64_result_t checked_optional_unavailable(void) {
    reml_abi_optional_f64_result_t result = {
        .abi_version = 1,
        .status = 1,
        .has_value = 0,
        .value = 0.0,
        .error_code = checked_feature_unavailable_code(),
    };
    return result;
}

/*
 * std_math native export bridge.
 *
 * Provides the std.math scalar operations used by the checked ABI.
 */

static double std_math_round_to(double value, int64_t places) {
    if (places <= 0) {
        return nearbyint(value);
    }
    if (places > 18) {
        places = 18;
    }
    double scale = pow(10.0, (double)places);
    return nearbyint(value * scale) / scale;
}

static double std_math_truncate_to(double value, int64_t places) {
    if (places <= 0) {
        return trunc(value);
    }
    if (places > 255) {
        places = 255;
    }
    double scale = pow(10.0, (double)places);
    return trunc(value * scale) / scale;
}

static double std_math_clamp(double value, double min, double max) {
    if (value < min) {
        return min;
    }
    if (value > max) {
        return max;
    }
    return value;
}

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK reml_abi_f64_result_t reml_runtime_std_math_round_to_checked_v1(
    double value,
    int64_t places
) {
    reml_abi_f64_result_t result = {
        .abi_version = 1,
        .status = 0,
        .value = std_math_round_to(value, places),
        .error_code = checked_empty_code(),
    };
    return result;
}
#endif

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK reml_abi_f64_result_t reml_runtime_std_math_truncate_to_checked_v1(
    double value,
    int64_t places
) {
    reml_abi_f64_result_t result = {
        .abi_version = 1,
        .status = 0,
        .value = std_math_truncate_to(value, places),
        .error_code = checked_empty_code(),
    };
    return result;
}
#endif

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK reml_abi_f64_result_t reml_runtime_std_math_clamp_checked_v1(
    double value,
    double min,
    double max
) {
    if (isnan(min) || isnan(max) || min > max) {
        static const uint8_t message[] = "runtime.numeric.invalid_input";
        return (reml_abi_f64_result_t){
            .abi_version = 1,
            .status = 1,
            .value = 0.0,
            .error_code = { .data = message, .length = sizeof(message) - 1 },
        };
    }
    reml_abi_f64_result_t result = {
        .abi_version = 1,
        .status = 0,
        .value = std_math_clamp(value, min, max),
        .error_code = checked_empty_code(),
    };
    return result;
}
#endif

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK reml_abi_optional_f64_result_t reml_runtime_std_math_z_score_checked_v1(
    double value,
    double mean,
    double stddev
) {
    reml_abi_optional_f64_result_t result = {
        .abi_version = 1,
        .status = 0,
        .has_value = 0,
        .value = 0.0,
        .error_code = checked_empty_code(),
    };
    if (isfinite(value) && isfinite(mean) && isfinite(stddev) && stddev > 0.0) {
        double score = (value - mean) / stddev;
        if (isfinite(score)) {
            result.has_value = 1;
            result.value = score;
        }
    }
    return result;
}
#endif

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK reml_abi_optional_f64_result_t reml_runtime_std_math_mean_checked_v1(
    reml_abi_owned_handle_t values
) {
    (void)values;
    return checked_optional_unavailable();
}
#endif

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK reml_abi_optional_f64_result_t reml_runtime_std_math_variance_checked_v1(
    reml_abi_owned_handle_t values
) {
    (void)values;
    return checked_optional_unavailable();
}
#endif

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK reml_abi_optional_f64_result_t reml_runtime_std_math_percentile_checked_v1(
    reml_abi_owned_handle_t values,
    double percentile
) {
    (void)values;
    (void)percentile;
    return checked_optional_unavailable();
}
#endif

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK reml_abi_owned_handle_result_t reml_runtime_std_math_rolling_average_checked_v1(
    int64_t window,
    reml_abi_owned_handle_t values
) {
    (void)window;
    (void)values;
    reml_abi_owned_handle_result_t result = {
        .abi_version = 1,
        .status = 1,
        .handle = { .pointer = NULL, .generation = 0 },
        .error_code = checked_feature_unavailable_code(),
    };
    return result;
}
#endif

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK reml_abi_f64_result_t reml_runtime_std_math_correlation_checked_v1(
    reml_abi_owned_handle_t x,
    reml_abi_owned_handle_t y
) {
    (void)x;
    (void)y;
    reml_abi_f64_result_t result = {
        .abi_version = 1,
        .status = 1,
        .value = 0.0,
        .error_code = checked_feature_unavailable_code(),
    };
    return result;
}
#endif

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK reml_abi_linear_model_result_t reml_runtime_std_math_linear_regression_checked_v1(
    reml_abi_owned_handle_t points
) {
    (void)points;
    reml_abi_linear_model_result_t result = {
        .abi_version = 1,
        .status = 1,
        .slope = 0.0,
        .intercept = 0.0,
        .r_squared = 0.0,
        .error_code = checked_feature_unavailable_code(),
    };
    return result;
}
#endif

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK reml_abi_owned_handle_result_t reml_runtime_std_math_histogram_checked_v1(
    reml_abi_owned_handle_t values,
    reml_abi_owned_handle_t buckets
) {
    (void)values;
    (void)buckets;
    reml_abi_owned_handle_result_t result = {
        .abi_version = 1,
        .status = 1,
        .handle = { .pointer = NULL, .generation = 0 },
        .error_code = checked_feature_unavailable_code(),
    };
    return result;
}
#endif

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK reml_abi_owned_handle_result_t reml_runtime_std_math_quantiles_checked_v1(
    reml_abi_owned_handle_t values,
    reml_abi_owned_handle_t points
) {
    (void)values;
    (void)points;
    reml_abi_owned_handle_result_t result = {
        .abi_version = 1,
        .status = 1,
        .handle = { .pointer = NULL, .generation = 0 },
        .error_code = checked_feature_unavailable_code(),
    };
    return result;
}
#endif
