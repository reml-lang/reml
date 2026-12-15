#include <uicomponents/classic.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(condition) do { if (!(condition)) { \
    fprintf(stderr, "line %d: %s\n", __LINE__, #condition); exit(EXIT_FAILURE); \
} } while (0)

typedef struct {
    UicRect clip;
    UicDrawCommand commands[96];
    size_t count;
    UicPoint check[3];
} Recording;

static bool same_rect(UicRect a, UicRect b)
{
    return a.x == b.x && a.y == b.y && a.width == b.width && a.height == b.height;
}

static void record(void *data, const UicDrawCommand *command)
{
    Recording *recording = data;
    CHECK(recording->count < sizeof(recording->commands) / sizeof(*recording->commands));
    CHECK(same_rect(command->clip, recording->clip));
    UicDrawCommand *saved = &recording->commands[recording->count++];
    *saved = *command;
    if (command->kind == UIC_STROKE_POLYLINE) {
        CHECK(command->point_count == 3 && command->points);
        memcpy(recording->check, command->points, sizeof(recording->check));
        saved->points = recording->check;
    }
}

static void paint(UicContext *ui, UicId checkbox, float size, float width, Recording *recording)
{
    UicWidgetInfo info;
    CHECK(uic_widget_info(ui, checkbox, &info));
    recording->clip = info.entry.clip;
    recording->count = 0;
    const UicPainter painter = {recording, record};
    uic_classic_paint_checkbox(&info, size, width, &painter);
}

static void expect_fill(UicDrawCommand command, UicRect rect, uint32_t color)
{
    CHECK(command.kind == UIC_FILL_RECT && command.color == color);
    CHECK(same_rect(command.bounds, rect));
}

static void expect_square(const Recording *recording, uint32_t face, uint32_t edge)
{
    CHECK(recording->count >= 5);
    const UicDrawCommand *commands = recording->commands;
    expect_fill(commands[0], (UicRect){22.5f, 15.25f, 12, 12}, face);
    expect_fill(commands[1], (UicRect){22.5f, 15.25f, 12, 1}, edge);
    expect_fill(commands[2], (UicRect){22.5f, 15.25f, 1, 12}, edge);
    expect_fill(commands[3], (UicRect){33.5f, 16.25f, 1, 11}, 0xffb5b5b5);
    expect_fill(commands[4], (UicRect){23.5f, 26.25f, 11, 1}, 0xffb5b5b5);
}

static void expect_check(const Recording *recording, uint32_t ink)
{
    CHECK(recording->count >= 6);
    const UicDrawCommand check = recording->commands[5];
    CHECK(check.kind == UIC_STROKE_POLYLINE && check.color == ink && check.line_width == 1.5f);
    CHECK(same_rect(check.bounds, (UicRect){25.5f, 18.75f, 6, 5}));
    CHECK(check.point_count == 3);
    CHECK(check.points[0].x == 25.5f && check.points[0].y == 20.75f);
    CHECK(check.points[1].x == 27.5f && check.points[1].y == 23.75f);
    CHECK(check.points[2].x == 31.5f && check.points[2].y == 18.75f);
}

static void expect_label(const Recording *recording, size_t index, const char *label,
                         float size, float width, uint32_t ink)
{
    CHECK(recording->count > index);
    const UicDrawCommand command = recording->commands[index];
    CHECK(command.kind == UIC_TEXT && command.color == ink && !command.centered);
    CHECK(command.text && strcmp(command.text, label) == 0);
    CHECK(command.font_family == NULL && command.font_size == size);
    CHECK(same_rect(command.bounds, (UicRect){37.5f, 11.25f, width, 21}));
}

static void expect_focus(const Recording *recording, size_t start, UicRect frame,
                         size_t columns, size_t side_rows)
{
    CHECK(recording->count == start + (columns + side_rows) * 2);
    const float right = frame.x + frame.width - 1, bottom = frame.y + frame.height - 1;
    for (size_t i = 0; i < columns; ++i) {
        const float x = frame.x + 2 * i;
        expect_fill(recording->commands[start++], (UicRect){x, frame.y, 1, 1}, 0xff000000);
        expect_fill(recording->commands[start++], (UicRect){x, bottom, 1, 1}, 0xff000000);
    }
    for (size_t i = 0; i < side_rows; ++i) {
        const float y = frame.y + 2 + 2 * i;
        expect_fill(recording->commands[start++], (UicRect){frame.x, y, 1, 1}, 0xff000000);
        expect_fill(recording->commands[start++], (UicRect){right, y, 1, 1}, 0xff000000);
    }
}

int main(void)
{
    const char *english = "Enable Workspace Toolbar";
    const char *japanese = "ワークスペースツールバーを有効にする";
    UicContext *ui = uic_create(200, 100);
    CHECK(ui);
    const UicId panel = uic_add(ui, (UicNode){.bounds = {20.5f, 12.25f, 65, 17}, .clip_children = true});
    CHECK(panel);
    const UicId checkbox = uic_checkbox(ui, (UicWidgetSpec){panel, {-2, -1, 140, 21}, english, NULL},
                                       false, NULL, NULL);
    CHECK(checkbox);
    Recording recording = {0};

    paint(ui, checkbox, 11, 62.25f, &recording);
    CHECK(same_rect(recording.clip, (UicRect){20.5f, 12.25f, 65, 17}));
    CHECK(recording.count == 6);
    expect_square(&recording, 0xffffffff, 0xff666666);
    expect_label(&recording, 5, english, 11, 121, 0xff000000);

    CHECK(uic_checkbox_set(ui, checkbox, true));
    paint(ui, checkbox, 11, 62.25f, &recording);
    CHECK(recording.count == 7);
    expect_square(&recording, 0xffffffff, 0xff666666);
    expect_check(&recording, 0xff000000);
    expect_label(&recording, 6, english, 11, 121, 0xff000000);

    CHECK(uic_pointer(ui, UIC_POINTER_DOWN, 25, 18));
    paint(ui, checkbox, 11, 62.25f, &recording);
    expect_square(&recording, 0xffd4d0c8, 0xff666666);
    expect_check(&recording, 0xff000000);
    expect_label(&recording, 6, english, 11, 121, 0xff000000);
    expect_focus(&recording, 7, (UicRect){37.5f, 14.25f, 63, 15}, 32, 6);

    uic_cancel_input(ui);
    uic_set_enabled(ui, checkbox, false);
    paint(ui, checkbox, 11, 62.25f, &recording);
    CHECK(recording.count == 7);
    expect_square(&recording, 0xffd4d0c8, 0xffa0a0a0);
    expect_check(&recording, 0xff777777);
    expect_label(&recording, 6, english, 11, 121, 0xff777777);

    uic_set_enabled(ui, checkbox, true);
    CHECK(uic_set_focus(ui, checkbox) && uic_set_label(ui, checkbox, japanese));
    paint(ui, checkbox, 9, 23.25f, &recording);
    expect_label(&recording, 6, japanese, 9, 121, 0xff000000);
    expect_focus(&recording, 7, (UicRect){37.5f, 14.25f, 24, 15}, 12, 6);

    paint(ui, checkbox, 9, 0, &recording);
    CHECK(recording.count == 7);
    expect_label(&recording, 6, japanese, 9, 121, 0xff000000);

    uic_set_bounds(ui, checkbox, (UicRect){-2, -1, 28.5f, 21});
    paint(ui, checkbox, 9, 23.25f, &recording);
    expect_label(&recording, 6, japanese, 9, 9.5f, 0xff000000);
    expect_focus(&recording, 7, (UicRect){37.5f, 14.25f, 9.5f, 15}, 5, 6);

    uic_set_bounds(ui, checkbox, (UicRect){-2, -1, 19.5f, 21});
    paint(ui, checkbox, 9, 23.25f, &recording);
    CHECK(recording.count == 7);
    expect_label(&recording, 6, japanese, 9, 0.5f, 0xff000000);

    uic_set_bounds(ui, checkbox, (UicRect){-2, -1, 16, 21});
    paint(ui, checkbox, 9, 23.25f, &recording);
    CHECK(recording.count == 6);
    expect_check(&recording, 0xff000000);

    CHECK(uic_set_label(ui, checkbox, NULL));
    paint(ui, checkbox, 0, 0, &recording);
    expect_focus(&recording, 6, (UicRect){20.5f, 13.25f, 16, 16}, 8, 7);

    UicWidgetInfo info;
    CHECK(uic_widget_info(ui, checkbox, &info));
    const UicPainter painter = {&recording, record};
    recording.count = 0;
    info.role = UIC_BUTTON;
    uic_classic_paint_checkbox(&info, 0, 0, &painter);
    CHECK(recording.count == 0);
    info.role = UIC_CHECKBOX;
    info.entry.clip.width = 0;
    uic_classic_paint_checkbox(&info, 0, 0, &painter);
    CHECK(recording.count == 0);

    uic_destroy(ui);
    return EXIT_SUCCESS;
}
