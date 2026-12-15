#include "libcocoa/text_editor.h"
#include "text_alignment.h"
#include "text_font.h"
#include "text_range.h"
#include "color_internal.h"
#include "libcocoa/common/types.h"
#include "libcocoa/interface.h"
#include "libcocoa/appkit/menu.h"

#include <float.h>
#include <math.h>

static const NSUInteger utf8_encoding = 4; /* NSUTF8StringEncoding */

static bool is_kind_of(libcocoa_ref object, const char *class_name)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)((id)object,
        sel_registerName("isKindOfClass:"), objc_getClass(class_name));
}

static bool is_text_view(libcocoa_ref editor)
{
    return is_kind_of(editor, "NSTextView");
}

static bool set_text_view_flag(libcocoa_ref editor, SEL setter, bool enabled)
{
    if (!is_text_view(editor) || !class_getInstanceMethod(object_getClass((id)editor), setter)) {
        return false;
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)editor, setter, enabled);
    return true;
}

static bool is_file_url(libcocoa_ref url)
{
    return is_kind_of(url, "NSURL") && libcocoa_url_is_file(url);
}

static CFStringRef editor_string(libcocoa_ref editor)
{
    return (CFStringRef)((id (*)(id, SEL))objc_msgSend)((id)editor, sel_registerName("string"));
}

static bool is_editable(libcocoa_ref editor)
{
    return ((BOOL (*)(id, SEL))objc_msgSend)((id)editor, sel_registerName("isEditable"));
}

static void insert_text(libcocoa_ref editor, id text, libcocoa_text_range range)
{
    ((void (*)(id, SEL, id, libcocoa_text_range))objc_msgSend)(
        (id)editor, sel_registerName("insertText:replacementRange:"), text, range);
}

libcocoa_ref libcocoa_text_editor_create(libcocoa_ref *editor)
{
    if (editor) {
        *editor = NULL;
    }
    Class cls = objc_getClass("NSTextView");
    if (!class_getClassMethod(cls, sel_registerName("scrollableTextView"))) {
        return NULL;
    }
    libcocoa_ref view = NULL;
    libcocoa_ref scroll = libcocoa_text_log(NULL, 13, 8, &view);
    if (!scroll || !view) {
        libcocoa_release(scroll);
        return NULL;
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)view, sel_registerName("setEditable:"), YES);
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)view, sel_registerName("setAllowsUndo:"), YES);
    if (editor) {
        *editor = view;
    }
    return scroll;
}

static bool perform_history_action(libcocoa_ref editor, bool redo)
{
    if (!is_text_view(editor)) {
        return false;
    }
    id manager = ((id (*)(id, SEL))objc_msgSend)((id)editor, sel_registerName("undoManager"));
    BOOL (*get_flag)(id, SEL) = (BOOL (*)(id, SEL))objc_msgSend;
    if (!get_flag(manager, sel_registerName(redo ? "canRedo" : "canUndo")) ||
        get_flag(manager, sel_registerName("isUndoing")) || get_flag(manager, sel_registerName("isRedoing"))) {
        return false;
    }
    if (!redo && ((NSInteger (*)(id, SEL))objc_msgSend)(manager, sel_registerName("groupingLevel")) > 1) {
        return false;
    }
    ((void (*)(id, SEL))objc_msgSend)(manager, sel_registerName(redo ? "redo" : "undo"));
    return true;
}

bool libcocoa_text_editor_undo(libcocoa_ref editor)
{
    return perform_history_action(editor, false);
}

bool libcocoa_text_editor_redo(libcocoa_ref editor)
{
    return perform_history_action(editor, true);
}

bool libcocoa_text_editor_show_find_bar(libcocoa_ref editor)
{
    SEL use_bar = sel_registerName("setUsesFindBar:");
    SEL find = sel_registerName("performTextFinderAction:");
    Class cls = objc_getClass("NSTextView");
    if (!is_text_view(editor) || !class_getInstanceMethod(cls, use_bar) ||
        !class_getInstanceMethod(cls, find)) {
        return false;
    }
    id (*get_object)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    id scroll = get_object((id)editor, sel_registerName("enclosingScrollView"));
    if (!scroll || !get_object(scroll, sel_registerName("window"))) {
        return false;
    }

    id empty = (id)CFSTR("");
    id sender = NSMenuItem_initWithTitle(NSMenuItem_alloc(), empty, find, empty);
    if (!sender) {
        return false;
    }
    const NSInteger show_find_interface = 1; /* NSTextFinderActionShowFindInterface */
    ((void (*)(id, SEL, NSInteger))objc_msgSend)(
        sender, sel_registerName("setTag:"), show_find_interface);
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)editor, use_bar, YES);
    ((void (*)(id, SEL, id))objc_msgSend)((id)editor, find, sender);
    libcocoa_release((libcocoa_ref)sender);
    return true;
}

bool libcocoa_text_editor_selection(libcocoa_ref editor, libcocoa_text_range *selection)
{
    if (!selection || !is_text_view(editor)) {
        return false;
    }
    libcocoa_text_range range = ((libcocoa_text_range (*)(id, SEL))objc_msgSend)(
        (id)editor, sel_registerName("selectedRange"));
    if (range.location == LIBCOCOA_TEXT_NOT_FOUND) {
        return false;
    }
    *selection = range;
    return true;
}

bool libcocoa_text_editor_select(libcocoa_ref editor, libcocoa_text_range selection)
{
    if (!is_text_view(editor) || !text_range_valid(editor_string(editor), selection)) {
        return false;
    }
    ((void (*)(id, SEL, libcocoa_text_range))objc_msgSend)(
        (id)editor, sel_registerName("setSelectedRange:"), selection);
    return true;
}

bool libcocoa_text_editor_replace_selection(libcocoa_ref editor, const char *replacement)
{
    libcocoa_text_range selection;
    if (!replacement || !libcocoa_text_editor_selection(editor, &selection) ||
        !text_range_valid(editor_string(editor), selection) || !is_editable(editor)) {
        return false;
    }
    libcocoa_ref text = libcocoa_string_from_utf8(replacement);
    if (!text) {
        return false;
    }
    insert_text(editor, (id)text, selection);
    return true;
}

bool libcocoa_text_editor_import_utf8_file(libcocoa_ref editor, libcocoa_ref file_url)
{
    if (!is_text_view(editor) || !is_editable(editor) || !is_file_url(file_url)) {
        return false;
    }
    id text = ((id (*)(Class, SEL))objc_msgSend)(objc_getClass("NSString"), sel_registerName("alloc"));
    text = ((id (*)(id, SEL, id, NSUInteger, id *))objc_msgSend)(text,
        sel_registerName("initWithContentsOfURL:encoding:error:"), (id)file_url, utf8_encoding, NULL);
    if (!text) {
        return false;
    }
    insert_text(editor, text, (libcocoa_text_range){0, (size_t)CFStringGetLength(editor_string(editor))});
    libcocoa_release((libcocoa_ref)text);
    return true;
}

bool libcocoa_text_editor_save_utf8_file(libcocoa_ref editor, libcocoa_ref file_url)
{
    return is_text_view(editor) && is_file_url(file_url) &&
        ((BOOL (*)(id, SEL, id, BOOL, NSUInteger, id *))objc_msgSend)((id)editor_string(editor),
            sel_registerName("writeToURL:atomically:encoding:error:"), (id)file_url, YES, utf8_encoding, NULL);
}

bool libcocoa_text_editor_set_line_wrap(libcocoa_ref editor, bool wrap)
{
    if (!is_text_view(editor)) {
        return false;
    }
    id view = (id)editor;
    id (*get_object)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    id scroll = get_object(view, sel_registerName("enclosingScrollView"));
    id container = get_object(view, sel_registerName("textContainer"));
    SEL set_size = sel_registerName("setSize:");
    if (!scroll || !container || !class_getInstanceMethod(object_getClass(container), set_size)) {
        return false;
    }

    void (*set_flag)(id, SEL, BOOL) = (void (*)(id, SEL, BOOL))objc_msgSend;
    void (*set_dimensions)(id, SEL, CGSize) = (void (*)(id, SEL, CGSize))objc_msgSend;
    CGSize (*get_dimensions)(id, SEL) = (CGSize (*)(id, SEL))objc_msgSend;
    if (wrap) {
        set_flag(view, sel_registerName("setHorizontallyResizable:"), NO);
        set_flag(scroll, sel_registerName("setHasHorizontalScroller:"), NO);
        set_flag(container, sel_registerName("setWidthTracksTextView:"), YES);
        CGSize viewport = get_dimensions(scroll, sel_registerName("contentSize"));
        if (viewport.width > 0) {
            SEL frame = sel_registerName("frame");
#if defined(__x86_64__)
            CGRect current = ((CGRect (*)(id, SEL))objc_msgSend_stret)(view, frame);
#else
            CGRect current = ((CGRect (*)(id, SEL))objc_msgSend)(view, frame);
#endif
            set_dimensions(view, sel_registerName("setFrameSize:"), CGSizeMake(viewport.width, current.size.height));
        }
    } else {
        set_flag(container, sel_registerName("setWidthTracksTextView:"), NO);
        CGSize extent = get_dimensions(container, sel_registerName("size"));
        set_dimensions(container, set_size, CGSizeMake(FLT_MAX, extent.height));
        CGSize maximum = get_dimensions(view, sel_registerName("maxSize"));
        set_dimensions(view, sel_registerName("setMaxSize:"), CGSizeMake(FLT_MAX, maximum.height));
        set_flag(view, sel_registerName("setHorizontallyResizable:"), YES);
        set_flag(scroll, sel_registerName("setHasHorizontalScroller:"), YES);
    }
    return true;
}

bool libcocoa_text_editor_set_editable(libcocoa_ref editor, bool editable)
{
    if (!is_text_view(editor)) {
        return false;
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)editor, sel_registerName("setEditable:"), editable);
    return true;
}

bool libcocoa_text_editor_editable(libcocoa_ref editor)
{
    return is_text_view(editor) && is_editable(editor);
}

bool libcocoa_text_editor_set_spell_checking(libcocoa_ref editor, bool enabled)
{
    return set_text_view_flag(editor, sel_registerName("setContinuousSpellCheckingEnabled:"), enabled);
}

bool libcocoa_text_editor_set_spelling_correction(libcocoa_ref editor, bool enabled)
{
    if (!is_text_view(editor)) {
        return false;
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)((id)editor,
        sel_registerName("setAutomaticSpellingCorrectionEnabled:"), enabled);
    return true;
}

bool libcocoa_text_editor_set_smart_punctuation(libcocoa_ref editor, bool quotes, bool dashes)
{
    if (!is_text_view(editor)) {
        return false;
    }
    void (*set_flag)(id, SEL, BOOL) = (void (*)(id, SEL, BOOL))objc_msgSend;
    set_flag((id)editor, sel_registerName("setAutomaticQuoteSubstitutionEnabled:"), quotes);
    set_flag((id)editor, sel_registerName("setAutomaticDashSubstitutionEnabled:"), dashes);
    return true;
}

bool libcocoa_text_editor_set_text_inset(libcocoa_ref editor, double horizontal, double vertical)
{
    if (!is_text_view(editor) || !isfinite(horizontal) || !isfinite(vertical) ||
        horizontal < 0 || vertical < 0) {
        return false;
    }
    ((void (*)(id, SEL, CGSize))objc_msgSend)((id)editor,
        sel_registerName("setTextContainerInset:"), CGSizeMake(horizontal, vertical));
    return true;
}

static id editor_font(libcocoa_ref editor)
{
    return is_text_view(editor)
        ? ((id (*)(id, SEL))objc_msgSend)((id)editor, sel_registerName("font")) : nil;
}

double libcocoa_text_editor_font_size(libcocoa_ref editor)
{
    id font = editor_font(editor);
    return font ? text_font_point_size(font) : NAN;
}

bool libcocoa_text_editor_set_font_size(libcocoa_ref editor, double points)
{
    id font = editor_font(editor);
    id resized = text_font_at_size(font, points);
    if (!resized) {
        return false;
    }
    if (resized != font) {
        ((void (*)(id, SEL, id))objc_msgSend)((id)editor, sel_registerName("setFont:"), resized);
    }
    return true;
}

bool libcocoa_text_editor_set_font_name(libcocoa_ref editor, const char *name)
{
    id current = editor_font(editor);
    if (!current) {
        return false;
    }

    Class font_class = objc_getClass("NSFont");
    CGFloat points = text_font_point_size(current);
    id font;
    if (name) {
        libcocoa_ref native_name = libcocoa_string_from_utf8(name);
        if (!native_name) {
            return false;
        }
        font = ((id (*)(Class, SEL, id, CGFloat))objc_msgSend)(
            font_class, sel_registerName("fontWithName:size:"), (id)native_name, points);
    } else {
        font = ((id (*)(Class, SEL, CGFloat))objc_msgSend)(
            font_class, sel_registerName("userFixedPitchFontOfSize:"), points);
    }
    if (!font || text_font_point_size(font) != points) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)editor, sel_registerName("setFont:"), font);
    return true;
}

bool libcocoa_text_editor_set_foreground_color(libcocoa_ref editor, const libcocoa_rgba *color)
{
    if (!is_text_view(editor) || ((BOOL (*)(id, SEL))objc_msgSend)(
        (id)editor, sel_registerName("isRichText"))) {
        return false;
    }
    id native = color ? libcocoa_color_make_srgb(*color) :
        ((id (*)(Class, SEL))objc_msgSend)(objc_getClass("NSColor"), sel_registerName("textColor"));
    if (!native) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)editor, sel_registerName("setTextColor:"), native);
    return true;
}

libcocoa_ref libcocoa_text_editor_copy_text(libcocoa_ref editor)
{
    if (!is_text_view(editor)) {
        return NULL;
    }
    return (libcocoa_ref)((id (*)(id, SEL))objc_msgSend)((id)editor_string(editor), sel_registerName("copy"));
}

bool libcocoa_text_editor_set_grammar_checking(libcocoa_ref editor, bool enabled)
{
    return set_text_view_flag(editor, sel_registerName("setGrammarCheckingEnabled:"), enabled);
}

bool libcocoa_text_editor_set_text_replacement(libcocoa_ref editor, bool enabled)
{
    return set_text_view_flag(editor, sel_registerName("setAutomaticTextReplacementEnabled:"), enabled);
}

bool libcocoa_text_editor_set_smart_spacing(libcocoa_ref editor, bool enabled)
{
    return set_text_view_flag(editor, sel_registerName("setSmartInsertDeleteEnabled:"), enabled);
}

bool libcocoa_text_editor_set_automatic_completion(libcocoa_ref editor, bool enabled)
{
    return set_text_view_flag(editor, sel_registerName("setAutomaticTextCompletionEnabled:"), enabled);
}

bool libcocoa_text_editor_set_caret_color(libcocoa_ref editor, const libcocoa_rgba *color)
{
    if (!is_text_view(editor)) {
        return false;
    }
    id native = color ? libcocoa_color_make_srgb(*color) :
        ((id (*)(Class, SEL))objc_msgSend)(objc_getClass("NSColor"), sel_registerName("textColor"));
    if (!native) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)editor, sel_registerName("setInsertionPointColor:"), native);
    return true;
}

bool libcocoa_text_editor_set_background_color(libcocoa_ref editor, const libcocoa_rgba *color)
{
    if (!is_text_view(editor)) {
        return false;
    }
    id native = color ? libcocoa_color_make_srgb(*color) :
        ((id (*)(Class, SEL))objc_msgSend)(objc_getClass("NSColor"), sel_registerName("textBackgroundColor"));
    if (!native) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)((id)editor, sel_registerName("setBackgroundColor:"), native);
    return true;
}

bool libcocoa_text_editor_set_alignment(libcocoa_ref editor, libcocoa_text_editor_alignment alignment)
{
    if (!is_text_view(editor) || alignment < LIBCOCOA_TEXT_EDITOR_ALIGN_LEFT ||
        alignment > LIBCOCOA_TEXT_EDITOR_ALIGN_NATURAL ||
        ((BOOL (*)(id, SEL))objc_msgSend)((id)editor, sel_registerName("isRichText"))) {
        return false;
    }
    ((void (*)(id, SEL, NSInteger))objc_msgSend)((id)editor, sel_registerName("setAlignment:"),
        text_alignment_to_native(alignment));
    return true;
}

bool libcocoa_text_editor_reveal_range(libcocoa_ref editor, libcocoa_text_range range)
{
    if (!is_text_view(editor) || !text_range_valid(editor_string(editor), range) ||
        !((id (*)(id, SEL))objc_msgSend)((id)editor, sel_registerName("enclosingScrollView"))) {
        return false;
    }
    ((void (*)(id, SEL, libcocoa_text_range))objc_msgSend)(
        (id)editor, sel_registerName("scrollRangeToVisible:"), range);
    return true;
}

libcocoa_ref libcocoa_text_editor_copy_selected_text(libcocoa_ref editor)
{
    libcocoa_text_range selection;
    if (!libcocoa_text_editor_selection(editor, &selection)) {
        return NULL;
    }
    CFStringRef text = editor_string(editor);
    size_t length = (size_t)CFStringGetLength(text);
    if (selection.location > length || selection.length > length - selection.location) {
        return NULL;
    }
    return (libcocoa_ref)CFStringCreateWithSubstring(kCFAllocatorDefault, text,
        CFRangeMake((CFIndex)selection.location, (CFIndex)selection.length));
}

bool libcocoa_text_editor_set_incremental_search(libcocoa_ref editor, bool enabled)
{
    return set_text_view_flag(editor, sel_registerName("setIncrementalSearchingEnabled:"), enabled);
}
