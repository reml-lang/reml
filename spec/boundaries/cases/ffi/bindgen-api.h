#ifndef REML_BINDGEN_API_H
#define REML_BINDGEN_API_H

#include "bindgen-types.h"

int check_limit(uint32_t id, Capacity limit);

uint32_t sum_samples(
    SampleInputs restrict samples,
    Capacity count
);

Capacity checked_compress2(unsigned char *destination, Capacity capacity);

#if REML_BINDGEN_VARIANT == 1
unsigned long bound_variant(void);
#else
unsigned int bound_variant(void);
#endif

#endif
