#include <libcocoa/interface.h>
#include <libcocoa/stepper.h>
#include <libcocoa/text_editor.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref scroll;
    libcocoa_ref editor;
    libcocoa_ref wrap;
    libcocoa_ref incremental_search;
    libcocoa_ref center_text;
    libcocoa_ref white_paper;
    libcocoa_ref colored_caret;
    libcocoa_ref automatic_completion;
    libcocoa_ref smart_spacing;
    libcocoa_ref text_replacement;
    libcocoa_ref grammar_checking;
    libcocoa_ref read_only;
    libcocoa_ref size_stepper;
    libcocoa_ref size_label;
    libcocoa_ref colored_text;
    libcocoa_ref proportional_font;
    libcocoa_ref roomy_text;
    libcocoa_ref smart_punctuation;
    libcocoa_ref spell_correction;
    libcocoa_ref spell_check;
} Example;

static void set_wrap(void *context)
{
    Example *example = context;
    libcocoa_text_editor_set_line_wrap(example->editor, libcocoa_checkbox_checked(example->wrap));
}

static void set_read_only(void *context)
{
    Example *example = context;
    libcocoa_text_editor_set_editable(example->editor, !libcocoa_checkbox_checked(example->read_only));
}

static void set_size(void *context)
{
    Example *example = context;
    double points = libcocoa_stepper_value(example->size_stepper);
    if (libcocoa_text_editor_set_font_size(example->editor, points)) {
        char label[32];
        snprintf(label, sizeof(label), "Text Size: %.0f pt", points);
        libcocoa_control_text(example->size_label, label);
    }
}

static void set_spell_check(void *context)
{
    Example *example = context;
    bool checked = libcocoa_checkbox_checked(example->spell_check);
    libcocoa_text_editor_set_spell_checking(example->editor, checked);
}

static void set_spell_correction(void *context)
{
    Example *example = context;
    bool checked = libcocoa_checkbox_checked(example->spell_correction);
    libcocoa_text_editor_set_spelling_correction(example->editor, checked);
}

static void set_smart_punctuation(void *context)
{
    Example *example = context;
    bool checked = libcocoa_checkbox_checked(example->smart_punctuation);
    libcocoa_text_editor_set_smart_punctuation(example->editor, checked, checked);
}

static void set_roomy_text(void *context)
{
    Example *example = context;
    bool checked = libcocoa_checkbox_checked(example->roomy_text);
    libcocoa_text_editor_set_text_inset(example->editor, checked ? 32 : 8, checked ? 18 : 8);
}

static void set_proportional_font(void *context)
{
    Example *example = context;
    bool checked = libcocoa_checkbox_checked(example->proportional_font);
    libcocoa_text_editor_set_font_name(example->editor, checked ? "Helvetica" : NULL);
}

static void set_colored_text(void *context)
{
    Example *example = context;
    bool checked = libcocoa_checkbox_checked(example->colored_text);
    libcocoa_text_editor_set_foreground_color(example->editor, checked ? &(const libcocoa_rgba){0.12, 0.47, 0.73, 1} : NULL);
}

static void set_grammar_checking(void *context)
{
    Example *example = context;
    libcocoa_text_editor_set_grammar_checking(example->editor, libcocoa_checkbox_checked(example->grammar_checking));
}

static void set_text_replacement(void *context)
{
    Example *example = context;
    libcocoa_text_editor_set_text_replacement(example->editor, libcocoa_checkbox_checked(example->text_replacement));
}

static void set_smart_spacing(void *context)
{
    Example *example = context;
    libcocoa_text_editor_set_smart_spacing(example->editor, libcocoa_checkbox_checked(example->smart_spacing));
}

static void set_automatic_completion(void *context)
{
    Example *example = context;
    libcocoa_text_editor_set_automatic_completion(example->editor, libcocoa_checkbox_checked(example->automatic_completion));
}

static void set_colored_caret(void *context)
{
    Example *example = context;
    const libcocoa_rgba color = {0.85, 0.45, 0.28, 1};
    libcocoa_text_editor_set_caret_color(example->editor, libcocoa_checkbox_checked(example->colored_caret) ? &color : NULL);
}

static void set_white_paper(void *context)
{
    Example *example = context;
    const libcocoa_rgba color = {0.97, 0.91, 0.74, 1};
    libcocoa_text_editor_set_background_color(example->editor, libcocoa_checkbox_checked(example->white_paper) ? &color : NULL);
}

static void set_center_text(void *context)
{
    Example *example = context;
    libcocoa_text_editor_set_alignment(example->editor, libcocoa_checkbox_checked(example->center_text)
        ? LIBCOCOA_TEXT_EDITOR_ALIGN_CENTER : LIBCOCOA_TEXT_EDITOR_ALIGN_NATURAL);
}

static void set_incremental_search(void *context)
{
    Example *example = context;
    libcocoa_text_editor_set_incremental_search(example->editor, libcocoa_checkbox_checked(example->incremental_search));
}

static void show_find(void *context)
{
    Example *example = context;
    libcocoa_text_editor_show_find_bar(example->editor);
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 615, 320, "Editor Options");
    example->scroll = libcocoa_text_editor_create(&example->editor);
    example->grammar_checking = libcocoa_control_checkbox("Check Grammar", false, set_grammar_checking, example);
    example->text_replacement = libcocoa_control_checkbox("Text Replacement", false, set_text_replacement, example);
    example->smart_spacing = libcocoa_control_checkbox("Smart Spacing", false, set_smart_spacing, example);
    example->automatic_completion = libcocoa_control_checkbox("Automatic Completion", false, set_automatic_completion, example);
    example->colored_caret = libcocoa_control_checkbox("Color Caret", false, set_colored_caret, example);
    example->white_paper = libcocoa_control_checkbox("Warm Background", false, set_white_paper, example);
    example->center_text = libcocoa_control_checkbox("Center Text", false, set_center_text, example);
    example->incremental_search = libcocoa_control_checkbox("Search While Typing", false, set_incremental_search, example);
    example->wrap = libcocoa_control_checkbox("Wrap Lines", true, set_wrap, example);
    example->read_only = libcocoa_control_checkbox("Read Only", false, set_read_only, example);
    example->size_stepper = libcocoa_stepper_create(9, 32, libcocoa_text_editor_font_size(example->editor), 1);
    example->size_label = libcocoa_control_label("");
    example->colored_text = libcocoa_control_checkbox("Colored Text", false, set_colored_text, example);
    example->proportional_font = libcocoa_control_checkbox("Proportional Font", false, set_proportional_font, example);
    example->roomy_text = libcocoa_control_checkbox("Roomy Text", false, set_roomy_text, example);
    example->smart_punctuation = libcocoa_control_checkbox("Smart Punctuation", false, set_smart_punctuation, example);
    example->spell_correction = libcocoa_control_checkbox("Correct Spelling", false, set_spell_correction, example);
    example->spell_check = libcocoa_control_checkbox("Check Spelling", false, set_spell_check, example);
    if (!example->grammar_checking || !example->text_replacement || !example->smart_spacing || !example->automatic_completion || !example->colored_caret || !example->white_paper || !example->center_text || !example->incremental_search || !example->window || !example->scroll || !example->wrap || !example->read_only || !example->size_label ||
        !example->spell_check ||
        !example->spell_correction ||
        !example->smart_punctuation ||
        !example->roomy_text ||
        !example->proportional_font ||
        !example->colored_text ||
        !libcocoa_stepper_set_callback(example->size_stepper, set_size, example)) {
        fputs("Could not create the editor options window.\n", stderr);
        exit(EXIT_FAILURE);
    }
    const libcocoa_ref controls[] = {example->wrap, example->read_only, example->size_label, example->size_stepper};
    libcocoa_ref toolbar = libcocoa_stack_create(false, 12, controls, 4);
    const libcocoa_ref checking_controls[] = {example->spell_check, example->spell_correction, example->smart_punctuation};
    libcocoa_ref checking = libcocoa_stack_create(false, 12, checking_controls, 3);
    const libcocoa_ref appearance_controls[] = {example->roomy_text, example->proportional_font, example->colored_text};
    libcocoa_ref appearance = libcocoa_stack_create(false, 12, appearance_controls, 3);
    const libcocoa_ref assistance_items[] = {example->grammar_checking, example->text_replacement, example->smart_spacing, example->automatic_completion};
    libcocoa_ref assistance = libcocoa_stack_create(false, 8, assistance_items,
        sizeof(assistance_items) / sizeof(assistance_items[0]));
    libcocoa_ref find = libcocoa_control_button("Find", show_find, example);
    const libcocoa_ref page_items[] = {find, example->colored_caret, example->white_paper, example->center_text, example->incremental_search};
    libcocoa_ref page = libcocoa_stack_create(false, 8, page_items, sizeof(page_items) / sizeof(page_items[0]));
    const libcocoa_ref rows[] = {toolbar, checking, appearance, assistance, page};
    libcocoa_ref settings = libcocoa_stack_create(true, 6, rows, 5);
    libcocoa_release(page);
    libcocoa_release(find);
    libcocoa_release(assistance);
    libcocoa_window_layout(example->window, settings, example->scroll, 12, 8);
    libcocoa_release(settings);
    libcocoa_release(appearance);
    libcocoa_release(checking);
    libcocoa_release(toolbar);
    libcocoa_window_minimum(example->window, 560, 240);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
    libcocoa_window_focus_view(example->window, example->editor);
    set_wrap(example);
    set_incremental_search(example);
    set_center_text(example);
    set_white_paper(example);
    set_colored_caret(example);
    set_automatic_completion(example);
    set_smart_spacing(example);
    set_text_replacement(example);
    set_grammar_checking(example);
    set_size(example);
    set_colored_text(example);
    set_proportional_font(example);
    set_roomy_text(example);
    set_smart_punctuation(example);
    set_spell_correction(example);
    set_spell_check(example);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_checkbox_clear_callback(example->wrap);
    libcocoa_checkbox_clear_callback(example->incremental_search);
    libcocoa_checkbox_clear_callback(example->center_text);
    libcocoa_checkbox_clear_callback(example->white_paper);
    libcocoa_checkbox_clear_callback(example->colored_caret);
    libcocoa_checkbox_clear_callback(example->automatic_completion);
    libcocoa_checkbox_clear_callback(example->smart_spacing);
    libcocoa_checkbox_clear_callback(example->text_replacement);
    libcocoa_checkbox_clear_callback(example->grammar_checking);
    libcocoa_checkbox_clear_callback(example->read_only);
    libcocoa_checkbox_clear_callback(example->colored_text);
    libcocoa_checkbox_clear_callback(example->proportional_font);
    libcocoa_checkbox_clear_callback(example->roomy_text);
    libcocoa_checkbox_clear_callback(example->smart_punctuation);
    libcocoa_checkbox_clear_callback(example->spell_correction);
    libcocoa_checkbox_clear_callback(example->spell_check);
    libcocoa_stepper_set_callback(example->size_stepper, NULL, NULL);
    libcocoa_release(example->window);
    libcocoa_release(example->scroll);
    libcocoa_release(example->wrap);
    libcocoa_release(example->incremental_search);
    libcocoa_release(example->center_text);
    libcocoa_release(example->white_paper);
    libcocoa_release(example->colored_caret);
    libcocoa_release(example->automatic_completion);
    libcocoa_release(example->smart_spacing);
    libcocoa_release(example->text_replacement);
    libcocoa_release(example->grammar_checking);
    libcocoa_release(example->read_only);
    libcocoa_release(example->size_stepper);
    libcocoa_release(example->size_label);
    libcocoa_release(example->colored_text);
    libcocoa_release(example->proportional_font);
    libcocoa_release(example->roomy_text);
    libcocoa_release(example->smart_punctuation);
    libcocoa_release(example->spell_correction);
    libcocoa_release(example->spell_check);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Editor Options", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
