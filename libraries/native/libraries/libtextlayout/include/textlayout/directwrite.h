#ifndef TEXTLAYOUT_DIRECTWRITE_H
#define TEXTLAYOUT_DIRECTWRITE_H
#include <textlayout/textlayout.h>
#ifdef __cplusplus
extern "C" {
#endif

/* 借用した IDWriteFactory。エンジンより先に解放しない。 */
void *tl_directwrite_factory(const tl_engine *engine);
/* IDWriteFontFace をエンジンから借りる。未登録の番号には NULL を返す。 */
const void *tl_directwrite_font(const tl_engine *engine, uint32_t font);

#ifdef __cplusplus
}
#endif
#endif
