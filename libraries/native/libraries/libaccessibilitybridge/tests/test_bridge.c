#include <accessibilitybridge/recording.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(x) do { if (!(x)) { fprintf(stderr, "line %d: %s\n", __LINE__, #x); exit(1); } } while (0)

typedef struct { ab_bridge *bridge; unsigned actions; } state;

static bool action(void *context, ab_id id, ab_action verb)
{
    state *s = context;
    CHECK(id == 3 && verb == AB_PRESS);
    const ab_node *root = ab_find(s->bridge, 1), *button = ab_find(s->bridge, id);
    ab_node next[] = {*root, *button};
    next[1].state = AB_CHECKABLE | AB_CHECKED;
    CHECK(ab_replace(s->bridge, next, 2, 1, id) == AB_OK);
    CHECK(ab_destroy(s->bridge) == AB_BUSY);
    ++s->actions;
    return true;
}

static bool event(ab_recording *recording, ab_id id, unsigned bit)
{
    size_t count;
    bool lost;
    const ab_event *events = ab_recording_events(recording, &count, &lost);
    CHECK(!lost);
    for (size_t i = 0; i < count; ++i)
        if (events[i].id == id && events[i].changes & bit) return true;
    return false;
}

int main(void)
{
    state s = {0};
    s.bridge = ab_create(action, &s);
    CHECK(s.bridge);
    ab_recording *recording = ab_record(s.bridge);
    CHECK(recording);
    char name[] = "開く";
    const ab_node root = {1, 0, "Window", AB_GROUP, {0, 0, 120, 100}, 0, 0};
    const ab_node disabled = {8, 1, "Unavailable", AB_MENU_ITEM, {0, 0, 30, 20}, AB_DISABLED, AB_PRESS};
    const ab_node checkbox = {3, 1, name, AB_CHECKBOX, {0, 0, 40, 20}, AB_CHECKABLE, AB_PRESS | AB_FOCUS};
    ab_node input[] = {disabled, root, checkbox};
    CHECK(ab_replace(s.bridge, input, 3, 1, 3) == AB_OK);
    name[0] = 0;
    CHECK(strcmp(ab_find(s.bridge, 3)->name, "開く") == 0);
    CHECK(ab_request(s.bridge, 8, AB_PRESS) == AB_REJECTED);
    CHECK(ab_visible(s.bridge, 8) && ab_hit(s.bridge, 9, 8) == 3);
    size_t count;
    const ab_id *children = ab_children(s.bridge, 1, &count);
    CHECK(count == 2 && children[0] == 8 && children[1] == 3);

    input[2] = input[0];
    CHECK(ab_replace(s.bridge, input, 3, 1, 3) == AB_INVALID);
    input[2] = *ab_find(s.bridge, 3);
    input[0].parent = 99;
    CHECK(ab_replace(s.bridge, input, 3, 1, 3) == AB_INVALID);
    input[0].parent = 3;
    input[2].parent = 8;
    CHECK(ab_replace(s.bridge, input, 3, 1, 3) == AB_INVALID);
    input[0].parent = 1;
    input[2].parent = 1;
    input[0].name = "\xed\xa0\x80";
    CHECK(ab_replace(s.bridge, input, 3, 1, 3) == AB_INVALID);
    input[0] = disabled;
    CHECK(ab_replace(s.bridge, input, 3, 1, 99) == AB_INVALID);
    input[0].state |= AB_HIDDEN;
    CHECK(ab_replace(s.bridge, input, 3, 1, 8) == AB_INVALID);
    input[0].bounds.width = INFINITY;
    CHECK(ab_replace(s.bridge, input, 3, 1, 3) == AB_INVALID);
    CHECK(ab_count(s.bridge) == 3 && ab_focus(s.bridge) == 3);

    ab_recording_reset(recording);
    CHECK(ab_request(s.bridge, 3, AB_PRESS) == AB_OK);
    CHECK(ab_count(s.bridge) == 2 && ab_find(s.bridge, 3)->state & AB_CHECKED && s.actions == 1);
    CHECK(event(recording, 3, AB_CHANGED_CHECK) && event(recording, 8, AB_REMOVED));
    CHECK(!event(recording, 3, AB_REMOVED) && !event(recording, 3, AB_ADDED));
    CHECK(ab_request(s.bridge, 8, AB_PRESS) == AB_GONE);
    input[0] = disabled;
    input[2] = *ab_find(s.bridge, 3);
    CHECK(ab_replace(s.bridge, input, 3, 1, 3) == AB_INVALID);

    const ab_node menu[] = {root, {33, 1, "Actions", AB_MENU, {10, 10, 40, 40}, 0, AB_COLLAPSE},
        {34, 33, "Disabled item", AB_MENU_ITEM, {10, 55, 40, 15}, AB_DISABLED, AB_PRESS}};
    CHECK(ab_replace(s.bridge, menu, 3, 1, 33) == AB_OK);
    CHECK(event(recording, 33, AB_CHANGED_MENU) && event(recording, 33, AB_CHANGED_FOCUS));
    CHECK(ab_hit(s.bridge, 15, 56) == 34 && ab_request(s.bridge, 34, AB_PRESS) == AB_REJECTED);
    ab_node hidden[] = {menu[0], menu[1], menu[2]};
    hidden[1].state = AB_HIDDEN;
    CHECK(ab_replace(s.bridge, hidden, 3, 1, 1) == AB_OK);
    CHECK(!ab_visible(s.bridge, 34) && event(recording, 33, AB_CHANGED_VISIBILITY));
    CHECK(ab_request(s.bridge, 34, AB_PRESS) == AB_REJECTED);

    CHECK(ab_disconnect(s.bridge) == AB_OK && ab_count(s.bridge) == 0);
    CHECK(ab_request(s.bridge, 34, AB_PRESS) == AB_GONE);
    CHECK(ab_replace(s.bridge, menu, 3, 1, 33) == AB_GONE && event(recording, 0, AB_DISCONNECTED));
    CHECK(ab_destroy(s.bridge) == AB_OK && ab_recording_destroy(recording) == AB_OK);
}
