#include <uicomponents/classic.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(condition) do { if (!(condition)) { \
    fprintf(stderr, "line %d: %s\n", __LINE__, #condition); exit(EXIT_FAILURE); \
} } while (0)

typedef struct {
    UicDrawCommand commands[32];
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
    CHECK(same_rect(command->clip, (UicRect){12.5f, 21.25f, 11, 8}));
    recording->commands[recording->count++] = *command;
}

static void paint(UicContext *ui, UicId button, Recording *recording)
{
    UicWidgetInfo info;
    CHECK(uic_widget_info(ui, button, &info));
    const UicPainter painter = {recording, record};
    recording->count = 0;
    uic_classic_paint_button(&info, &painter);
}

static void expect_fill(const UicDrawCommand *command, UicRect bounds, uint32_t color)
{
    CHECK(command->kind == UIC_FILL_RECT && command->color == color);
    CHECK(same_rect(command->bounds, bounds));
}

static void expect_button(const Recording *recording, uint32_t face, uint32_t upper, uint32_t lower,
                          uint32_t ink, float shift)
{
    CHECK(recording->count >= 7);
    const UicDrawCommand *commands = recording->commands;
    expect_fill(&commands[0], (UicRect){10.5f, 20.25f, 20, 14}, 0xffa0a0a0);
    expect_fill(&commands[1], (UicRect){11.5f, 21.25f, 18, 12}, face);
    expect_fill(&commands[2], (UicRect){11.5f, 21.25f, 18, 1}, upper);
    expect_fill(&commands[3], (UicRect){11.5f, 21.25f, 1, 12}, upper);
    expect_fill(&commands[4], (UicRect){11.5f, 32.25f, 18, 1}, lower);
    expect_fill(&commands[5], (UicRect){28.5f, 21.25f, 1, 12}, lower);

    const UicDrawCommand label = commands[6];
    CHECK(label.kind == UIC_TEXT && label.color == ink && label.centered);
    CHECK(label.text && strcmp(label.text, "Dock Tree") == 0);
    CHECK(label.font_size == 11 && label.font_family == NULL);
    CHECK(same_rect(label.bounds, (UicRect){14.5f + shift, 24.25f + shift, 12, 6}));
}

static void expect_focus(const Recording *recording)
{
    static const float columns[] = {14.5f, 16.5f, 18.5f, 20.5f, 22.5f, 24.5f};
    static const float rows[] = {25.25f, 27.25f, 29.25f};
    size_t i = 7;
    CHECK(recording->count == 25);
    for (size_t x = 0; x < sizeof(columns) / sizeof(*columns); ++x) {
        expect_fill(&recording->commands[i++], (UicRect){columns[x], 23.25f, 1, 1}, 0xff000000);
        expect_fill(&recording->commands[i++], (UicRect){columns[x], 30.25f, 1, 1}, 0xff000000);
    }
    for (size_t y = 0; y < sizeof(rows) / sizeof(*rows); ++y) {
        expect_fill(&recording->commands[i++], (UicRect){14.5f, rows[y], 1, 1}, 0xff000000);
        expect_fill(&recording->commands[i++], (UicRect){25.5f, rows[y], 1, 1}, 0xff000000);
    }
}

static void check_unsupported(const UicContext *ui, UicId button)
{
    UicWidgetInfo info;
    CHECK(uic_widget_info(ui, button, &info));
    Recording recording = {0};
    const UicPainter painter = {&recording, record};
    UicWidgetInfo other_role = info;
    other_role.role = UIC_CHECKBOX;
    uic_classic_paint_button(&other_role, &painter);
    CHECK(recording.count == 0);

    UicWidgetInfo clipped = info;
    clipped.entry.clip.width = 0;
    uic_classic_paint_button(&clipped, &painter);
    CHECK(recording.count == 0);
}

int main(void)
{
    UicContext *ui = uic_create(100, 100);
    CHECK(ui);
    const UicId panel = uic_add(ui, (UicNode){.bounds = {12.5f, 21.25f, 11, 8}, .clip_children = true});
    CHECK(panel);
    const UicId button = uic_button(ui, (UicWidgetSpec){panel, {-2, -1, 20, 14}, "Dock Tree", NULL},
                                   NULL, NULL);
    CHECK(button);
    Recording recording = {0};

    paint(ui, button, &recording);
    CHECK(recording.count == 7);
    expect_button(&recording, 0xffededed, 0xffffffff, 0xff707070, 0xff000000, 0);

    CHECK(uic_pointer(ui, UIC_POINTER_MOVE, 16, 25));
    paint(ui, button, &recording);
    CHECK(recording.count == 7);
    expect_button(&recording, 0xfff5f5f5, 0xffffffff, 0xff707070, 0xff000000, 0);

    CHECK(uic_pointer(ui, UIC_POINTER_DOWN, 16, 25));
    paint(ui, button, &recording);
    expect_button(&recording, 0xffdadada, 0xff777777, 0xffffffff, 0xff000000, 1);
    expect_focus(&recording);

    CHECK(uic_pointer(ui, UIC_POINTER_UP, 16, 25));
    uic_pointer(ui, UIC_POINTER_LEAVE, 0, 0);
    paint(ui, button, &recording);
    expect_button(&recording, 0xffededed, 0xffffffff, 0xff707070, 0xff000000, 0);
    expect_focus(&recording);

    uic_set_enabled(ui, button, false);
    CHECK(!uic_pointer(ui, UIC_POINTER_MOVE, 16, 25));
    paint(ui, button, &recording);
    CHECK(recording.count == 7);
    expect_button(&recording, 0xffededed, 0xffffffff, 0xff707070, 0xff808080, 0);

    check_unsupported(ui, button);
    uic_destroy(ui);
    return EXIT_SUCCESS;
}
