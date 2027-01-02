//
// Created by dolphilia on 2024/01/31.
//

#ifndef RAIA_SKIA_SK_FONT_MGR_FONTCONFIG_H
#define RAIA_SKIA_SK_FONT_MGR_FONTCONFIG_H

#include <fontconfig/fontconfig.h>
#include "../handles/static_sk_font_mgr.h"

#ifdef __cplusplus
extern "C" {
#endif
/* fc は NULL または所有権を渡す設定。生成に失敗すると 0 を返す。 */
sk_font_mgr_t CSkia_SkFontMgr_New_FontConfig(FcConfig *fc);
#ifdef __cplusplus
}
#endif

#endif //RAIA_SKIA_SK_FONT_MGR_FONTCONFIG_H
