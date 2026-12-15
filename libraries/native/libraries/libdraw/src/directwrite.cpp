// 固定した Reskia の DLL 内でだけ Skia の型とハンドルを扱う。
#include "src/utils/win/SkDWriteNTDDI_VERSION.h"
#include "src/ports/SkTypeface_win_dw.h"
#include "handles/static_sk_typeface-internal.h"
#include "handles/static_sk_typeface.h"

extern "C" __declspec(dllexport) sk_typeface_t
reml_typeface_from_directwrite(void *factory_ptr, const void *face_ptr)
{
    if (!factory_ptr || !face_ptr) return 0;
    auto factory = static_cast<IDWriteFactory *>(factory_ptr);
    auto face = static_cast<IDWriteFontFace *>(const_cast<void *>(face_ptr));
    // フォント名で再検索すると、代替フォントやコレクションの字形番号がずれる。
    // 描画には配置時の face を保持し、同じファクトリーから補助情報だけを取得する。
    SkTScopedComPtr<IDWriteFontCollection> collection;
    SkTScopedComPtr<IDWriteFont> font;
    SkTScopedComPtr<IDWriteFontFamily> family;
    if (FAILED(factory->GetSystemFontCollection(&collection)) ||
        FAILED(collection->GetFontFromFontFace(face, &font)) ||
        FAILED(font->GetFontFamily(&family))) return 0;
    auto result = DWriteFontTypeface::Make(factory, face, font.get(), family.get(), nullptr,
                                          SkFontArguments::Palette{0, nullptr, 0});
    return result ? static_sk_typeface_make(std::move(result)) : 0;
}
