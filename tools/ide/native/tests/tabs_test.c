#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "tabs.h"

#define CHECK(expression) do { \
    if (!(expression)) { \
        fprintf(stderr, "line %d: %s\n", __LINE__, #expression); \
        exit(EXIT_FAILURE); \
    } \
} while (0)

static int measurements;

static double ten_per_byte(void *context, const char *label)
{
    (void)context;
    ++measurements;
    return 10.0 * (double)strlen(label);
}

static tab *add(tabs *list, const char *path)
{
    editor *ed = editor_create("", 0);
    problems *found = problems_create();
    CHECK(ed && found);
    tab *added = tabs_add(list, ed, found);
    CHECK(added);
    if (path) added->file.path = strdup(path);
    return added;
}

static bool label_is(const tabs *list, const tab *which, const char *expected)
{
    char label[512];
    tabs_label(list, which, label, sizeof(label));
    return !strcmp(label, expected);
}

int main(void)
{
    tabs *list = tabs_create();
    CHECK(list && !tabs_count(list) && !tabs_active(list) && !tabs_next(list, 1));

    /* The first is active. Others go after the active one. */
    tab *a = add(list, "/p/one/main.reml");
    CHECK(tabs_active(list) == a);
    tab *b = add(list, NULL);
    tab *c = add(list, "/p/two/util.reml");
    CHECK(tabs_at(list, 0) == a && tabs_at(list, 1) == c && tabs_at(list, 2) == b && tabs_active(list) == a);

    CHECK(tabs_next(list, 1) == c && tabs_next(list, -1) == b && tabs_next(list, 3) == a);
    CHECK(tabs_find(list, "/p/two/util.reml") == c && !tabs_find(list, "/p/two") && !tabs_find(list, NULL));
    CHECK(tab_blank(b) && !tab_blank(a));
    editor_insert(b->ed, "x", 1);
    CHECK(!tab_blank(b));

    CHECK(label_is(list, a, "main.reml") && label_is(list, b, "無題"));
    tab *d = add(list, "/p/two/main.reml");
    CHECK(label_is(list, a, "main.reml — one") && label_is(list, d, "main.reml — two"));
    CHECK(label_is(list, c, "util.reml"));

    /* Closing the active tab moves right, then left from the end. */
    tabs_activate(list, d); /* a d c b */
    tabs_close(list, d);
    CHECK(tabs_active(list) == c && tabs_count(list) == 3 && label_is(list, a, "main.reml"));
    tabs_activate(list, b);
    tabs_close(list, b);
    CHECK(tabs_active(list) == c);
    tabs_close(list, a);
    CHECK(tabs_active(list) == c && tabs_count(list) == 1);

    /* Widths have limits, and the active tab is kept in view. */
    tab *e = add(list, "/p/a_name_that_is_far_longer_than_a_tab_may_be.reml");
    tab *f = add(list, "/p/x");
    tabs_arrange(list, 200, ten_per_byte, NULL); /* c f e: both were added beside c. */
    CHECK(c->width == 146 && e->width == 240 && f->width == 90 && f->x == 146 && e->x == 236);
    CHECK(tabs_offset(list) == 0);
    const int measured = measurements;
    tabs_arrange(list, 200, ten_per_byte, NULL);
    CHECK(measured == 3 && measurements == measured); /* Unchanged labels are remembered. */
    tabs_activate(list, e);
    tabs_arrange(list, 200, ten_per_byte, NULL);
    CHECK(tabs_offset(list) == e->x);
    tabs_scroll(list, 10000);
    CHECK(tabs_offset(list) == e->x + e->width - 200);
    /* Scrolling away stays until the active tab changes. */
    tabs_arrange(list, 200, ten_per_byte, NULL);
    CHECK(tabs_offset(list) == e->x + e->width - 200);
    tabs_scroll(list, -10000);
    CHECK(tabs_offset(list) == 0);

    bool close = true;
    CHECK(tabs_hit(list, 10, &close) == c && !close);
    CHECK(tabs_hit(list, c->width - 5, &close) == c && close);
    CHECK(tabs_hit(list, c->width, &close) == f && !close);
    tabs_arrange(list, 2000, ten_per_byte, NULL);
    CHECK(!tabs_hit(list, 1500, &close) && !close);

    /* Dragging. c (146), f (90) and e (240) lie in this order. */
    tabs_activate(list, c);
    CHECK(!tabs_drag(list, c, 0) && !tabs_drag(list, c, 45));
    CHECK(tabs_drag(list, c, 46) && tabs_at(list, 0) == f && tabs_at(list, 1) == c);
    CHECK(f->x == 0 && c->x == 90 && tabs_active(list) == c);
    /* The same place does not move it back, though one point to the left does. */
    CHECK(!tabs_drag(list, c, 46) && !tabs_drag(list, c, 45));
    CHECK(tabs_drag(list, c, 44) && tabs_at(list, 0) == c);
    /* Far moves pass several tabs, and stop at the ends. */
    CHECK(tabs_drag(list, c, 10000) && tabs_at(list, 2) == c && c->x == 330 && e->x == 90);
    CHECK(tabs_drag(list, c, -10000) && tabs_at(list, 0) == c && c->x == 0 && f->x == 146 && e->x == 236);
    tabs_arrange(list, 2000, ten_per_byte, NULL);
    CHECK(c->x == 0 && f->x == 146 && e->x == 236);
    tabs_close(list, f);
    CHECK(!tabs_drag(list, f, 0)); /* Closed while it was being dragged. */

    tabs_destroy(list);
    return EXIT_SUCCESS;
}
