#include <uicomponents/widgets.h>

#include <stdlib.h>
#include <string.h>

typedef struct {
    UicRole role;
    UicId group, selected;
    bool checked;
    UicNotify notify;
    void *data;
    char icon[];
} Widget;

static bool widget_action(UicContext *ui, UicId id, UicAction action, void *data);

static const UicBehavior control_behavior = {widget_action, free};
static const UicBehavior group_behavior = {NULL, free};

static Widget *get_widget(const UicContext *ui, UicId id)
{
    Widget *widget = uic_node_data(ui, id, &control_behavior);
    return widget ? widget : uic_node_data(ui, id, &group_behavior);
}

static UicId add_widget(UicContext *ui, UicWidgetSpec spec, Widget initial)
{
    const size_t length = spec.icon ? strlen(spec.icon) : 0;
    if (length >= SIZE_MAX - sizeof(Widget)) return UIC_NONE;
    Widget *widget = malloc(sizeof(*widget) + length + 1);
    if (!widget) return UIC_NONE;
    *widget = initial;
    memcpy(widget->icon, spec.icon ? spec.icon : "", length + 1);
    const bool group = widget->role == UIC_RADIO_GROUP;
    const UicId id = uic_add(ui, (UicNode){
        .parent = spec.parent, .bounds = spec.bounds, .label = spec.label,
        .clip_children = group, .behavior = group ? &group_behavior : &control_behavior,
        .data = widget
    });
    if (!id) free(widget);
    return id;
}

UicId uic_button(UicContext *ui, UicWidgetSpec spec, UicNotify notify, void *data)
{
    return add_widget(ui, spec, (Widget){.role = UIC_BUTTON, .notify = notify, .data = data});
}

UicId uic_checkbox(UicContext *ui, UicWidgetSpec spec, bool checked, UicNotify notify, void *data)
{
    return add_widget(ui, spec, (Widget){
        .role = UIC_CHECKBOX, .checked = checked, .notify = notify, .data = data
    });
}

UicId uic_radio_group(UicContext *ui, UicWidgetSpec spec, UicNotify notify, void *data)
{
    return add_widget(ui, spec, (Widget){.role = UIC_RADIO_GROUP, .notify = notify, .data = data});
}

UicId uic_radio_option(UicContext *ui, UicWidgetSpec spec)
{
    if (!uic_node_data(ui, spec.parent, &group_behavior)) return UIC_NONE;
    return add_widget(ui, spec, (Widget){.role = UIC_RADIO, .group = spec.parent});
}

bool uic_checkbox_set(UicContext *ui, UicId id, bool checked)
{
    Widget *widget = get_widget(ui, id);
    if (!widget || widget->role != UIC_CHECKBOX) return false;
    widget->checked = checked;
    return true;
}

bool uic_checkbox_get(const UicContext *ui, UicId id, bool *checked)
{
    const Widget *widget = get_widget(ui, id);
    if (!widget || widget->role != UIC_CHECKBOX) return false;
    *checked = widget->checked;
    return true;
}

static bool is_option(const UicContext *ui, UicId option, UicId group)
{
    const Widget *widget = get_widget(ui, option);
    return widget && widget->role == UIC_RADIO && widget->group == group;
}

bool uic_radio_select(UicContext *ui, UicId group, UicId option)
{
    Widget *widget = uic_node_data(ui, group, &group_behavior);
    if (!widget || (option && !is_option(ui, option, group))) return false;
    widget->selected = option;
    return true;
}

UicId uic_radio_selected(const UicContext *ui, UicId group)
{
    const Widget *widget = uic_node_data(ui, group, &group_behavior);
    if (!widget || !is_option(ui, widget->selected, group)) return UIC_NONE;
    return widget->selected;
}

bool uic_widget_info(const UicContext *ui, UicId id, UicWidgetInfo *info)
{
    const Widget *widget = get_widget(ui, id);
    UicEntry entry;
    if (!widget || !uic_inspect(ui, id, &entry)) return false;
    *info = (UicWidgetInfo){
        .entry = entry, .role = widget->role, .icon = widget->icon[0] ? widget->icon : NULL,
        .checked = widget->role == UIC_RADIO ? uic_radio_selected(ui, widget->group) == id
                                            : widget->checked
    };
    return true;
}

static bool navigate_radio(UicContext *ui, UicId id, UicId group, bool backwards)
{
    UicId first = UIC_NONE, previous = UIC_NONE, target = UIC_NONE;
    bool passed_current = false;
    for (UicId option = uic_first_child(ui, group); option; option = uic_next_sibling(ui, option)) {
        UicEntry entry;
        if (!is_option(ui, option, group) || !uic_inspect(ui, option, &entry) || !entry.enabled)
            continue;
        if (!first) first = option;
        if (backwards && option == id && previous) {
            target = previous;
            break;
        }
        if (!backwards && passed_current) {
            target = option;
            break;
        }
        passed_current = option == id;
        previous = option;
    }
    if (!target) target = backwards ? previous : first;
    return target && uic_set_focus(ui, target) && uic_activate(ui, target);
}

static bool widget_action(UicContext *ui, UicId id, UicAction action, void *data)
{
    Widget *widget = data;
    if (action != UIC_ACTION_ACTIVATE)
        return widget->role == UIC_RADIO
            && navigate_radio(ui, id, widget->group, action == UIC_ACTION_PREVIOUS);

    UicEvent event = {.kind = UIC_BUTTON_INVOKED, .control = id};
    switch (widget->role) {
        case UIC_BUTTON:
            break;
        case UIC_CHECKBOX:
            widget->checked = !widget->checked;
            event = (UicEvent){.kind = UIC_CHECKBOX_CHANGED, .control = id, .checked = widget->checked};
            break;
        case UIC_RADIO: {
            const UicId group = widget->group;
            widget = uic_node_data(ui, group, &group_behavior);
            if (widget->selected == id) return true;
            widget->selected = id;
            event = (UicEvent){.kind = UIC_RADIO_CHANGED, .control = group, .selected = id};
            break;
        }
        case UIC_RADIO_GROUP:
            return false;
    }
    if (widget->notify) widget->notify(ui, event, widget->data);
    return true;
}
