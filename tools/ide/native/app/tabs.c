#include "tabs.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* The label has margins, and the modified dot and close button after it. */
static const double EXTRA = 56, MIN_WIDTH = 90, MAX_WIDTH = 240, CLOSE_WIDTH = 24;

struct tabs {
    tab **items;
    size_t count, capacity;
    tab *active;
    double offset, width, content;
    bool reveal; /* The active tab is to be brought into view. */
};

tabs *tabs_create(void) { return calloc(1, sizeof(tabs)); }

static void free_tab(tab *which)
{
    editor_set_highlighter(which->ed, NULL, NULL);
    highlight_destroy(which->colors);
    problems_destroy(which->found);
    editor_destroy(which->ed);
    file_close(&which->file);
    free(which);
}

void tabs_destroy(tabs *list)
{
    if (!list) return;
    for (size_t i = 0; i < list->count; ++i) free_tab(list->items[i]);
    free(list->items);
    free(list);
}

size_t tabs_count(const tabs *list) { return list->count; }
tab *tabs_at(const tabs *list, size_t index) { return index < list->count ? list->items[index] : NULL; }
tab *tabs_active(const tabs *list) { return list->active; }

static size_t index_of(const tabs *list, const tab *which)
{
    size_t index = 0;
    while (index < list->count && list->items[index] != which) ++index;
    return index;
}

tab *tabs_add(tabs *list, editor *ed, problems *found)
{
    if (list->count == list->capacity) {
        const size_t capacity = list->capacity ? list->capacity * 2 : 8;
        tab **items = realloc(list->items, capacity * sizeof(*items));
        if (!items) return NULL;
        list->items = items;
        list->capacity = capacity;
    }
    tab *added = calloc(1, sizeof(*added));
    if (!added) return NULL;
    added->ed = ed;
    added->found = found;
    const size_t at = list->count ? index_of(list, list->active) + 1 : 0;
    memmove(list->items + at + 1, list->items + at, (list->count - at) * sizeof(*list->items));
    list->items[at] = added;
    ++list->count;
    if (!list->active) {
        list->active = added;
        list->reveal = true;
    }
    return added;
}

void tabs_activate(tabs *list, tab *which)
{
    if (index_of(list, which) == list->count) return;
    list->active = which;
    list->reveal = true;
}

void tabs_close(tabs *list, tab *which)
{
    const size_t index = index_of(list, which);
    if (index == list->count) return;
    memmove(list->items + index, list->items + index + 1, (list->count - index - 1) * sizeof(*list->items));
    --list->count;
    if (list->active == which) {
        list->active = list->count ? list->items[index < list->count ? index : list->count - 1] : NULL;
        list->reveal = true;
    }
    free_tab(which);
}

tab *tabs_next(const tabs *list, int step)
{
    if (!list->count) return NULL;
    const long count = (long)list->count;
    return list->items[((long)index_of(list, list->active) + step % count + count) % count];
}

tab *tabs_find(const tabs *list, const char *path)
{
    for (size_t i = 0; path && i < list->count; ++i) {
        const char *other = list->items[i]->file.path;
        if (other && !strcmp(other, path)) return list->items[i];
    }
    return NULL;
}

bool tab_blank(const tab *which)
{
    return !which->file.path && !editor_modified(which->ed) && !doc_length(editor_document(which->ed));
}

void tabs_label(const tabs *list, const tab *which, char *out, size_t size)
{
    const char *name = file_name(&which->file);
    if (!name) {
        snprintf(out, size, "無題");
        return;
    }
    bool shared = false;
    for (size_t i = 0; i < list->count && !shared; ++i) {
        const char *other = file_name(&list->items[i]->file);
        shared = list->items[i] != which && other && !strcmp(other, name);
    }
    const char *end = name - 1, *from = end;
    while (shared && from > which->file.path && from[-1] != '/') --from;
    if (shared && end > from) snprintf(out, size, "%s — %.*s", name, (int)(end - from), from);
    else snprintf(out, size, "%s", name);
}

static uint64_t hash_of(const char *text)
{
    uint64_t hash = 14695981039346656037u;
    for (; *text; ++text) hash = (hash ^ (unsigned char)*text) * 1099511628211u;
    return hash;
}

static void clamp_offset(tabs *list)
{
    if (list->offset > list->content - list->width) list->offset = list->content - list->width;
    if (list->offset < 0) list->offset = 0;
}

void tabs_arrange(tabs *list, double width, double (*measure)(void *context, const char *label),
                  void *context)
{
    double x = 0;
    for (size_t i = 0; i < list->count; ++i) {
        char label[512];
        tabs_label(list, list->items[i], label, sizeof(label));
        /* Measuring lays the text out, and this runs for every frame. */
        const uint64_t hash = hash_of(label);
        if (hash != list->items[i]->measured) {
            list->items[i]->measured = hash;
            list->items[i]->label_width = measure(context, label);
        }
        double wide = (double)(long)(list->items[i]->label_width + EXTRA);
        if (wide < MIN_WIDTH) wide = MIN_WIDTH;
        if (wide > MAX_WIDTH) wide = MAX_WIDTH;
        list->items[i]->x = x;
        list->items[i]->width = wide;
        x += wide;
    }
    if (width != list->width) list->reveal = true;
    list->width = width;
    list->content = x;
    if (list->reveal && list->active) {
        const tab *active = list->active;
        if (active->x + active->width > list->offset + width) list->offset = active->x + active->width - width;
        if (active->x < list->offset) list->offset = active->x;
        list->reveal = false;
    }
    clamp_offset(list);
}

double tabs_offset(const tabs *list) { return list->offset; }

void tabs_scroll(tabs *list, double delta)
{
    list->offset += delta;
    clamp_offset(list);
}

/* Exchanges a tab with the one after it. */
static void exchange(tabs *list, size_t index)
{
    tab *first = list->items[index], *second = list->items[index + 1];
    second->x = first->x;
    first->x = second->x + second->width;
    list->items[index] = second;
    list->items[index + 1] = first;
}

bool tabs_drag(tabs *list, tab *which, double left)
{
    size_t index = index_of(list, which);
    if (index == list->count) return false;
    const size_t from = index;
    while (index + 1 < list->count) {
        const tab *next = list->items[index + 1];
        if (left + which->width <= next->x + next->width / 2) break;
        exchange(list, index++);
    }
    while (index > 0) {
        const tab *previous = list->items[index - 1];
        if (left >= previous->x + previous->width / 2) break;
        exchange(list, --index);
    }
    return index != from;
}

tab *tabs_hit(const tabs *list, double x, bool *close)
{
    const double at = x + list->offset;
    for (size_t i = 0; i < list->count; ++i) {
        tab *which = list->items[i];
        if (at < which->x || at >= which->x + which->width) continue;
        *close = at >= which->x + which->width - CLOSE_WIDTH;
        return which;
    }
    *close = false;
    return NULL;
}
