#include "../include/reml_runtime.h"
#include "../include/reml_platform.h"

#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>

#ifdef REML_PLATFORM_WINDOWS
#include <windows.h>
typedef CRITICAL_SECTION reml_atomic_mutex_t;
static bool reml_atomic_mutex_init(reml_atomic_mutex_t* mutex) {
    InitializeCriticalSection(mutex);
    return true;
}
static void reml_atomic_mutex_destroy(reml_atomic_mutex_t* mutex) {
    DeleteCriticalSection(mutex);
}
static void reml_atomic_mutex_lock(reml_atomic_mutex_t* mutex) {
    EnterCriticalSection(mutex);
}
static void reml_atomic_mutex_unlock(reml_atomic_mutex_t* mutex) {
    LeaveCriticalSection(mutex);
}
#else
#include <pthread.h>
typedef pthread_mutex_t reml_atomic_mutex_t;
static bool reml_atomic_mutex_init(reml_atomic_mutex_t* mutex) {
    return pthread_mutex_init(mutex, NULL) == 0;
}
static void reml_atomic_mutex_destroy(reml_atomic_mutex_t* mutex) {
    pthread_mutex_destroy(mutex);
}
static void reml_atomic_mutex_lock(reml_atomic_mutex_t* mutex) {
    pthread_mutex_lock(mutex);
}
static void reml_atomic_mutex_unlock(reml_atomic_mutex_t* mutex) {
    pthread_mutex_unlock(mutex);
}
#endif

#define REML_P50_ATOMIC_MAGIC UINT64_C(0x52454d4c41544f4d)

typedef struct reml_p50_atomic {
    uint64_t magic;
    reml_atomic_mutex_t lock;
    void* value;
} reml_p50_atomic_t;

static void release_p50_atomic(void* payload) {
    if (payload == NULL) {
        return;
    }
    reml_p50_atomic_t* atomic = (reml_p50_atomic_t*)payload;
    dec_ref(atomic->value);
    reml_atomic_mutex_destroy(&atomic->lock);
    free(atomic);
}

static reml_p50_atomic_t* p50_atomic_from_value(void* value) {
    if (value == NULL || reml_get_type_tag(value) != REML_TAG_FOREIGN_OWNER) {
        return NULL;
    }
    reml_p50_atomic_t* payload = (reml_p50_atomic_t*)reml_foreign_owner_payload(value);
    if (payload == NULL || payload->magic != REML_P50_ATOMIC_MAGIC) {
        return NULL;
    }
    return payload;
}

static int32_t p50_memory_order_tag(void* value) {
    for (int32_t tag = 0; tag <= 4; tag++) {
        if (reml_is_ctor_tag(value, tag)) {
            return tag;
        }
    }
    return -1;
}

static bool valid_load_order(void* order) {
    int32_t tag = p50_memory_order_tag(order);
    return tag == 0 || tag == 1 || tag == 4;
}

static bool valid_exchange_orders(void* success, void* failure) {
    int32_t success_tag = p50_memory_order_tag(success);
    int32_t failure_tag = p50_memory_order_tag(failure);
    return (success_tag >= 0 && success_tag <= 4) &&
           (failure_tag == 0 || failure_tag == 1 || failure_tag == 4);
}

void* reml_std_concurrency_atomic_new_v1(void* value) {
    reml_p50_atomic_t* payload = (reml_p50_atomic_t*)malloc(sizeof(reml_p50_atomic_t));
    if (payload == NULL) {
        return NULL;
    }
    if (!reml_atomic_mutex_init(&payload->lock)) {
        free(payload);
        return NULL;
    }
    inc_ref(value);
    payload->magic = REML_P50_ATOMIC_MAGIC;
    payload->value = value;
    void* owner = reml_foreign_owner_new(payload, (void*)release_p50_atomic);
    if (owner == NULL) {
        release_p50_atomic(payload);
        return NULL;
    }
    return owner;
}

void* reml_std_concurrency_atomic_load(void* atomic_value, void* order) {
    if (!valid_load_order(order)) {
        return NULL;
    }
    reml_p50_atomic_t* atomic = p50_atomic_from_value(atomic_value);
    if (atomic == NULL) {
        return NULL;
    }
    reml_atomic_mutex_lock(&atomic->lock);
    void* value = atomic->value;
    inc_ref(value);
    reml_atomic_mutex_unlock(&atomic->lock);
    return value;
}

void* reml_std_concurrency_atomic_compare_exchange(
    void* atomic_value,
    void* current,
    void* new_value,
    void* success,
    void* failure
) {
    if (!valid_exchange_orders(success, failure)) {
        return NULL;
    }
    reml_p50_atomic_t* atomic = p50_atomic_from_value(atomic_value);
    if (atomic == NULL) {
        return NULL;
    }
    reml_atomic_mutex_lock(&atomic->lock);
    void* observed = atomic->value;
    bool equal = reml_collection_value_compare((uintptr_t)observed, (uintptr_t)current) == 0;
    void* result;
    if (equal) {
        inc_ref(new_value);
        atomic->value = new_value;
        reml_atomic_mutex_unlock(&atomic->lock);
        result = reml_result_ok_payload(observed);
    } else {
        inc_ref(observed);
        reml_atomic_mutex_unlock(&atomic->lock);
        result = reml_result_err_payload(observed);
    }
    return result;
}
