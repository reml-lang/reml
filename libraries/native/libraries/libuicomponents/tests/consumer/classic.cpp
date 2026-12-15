#include <uicomponents/classic.h>

#include <cstring>

struct Recording {
    unsigned fills;
    unsigned ellipses;
    bool button_label;
    bool checkbox_label;
    bool radio_label;
    bool check_path;
};

static void record(void *data, const UicDrawCommand *command)
{
    auto &recording = *static_cast<Recording *>(data);
    if (command->kind == UIC_FILL_RECT) ++recording.fills;
    if (command->kind == UIC_FILL_ELLIPSE) ++recording.ellipses;
    if (command->kind == UIC_TEXT) {
        recording.button_label = command->centered && std::strcmp(command->text, "Dock Tree") == 0;
        recording.checkbox_label = !command->centered && command->font_size == 11
            && std::strcmp(command->text, "Enable Workspace Toolbar") == 0;
        recording.radio_label = !command->centered && command->font_size == 11
            && std::strcmp(command->text, "All Playback") == 0;
    }
    if (command->kind == UIC_STROKE_POLYLINE)
        recording.check_path = command->line_width == 1.5f && command->point_count == 3
            && command->points[2].x - command->points[0].x == 6;
}

int main()
{
    UicContext *ui = uic_create(200, 140);
    if (!ui) return 1;
    const UicId button = uic_button(ui, {UIC_NONE, {10, 10, 112, 26}, "Dock Tree", nullptr},
                                   nullptr, nullptr);
    UicWidgetInfo info;
    Recording recording{};
    const UicPainter painter{&recording, record};
    if (button && uic_widget_info(ui, button, &info))
        uic_classic_paint_button(&info, &painter);
    const bool button_ok = recording.fills == 6 && recording.button_label;

    recording = {};
    const UicId checkbox = uic_checkbox(ui, {UIC_NONE, {10, 40, 170, 24}, "Enable Workspace Toolbar", nullptr},
                                       true, nullptr, nullptr);
    if (checkbox && uic_widget_info(ui, checkbox, &info))
        uic_classic_paint_checkbox(&info, 11, 124, &painter);
    const bool checkbox_ok = recording.fills == 5 && recording.checkbox_label && recording.check_path;

    recording = {};
    const UicId group = uic_radio_group(ui, {UIC_NONE, {10, 70, 170, 60}, nullptr, nullptr},
                                        nullptr, nullptr);
    const UicId record_only = uic_radio_option(ui, {group, {0, 0, 170, 24}, "Record Only", nullptr});
    const UicId all_playback = uic_radio_option(ui, {group, {0, 30, 170, 24}, "All Playback", nullptr});
    if (record_only && all_playback && uic_radio_select(ui, group, record_only)
        && uic_activate(ui, all_playback) && uic_widget_info(ui, all_playback, &info))
        uic_classic_paint_radio(&info, 11, 60, &painter);
    const bool radio_ok = recording.ellipses == 3 && recording.radio_label;
    uic_destroy(ui);
    return button_ok && checkbox_ok && radio_ok ? 0 : 1;
}
