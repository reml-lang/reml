#include "reml_runtime.h"

#ifdef NDEBUG
#undef NDEBUG
#endif
#include <assert.h>
#include <math.h>
#include <stdio.h>
#include <string.h>

/* C だけの構成は1、Rust のランタイムは2を返す。 */
static uint32_t expected_version = 1;

static bool succeeded(uint32_t version, uint32_t status) {
    return version == expected_version && status == 0;
}

static void assert_error(uint32_t version, uint32_t status, reml_abi_string_ref_t code,
                         const char *expected) {
    assert(version == expected_version && status != 0);
    assert(code.data != NULL && code.length == (int64_t)strlen(expected));
    assert(memcmp(code.data, expected, (size_t)code.length) == 0);
}

static void assert_iter_error(reml_abi_result_t result, const char *expected) {
    assert_error(result.abi_version, result.status, result.error_code, expected);
}

static reml_abi_owned_handle_t snapshot(void **values, size_t count) {
    void *list = NULL;
    while (count > 0) {
        --count;
        void *head = List_u002Epush_front(list, values[count]);
        dec_ref(values[count]);
        dec_ref(list);
        list = head;
    }
    void *iterator = reml_std_collections_list_iter(list);
    reml_abi_owned_handle_result_t checked =
        reml_runtime_collections_iter_checked_from_v1(iterator);
    dec_ref(iterator);
    dec_ref(list);
    assert(succeeded(checked.abi_version, checked.status));
    return checked.handle;
}

static void *point(double x, double y) {
    void *fields[] = {reml_box_float(x), reml_box_float(y)};
    void *value = reml_tuple_from(2, fields);
    dec_ref(fields[0]);
    dec_ref(fields[1]);
    return value;
}

static void *bucket(const char *name, double min, double max) {
    void *fields[] = {
        reml_box_string((reml_string_t){name, (int64_t)strlen(name)}),
        reml_box_float(min),
        reml_box_float(max),
    };
    void *value = reml_record_from(3, fields);
    dec_ref(fields[0]);
    dec_ref(fields[1]);
    dec_ref(fields[2]);
    return value;
}

static void release(reml_abi_owned_handle_t handle) {
    reml_abi_result_t result = reml_runtime_collections_iter_release_v1(handle);
    assert(succeeded(result.abi_version, result.status));
}

struct nested_owner {
    reml_abi_owned_handle_t handle;
    unsigned releases;
};

static void release_nested(void *payload) {
    struct nested_owner *nested = payload;
    ++nested->releases;
    release(nested->handle);
}

static void test_reentrant_release(void) {
    struct nested_owner nested = {snapshot(NULL, 0), 0};
    void *item[] = {reml_foreign_owner_new(&nested, (void *)release_nested)};
    assert(item[0] != NULL);
    release(snapshot(item, 1));
    assert(nested.releases == 1);
    assert_iter_error(reml_runtime_collections_iter_collect_checked_v1(nested.handle),
                      "runtime.abi.handle_released");
}

static void test_stale_address(bool require_reuse) {
    reml_abi_owned_handle_t old = snapshot(NULL, 0);
    const uintptr_t old_address = (uintptr_t)old.pointer;
    release(old);
    assert_iter_error(reml_runtime_collections_iter_collect_checked_v1(old),
                      "runtime.abi.handle_released");
    assert_iter_error(reml_runtime_collections_iter_release_v1(old),
                      "runtime.abi.handle_released");

    reml_abi_owned_handle_t current = snapshot(NULL, 0);
    for (unsigned attempt = 0; (uintptr_t)current.pointer != old_address && attempt < 256;
         ++attempt) {
        release(current);
        current = snapshot(NULL, 0);
    }
    const bool reused = (uintptr_t)current.pointer == old_address;
    assert(!require_reuse || reused);
    assert(current.generation != old.generation);
    // 再利用を観測できないアロケータでも、同じアドレスに古い世代を渡して検査する。
    reml_abi_owned_handle_t stale = {current.pointer, old.generation};
    assert_iter_error(reml_runtime_collections_iter_collect_checked_v1(stale),
                      "runtime.abi.handle_generation_mismatch");
    assert_iter_error(reml_runtime_collections_iter_release_v1(stale),
                      "runtime.abi.handle_generation_mismatch");
    reml_abi_result_t empty = reml_runtime_collections_iter_collect_checked_v1(current);
    assert(succeeded(empty.abi_version, empty.status) && empty.value == NULL);
    release(current);
    puts(reused ? "同一アドレスの再利用時に古い世代を拒否"
                : "現在のアドレスと古い世代を組み合わせたハンドルを拒否");
}

static void test_numeric(reml_abi_f64_result_t zero, bool require_reuse) {
    assert(succeeded(zero.abi_version, zero.status) && zero.value == 0.0);
    reml_abi_owned_handle_t empty = snapshot(NULL, 0);
    reml_abi_optional_f64_result_t none = reml_runtime_std_math_mean_checked_v1(empty);
    assert(succeeded(none.abi_version, none.status) && none.has_value == 0);
    release(empty);

    void *pairs[] = {point(1, 3), point(2, 5), point(3, 7)};
    reml_abi_owned_handle_t points = snapshot(pairs, 3);
    for (unsigned attempt = 0; attempt < 2; ++attempt) {
        reml_abi_linear_model_result_t model =
            reml_runtime_std_math_linear_regression_checked_v1(points);
        assert(succeeded(model.abi_version, model.status));
        assert(model.slope == 2.0 && model.intercept == 1.0 && model.r_squared == 1.0);
    }
    release(points);

    void *sample[] = {reml_box_float(1), reml_box_float(2), reml_box_float(8)};
    void *bounds[] = {bucket("low", 0, 5), bucket("high", 5, 10)};
    reml_abi_owned_handle_t values = snapshot(sample, 3);
    reml_abi_owned_handle_t buckets = snapshot(bounds, 2);
    void *bad_bounds[] = {reml_box_float(0.0)};
    reml_abi_owned_handle_t invalid = snapshot(bad_bounds, 1);
    reml_abi_owned_handle_result_t failed =
        reml_runtime_std_math_histogram_checked_v1(values, invalid);
    assert_error(failed.abi_version, failed.status, failed.error_code,
                 "runtime.numeric.invalid_input");
    reml_abi_optional_f64_result_t bad_bound = reml_runtime_std_math_mean_checked_v1(invalid);
    assert(succeeded(bad_bound.abi_version, bad_bound.status));
    assert(bad_bound.has_value == 1 && bad_bound.value == 0.0);
    release(invalid);
    reml_abi_owned_handle_result_t histogram =
        reml_runtime_std_math_histogram_checked_v1(values, buckets);
    assert(succeeded(histogram.abi_version, histogram.status));
    release(buckets);

    reml_abi_result_t collected = reml_runtime_collections_iter_collect_checked_v1(histogram.handle);
    assert(succeeded(collected.abi_version, collected.status));
    release(histogram.handle);
    reml_list_node_t *list = collected.value;
    assert(list != NULL && list->tail != NULL && list->tail->tail == NULL);
    assert(reml_unbox_i64(reml_field_access(list->head, "1")) == 2);
    assert(reml_unbox_i64(reml_field_access(list->tail->head, "1")) == 1);
    dec_ref(collected.value);

    void *quantile_point[] = {reml_box_float(0.5)};
    reml_abi_owned_handle_t probabilities = snapshot(quantile_point, 1);
    reml_abi_owned_handle_result_t quantiles =
        reml_runtime_std_math_quantiles_checked_v1(values, probabilities);
    assert(succeeded(quantiles.abi_version, quantiles.status));
    release(probabilities);
    reml_abi_optional_f64_result_t reused = reml_runtime_std_math_mean_checked_v1(values);
    assert(succeeded(reused.abi_version, reused.status));
    assert(reused.has_value == 1 && fabs(reused.value - 11.0 / 3.0) < 1e-12);
    release(values);

    collected = reml_runtime_collections_iter_collect_checked_v1(quantiles.handle);
    assert(succeeded(collected.abi_version, collected.status));
    release(quantiles.handle);
    list = collected.value;
    assert(list != NULL && list->tail == NULL);
    assert(reml_unbox_float(reml_tuple_get(list->head, 0)) == 0.5);
    assert(reml_unbox_float(reml_tuple_get(list->head, 1)) == 2.0);
    dec_ref(collected.value);

    test_reentrant_release();
    test_stale_address(require_reuse);
    puts("零、空の平均、線形回帰、ヒストグラム、分位点と所有・借用の契約を確認");
}

static void test_unavailable(reml_abi_f64_result_t zero, bool c_only) {
    const char *unavailable = "runtime.feature.unavailable";
    if (c_only) {
        assert(succeeded(zero.abi_version, zero.status) && zero.value == 0.0);
    } else {
        assert_error(zero.abi_version, zero.status, zero.error_code, unavailable);
    }
    const reml_abi_owned_handle_t invalid = {NULL, 0};
    reml_abi_optional_f64_result_t mean = reml_runtime_std_math_mean_checked_v1(invalid);
    assert_error(mean.abi_version, mean.status, mean.error_code, unavailable);
    reml_abi_linear_model_result_t model =
        reml_runtime_std_math_linear_regression_checked_v1(invalid);
    assert_error(model.abi_version, model.status, model.error_code, unavailable);
    reml_abi_owned_handle_result_t histogram =
        reml_runtime_std_math_histogram_checked_v1(invalid, invalid);
    assert_error(histogram.abi_version, histogram.status, histogram.error_code, unavailable);
    reml_abi_owned_handle_result_t quantiles =
        reml_runtime_std_math_quantiles_checked_v1(invalid, invalid);
    assert_error(quantiles.abi_version, quantiles.status, quantiles.error_code, unavailable);
    puts("数値機能の未対応を通常の成功から区別できることを確認");
}

int main(int argc, char **argv) {
    assert(argc == 2 || argc == 3);
    if (strcmp(argv[1], "c-only") != 0) expected_version = 2;
    reml_abi_f64_result_t zero = reml_runtime_std_math_round_to_checked_v1(0.0, 0);
    if (strcmp(argv[1], "rust-numeric") == 0) {
        assert(argc == 2 || strcmp(argv[2], "--require-address-reuse") == 0);
        test_numeric(zero, argc == 3);
    } else {
        const bool c_only = strcmp(argv[1], "c-only") == 0;
        assert(argc == 2 && (c_only || strcmp(argv[1], "rust-default") == 0));
        test_unavailable(zero, c_only);
    }
    return 0;
}
