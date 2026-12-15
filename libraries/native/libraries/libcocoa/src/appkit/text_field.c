#include "libcocoa/appkit/text_field.h"
#include "libcocoa/appkit/control.h"
#include "libcocoa/entry.h"
#include "libcocoa/windows.h"
#include "control_action.h"
#include "text_alignment.h"
#include "text_observer.h"
#include "text_range.h"

extern id const NSControlTextDidChangeNotification;
static char change_key;

static bool is_entry(libcocoa_ref field)
{
    id native = (id)field;
    BOOL (*kind)(id, SEL, Class) = (BOOL (*)(id, SEL, Class))objc_msgSend;
    SEL check = sel_registerName("isKindOfClass:");
    return kind(native, check, objc_getClass("NSTextField")) &&
        !kind(native, check, objc_getClass("NSSecureTextField")) &&
        !kind(native, check, objc_getClass("NSSearchField"));
}

libcocoa_ref libcocoa_entry_copy_text(libcocoa_ref field)
{
    if (!is_entry(field)) return NULL;
    id native = (id)field;
    id (*get)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    id editor = get(native, sel_registerName("currentEditor"));
    id text = editor ? get(editor, sel_registerName("string")) : NSControl_stringValue(native);
    return (libcocoa_ref)get(text, sel_registerName("copy"));
}

libcocoa_ref libcocoa_entry_copy_selected_text(libcocoa_ref field)
{
    if (!is_entry(field)) return NULL;
    id (*get)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    id editor = get((id)field, sel_registerName("currentEditor"));
    if (!editor) return libcocoa_retain((libcocoa_ref)CFSTR(""));
    libcocoa_text_range range = ((libcocoa_text_range (*)(id, SEL))objc_msgSend)(
        editor, sel_registerName("selectedRange"));
    if (!range.length) return libcocoa_retain((libcocoa_ref)CFSTR(""));
    CFStringRef text = (CFStringRef)get(editor, sel_registerName("string"));
    if (!text) return NULL;
    size_t length = (size_t)CFStringGetLength(text);
    if (range.location > length || range.length > length - range.location) return NULL;
    return (libcocoa_ref)CFStringCreateWithSubstring(NULL, text,
        CFRangeMake((CFIndex)range.location, (CFIndex)range.length));
}

bool libcocoa_entry_set_text(libcocoa_ref field, const char *text)
{
    if (!is_entry(field) || !text) return false;
    libcocoa_ref string = libcocoa_string_from_utf8(text);
    if (!string) return false;
    NSControl_setStringValue((id)field, (id)string);
    return true;
}

bool libcocoa_entry_set_change_callback(libcocoa_ref field, libcocoa_callback callback, void *context)
{
    return is_entry(field) &&
        libcocoa_text_set_observer(field, &change_key, NSControlTextDidChangeNotification, callback, context);
}

bool libcocoa_entry_set_submit_callback(libcocoa_ref field, libcocoa_callback callback, void *context)
{
    if (!is_entry(field) || !libcocoa_control_bind_action(field, callback, context)) return false;
    if (callback) {
        id cell = ((id (*)(id, SEL))objc_msgSend)((id)field, sel_registerName("cell"));
        ((void (*)(id, SEL, BOOL))objc_msgSend)(cell, sel_registerName("setSendsActionOnEndEditing:"), NO);
    }
    return true;
}

static bool end_entry_edit(id native)
{
    id (*get)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    if (!get(native, sel_registerName("currentEditor"))) return true;
    id window = get(native, sel_registerName("window"));
    return ((BOOL (*)(id, SEL, id))objc_msgSend)(window, sel_registerName("makeFirstResponder:"), nil);
}

bool libcocoa_entry_set_read_only(libcocoa_ref field, bool read_only)
{
    if (!is_entry(field) || (read_only && !end_entry_edit((id)field))) return false;
    id native = (id)field;
    void (*set_flag)(id, SEL, BOOL) = (void (*)(id, SEL, BOOL))objc_msgSend;
    set_flag(native, sel_registerName("setEditable:"), !read_only);
    set_flag(native, sel_registerName("setSelectable:"), YES);
    return true;
}

bool libcocoa_entry_set_alignment(libcocoa_ref field, libcocoa_entry_alignment alignment)
{
    if (!is_entry(field) || alignment < LIBCOCOA_ENTRY_ALIGN_LEFT || alignment > LIBCOCOA_ENTRY_ALIGN_NATURAL) {
        return false;
    }
    NSInteger native_alignment = text_alignment_to_native(alignment);
    id native = (id)field;
    NSInteger current = ((NSInteger (*)(id, SEL))objc_msgSend)(native, sel_registerName("alignment"));
    if (current == native_alignment) return true;
    if (!end_entry_edit(native)) return false;
    ((void (*)(id, SEL, NSInteger))objc_msgSend)(native, sel_registerName("setAlignment:"), native_alignment);
    return true;
}

bool libcocoa_entry_set_placeholder(libcocoa_ref field, const char *placeholder)
{
    SEL setter = sel_registerName("setPlaceholderString:");
    if (!is_entry(field) || !class_getInstanceMethod(objc_getClass("NSTextField"), setter)) return false;
    libcocoa_ref string = placeholder ? libcocoa_string_from_utf8(placeholder) : NULL;
    if (placeholder && !string) return false;
    ((void (*)(id, SEL, id))objc_msgSend)((id)field, setter, (id)string);
    return true;
}

bool libcocoa_entry_select_all(libcocoa_ref field)
{
    if (!is_entry(field)) return false;
    id native = (id)field;
    id (*get)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    BOOL (*flag)(id, SEL) = (BOOL (*)(id, SEL))objc_msgSend;
    libcocoa_ref window = (libcocoa_ref)get(native, sel_registerName("window"));
    if (!libcocoa_window_visible(window) || flag(native, sel_registerName("isHiddenOrHasHiddenAncestor")) ||
        !flag(native, sel_registerName("isEnabled")) || !flag(native, sel_registerName("isSelectable"))) {
        return false;
    }
    ((void (*)(id, SEL, id))objc_msgSend)(native, sel_registerName("selectText:"), nil);
    id editor = get(native, sel_registerName("currentEditor"));
    if (!editor) return false;
    typedef struct { NSUInteger location, length; } NativeRange;
    NativeRange selection = ((NativeRange (*)(id, SEL))objc_msgSend)(editor, sel_registerName("selectedRange"));
    id text = get(editor, sel_registerName("string"));
    NSUInteger length = ((NSUInteger (*)(id, SEL))objc_msgSend)(text, sel_registerName("length"));
    return selection.location == 0 && selection.length == length;
}

bool libcocoa_entry_select_range(libcocoa_ref field, libcocoa_text_range range)
{
    libcocoa_ref snapshot = libcocoa_entry_copy_text(field);
    bool valid = text_range_valid((CFStringRef)snapshot, range);
    libcocoa_release(snapshot);
    if (!valid) return false;

    id (*get)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    id editor = get((id)field, sel_registerName("currentEditor"));
    if (!editor) {
        if (!libcocoa_entry_select_all(field)) return false;
        editor = get((id)field, sel_registerName("currentEditor"));
        if (!text_range_valid((CFStringRef)get(editor, sel_registerName("string")), range)) return false;
    }
    ((void (*)(id, SEL, libcocoa_text_range))objc_msgSend)(editor, sel_registerName("setSelectedRange:"), range);
    return true;
}

bool libcocoa_entry_replace_selection(libcocoa_ref field, const char *replacement)
{
    if (!replacement || !is_entry(field)) return false;
    id (*get)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    id editor = get((id)field, sel_registerName("currentEditor"));
    if (!editor || !((BOOL (*)(id, SEL))objc_msgSend)(editor, sel_registerName("isEditable"))) return false;
    CFStringRef text = (CFStringRef)libcocoa_string_from_utf8(replacement);
    if (!text) return false;
    CFRange input = CFRangeMake(0, CFStringGetLength(text));
    if (CFStringFindCharacterFromSet(text, CFCharacterSetGetPredefined(kCFCharacterSetNewline), input, 0, NULL)) {
        return false;
    }
    libcocoa_text_range selection = ((libcocoa_text_range (*)(id, SEL))objc_msgSend)(
        editor, sel_registerName("selectedRange"));
    if (!text_range_valid((CFStringRef)get(editor, sel_registerName("string")), selection)) return false;
    ((void (*)(id, SEL, id, libcocoa_text_range))objc_msgSend)(editor,
        sel_registerName("insertText:replacementRange:"), (id)text, selection);
    return true;
}

static id createTextField(SEL selector, id value) {
    id cls = (id)objc_getClass("NSTextField");
    SEL responds = sel_registerName("respondsToSelector:");
    if (!((BOOL (*)(id, SEL, SEL))objc_msgSend)(cls, responds, selector)) {
        return nil;
    }
    return ((id (*)(id, SEL, id))objc_msgSend)(cls, selector, value);
}

id NSTextField_labelWithString(id value) {
    return createTextField(sel_registerName("labelWithString:"), value);
}

id NSTextField_textFieldWithString(id value) {
    return createTextField(sel_registerName("textFieldWithString:"), value);
}
