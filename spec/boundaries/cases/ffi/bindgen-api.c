#include "bindgen-api.h"

int check_limit(uint32_t id, Capacity limit) {
    return id < limit ? (int)id : 0;
}

uint32_t sum_samples(SampleInputs restrict samples, Capacity count) {
    uint32_t sum = 0;
    for (Capacity index = 0; index < count; ++index) {
        sum += samples[index];
    }
    return sum;
}

#if REML_BINDGEN_VARIANT == 1
unsigned long bound_variant(void) { return 1; }
#else
unsigned int bound_variant(void) { return 2; }
#endif
