// Windows SDK の COM インターフェイスはこのファイルの中に閉じる。
#define NOMINMAX
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <dwrite_1.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>
#include <textlayout/directwrite.h>

namespace {
template <class T> struct Ref {
    T *ptr = nullptr;
    Ref() = default;
    Ref(const Ref &) = delete;
    Ref &operator=(const Ref &) = delete;
    ~Ref() { if (ptr) ptr->Release(); }
    T *operator->() const { return ptr; }
    void **out() { return reinterpret_cast<void **>(&ptr); }
};
static bool factory(Ref<IDWriteFactory> &result) {
    return SUCCEEDED(DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED, __uuidof(IDWriteFactory),
        reinterpret_cast<IUnknown **>(&result.ptr)));
}
static wchar_t *wide(const char *text, int length, UINT32 *count) {
    int n = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text, length, nullptr, 0);
    if (!n && length) return nullptr;
    auto result = static_cast<wchar_t *>(calloc((size_t)n+1, sizeof(wchar_t)));
    if (!result) return nullptr;
    if (n && MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text, length, result, n) != n) {
        free(result);
        return nullptr;
    }
    if (count) *count = (UINT32)n;
    return result;
}
static char *name_of(IDWriteFontFamily *family) {
    Ref<IDWriteLocalizedStrings> names;
    if (FAILED(family->GetFamilyNames(&names.ptr))) return nullptr;
    UINT32 n;
    if (FAILED(names->GetStringLength(0, &n)) || n > 4096) return nullptr;
    auto wide_name = static_cast<wchar_t *>(calloc(n + 1, sizeof(wchar_t)));
    if (!wide_name) return nullptr;
    char *name = nullptr;
    if (SUCCEEDED(names->GetString(0, wide_name, n + 1))) {
        int size = WideCharToMultiByte(CP_UTF8, 0, wide_name, -1, nullptr, 0, nullptr, nullptr);
        if (size > 1) {
            name = static_cast<char *>(malloc(size));
            if (name && !WideCharToMultiByte(CP_UTF8, 0, wide_name, -1, name, size, nullptr, nullptr)) {
                free(name);
                name = nullptr;
            }
        }
    }
    free(wide_name);
    return name;
}
static int by_name(const void *a, const void *b) {
    return _stricmp(*static_cast<char *const *>(a), *static_cast<char *const *>(b));
}
static bool regular(IDWriteFontFamily *family, Ref<IDWriteFont> &font) {
    return SUCCEEDED(family->GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL,
        DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, &font.ptr));
}
}

char **tl_families(bool fixed, size_t *count) {
    if (!count) return nullptr;
    *count = 0;
    Ref<IDWriteFactory> f;
    Ref<IDWriteFontCollection> fonts;
    if (!factory(f) || FAILED(f->GetSystemFontCollection(&fonts.ptr))) return nullptr;
    UINT32 n = fonts->GetFontFamilyCount();
    auto result = static_cast<char **>(calloc((size_t)n+1, sizeof(char *)));
    if (!result) return nullptr;
    for (UINT32 i = 0; i < n; ++i) {
        Ref<IDWriteFontFamily> family;
        Ref<IDWriteFont> font;
        Ref<IDWriteFont1> version;
        if (FAILED(fonts->GetFontFamily(i, &family.ptr)) || !regular(family.ptr, font) ||
            FAILED(font->QueryInterface(__uuidof(IDWriteFont1), version.out())) ||
            (version->IsMonospacedFont() != FALSE) != fixed) continue;
        if (auto name = name_of(family.ptr)) result[(*count)++] = name;
    }
    qsort(result, *count, sizeof(char *), by_name);
    return result;
}
void tl_families_free(char **names, size_t count) {
    if (!names) return;
    for (size_t i = 0; i < count; ++i) free(names[i]);
    free(names);
}

struct tl_engine {
    IDWriteFactory *factory;
    IDWriteTextFormat *format;
    IDWriteTypography *features;
    tl_metrics metrics;
    IDWriteFontFace *faces[64];
    uint32_t count;
};
void tl_engine_destroy(tl_engine *engine) {
    if (!engine) return;
    for (uint32_t i = 0; i < engine->count; ++i) engine->faces[i]->Release();
    if (engine->format) engine->format->Release();
    if (engine->features) engine->features->Release();
    if (engine->factory) engine->factory->Release();
    free(engine);
}
static bool configure(tl_engine *e, const tl_style *style, const wchar_t *name) {
    Ref<IDWriteFactory> f;
    Ref<IDWriteFontCollection> fonts;
    if (!factory(f) || FAILED(f->GetSystemFontCollection(&fonts.ptr))) return false;
    e->factory = f.ptr;
    f.ptr = nullptr;
    UINT32 index = 0;
    BOOL found = FALSE;
    if (!name || FAILED(fonts->FindFamilyName(name, &index, &found)) || !found) {
        name = style->proportional ? L"Segoe UI" : L"Consolas";
        if (FAILED(fonts->FindFamilyName(name, &index, &found)) || !found) {
            name = style->proportional ? L"Arial" : L"Courier New";
            if (FAILED(fonts->FindFamilyName(name, &index, &found)) || !found) return false;
        }
    }
    Ref<IDWriteFontFamily> family;
    Ref<IDWriteFont> font;
    if (FAILED(fonts->GetFontFamily(index, &family.ptr)) || !regular(family.ptr, font)) return false;
    DWRITE_FONT_METRICS m;
    font->GetMetrics(&m);
    if (!m.designUnitsPerEm) return false;
    const double scale = style->size / m.designUnitsPerEm;
    const double height = ceil(style->size * (style->line_height ? style->line_height : 1.6));
    if (!isfinite(height)) return false;
    e->metrics = {style->size, m.ascent * scale, m.descent * scale, height};
    if (FAILED(e->factory->CreateTextFormat(name, fonts.ptr, DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, (float)style->size,
            L"ja-JP", &e->format)) ||
        FAILED(e->format->SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP))) return false;
    if (!style->ligatures) {
        if (FAILED(e->factory->CreateTypography(&e->features)) ||
            FAILED(e->features->AddFontFeature({DWRITE_FONT_FEATURE_TAG_STANDARD_LIGATURES, 0}))) return false;
    }
    return true;
}
tl_engine *tl_engine_create_styled(const tl_style *s) {
    if (!s || !isfinite(s->size) || s->size <= 0 || s->size > 65535 ||
        !isfinite(s->line_height) || s->line_height < 0) return nullptr;
    auto e = static_cast<tl_engine *>(calloc(1, sizeof(tl_engine)));
    if (!e) return nullptr;
    bool specified = s->family && *s->family;
    wchar_t *name = specified ? wide(s->family, -1, nullptr) : nullptr;
    if ((specified && !name) || !configure(e, s, name)) {
        tl_engine_destroy(e);
        e = nullptr;
    }
    free(name);
    return e;
}
tl_engine *tl_engine_create(const char *name, double size) {
    tl_style style = {name, size, false, false, 0};
    return tl_engine_create_styled(&style);
}
tl_metrics tl_engine_metrics(const tl_engine *e) { return e->metrics; }
void *tl_directwrite_factory(const tl_engine *e) { return e ? e->factory : nullptr; }
const void *tl_directwrite_font(const tl_engine *e, uint32_t id) {
    return e && id < e->count ? e->faces[id] : nullptr;
}

struct tl_line {
    tl_engine *engine;
    IDWriteTextLayout *layout;
    // UTF-16 添字から UTF-8 オフセットへ変換する。サロゲート対は先頭に寄せる。
    UINT32 units;
    uint32_t *bytes;
    bool *stop;
    tl_run *runs;
    size_t count;
    double width;
};
void tl_line_destroy(tl_line *line) {
    if (!line) return;
    if (line->layout) line->layout->Release();
    for (size_t i = 0; i < line->count; ++i) {
        free(const_cast<uint16_t *>(line->runs[i].glyphs));
        free(const_cast<uint32_t *>(line->runs[i].offsets));
        free(const_cast<tl_point *>(line->runs[i].positions));
    }
    free(line->runs);
    free(line->bytes);
    free(line->stop);
    free(line);
}

namespace {
// 描画要求は同期的に完結する。行に保存する配列とフォントは借用せず保持する。
struct Runs final : IDWriteTextRenderer {
    ULONG refs = 1;
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID id, void **out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        if (id != __uuidof(IUnknown) && id != __uuidof(IDWritePixelSnapping) &&
            id != __uuidof(IDWriteTextRenderer)) return E_NOINTERFACE;
        *out = static_cast<IDWriteTextRenderer *>(this);
        AddRef();
        return S_OK;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return ++refs; }
    ULONG STDMETHODCALLTYPE Release() override { return --refs; }
    HRESULT STDMETHODCALLTYPE IsPixelSnappingDisabled(void *, BOOL *out) override {
        *out = TRUE;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetCurrentTransform(void *, DWRITE_MATRIX *out) override {
        *out = {1,0,0,1,0,0};
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetPixelsPerDip(void *, FLOAT *out) override {
        *out = 1;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE DrawGlyphRun(void *ctx, FLOAT x, FLOAT y, DWRITE_MEASURING_MODE,
            const DWRITE_GLYPH_RUN *g, const DWRITE_GLYPH_RUN_DESCRIPTION *d, IUnknown *) override {
        if (!g->glyphCount) return S_OK;
        auto line = static_cast<tl_line *>(ctx);
        if (!d || !d->clusterMap || !d->stringLength || d->textPosition > line->units ||
            d->stringLength > line->units - d->textPosition || !g->fontFace ||
            !g->glyphIndices || !g->glyphAdvances || g->isSideways) return E_INVALIDARG;
        tl_engine *e = line->engine;
        uint32_t id = 0;
        while (id < e->count && e->faces[id] != g->fontFace) ++id;
        if (id == e->count) {
            if (id == sizeof(e->faces)/sizeof(*e->faces)) return E_OUTOFMEMORY;
            g->fontFace->AddRef();
            e->faces[e->count++] = g->fontFace;
        }
        const UINT32 n = g->glyphCount;
        auto runs = static_cast<tl_run *>(realloc(line->runs, (line->count+1)*sizeof(tl_run)));
        if (!runs) return E_OUTOFMEMORY;
        line->runs = runs;
        auto glyphs = static_cast<uint16_t *>(calloc(n, sizeof(uint16_t)));
        auto pos = static_cast<tl_point *>(calloc(n, sizeof(tl_point)));
        auto offsets = static_cast<uint32_t *>(calloc(n, sizeof(uint32_t)));
        runs[line->count++] = {id, n, glyphs, pos, offsets};
        if (!glyphs || !pos || !offsets) return E_OUTOFMEMORY;
        // 1文字から複数のグリフを得た場合も同じ先頭バイトを返す。
        for (UINT32 i = 0; i < n; ++i) offsets[i] = UINT32_MAX;
        for (UINT32 i = 0; i < d->stringLength; ++i) {
            UINT32 k = d->clusterMap[i];
            if (k >= n) return E_INVALIDARG;
            if (offsets[k] == UINT32_MAX) offsets[k] = line->bytes[d->textPosition+i];
        }
        if (offsets[0] == UINT32_MAX) return E_INVALIDARG;
        const bool rtl = (g->bidiLevel & 1) != 0;
        for (UINT32 i = 0; i < n; ++i) {
            if (offsets[i] == UINT32_MAX) offsets[i] = offsets[i-1];
            const auto delta = g->glyphOffsets ? g->glyphOffsets[i] : DWRITE_GLYPH_OFFSET{};
            if (rtl) x -= g->glyphAdvances[i];
            glyphs[i] = g->glyphIndices[i];
            pos[i] = {x + (rtl ? -delta.advanceOffset : delta.advanceOffset), y-delta.ascenderOffset};
            if (!rtl) x += g->glyphAdvances[i];
        }
        // 返す配列の順は他のバックエンドと同じく左から右。
        if (rtl) for (UINT32 i = 0; i < n/2; ++i) {
            const UINT32 j = n-1-i;
            auto glyph = glyphs[i]; glyphs[i] = glyphs[j]; glyphs[j] = glyph;
            auto p = pos[i]; pos[i] = pos[j]; pos[j] = p;
            auto offset = offsets[i]; offsets[i] = offsets[j]; offsets[j] = offset;
        }
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE DrawUnderline(void *, FLOAT, FLOAT, const DWRITE_UNDERLINE *,
                                            IUnknown *) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE DrawStrikethrough(void *, FLOAT, FLOAT, const DWRITE_STRIKETHROUGH *,
                                                IUnknown *) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE DrawInlineObject(void *, FLOAT, FLOAT, IDWriteInlineObject *,
                                               BOOL, BOOL, IUnknown *) override { return E_NOTIMPL; }
};
}

// Windows 内蔵 ICU の書記素境界を使う。合字の区切りとカーソルの区切りは異なる。
namespace {
struct Breaks {
    using Open = void *(__cdecl *)(int32_t, const char *, const wchar_t *, int32_t, int32_t *);
    using Next = int32_t (__cdecl *)(void *);
    using Close = void (__cdecl *)(void *);
    HMODULE lib = LoadLibraryExW(L"icu.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
    ~Breaks() { if (lib) FreeLibrary(lib); }
    template <class T> T function(const char *name) const {
        auto address = GetProcAddress(lib, name);
        T result = nullptr;
        static_assert(sizeof(result) == sizeof(address));
        memcpy(&result, &address, sizeof(result));
        return result;
    }
    bool calculate(tl_line *line, const wchar_t *text) {
        if (!lib) return false;
        auto open = function<Open>("ubrk_open");
        auto next = function<Next>("ubrk_next");
        auto close = function<Close>("ubrk_close");
        if (!open || !next || !close) return false;
        int32_t status = 0;
        void *it = open(0 /* UBRK_CHARACTER */, "und", text, (int32_t)line->units, &status);
        if (!it) return false;
        if (status <= 0) {
            for (int32_t i; (i = next(it)) >= 0 && (UINT32)i <= line->units;) line->stop[i] = true;
        }
        close(it);
        return line->stop[line->units];
    }
};
static bool shape(tl_line *line, const wchar_t *text) {
    const UINT32 n = line->units;
    auto e = line->engine;
    line->bytes = static_cast<uint32_t *>(calloc((size_t)n+1, sizeof(uint32_t)));
    line->stop = static_cast<bool *>(calloc((size_t)n+1, sizeof(bool)));
    if (!line->bytes || !line->stop) return false;
    line->stop[0] = true;
    if (!n) return true;
    uint32_t byte = 0;
    for (UINT32 i = 0; i < n; ++i) {
        line->bytes[i] = byte;
        if (IS_HIGH_SURROGATE(text[i])) {
            line->bytes[++i] = byte;
            byte += 4;
        } else {
            byte += text[i] < 128 ? 1 : text[i] < 2048 ? 2 : 3;
        }
    }
    line->bytes[n] = byte;
    static Breaks breaks;
    if (!breaks.calculate(line, text)) return false;
    if (FAILED(e->factory->CreateTextLayout(text, n, e->format, 16777216, 16777216,
                                            &line->layout))) return false;
    if (e->features && FAILED(line->layout->SetTypography(e->features, {0,n}))) return false;
    DWRITE_TEXT_METRICS metrics;
    DWRITE_LINE_METRICS row;
    UINT32 rows;
    if (FAILED(line->layout->GetMetrics(&metrics)) ||
        FAILED(line->layout->GetLineMetrics(&row, 1, &rows)) || rows != 1) return false;
    line->width = metrics.widthIncludingTrailingWhitespace;
    Runs runs;
    return SUCCEEDED(line->layout->Draw(line, &runs, 0, -row.baseline));
}
static UINT32 unit(const tl_line *line, size_t byte) {
    UINT32 lo = 0, hi = line->units;
    while (lo < hi) {
        UINT32 mid = lo + (hi - lo)/2;
        if (line->bytes[mid] < byte) lo = mid + 1;
        else hi = mid;
    }
    return lo;
}
}

tl_line *tl_line_create(tl_engine *engine, const char *text, size_t len) {
    if (!engine || !text || len > INT_MAX || memchr(text, '\r', len) ||
        memchr(text, '\n', len) || memchr(text, 0, len)) return nullptr;
    auto line = static_cast<tl_line *>(calloc(1, sizeof(tl_line)));
    if (!line) return nullptr;
    line->engine = engine;
    auto w = wide(text, (int)len, &line->units);
    if (!w || !shape(line, w)) {
        tl_line_destroy(line);
        line = nullptr;
    }
    free(w);
    return line;
}
double tl_line_width(const tl_line *line) { return line->width; }
size_t tl_line_run_count(const tl_line *line) { return line->count; }
bool tl_line_run(const tl_line *line, size_t i, tl_run *out) {
    if (!line || !out || i >= line->count) return false;
    *out = line->runs[i];
    return true;
}
size_t tl_line_previous(const tl_line *line, size_t byte) {
    UINT32 i = unit(line, byte);
    if (line->bytes[i] < byte) return line->bytes[i];
    while (i && !line->stop[--i]) {}
    return line->bytes[i];
}
size_t tl_line_next(const tl_line *line, size_t byte) {
    UINT32 i = unit(line, byte);
    while (i < line->units && (!line->stop[i] || line->bytes[i] <= byte)) ++i;
    return line->bytes[i];
}
double tl_line_x(const tl_line *line, size_t byte) {
    UINT32 i = unit(line, byte);
    if (!line->units || line->bytes[i] != byte) return 0;
    const bool last = i == line->units;
    if (last) i = unit(line, tl_line_previous(line, byte));
    FLOAT x, y;
    DWRITE_HIT_TEST_METRICS hit;
    if (FAILED(line->layout->HitTestTextPosition(i, last, &x, &y, &hit))) return 0;
    return x;
}
size_t tl_line_offset(const tl_line *line, double x) {
    if (!line->units || !isfinite(x)) return 0;
    BOOL trailing, inside;
    DWRITE_HIT_TEST_METRICS hit;
    if (FAILED(line->layout->HitTestPoint((float)x, 0, &trailing, &inside, &hit))) return 0;
    UINT32 i = hit.textPosition;
    if (trailing) i += hit.length;
    if (i >= line->units) return line->bytes[line->units];
    while (!line->stop[i]) i = trailing ? i+1 : i-1;
    return line->bytes[i];
}

size_t tl_line_break(const tl_line *line, size_t offset, double width) {
    if (!line || width < 0 || !isfinite(width)) return SIZE_MAX;
    const UINT32 start = unit(line, offset);
    if (line->bytes[start] != offset) return SIZE_MAX;
    if (start == line->units || !width) return tl_line_next(line, offset);
    // 折返し可能なクラスタの終端を優先し、収まらない単語は書記素で分ける。
    auto clusters = static_cast<DWRITE_CLUSTER_METRICS *>(calloc(line->units, sizeof(DWRITE_CLUSTER_METRICS)));
    if (!clusters) return SIZE_MAX;
    UINT32 n;
    if (FAILED(line->layout->GetClusterMetrics(clusters, line->units, &n))) {
        free(clusters);
        return SIZE_MAX;
    }
    UINT32 end = 0, fit = start, wrap = start;
    for (UINT32 i = 0; i < n; ++i) {
        end += clusters[i].length;
        if (end <= start) continue;
        width -= clusters[i].width;
        if (width < 0) break;
        if (!line->stop[end]) continue;
        fit = end;
        if (clusters[i].canWrapLineAfter) wrap = end;
    }
    free(clusters);
    if (fit < line->units && wrap > start) fit = wrap;
    return fit > start ? line->bytes[fit] : tl_line_next(line, offset);
}

static int by_left(const void *a, const void *b) {
    auto x = static_cast<const DWRITE_HIT_TEST_METRICS *>(a)->left;
    auto y = static_cast<const DWRITE_HIT_TEST_METRICS *>(b)->left;
    return (x > y) - (x < y);
}
size_t tl_line_selection(const tl_line *line, size_t start, size_t end,
                         tl_interval *out, size_t capacity) {
    if (!line || start > end || (capacity && !out)) return SIZE_MAX;
    UINT32 a = unit(line, start), b = unit(line, end);
    if (line->bytes[a] != start || line->bytes[b] != end) return SIZE_MAX;
    if (a == b) return 0;
    auto hits = static_cast<DWRITE_HIT_TEST_METRICS *>(calloc(b-a, sizeof(DWRITE_HIT_TEST_METRICS)));
    if (!hits) return SIZE_MAX;
    UINT32 n;
    if (FAILED(line->layout->HitTestTextRange(a, b-a, 0, 0, hits, b-a, &n))) {
        free(hits);
        return SIZE_MAX;
    }
    qsort(hits, n, sizeof(*hits), by_left);
    for (UINT32 i = 0; i < n && i < capacity; ++i)
        out[i] = {hits[i].left, hits[i].left + hits[i].width};
    free(hits);
    return n;
}
