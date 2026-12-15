#include <textlayout/coretext.h>

#include <CoreText/CoreText.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>

enum { MAX_FONTS = 64 };

struct tl_engine {
    CTFontRef fonts[MAX_FONTS]; /* The first entry is the primary font. */
    uint32_t font_count;
    tl_metrics metrics;
    bool ligatures;
    CTParagraphStyleRef paragraph; /* Tab stops every four spaces. */
};

typedef struct {
    uint32_t font;
    size_t count;
    uint16_t *glyphs;
    tl_point *positions;
    uint32_t *offsets;
} line_run;

struct tl_line {
    CTLineRef line;
    CTTypesetterRef typesetter;
    CFStringRef string;
    char *text;
    size_t length;
    double width;
    line_run *runs;
    size_t run_count;
};

/* Turns off the OpenType features that join characters, which programming
 * fonts use besides ordinary ligatures. */
static CTFontRef without_ligatures(CTFontRef font)
{
    const char *const tags[] = {"liga", "clig", "calt", "dlig"};
    CFMutableArrayRef features = CFArrayCreateMutable(NULL, 0, &kCFTypeArrayCallBacks);
    const int off = 0;
    CFNumberRef zero = CFNumberCreate(NULL, kCFNumberIntType, &off);
    for (size_t i = 0; features && zero && i < sizeof(tags) / sizeof(tags[0]); ++i) {
        CFStringRef tag = CFStringCreateWithCString(NULL, tags[i], kCFStringEncodingASCII);
        const void *keys[] = {kCTFontOpenTypeFeatureTag, kCTFontOpenTypeFeatureValue};
        const void *values[] = {tag, zero};
        CFDictionaryRef feature = CFDictionaryCreate(NULL, keys, values, 2, &kCFTypeDictionaryKeyCallBacks,
                                                     &kCFTypeDictionaryValueCallBacks);
        if (feature) CFArrayAppendValue(features, feature);
        if (feature) CFRelease(feature);
        if (tag) CFRelease(tag);
    }
    const void *key = kCTFontFeatureSettingsAttribute, *value = features;
    CFDictionaryRef attributes = features ? CFDictionaryCreate(NULL, &key, &value, 1,
        &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks) : NULL;
    CTFontDescriptorRef descriptor = attributes ? CTFontDescriptorCreateWithAttributes(attributes) : NULL;
    CTFontRef plain = descriptor ? CTFontCreateCopyWithAttributes(font, 0, NULL, descriptor) : NULL;
    if (descriptor) CFRelease(descriptor);
    if (attributes) CFRelease(attributes);
    if (features) CFRelease(features);
    if (zero) CFRelease(zero);
    if (!plain) return font;
    CFRelease(font);
    return plain;
}

/* The family's regular face, or NULL when it is not installed. */
static CTFontRef family_font(const char *family, double size)
{
    CFStringRef name = CFStringCreateWithCString(NULL, family, kCFStringEncodingUTF8);
    if (!name) return NULL;
    const void *key = kCTFontFamilyNameAttribute, *value = name;
    CFDictionaryRef attributes = CFDictionaryCreate(NULL, &key, &value, 1, &kCFTypeDictionaryKeyCallBacks,
                                                    &kCFTypeDictionaryValueCallBacks);
    CTFontDescriptorRef wanted = attributes ? CTFontDescriptorCreateWithAttributes(attributes) : NULL;
    CFSetRef mandatory = CFSetCreate(NULL, &key, 1, &kCFTypeSetCallBacks);
    CTFontDescriptorRef found = wanted ? CTFontDescriptorCreateMatchingFontDescriptor(wanted, mandatory) : NULL;
    CTFontRef font = found ? CTFontCreateWithFontDescriptor(found, size, NULL) : NULL;
    if (found) CFRelease(found);
    if (mandatory) CFRelease(mandatory);
    if (wanted) CFRelease(wanted);
    if (attributes) CFRelease(attributes);
    CFRelease(name);
    return font;
}

tl_engine *tl_engine_create(const char *family, double size)
{
    return tl_engine_create_styled(&(tl_style){.family = family, .size = size});
}

tl_engine *tl_engine_create_styled(const tl_style *style)
{
    if (!style || !(style->size > 0)) return NULL;
    const double size = style->size;
    CTFontRef font = style->family && *style->family ? family_font(style->family, size) : NULL;
    if (!font) {
        font = CTFontCreateUIFontForLanguage(
            style->proportional ? kCTFontUIFontSystem : kCTFontUIFontUserFixedPitch, size, NULL);
    }
    if (!font) return NULL;
    if (!style->ligatures) font = without_ligatures(font);
    tl_engine *engine = calloc(1, sizeof(*engine));
    if (!engine) {
        CFRelease(font);
        return NULL;
    }
    engine->fonts[0] = font;
    engine->font_count = 1;
    engine->ligatures = style->ligatures;
    engine->metrics = (tl_metrics){size, CTFontGetAscent(font), CTFontGetDescent(font),
                                   ceil(size * (style->line_height > 0 ? style->line_height : 1.6))};
    const UniChar space = ' ';
    CGGlyph glyph = 0;
    CTFontGetGlyphsForCharacters(font, &space, &glyph, 1);
    const CGFloat interval = 4 * CTFontGetAdvancesForGlyphs(font, kCTFontOrientationHorizontal, &glyph, NULL, 1);
    CFArrayRef stops = CFArrayCreate(NULL, NULL, 0, &kCFTypeArrayCallBacks);
    const CTParagraphStyleSetting settings[] = {
        {kCTParagraphStyleSpecifierTabStops, sizeof(stops), &stops},
        {kCTParagraphStyleSpecifierDefaultTabInterval, sizeof(interval), &interval},
    };
    engine->paragraph = CTParagraphStyleCreate(settings, 2);
    if (stops) CFRelease(stops);
    if (!engine->paragraph) {
        tl_engine_destroy(engine);
        return NULL;
    }
    return engine;
}

void tl_engine_destroy(tl_engine *engine)
{
    if (!engine) return;
    for (uint32_t i = 0; i < engine->font_count; ++i) CFRelease(engine->fonts[i]);
    if (engine->paragraph) CFRelease(engine->paragraph);
    free(engine);
}

tl_metrics tl_engine_metrics(const tl_engine *engine) { return engine->metrics; }

const void *tl_coretext_font(const tl_engine *engine, uint32_t font)
{
    return engine && font < engine->font_count ? engine->fonts[font] : NULL;
}

static uint32_t font_identifier(tl_engine *engine, CTFontRef font)
{
    for (uint32_t i = 0; i < engine->font_count; ++i) {
        if (CFEqual(engine->fonts[i], font)) return i;
    }
    if (engine->font_count == MAX_FONTS) return 0;
    engine->fonts[engine->font_count] = (CTFontRef)CFRetain(font);
    return engine->font_count++;
}

/* The byte offset for every UTF-16 index of the line. */
static uint32_t *byte_offsets(const tl_line *line)
{
    uint32_t *map = malloc(((size_t)CFStringGetLength(line->string) + 1) * sizeof(*map));
    if (!map) return NULL;
    size_t unit = 0;
    for (size_t i = 0; i < line->length; ++i) {
        const unsigned char byte = (unsigned char)line->text[i];
        if ((byte & 0xc0) == 0x80) continue;
        map[unit++] = (uint32_t)i;
        if (byte >= 0xf0) map[unit++] = (uint32_t)i;
    }
    map[unit] = (uint32_t)line->length;
    return map;
}

static bool copy_runs(tl_engine *engine, tl_line *line, const uint32_t *map)
{
    CFArrayRef runs = CTLineGetGlyphRuns(line->line);
    const size_t count = (size_t)CFArrayGetCount(runs);
    if (!count) return true;
    line->runs = calloc(count, sizeof(*line->runs));
    if (!line->runs) return false;
    line->run_count = count;
    for (size_t i = 0; i < count; ++i) {
        CTRunRef run = CFArrayGetValueAtIndex(runs, (CFIndex)i);
        line_run *out = &line->runs[i];
        out->count = (size_t)CTRunGetGlyphCount(run);
        out->font = font_identifier(engine, CFDictionaryGetValue(CTRunGetAttributes(run), kCTFontAttributeName));
        if (!out->count) continue;
        out->glyphs = malloc(out->count * sizeof(*out->glyphs));
        out->positions = malloc(out->count * sizeof(*out->positions));
        out->offsets = malloc(out->count * sizeof(*out->offsets));
        CGPoint *points = malloc(out->count * sizeof(*points));
        CFIndex *indices = malloc(out->count * sizeof(*indices));
        if (!out->glyphs || !out->positions || !out->offsets || !points || !indices) {
            free(points);
            free(indices);
            return false;
        }
        CTRunGetStringIndices(run, CFRangeMake(0, 0), indices);
        for (size_t g = 0; g < out->count; ++g) out->offsets[g] = map[indices[g]];
        free(indices);
        CTRunGetGlyphs(run, CFRangeMake(0, 0), out->glyphs);
        CTRunGetPositions(run, CFRangeMake(0, 0), points);
        for (size_t g = 0; g < out->count; ++g) {
            out->positions[g] = (tl_point){(float)points[g].x, (float)-points[g].y};
        }
        free(points);
    }
    return true;
}

tl_line *tl_line_create(tl_engine *engine, const char *text, size_t length)
{
    if (!engine || length >= UINT32_MAX || (length && !text)) return NULL;
    tl_line *line = calloc(1, sizeof(*line));
    if (!line) return NULL;
    line->length = length;
    line->text = malloc(length + 1);
    if (!line->text) goto fail;
    for (size_t i = 0; i < length; ++i) line->text[i] = text[i];
    line->text[length] = '\0';
    line->string = CFStringCreateWithBytes(NULL, (const UInt8 *)line->text, (CFIndex)length,
                                           kCFStringEncodingUTF8, false);
    if (!line->string) goto fail;

    const int level = engine->ligatures ? 1 : 0;
    CFNumberRef ligatures = CFNumberCreate(NULL, kCFNumberIntType, &level);
    const void *keys[] = {kCTFontAttributeName, kCTLigatureAttributeName, kCTParagraphStyleAttributeName};
    const void *values[] = {engine->fonts[0], ligatures, engine->paragraph};
    CFDictionaryRef attributes = CFDictionaryCreate(NULL, keys, values, 3, &kCFTypeDictionaryKeyCallBacks,
                                                    &kCFTypeDictionaryValueCallBacks);
    CFAttributedStringRef attributed = CFAttributedStringCreate(NULL, line->string, attributes);
    if (attributed) line->typesetter = CTTypesetterCreateWithAttributedString(attributed);
    if (line->typesetter) line->line = CTTypesetterCreateLine(line->typesetter, CFRangeMake(0, 0));
    if (attributed) CFRelease(attributed);
    if (attributes) CFRelease(attributes);
    if (ligatures) CFRelease(ligatures);
    uint32_t *map = line->line ? byte_offsets(line) : NULL;
    const bool copied = map && copy_runs(engine, line, map);
    free(map);
    if (!copied) goto fail;
    line->width = CTLineGetTypographicBounds(line->line, NULL, NULL, NULL);
    return line;

fail:
    tl_line_destroy(line);
    return NULL;
}

void tl_line_destroy(tl_line *line)
{
    if (!line) return;
    for (size_t i = 0; i < line->run_count; ++i) {
        free(line->runs[i].glyphs);
        free(line->runs[i].positions);
        free(line->runs[i].offsets);
    }
    free(line->runs);
    if (line->line) CFRelease(line->line);
    if (line->typesetter) CFRelease(line->typesetter);
    if (line->string) CFRelease(line->string);
    free(line->text);
    free(line);
}

double tl_line_width(const tl_line *line) { return line->width; }
size_t tl_line_run_count(const tl_line *line) { return line->run_count; }

bool tl_line_run(const tl_line *line, size_t index, tl_run *out)
{
    if (!line || !out || index >= line->run_count) return false;
    const line_run *run = &line->runs[index];
    *out = (tl_run){run->font, run->count, run->glyphs, run->positions, run->offsets};
    return true;
}

/* CoreText indexes UTF-16 code units. */
static CFIndex units_before(const tl_line *line, size_t offset)
{
    CFIndex units = 0;
    for (size_t i = 0; i < offset && i < line->length; ++i) {
        const unsigned char byte = (unsigned char)line->text[i];
        if ((byte & 0xc0) != 0x80) units += byte >= 0xf0 ? 2 : 1;
    }
    return units;
}

static size_t bytes_before(const tl_line *line, CFIndex units)
{
    size_t i = 0;
    CFIndex seen = 0;
    while (i < line->length && seen < units) {
        seen += (unsigned char)line->text[i] >= 0xf0 ? 2 : 1;
        do ++i; while (i < line->length && ((unsigned char)line->text[i] & 0xc0) == 0x80);
    }
    return i;
}

double tl_line_x(const tl_line *line, size_t offset)
{
    return CTLineGetOffsetForStringIndex(line->line, units_before(line, offset), NULL);
}

size_t tl_line_offset(const tl_line *line, double x)
{
    const CFIndex length = CFStringGetLength(line->string);
    CFIndex index = CTLineGetStringIndexForPosition(line->line, CGPointMake(x, 0));
    if (index == kCFNotFound || index < 0) return 0;
    if (index >= length) return line->length;
    return bytes_before(line, CFStringGetRangeOfComposedCharactersAtIndex(line->string, index).location);
}

size_t tl_line_previous(const tl_line *line, size_t offset)
{
    const CFIndex index = units_before(line, offset);
    if (index <= 0) return 0;
    return bytes_before(line, CFStringGetRangeOfComposedCharactersAtIndex(line->string, index - 1).location);
}

size_t tl_line_next(const tl_line *line, size_t offset)
{
    const CFIndex index = units_before(line, offset);
    if (index >= CFStringGetLength(line->string)) return line->length;
    const CFRange range = CFStringGetRangeOfComposedCharactersAtIndex(line->string, index);
    return bytes_before(line, range.location + range.length);
}

static bool byte_boundary(const tl_line *line, size_t i)
{
    return i == line->length || (i < line->length && (line->text[i] & 0xc0) != 0x80);
}

size_t tl_line_break(const tl_line *line, size_t offset, double width)
{
    if (!line || !byte_boundary(line, offset) || !isfinite(width) || width < 0) return SIZE_MAX;
    if (offset == line->length) return offset;
    const CFIndex start = units_before(line, offset);
    const CFIndex count = CTTypesetterSuggestLineBreak(line->typesetter, start, width);
    if (count <= 0) return tl_line_next(line, offset);
    const CFRange last = CFStringGetRangeOfComposedCharactersAtIndex(line->string, start + count - 1);
    return bytes_before(line, last.location + last.length);
}

size_t tl_line_selection(const tl_line *line, size_t start, size_t end,
                         tl_interval *out, size_t capacity)
{
    if (!line || (capacity && !out) || start > end ||
        !byte_boundary(line, start) || !byte_boundary(line, end)) return SIZE_MAX;
    if (start == end) return 0;
    const CFIndex a = units_before(line, start), b = units_before(line, end);
    CFArrayRef runs = CTLineGetGlyphRuns(line->line);
    size_t count = 0;
    for (CFIndex i = 0; i < CFArrayGetCount(runs); ++i) {
        CTRunRef run = CFArrayGetValueAtIndex(runs, i);
        const CFRange range = CTRunGetStringRange(run);
        const CFIndex first = range.location, last = first + range.length;
        if (last <= a || first >= b || !CTRunGetGlyphCount(run)) continue;
        /* 双方向境界にはキャレットが二つある。端点は選択側のランから取る。 */
        CGPoint origin;
        CTRunGetPositions(run, CFRangeMake(0, 1), &origin);
        const double right = origin.x + CTRunGetTypographicBounds(run, CFRangeMake(0, 0), NULL, NULL, NULL);
        const bool rtl = (CTRunGetStatus(run) & kCTRunStatusRightToLeft) != 0;
        const double x = a <= first ? (rtl ? right : origin.x) :
            CTLineGetOffsetForStringIndex(line->line, a, NULL);
        const double y = b >= last ? (rtl ? origin.x : right) :
            CTLineGetOffsetForStringIndex(line->line, b, NULL);
        if (count < capacity) out[count] = (tl_interval){fmin(x, y), fmax(x, y)};
        ++count;
    }
    return count;
}

static int by_name(const void *left, const void *right)
{
    return strcasecmp(*(char *const *)left, *(char *const *)right);
}

char **tl_families(bool fixed_pitch, size_t *count)
{
    *count = 0;
    CFArrayRef names = CTFontManagerCopyAvailableFontFamilyNames();
    if (!names) return NULL;
    const size_t total = (size_t)CFArrayGetCount(names);
    char **families = calloc(total ? total : 1, sizeof(*families));
    for (size_t i = 0; families && i < total; ++i) {
        char name[256];
        /* Names starting with a dot are the system's private fonts. */
        if (!CFStringGetCString(CFArrayGetValueAtIndex(names, (CFIndex)i), name, sizeof(name),
                                kCFStringEncodingUTF8) || name[0] == '.') continue;
        CTFontRef font = family_font(name, 12);
        if (!font) continue;
        const bool fixed = (CTFontGetSymbolicTraits(font) & kCTFontTraitMonoSpace) != 0;
        CFRelease(font);
        if (fixed != fixed_pitch) continue;
        char *copy = strdup(name);
        if (copy) families[(*count)++] = copy;
    }
    CFRelease(names);
    if (families) qsort(families, *count, sizeof(*families), by_name);
    return families;
}

void tl_families_free(char **families, size_t count)
{
    for (size_t i = 0; families && i < count; ++i) free(families[i]);
    free(families);
}
