#ifndef LIBCOCOA_TEXT_OBSERVER_H
#define LIBCOCOA_TEXT_OBSERVER_H

#include "libcocoa/common/types.h"
#include "libcocoa/panels.h"

/* A selector observer retained by its validated main-thread source. */
bool libcocoa_text_set_observer(libcocoa_ref source, const void *key, id name,
                                libcocoa_callback callback, void *context);

#endif
