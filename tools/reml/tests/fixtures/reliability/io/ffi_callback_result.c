#include <stdint.h>
#include <stdlib.h>

static int32_t received;
static int32_t failed_once;
static int32_t released;

int32_t reml_test_callback_abort(int32_t (*callback)(void)) {
    int32_t first = callback();
    if (first == 1) {
        received = first;
    } else {
        received = first + callback();
    }
    return 42;
}

int32_t reml_test_callback_continue(int32_t (*callback)(void)) {
    int32_t first = callback();
    received = first + callback();
    return 42;
}

int32_t reml_test_callback_received(void) {
    return received;
}

int32_t reml_test_callback_fail_once(void) {
    return failed_once++ == 0;
}

void reml_test_callback_void(void (*callback)(void)) {
    callback();
    received = 42;
}

int64_t* reml_test_callback_owned(int32_t (*callback)(void), int32_t allocate) {
    received = callback();
    if (!allocate) {
        return NULL;
    }
    int64_t* value = malloc(sizeof(*value));
    if (value == NULL) {
        abort();
    }
    *value = 42;
    return value;
}

void reml_test_callback_release(void* address) {
    if (address == NULL) {
        abort();
    }
    free(address);
    ++released;
}

int32_t reml_test_callback_released(void) {
    return released;
}
