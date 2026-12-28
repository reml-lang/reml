#include "reml_runtime.h"
#include <assert.h>

void* Option_u002Eok_or(void* option_value, void* err_closure);
void* Result_u002Efrom_option(void* option_value, void* error);
void* Generator_u002Efrom_fn(void* closure);

static int pulls;
static int steps;

static void* next_nullable(void* env, int64_t argc, void** argv) {
    (void)env;
    (void)argv;
    assert(argc == 0);
    return pulls++ == 0 ? reml_option_some(NULL) : NULL;
}

static void* fold_nullable(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 2 && argv[1] == NULL);
    ++steps;
    return NULL;
}

static void* fold_failure(void* env, int64_t argc, void** argv) {
    (void)env;
    (void)argc;
    (void)argv;
    reml_panic_raise("fold", 4);
    return NULL;
}

static void verify_nullable_fold(void* callback, bool raises) {
    pulls = steps = 0;
    void* next = reml_closure_new(NULL, (void*)next_nullable);
    void* generator = Generator_u002Efrom_fn(next);
    dec_ref(next);
    void* iter = reml_std_collections_iter_from_generator(generator);
    dec_ref(generator);
    void* taken = reml_std_collections_iter_generator_take(iter, 2);
    dec_ref(iter);
    void* step = reml_closure_new(NULL, callback);
    void* initial = reml_box_i64(7);
    uint64_t before = reml_panic_generation();
    void* result = reml_iter_fold_propagating(taken, initial, step);
    assert(result == NULL);
    assert(reml_unbox_i64(initial) == 7);
    assert(reml_panic_generation() == before + (raises ? 1 : 0));
    assert(pulls == (raises ? 1 : 2));
    assert(steps == (raises ? 0 : 1));
    dec_ref(initial);
    dec_ref(step);
    dec_ref(taken);
}

int main(void) {
#ifdef DEBUG
    size_t allocations = reml_debug_get_alloc_count();
    size_t frees = reml_debug_get_free_count();
#endif
    assert(reml_option_payload(NULL) == NULL);

    void* payload = reml_box_i64(42);
    void* some = reml_option_some(payload);
    assert(some == payload);
    assert(reml_unbox_i64(reml_option_payload(some)) == 42);
    assert(reml_take_ctor_payload_Some(some) == payload);
    dec_ref(payload);

    void* inner = reml_option_some(NULL);
    assert(inner != NULL);
    assert(reml_ctor_payload_Some(inner) == NULL);
    inc_ref(inner);
    void* outer = reml_option_some(inner);
    assert(outer != NULL && outer != inner);
    assert(reml_option_payload(outer) == inner);
    void* transferred = reml_take_ctor_payload_Some(outer);
    assert(transferred == inner);
    dec_ref(inner);
    assert(reml_option_payload(transferred) == NULL);
    assert(reml_take_ctor_payload_Some(transferred) == NULL);

    void* value = reml_option_some(NULL);
    void* result = reml_adt_new(1, value);
    dec_ref(value);
    assert(reml_is_ctor_tag(result, 1));
    assert(reml_adt_payload(result) != NULL);
    assert(reml_option_payload(reml_adt_payload(result)) == NULL);
    dec_ref(result);

    // `ok_or` は引数を借用する。
    void* borrowed = reml_option_some(NULL);
    void* legacy = Option_u002Eok_or(borrowed, NULL);
    dec_ref(borrowed);
    assert(reml_is_ctor_tag(legacy, 0));
    assert(reml_adt_payload(legacy) == NULL);
    dec_ref(legacy);

    // `from_option` も引数を借用し、`Some(None)` と `None` を区別する。
    void* error = reml_box_i64(7);
    void* nested = reml_option_some(NULL);
    void* present = Result_u002Efrom_option(nested, error);
    void* missing = Result_u002Efrom_option(NULL, error);
    assert(reml_is_ctor_tag(present, 0) && reml_adt_payload(present) == NULL);
    assert(reml_is_ctor_tag(missing, 1));
    assert(reml_unbox_i64(reml_adt_payload(missing)) == 7);
    dec_ref(present);
    dec_ref(missing);
    dec_ref(nested);
    dec_ref(error);
    verify_nullable_fold((void*)fold_nullable, false);
    verify_nullable_fold((void*)fold_failure, true);
#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations == reml_debug_get_free_count() - frees);
#endif
    return 0;
}
