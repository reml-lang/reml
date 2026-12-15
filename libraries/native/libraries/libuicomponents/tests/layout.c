#include <uicomponents/layout.h>
#include <math.h>
#include <stdio.h>

#define CHECK(expr) do { if (!(expr)) { fprintf(stderr, "%d: %s\n", __LINE__, #expr); return 1; } } while (0)

static bool click(UicContext *ui, UicId id, UicAction action, void *data)
{
    (void)ui;
    (void)id;
    if (action != UIC_ACTION_ACTIVATE) return false;
    ++*(int *)data;
    return true;
}

int main(void)
{
    UicLayout cells[] = {
        {.preferred = {40, 28}, .minimum = {20, 0}},
        {.preferred = {20, 28}, .grow = 1},
        {.preferred = {20, 28}, .grow = 3},
    };
    UicLayout row = {.direction = UIC_ROW, .children = cells, .count = 3, .padding = 4, .gap = 2};
    CHECK(uic_layout(&row, (UicRect){10, 20, 132, 40}));
    CHECK(row.measured.width == 92 && row.measured.height == 36);
    CHECK(cells[0].bounds.x == 14 && cells[0].bounds.height == 32);
    CHECK(cells[1].bounds.width == 30 && cells[2].bounds.width == 50);
    CHECK(cells[2].bounds.x == 88);
    CHECK(uic_layout(&row, (UicRect){0, 0, 62, 40}));
    CHECK(cells[0].bounds.width == 30 && cells[1].bounds.width == 10);
    CHECK(uic_layout(&row, (UicRect){0, 0, 0, 0}));
    CHECK(cells[0].clip.width == 0 && cells[0].clip.height == 0);
    UicLayout layers[] = {
        {.direction = UIC_COLUMN, .children = cells, .count = 3, .scroll = true, .offset = 200},
        {.preferred = {6, 8}},
    };
    UicLayout stack = {.direction = UIC_STACK, .children = layers, .count = 2};
    CHECK(uic_layout(&stack, (UicRect){0, 0, 100, 42}));
    CHECK(layers[0].scroll_limit == 42 && layers[1].bounds.height == 42);
    CHECK(cells[0].clip.height == 0 && cells[1].clip.height == 14);
    CHECK(cells[2].bounds.y == 14 && cells[2].clip.height == 28);
    CHECK(!uic_layout(&stack, (UicRect){0, 0, NAN, 32}));
    UicLayout cycle = {.direction = UIC_ROW, .children = &cycle, .count = 1};
    CHECK(!uic_layout(&cycle, (UicRect){0, 0, 10, 20}));

    UicContext *ui = uic_create(100, 42);
    const UicBehavior button = {.action = click};
    int calls = 0;
    UicNode node = {.bounds = cells[2].clip, .data = &calls, .behavior = &button};
    UicId a = uic_add(ui, node), b = uic_add(ui, node);
    CHECK(a && b && uic_hit(ui, 1, 15) == b);
    CHECK(uic_set_focus(ui, b));
    CHECK(uic_move_before(ui, b, a) && uic_hit(ui, 1, 15) == a);
    CHECK(uic_focus(ui) == b && uic_first_child(ui, UIC_NONE) == b);
    CHECK(uic_move_before(ui, b, UIC_NONE));
    CHECK(uic_pointer(ui, UIC_POINTER_DOWN, 1, 15));
    CHECK(uic_move_before(ui, b, a) && uic_move_before(ui, b, UIC_NONE));
    CHECK(uic_pointer(ui, UIC_POINTER_UP, 1, 15) && calls == 1);
    CHECK(uic_pointer(ui, UIC_POINTER_DOWN, 1, 15));
    uic_remove(ui, b);
    uic_pointer(ui, UIC_POINTER_UP, 1, 15);
    CHECK(calls == 1 && uic_focus(ui) != b && !uic_move_before(ui, a, b));
    uic_destroy(ui);
    return 0;
}
