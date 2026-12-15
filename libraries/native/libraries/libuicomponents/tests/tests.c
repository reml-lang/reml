#include <uicomponents/widgets.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(condition) do { if (!(condition)) { \
    fprintf(stderr, "line %d: %s\n", __LINE__, #condition); exit(EXIT_FAILURE); \
} } while (0)

typedef struct {
    UicContext *ui;
    UicId button, checkbox, group, first, disabled, last;
    UicId remove;
    unsigned invocations, toggles, selections;
    UicEvent latest;
} Form;

static UicWidgetSpec control(UicId parent, float x, float y, const char *label)
{
    return (UicWidgetSpec){parent, {x, y, 120, 24}, label, NULL};
}

static void record(UicContext *ui, UicEvent event, void *data)
{
    Form *form = data;
    bool checked;
    switch (event.kind) {
        case UIC_BUTTON_INVOKED:
            ++form->invocations;
            CHECK(event.control == form->button);
            break;
        case UIC_CHECKBOX_CHANGED:
            ++form->toggles;
            CHECK(event.control == form->checkbox);
            CHECK(uic_checkbox_get(ui, event.control, &checked) && checked == event.checked);
            break;
        case UIC_RADIO_CHANGED: {
            ++form->selections;
            CHECK(event.control == form->group);
            CHECK(uic_radio_selected(ui, event.control) == event.selected);
            UicWidgetInfo first, last;
            if (uic_widget_info(ui, form->first, &first) && uic_widget_info(ui, form->last, &last))
                CHECK(!(first.checked && last.checked));
            break;
        }
    }
    form->latest = event;
    uic_remove(ui, form->remove);
}

static void create_form(Form *form)
{
    *form = (Form){.ui = uic_create(220, 190)};
    CHECK(form->ui);
    UicContext *ui = form->ui;
    form->button = uic_button(ui, control(0, 8, 8, "Apply"), record, form);
    form->checkbox = uic_checkbox(ui, control(0, 8, 38, "Include details"), false, record, form);
    form->group = uic_radio_group(ui, (UicWidgetSpec){0, {8, 66, 160, 108}, "Output", NULL}, record, form);
    form->first = uic_radio_option(ui, control(form->group, 0, 26, "Summary"));
    form->disabled = uic_radio_option(ui, control(form->group, 0, 52, "Archived"));
    form->last = uic_radio_option(ui, control(form->group, 0, 78, "Full report"));
    CHECK(form->button && form->checkbox && form->group && form->first && form->disabled && form->last);
    CHECK(uic_radio_select(ui, form->group, form->first));
    uic_set_enabled(ui, form->disabled, false);
}

static UicWidgetInfo info(UicContext *ui, UicId id)
{
    UicWidgetInfo widget;
    CHECK(uic_widget_info(ui, id, &widget));
    return widget;
}

static void click(UicContext *ui, UicId id)
{
    const UicRect clip = info(ui, id).entry.clip;
    const float x = clip.x + clip.width / 2, y = clip.y + clip.height / 2;
    uic_pointer(ui, UIC_POINTER_DOWN, x, y);
    uic_pointer(ui, UIC_POINTER_UP, x, y);
}

static void press(UicContext *ui, UicKey key)
{
    CHECK(uic_key(ui, key, true, false));
    uic_key(ui, key, false, false);
}

static void check_button(void)
{
    Form form;
    create_form(&form);
    UicContext *ui = form.ui;

    uic_pointer(ui, UIC_POINTER_DOWN, 12, 12);
    CHECK(form.invocations == 0 && info(ui, form.button).entry.pressed);
    uic_pointer(ui, UIC_POINTER_UP, 12, 12);
    CHECK(form.invocations == 1 && uic_focus(ui) == form.button);
    CHECK(!info(ui, form.button).entry.pressed);

    CHECK(uic_key(ui, UIC_KEY_SPACE, true, false));
    CHECK(info(ui, form.button).entry.pressed && form.invocations == 1);
    CHECK(uic_key(ui, UIC_KEY_SPACE, true, true));
    CHECK(uic_key(ui, UIC_KEY_SPACE, false, false));
    CHECK(!uic_key(ui, UIC_KEY_SPACE, false, false));
    CHECK(form.invocations == 2);
    press(ui, UIC_KEY_ENTER);
    CHECK(form.invocations == 3);

    CHECK(uic_activate(ui, form.button));
    CHECK(form.invocations == 4);
    uic_set_enabled(ui, form.button, false);
    CHECK(uic_focus(ui) == UIC_NONE && !uic_activate(ui, form.button));
    click(ui, form.button);
    CHECK(!uic_key(ui, UIC_KEY_ENTER, true, false) && form.invocations == 4);
    press(ui, UIC_KEY_TAB);
    CHECK(uic_focus(ui) == form.checkbox);
    uic_destroy(ui);
}

static void check_checkbox(void)
{
    Form form;
    create_form(&form);
    UicContext *ui = form.ui;

    CHECK(uic_checkbox_set(ui, form.checkbox, true));
    CHECK(uic_checkbox_set(ui, form.checkbox, true));
    CHECK(form.toggles == 0 && info(ui, form.checkbox).checked);
    click(ui, form.checkbox);
    CHECK(form.toggles == 1 && !form.latest.checked && !info(ui, form.checkbox).checked);
    press(ui, UIC_KEY_SPACE);
    CHECK(form.toggles == 2 && form.latest.checked && info(ui, form.checkbox).checked);
    CHECK(uic_activate(ui, form.checkbox));
    CHECK(form.toggles == 3 && !form.latest.checked);

    uic_set_enabled(ui, form.checkbox, false);
    CHECK(uic_checkbox_set(ui, form.checkbox, true));
    CHECK(!uic_set_focus(ui, form.checkbox) && !uic_activate(ui, form.checkbox));
    click(ui, form.checkbox);
    uic_set_visible(ui, form.checkbox, false);
    CHECK(uic_checkbox_set(ui, form.checkbox, false));
    CHECK(form.toggles == 3);
    uic_destroy(ui);
}

static void check_radio(void)
{
    Form form;
    create_form(&form);
    UicContext *ui = form.ui;

    CHECK(info(ui, form.first).checked && !info(ui, form.last).checked);
    click(ui, form.first);
    click(ui, form.disabled);
    CHECK(!uic_activate(ui, form.disabled) && form.selections == 0);
    press(ui, UIC_KEY_DOWN);
    CHECK(uic_focus(ui) == form.last && form.selections == 1);
    CHECK(!info(ui, form.first).checked && info(ui, form.last).checked);
    press(ui, UIC_KEY_RIGHT);
    CHECK(uic_focus(ui) == form.first && form.selections == 2);
    press(ui, UIC_KEY_UP);
    CHECK(uic_focus(ui) == form.last && form.selections == 3);
    press(ui, UIC_KEY_SPACE);
    CHECK(form.selections == 3);
    CHECK(uic_activate(ui, form.first));
    CHECK(form.selections == 4 && form.latest.selected == form.first);
    CHECK(uic_activate(ui, form.first) && form.selections == 4);
    press(ui, UIC_KEY_SPACE);
    CHECK(form.selections == 5 && form.latest.selected == form.last);
    click(ui, form.first);
    CHECK(form.selections == 6 && form.latest.selected == form.first);

    const UicRect last = info(ui, form.last).entry.clip;
    const float x = last.x + last.width / 2, y = last.y + last.height / 2;
    CHECK(uic_pointer(ui, UIC_POINTER_DOWN, x, y) && info(ui, form.last).entry.pressed);
    press(ui, UIC_KEY_ESCAPE);
    uic_pointer(ui, UIC_POINTER_UP, x, y);
    CHECK(form.selections == 6 && uic_radio_selected(ui, form.group) == form.first);

    UicId other = uic_radio_group(ui, control(0, 0, 0, "Other"), NULL, NULL);
    CHECK(other);
    UicId unrelated = uic_radio_option(ui, control(other, 0, 0, "Unrelated"));
    CHECK(unrelated && !uic_radio_select(ui, form.group, unrelated));
    CHECK(!uic_radio_option(ui, control(form.button, 0, 0, "Invalid")));
    CHECK(uic_radio_selected(ui, form.group) == form.first);
    CHECK(uic_radio_select(ui, form.group, form.disabled));
    CHECK(info(ui, form.disabled).checked && !info(ui, form.first).checked);
    CHECK(uic_radio_select(ui, form.group, UIC_NONE));
    CHECK(!uic_radio_selected(ui, form.group) && form.selections == 6);

    uic_set_enabled(ui, form.group, false);
    CHECK(!info(ui, form.last).entry.enabled && !uic_activate(ui, form.last));
    click(ui, form.last);
    CHECK(form.selections == 6);
    uic_destroy(ui);
}

static void check_cancellation(void)
{
    Form form;
    create_form(&form);
    UicContext *ui = form.ui;

    uic_pointer(ui, UIC_POINTER_DOWN, 12, 12);
    uic_pointer(ui, UIC_POINTER_MOVE, 180, 12);
    CHECK(!info(ui, form.button).entry.pressed);
    uic_pointer(ui, UIC_POINTER_UP, 180, 12);
    uic_pointer(ui, UIC_POINTER_UP, 12, 12);
    CHECK(form.invocations == 0);

    uic_pointer(ui, UIC_POINTER_DOWN, 12, 12);
    uic_pointer(ui, UIC_POINTER_LEAVE, 0, 0);
    uic_pointer(ui, UIC_POINTER_MOVE, 12, 12);
    CHECK(info(ui, form.button).entry.pressed);
    uic_pointer(ui, UIC_POINTER_UP, 12, 12);
    CHECK(form.invocations == 1);

    uic_pointer(ui, UIC_POINTER_DOWN, 12, 12);
    press(ui, UIC_KEY_ESCAPE);
    uic_pointer(ui, UIC_POINTER_UP, 12, 12);
    uic_pointer(ui, UIC_POINTER_DOWN, 12, 12);
    uic_set_visible(ui, form.button, false);
    uic_set_visible(ui, form.button, true);
    uic_pointer(ui, UIC_POINTER_UP, 12, 12);
    CHECK(form.invocations == 1);

    CHECK(uic_set_focus(ui, form.button));
    CHECK(uic_key(ui, UIC_KEY_SPACE, true, false));
    uic_cancel_input(ui);
    CHECK(!uic_key(ui, UIC_KEY_SPACE, false, false));
    CHECK(uic_key(ui, UIC_KEY_SPACE, true, false));
    press(ui, UIC_KEY_TAB);
    CHECK(uic_focus(ui) == form.checkbox);
    CHECK(!uic_key(ui, UIC_KEY_SPACE, false, false) && form.toggles == 0);
    press(ui, UIC_KEY_BACK_TAB);
    CHECK(uic_focus(ui) == form.button);
    press(ui, UIC_KEY_BACK_TAB);
    CHECK(uic_focus(ui) == form.last);
    press(ui, UIC_KEY_BACK_TAB);
    CHECK(uic_focus(ui) == form.first);

    uic_resize(ui, 220, 30);
    CHECK(uic_focus(ui) == UIC_NONE && !uic_activate(ui, form.last));
    uic_destroy(ui);
}

static void check_lifetime(void)
{
    Form form;
    create_form(&form);
    UicContext *ui = form.ui;

    form.remove = form.button;
    click(ui, form.button);
    CHECK(form.invocations == 1 && uic_focus(ui) == UIC_NONE);
    CHECK(!uic_activate(ui, form.button) && !uic_hit(ui, 12, 12));

    form.remove = form.checkbox;
    CHECK(uic_set_focus(ui, form.checkbox));
    press(ui, UIC_KEY_SPACE);
    CHECK(form.toggles == 1 && uic_focus(ui) == UIC_NONE);
    CHECK(!uic_activate(ui, form.checkbox));

    form.remove = form.group;
    CHECK(uic_set_focus(ui, form.first));
    press(ui, UIC_KEY_RIGHT);
    CHECK(form.selections == 1 && form.latest.selected == form.last);
    CHECK(uic_focus(ui) == UIC_NONE && !uic_activate(ui, form.last));
    CHECK(!uic_first_child(ui, form.group));
    UicId held = uic_button(ui, control(0, 8, 8, "Held"), NULL, NULL);
    CHECK(held > form.last);
    uic_pointer(ui, UIC_POINTER_DOWN, 12, 12);
    uic_remove(ui, held);
    const UicId replacement = uic_button(ui, control(0, 8, 8, "Replacement"), record, &form);
    CHECK(replacement > held);
    form.button = replacement;
    uic_pointer(ui, UIC_POINTER_UP, 12, 12);
    CHECK(form.invocations == 1);
    click(ui, replacement);
    CHECK(form.invocations == 2);

    form.group = uic_radio_group(ui, (UicWidgetSpec){0, {8, 66, 160, 108}, "Output", NULL}, record, &form);
    form.first = uic_radio_option(ui, control(form.group, 0, 26, "Summary"));
    form.last = uic_radio_option(ui, control(form.group, 0, 78, "Full"));
    form.remove = form.last;
    CHECK(uic_activate(ui, form.last));
    CHECK(form.selections == 2 && uic_radio_selected(ui, form.group) == UIC_NONE);
    CHECK(uic_activate(ui, form.first) && form.selections == 3);
    uic_destroy(ui);
}

typedef struct {
    size_t count;
    char text[4][24];
    UicRect clip[4];
    uint32_t color[4];
    uint32_t last_fill;
} Recording;

static void draw(void *data, const UicDrawCommand *command)
{
    Recording *record = data;
    if (command->kind == UIC_FILL_RECT) record->last_fill = command->color;
    if (command->kind != UIC_TEXT) return;
    CHECK(record->count < 4);
    const size_t i = record->count++;
    snprintf(record->text[i], sizeof(record->text[i]), "%s", command->text);
    record->clip[i] = command->clip;
    record->color[i] = command->color;
}

static void check_paint(void)
{
    UicContext *ui = uic_create(200, 100);
    CHECK(ui);
    UicId panel = uic_add(ui, (UicNode){.bounds = {10, 10, 48, 42}, .clip_children = true});
    UicId top = uic_button(ui, control(0, 30, 10, "Top"), NULL, NULL);
    char title[] = "Clipped";
    UicWidgetSpec spec = control(panel, 24, 0, title);
    spec.icon = "*";
    UicId clipped = uic_button(ui, spec, NULL, NULL);
    CHECK(panel && top && clipped);
    title[0] = '?';
    CHECK(uic_hit(ui, 35, 12) == top);
    CHECK(uic_hit(ui, 59, 12) == top);
    CHECK(info(ui, clipped).entry.clip.width == 24);
    CHECK(uic_set_label(ui, top, "On top"));
    uic_set_enabled(ui, top, false);
    CHECK(uic_hit(ui, 35, 12) == top && !uic_pointer(ui, UIC_POINTER_DOWN, 35, 12));

    Recording record = {0};
    UicPainter painter = {&record, draw};
    UicTheme theme = uic_default_theme();
    theme.text = 0xff010203;
    uic_widgets_paint(ui, &theme, &painter);
    CHECK(record.count == 3);
    CHECK(!strcmp(record.text[0], "*") && !strcmp(record.text[1], "Clipped"));
    CHECK(!strcmp(record.text[2], "On top") && record.clip[1].width == 24);
    CHECK(record.color[1] == theme.text && record.color[2] == theme.disabled_text);
    CHECK(record.last_fill == theme.disabled);
    uic_set_visible(ui, top, false);
    CHECK(uic_hit(ui, 35, 12) == clipped && !uic_hit(ui, 59, 12));
    uic_remove(ui, panel);
    CHECK(!uic_hit(ui, 35, 12) && !uic_inspect(ui, clipped, &(UicEntry){0}));
    uic_destroy(ui);
}

static bool popup_action(UicContext *ui, UicId id, UicAction action, void *data)
{
    (void)ui;
    if (action != UIC_ACTION_ACTIVATE) return false;
    *(UicId *)data = id;
    return true;
}

typedef struct { UicId ids[16]; size_t count; } VisitOrder;

static void ordered_entry(void *data, const UicEntry *entry)
{
    VisitOrder *order = data;
    CHECK(order->count < sizeof(order->ids) / sizeof(order->ids[0]));
    order->ids[order->count++] = entry->id;
}

static void check_popup(void)
{
    UicContext *ui = uic_create(200, 130);
    CHECK(ui);
    UicId invoked = UIC_NONE;
    static const UicBehavior behavior = {.action = popup_action};
    const UicId owner = uic_add(ui, (UicNode){.bounds = {4, 4, 22, 20}, .label = "Tree row",
        .behavior = &behavior, .data = &invoked});
    const UicId parent = uic_add(ui, (UicNode){.bounds = {30, 30, 100, 75}, .clip_children = true});
    const UicId sort = uic_add(ui, (UicNode){.parent = parent, .bounds = {2, 2, 95, 35}, .label = "Sort Tree",
        .behavior = &behavior, .data = &invoked});
    const UicId disabled = uic_add(ui, (UicNode){.parent = parent, .bounds = {2, 38, 95, 30}, .label = "Paste",
        .behavior = &behavior, .data = &invoked});
    const UicId child = uic_add(ui, (UicNode){.bounds = {90, 45, 115, 68}, .clip_children = true});
    const UicId filename = uic_add(ui, (UicNode){.parent = child, .bounds = {2, 4, 110, 16}, .label = "by Filename",
        .behavior = &behavior, .data = &invoked});
    const UicId cover = uic_add(ui, (UicNode){.bounds = {28, 28, 155, 88}, .label = "Other content",
        .behavior = &behavior, .data = &invoked});
    CHECK(owner && parent && sort && disabled && child && filename && cover);
    uic_set_visible(ui, child, false);
    uic_set_visible(ui, parent, false);
    uic_set_enabled(ui, disabled, false);
    CHECK(uic_set_focus(ui, owner));
    CHECK(uic_open_popup(ui, owner, parent));
    CHECK(uic_popup_depth(ui) == 1 && uic_focus(ui) == sort);
    CHECK(uic_hit(ui, 95, 51) == sort);
    CHECK(uic_hit(ui, 43, 75) == disabled && !uic_activate(ui, disabled));
    CHECK(!uic_activate(ui, cover));
    CHECK(!uic_open_popup(ui, owner, child));
    CHECK(uic_open_popup(ui, sort, child));
    CHECK(uic_popup_depth(ui) == 2 && uic_focus(ui) == filename);
    CHECK(uic_hit(ui, 95, 51) == filename);
    CHECK(uic_hit(ui, 95, 66) == UIC_NONE);

    UicEntry panel, row;
    CHECK(uic_inspect(ui, child, &panel) && panel.parent == sort && panel.clip.width == 110);
    CHECK(uic_inspect(ui, filename, &row) && row.parent == child && row.clip.width == 108);
    VisitOrder order = {0};
    uic_visit(ui, ordered_entry, &order);
    CHECK(order.count == 7 && order.ids[1] == cover && order.ids[2] == parent && order.ids[5] == child);

    CHECK(uic_pointer(ui, UIC_POINTER_DOWN, 95, 51));
    CHECK(uic_pointer(ui, UIC_POINTER_UP, 95, 51) && invoked == filename);
    press(ui, UIC_KEY_ESCAPE);
    CHECK(uic_popup_depth(ui) == 1 && uic_focus(ui) == sort && !uic_activate(ui, filename));
    press(ui, UIC_KEY_ESCAPE);
    CHECK(uic_popup_depth(ui) == 0 && uic_focus(ui) == owner && uic_hit(ui, 95, 51) == cover);
    CHECK(uic_open_popup(ui, owner, parent));
    CHECK(uic_pointer(ui, UIC_POINTER_DOWN, 9, 9) && uic_popup_depth(ui) == 0);
    CHECK(uic_pointer(ui, UIC_POINTER_UP, 9, 9) && invoked == filename && uic_focus(ui) == owner);

    CHECK(uic_open_popup(ui, owner, parent) && uic_open_popup(ui, sort, child));
    CHECK(uic_pointer(ui, UIC_POINTER_DOWN, 95, 51));
    uic_remove(ui, owner);
    CHECK(!uic_popup_depth(ui) && !uic_focus(ui));
    CHECK(!uic_inspect(ui, child, &panel) && !uic_activate(ui, filename));
    CHECK(uic_pointer(ui, UIC_POINTER_UP, 95, 51) && invoked == filename);
    uic_destroy(ui);
}

int main(int argc, char **argv)
{
    static const struct { const char *name; void (*run)(void); } cases[] = {
        {"button", check_button}, {"checkbox", check_checkbox}, {"radio", check_radio},
        {"cancellation", check_cancellation}, {"lifetime", check_lifetime}, {"paint", check_paint},
        {"popup", check_popup}
    };
    for (size_t i = 0; i < sizeof(cases) / sizeof(*cases); ++i) {
        if (argc == 2 && !strcmp(cases[i].name, argv[1])) {
            cases[i].run();
            return EXIT_SUCCESS;
        }
    }
    return EXIT_FAILURE;
}
