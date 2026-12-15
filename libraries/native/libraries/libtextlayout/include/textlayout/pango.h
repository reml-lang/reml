#ifndef TEXTLAYOUT_PANGO_H
#define TEXTLAYOUT_PANGO_H
#include <textlayout/textlayout.h>

/* 使用したフォントファイルとコレクション内の番号。パスはエンジンから借りる。 */
const char *tl_pango_font(const tl_engine *engine, uint32_t font, int *index);
#endif
