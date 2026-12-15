#include <libcocoa/libcocoa.h>
#include <libcocoa/interface.h>
#include <libcocoa/text_editor.h>

#include <TargetConditionals.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    CHECK(!libcocoa_text_editor_undo(NULL));
    CHECK(!libcocoa_text_editor_redo(libcocoa_string_from_utf8("Not an editor")));
    libcocoa_ref editor = NULL;
    libcocoa_ref temporary = libcocoa_pool_create();
    libcocoa_ref scroll = libcocoa_text_editor_create(&editor);
    libcocoa_pool_drain(temporary);
    CHECK(scroll && editor);
    BOOL (*flag)(id, SEL) = (BOOL (*)(id, SEL))objc_msgSend;
    CHECK(flag((id)editor, sel_registerName("isEditable")));
    CHECK(flag((id)editor, sel_registerName("allowsUndo")));
    CHECK(!flag((id)editor, sel_registerName("isRichText")));
    CHECK(!libcocoa_text_editor_undo(editor));
    CHECK(!libcocoa_text_editor_redo(editor));
    CHECK(!libcocoa_text_editor_show_find_bar(NULL));
    CHECK(!libcocoa_text_editor_show_find_bar(libcocoa_string_from_utf8("Not an editor")));
    CHECK(!libcocoa_text_editor_show_find_bar(editor));
    libcocoa_text_log_write(editor, "A😀e\u0301日", false);
    CHECK(libcocoa_text_editor_select(editor, (libcocoa_text_range){1, 4}));
    CHECK(!libcocoa_text_editor_select(editor, (libcocoa_text_range){2, 0}));
    CHECK(!libcocoa_text_editor_select(editor, (libcocoa_text_range){3, 1}));
    CHECK(!libcocoa_text_editor_select(editor, (libcocoa_text_range){1, SIZE_MAX}));
    libcocoa_text_range selection;
    CHECK(libcocoa_text_editor_selection(editor, &selection));
    CHECK(selection.location == 1 && selection.length == 4);
    CHECK(libcocoa_text_editor_select(editor, (libcocoa_text_range){6, 0}));
    CHECK(libcocoa_text_editor_selection(editor, &selection) && selection.location == 6 && selection.length == 0);
    CHECK(libcocoa_text_editor_select(editor, (libcocoa_text_range){1, 2}));
    CHECK(!libcocoa_text_editor_replace_selection(editor, "\xff"));
    CHECK(libcocoa_text_editor_replace_selection(editor, ""));
    libcocoa_ref text = (libcocoa_ref)((id (*)(id, SEL))objc_msgSend)((id)editor, sel_registerName("string"));
    CHECK(libcocoa_string_equal(text, libcocoa_string_from_utf8("Ae\u0301日")));
    CHECK(!libcocoa_text_editor_set_line_wrap(NULL, false));
    CHECK(libcocoa_text_editor_set_line_wrap(editor, false));
    CHECK(flag((id)editor, sel_registerName("isHorizontallyResizable")));
    CHECK(flag((id)scroll, sel_registerName("hasHorizontalScroller")));
    CHECK(libcocoa_text_editor_set_line_wrap(editor, true));
    CHECK(!flag((id)editor, sel_registerName("isHorizontallyResizable")));
    CHECK(!flag((id)scroll, sel_registerName("hasHorizontalScroller")));
    CHECK(libcocoa_text_editor_editable(editor));
    CHECK(!libcocoa_text_editor_set_editable(NULL, false));
    CHECK(libcocoa_text_editor_set_editable(editor, false));
    CHECK(!libcocoa_text_editor_editable(editor));
    CHECK(!libcocoa_text_editor_replace_selection(editor, "Blocked"));
    CHECK(libcocoa_text_editor_select(editor, (libcocoa_text_range){0, 1}));
    CHECK(libcocoa_text_editor_set_editable(editor, true));
    CHECK(libcocoa_text_editor_replace_selection(editor, "a"));
    CHECK(isnan(libcocoa_text_editor_font_size(NULL)));
    CHECK(libcocoa_text_editor_set_font_size(editor, 19.5));
    CHECK(!libcocoa_text_editor_set_font_size(editor, INFINITY));
    CHECK(!libcocoa_text_editor_set_font_size(editor, 0));
    CHECK(libcocoa_text_editor_font_size(editor) == 19.5);
    CHECK(!libcocoa_text_editor_set_spell_checking(NULL, true));
    CHECK(libcocoa_text_editor_set_spell_checking(editor, true));
    CHECK(flag((id)editor, sel_registerName("isContinuousSpellCheckingEnabled")));
    CHECK(libcocoa_text_editor_set_spell_checking(editor, false));
    CHECK(!flag((id)editor, sel_registerName("isContinuousSpellCheckingEnabled")));
    CHECK(!libcocoa_text_editor_set_spelling_correction(NULL, true));
    CHECK(libcocoa_text_editor_set_spelling_correction(editor, true));
    CHECK(flag((id)editor, sel_registerName("isAutomaticSpellingCorrectionEnabled")));
    CHECK(libcocoa_text_editor_set_spelling_correction(editor, false));
    CHECK(!flag((id)editor, sel_registerName("isAutomaticSpellingCorrectionEnabled")));
    CHECK(!libcocoa_text_editor_set_smart_punctuation(NULL, true, true));
    CHECK(libcocoa_text_editor_set_smart_punctuation(editor, true, false));
    CHECK(flag((id)editor, sel_registerName("isAutomaticQuoteSubstitutionEnabled")));
    CHECK(!flag((id)editor, sel_registerName("isAutomaticDashSubstitutionEnabled")));
    CHECK(libcocoa_text_editor_set_smart_punctuation(editor, false, true));
    CHECK(!flag((id)editor, sel_registerName("isAutomaticQuoteSubstitutionEnabled")));
    CHECK(flag((id)editor, sel_registerName("isAutomaticDashSubstitutionEnabled")));
    CHECK(!libcocoa_text_editor_set_text_inset(NULL, 8, 8));
    CHECK(!libcocoa_text_editor_set_text_inset(editor, -1, 1) && !libcocoa_text_editor_set_text_inset(editor, 1, NAN));
    CHECK(libcocoa_text_editor_set_text_inset(editor, 12, 21));
    CGSize inset = ((CGSize (*)(id, SEL))objc_msgSend)((id)editor, sel_registerName("textContainerInset"));
    CHECK(inset.width == 12 && inset.height == 21);
    CHECK(libcocoa_text_editor_set_text_inset(editor, 0, 0));
    CHECK(!libcocoa_text_editor_set_font_name(NULL, "Helvetica"));
    CHECK(libcocoa_text_editor_set_font_name(editor, "Helvetica"));
    id (*get_object)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    id helvetica = get_object((id)editor, sel_registerName("font"));
    id name = get_object(helvetica, sel_registerName("fontName"));
    CHECK(libcocoa_string_equal((libcocoa_ref)name, libcocoa_string_from_utf8("Helvetica")));
    CHECK(!libcocoa_text_editor_set_font_name(editor, "NoSuchLibCocoaFont") && !libcocoa_text_editor_set_font_name(editor, "\xff"));
    CHECK(get_object((id)editor, sel_registerName("font")) == helvetica);
    CHECK(libcocoa_text_editor_font_size(editor) == 19.5);
    CHECK(libcocoa_text_editor_set_font_name(editor, NULL));
    CHECK(libcocoa_text_editor_font_size(editor) == 19.5);
    const libcocoa_rgba custom = {0.1, 0.6, 0.2, 1};
    const libcocoa_rgba invalid = {0.1, 0.6, NAN, 1};
    CHECK(!libcocoa_text_editor_set_foreground_color(NULL, &custom));
    CHECK(libcocoa_text_editor_set_foreground_color(editor, &custom));
    SEL text_color = sel_registerName("textColor");
    id applied = get_object((id)editor, text_color);
    CHECK(applied && !libcocoa_text_editor_set_foreground_color(editor, &invalid));
    CHECK(get_object((id)editor, text_color) == applied);
    CHECK(libcocoa_text_editor_set_foreground_color(editor, NULL));
    id system_color = get_object((id)objc_getClass("NSColor"), text_color);
    CHECK(get_object((id)editor, text_color) == system_color);
    SEL grammar_checking = sel_registerName("isGrammarCheckingEnabled");
    CHECK(!libcocoa_text_editor_set_grammar_checking(NULL, true));
    if (class_getInstanceMethod(objc_getClass("NSTextView"), grammar_checking)) {
        CHECK(libcocoa_text_editor_set_grammar_checking(editor, true));
        CHECK(flag((id)editor, grammar_checking));
        CHECK(libcocoa_text_editor_set_grammar_checking(editor, false));
        CHECK(!flag((id)editor, grammar_checking));
    }
    SEL text_replacement = sel_registerName("isAutomaticTextReplacementEnabled");
    CHECK(!libcocoa_text_editor_set_text_replacement(NULL, true));
    if (class_getInstanceMethod(objc_getClass("NSTextView"), text_replacement)) {
        CHECK(libcocoa_text_editor_set_text_replacement(editor, true));
        CHECK(flag((id)editor, text_replacement));
        CHECK(libcocoa_text_editor_set_text_replacement(editor, false));
        CHECK(!flag((id)editor, text_replacement));
    }
    SEL smart_spacing = sel_registerName("smartInsertDeleteEnabled");
    CHECK(!libcocoa_text_editor_set_smart_spacing(NULL, true));
    if (class_getInstanceMethod(objc_getClass("NSTextView"), smart_spacing)) {
        CHECK(libcocoa_text_editor_set_smart_spacing(editor, true));
        CHECK(flag((id)editor, smart_spacing));
        CHECK(libcocoa_text_editor_set_smart_spacing(editor, false));
        CHECK(!flag((id)editor, smart_spacing));
    }
    SEL automatic_completion = sel_registerName("isAutomaticTextCompletionEnabled");
    CHECK(!libcocoa_text_editor_set_automatic_completion(NULL, true));
    if (class_getInstanceMethod(objc_getClass("NSTextView"), automatic_completion)) {
        CHECK(libcocoa_text_editor_set_automatic_completion(editor, true));
        CHECK(flag((id)editor, automatic_completion));
        CHECK(libcocoa_text_editor_set_automatic_completion(editor, false));
        CHECK(!flag((id)editor, automatic_completion));
    }
    SEL colored_caret = sel_registerName("insertionPointColor");
    CHECK(!libcocoa_text_editor_set_caret_color(NULL, &custom));
    CHECK(libcocoa_text_editor_set_caret_color(editor, &custom));
    CHECK(!libcocoa_text_editor_set_caret_color(editor, &invalid));
    CHECK(get_object((id)editor, colored_caret));
    CHECK(libcocoa_text_editor_set_caret_color(editor, NULL));
    CHECK(get_object((id)editor, colored_caret) == get_object((id)objc_getClass("NSColor"), sel_registerName("textColor")));
    SEL white_paper = sel_registerName("backgroundColor");
    CHECK(!libcocoa_text_editor_set_background_color(NULL, &custom));
    CHECK(libcocoa_text_editor_set_background_color(editor, &custom));
    CHECK(!libcocoa_text_editor_set_background_color(editor, &invalid));
    CHECK(get_object((id)editor, white_paper));
    CHECK(libcocoa_text_editor_set_background_color(editor, NULL));
    CHECK(get_object((id)editor, white_paper) == get_object((id)objc_getClass("NSColor"), sel_registerName("textBackgroundColor")));
    NSInteger (*alignment)(id, SEL) = (NSInteger (*)(id, SEL))objc_msgSend;
    SEL get_alignment = sel_registerName("alignment");
    CHECK(!libcocoa_text_editor_set_alignment(NULL, LIBCOCOA_TEXT_EDITOR_ALIGN_CENTER));
    CHECK(libcocoa_text_editor_set_alignment(editor, LIBCOCOA_TEXT_EDITOR_ALIGN_CENTER));
    CHECK(!libcocoa_text_editor_set_alignment(editor, (libcocoa_text_editor_alignment)99));
    CHECK(alignment((id)editor, get_alignment) == (TARGET_ABI_USES_IOS_VALUES ? 1 : 2));
    CHECK(libcocoa_text_editor_set_alignment(editor, LIBCOCOA_TEXT_EDITOR_ALIGN_RIGHT));
    CHECK(alignment((id)editor, get_alignment) == (TARGET_ABI_USES_IOS_VALUES ? 2 : 1));
    CHECK(libcocoa_text_editor_set_alignment(editor, LIBCOCOA_TEXT_EDITOR_ALIGN_NATURAL));
    CHECK(alignment((id)editor, get_alignment) == 4);
    CHECK(!libcocoa_text_editor_reveal_range(NULL, (libcocoa_text_range){0, 0}));
    CHECK(libcocoa_text_editor_select(editor, (libcocoa_text_range){0, 1}));
    CHECK(!libcocoa_text_editor_reveal_range(editor, (libcocoa_text_range){2, 0}));
    CHECK(libcocoa_text_editor_reveal_range(editor, (libcocoa_text_range){4, 0}));
    CHECK(libcocoa_text_editor_selection(editor, &selection));
    CHECK(selection.location == 0 && selection.length == 1);
    CHECK(!libcocoa_text_editor_copy_selected_text(NULL));
    CHECK(libcocoa_text_editor_select(editor, (libcocoa_text_range){1, 2}));
    libcocoa_ref snapshot = libcocoa_text_editor_copy_selected_text(editor);
    CHECK(snapshot && libcocoa_string_equal(snapshot, libcocoa_string_from_utf8("e\u0301")));
    CHECK(libcocoa_text_editor_replace_selection(editor, "B"));
    CHECK(libcocoa_string_equal(snapshot, libcocoa_string_from_utf8("e\u0301")));
    libcocoa_release(snapshot);
    CHECK(libcocoa_text_editor_select(editor, (libcocoa_text_range){0, 0}));
    libcocoa_ref empty_selection = libcocoa_text_editor_copy_selected_text(editor);
    CHECK(empty_selection && libcocoa_string_equal(empty_selection, libcocoa_string_from_utf8("")));
    libcocoa_release(empty_selection);
    SEL incremental_search = sel_registerName("isIncrementalSearchingEnabled");
    CHECK(!libcocoa_text_editor_set_incremental_search(NULL, true));
    if (class_getInstanceMethod(objc_getClass("NSTextView"), incremental_search)) {
        CHECK(libcocoa_text_editor_set_incremental_search(editor, true));
        CHECK(flag((id)editor, incremental_search));
        CHECK(libcocoa_text_editor_set_incremental_search(editor, false));
        CHECK(!flag((id)editor, incremental_search));
    }
    libcocoa_release(scroll);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
