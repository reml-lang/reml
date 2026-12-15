#ifndef TEXTLAYOUT_CORETEXT_H
#define TEXTLAYOUT_CORETEXT_H

#include <textlayout/textlayout.h>

/* The CTFontRef behind a run's font identifier, borrowed from the engine. */
const void *tl_coretext_font(const tl_engine *engine, uint32_t font);

#endif
