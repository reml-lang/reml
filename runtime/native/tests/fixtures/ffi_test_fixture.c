 #include <stdint.h>
 #include <stdlib.h>

static int64_t ownership_allocations = 0;
static int64_t ownership_frees = 0;

double reml_ffi_test_sentinel(double value) {
    return value * 3.0 + 17.0;
}

static void (*on_call)(void);

void reml_ffi_test_set_on_call(void (*callback)(void)) {
    on_call = callback;
}

double reml_ffi_test_call_with_hook(double value) {
    if (on_call != NULL) {
        on_call();
    }
    return reml_ffi_test_sentinel(value);
}

void reml_ffi_ownership_reset(void) {
    ownership_allocations = 0;
    ownership_frees = 0;
}

int64_t* reml_ffi_ownership_alloc(int64_t value) {
    int64_t* pointer = (int64_t*)malloc(sizeof(int64_t));
    if (pointer != NULL) {
        *pointer = value;
        ownership_allocations += 1;
    }
    return pointer;
}

int64_t reml_ffi_ownership_borrow(const int64_t* pointer) {
    return pointer == NULL ? -1 : *pointer;
}

void reml_ffi_ownership_free(int64_t* pointer) {
    if (pointer != NULL) {
        free(pointer);
        ownership_frees += 1;
    }
}

void reml_ffi_ownership_take(int64_t* pointer) {
    reml_ffi_ownership_free(pointer);
}

int64_t reml_ffi_ownership_allocation_count(void) {
    return ownership_allocations;
}

int64_t reml_ffi_ownership_free_count(void) {
    return ownership_frees;
}
