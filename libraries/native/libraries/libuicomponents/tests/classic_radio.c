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
    recording->commands[recording->count++] = *command;
}

static void paint(UicContext *ui, UicId option, float size, float width, Recording *recording)
{
    UicWidgetInfo info;
    CHECK(uic_widget_info(ui, option, &info));
    recording->clip = info.entry.clip;
    recording->count = 0;
    const UicPainter painter = {recording, record};
    uic_classic_paint_radio(&info, size, width, &painter);
}

static void expect_shape(UicDrawCommand command, UicDrawKind kind, UicRect rect, uint32_t color)
{
    CHECK(command.kind == kind && command.color == color && same_rect(command.bounds, rect));
}

static void expect_rings(const Recording *recording, float y, uint32_t outer, uint32_t inner)
{
    CHECK(recording->count >= 2);
    expect_shape(recording->commands[0], UIC_FILL_ELLIPSE, (UicRect){12.5f, y, 11, 11}, outer);
    expect_shape(recording->commands[1], UIC_FILL_ELLIPSE, (UicRect){13.5f, y + 1, 9, 9}, inner);
}

static void expect_dot(const Recording *recording, uint32_t ink)
{
    CHECK(recording->count >= 3);
    expect_shape(recording->commands[2], UIC_FILL_ELLIPSE, (UicRect){16, 27.25f, 4, 4}, ink);
}

static void expect_label(const Recording *recording, size_t index, const char *label,
                         float size, UicRect bounds, uint32_t ink)
{
    CHECK(recording->count > index);
    const UicDrawCommand command = recording->commands[index];
    CHECK(command.kind == UIC_TEXT && command.color == ink && !command.centered);
    CHECK(command.text && strcmp(command.text, label) == 0);
    CHECK(command.font_size == size && command.font_family == NULL && same_rect(command.bounds, bounds));
}

static void expect_focus(const Recording *recording, float right, size_t columns)
{
    const size_t side_rows = 9;
    size_t i = 4;
    CHECK(recording->count == i + (columns + side_rows) * 2);
    for (size_t column = 0; column < columns; ++column) {
        const float x = 26.5f + 2 * column;
        expect_shape(recording->commands[i++], UIC_FILL_RECT, (UicRect){x, 19.25f, 1, 1}, 0xff000000);
        expect_shape(recording->commands[i++], UIC_FILL_RECT, (UicRect){x, 38.25f, 1, 1}, 0xff000000);
    }
    for (size_t row = 0; row < side_rows; ++row) {
        const float y = 21.25f + 2 * row;
        expect_shape(recording->commands[i++], UIC_FILL_RECT, (UicRect){26.5f, y, 1, 1}, 0xff000000);
        expect_shape(recording->commands[i++], UIC_FILL_RECT, (UicRect){right, y, 1, 1}, 0xff000000);
    }
}

int main(void)
{
    const char *english = "Record Only";
    const char *japanese = "録音時のみ";
    UicContext *ui = uic_create(200, 100);
    CHECK(ui);
    const UicId group = uic_radio_group(ui, (UicWidgetSpec){0, {12.5f, 20.25f, 60, 46}, NULL, NULL},
                                       NULL, NULL);
    CHECK(group);
    const UicId first = uic_radio_option(ui, (UicWidgetSpec){group, {-2, -1, 120, 20}, english, NULL});
    const UicId second = uic_radio_option(ui, (UicWidgetSpec){group, {-2, 23, 120, 19}, "All Playback", NULL});
    CHECK(first && second && uic_radio_select(ui, group, first));
    Recording recording = {0};

    paint(ui, first, 11, 55.25f, &recording);
    CHECK(same_rect(recording.clip, (UicRect){12.5f, 20.25f, 60, 19}));
    CHECK(recording.count == 4);
    expect_rings(&recording, 23.75f, 0xff707070, 0xffffffff);
    expect_dot(&recording, 0xff000000);
    expect_label(&recording, 3, english, 11, (UicRect){26.5f, 19.25f, 104, 20}, 0xff000000);

    paint(ui, second, 11, 61, &recording);
    CHECK(recording.count == 3);
    expect_rings(&recording, 47.25f, 0xff707070, 0xffffffff);
    expect_label(&recording, 2, "All Playback", 11, (UicRect){26.5f, 43.25f, 104, 19}, 0xff000000);

    CHECK(uic_pointer(ui, UIC_POINTER_DOWN, 20, 25));
    paint(ui, first, 11, 55.25f, &recording);
    expect_rings(&recording, 23.75f, 0xff707070, 0xfff0f0f0);
    expect_dot(&recording, 0xff000000);
    expect_label(&recording, 3, english, 11, (UicRect){26.5f, 19.25f, 104, 20}, 0xff000000);
    expect_focus(&recording, 81.5f, 28);

    uic_set_enabled(ui, first, false);
    paint(ui, first, 11, 55.25f, &recording);
    CHECK(recording.count == 4);
    expect_rings(&recording, 23.75f, 0xffa0a0a0, 0xfff0f0f0);
    expect_dot(&recording, 0xff808080);
    expect_label(&recording, 3, english, 11, (UicRect){26.5f, 19.25f, 104, 20}, 0xff808080);

    uic_set_enabled(ui, first, true);
    CHECK(uic_set_focus(ui, first) && uic_set_label(ui, first, japanese));
    paint(ui, first, 9, 23.25f, &recording);
    expect_rings(&recording, 23.75f, 0xff707070, 0xffffffff);
    expect_label(&recording, 3, japanese, 9, (UicRect){26.5f, 19.25f, 104, 20}, 0xff000000);
    expect_focus(&recording, 49.5f, 12);

    paint(ui, first, 9, 0, &recording);
    CHECK(recording.count == 4);
    expect_label(&recording, 3, japanese, 9, (UicRect){26.5f, 19.25f, 104, 20}, 0xff000000);

    uic_set_bounds(ui, first, (UicRect){-2, -1, 24.5f, 20});
    paint(ui, first, 9, 23.25f, &recording);
    CHECK(same_rect(recording.clip, (UicRect){12.5f, 20.25f, 22.5f, 19}));
    expect_label(&recording, 3, japanese, 9, (UicRect){26.5f, 19.25f, 8.5f, 20}, 0xff000000);
    expect_focus(&recording, 34, 5);

    uic_set_bounds(ui, first, (UicRect){-2, -1, 16, 20});
    paint(ui, first, 9, 23.25f, &recording);
    CHECK(recording.count == 3);
    expect_dot(&recording, 0xff000000);

    uic_set_bounds(ui, first, (UicRect){-2, -1, 120, 20});
    CHECK(uic_set_label(ui, first, ""));
    paint(ui, first, 9, 24, &recording);
    CHECK(recording.count == 3);

    CHECK(uic_set_label(ui, first, NULL));
    paint(ui, first, 9, 24, &recording);
    CHECK(recording.count == 3);

    UicWidgetInfo info;
    CHECK(uic_widget_info(ui, group, &info));
    const UicPainter painter = {&recording, record};
    recording.count = 0;
    uic_classic_paint_radio(&info, 11, 0, &painter);
    CHECK(recording.count == 0);
    CHECK(uic_widget_info(ui, first, &info));
    info.entry.clip.width = 0;
    uic_classic_paint_radio(&info, 11, 0, &painter);
    CHECK(recording.count == 0);

    uic_destroy(ui);
    return EXIT_SUCCESS;
}
