#ifndef IDE_TABS_H
#define IDE_TABS_H

#include "disk.h"
#include "editor.h"
#include "highlight.h"
#include "problems.h"

#include <stddef.h>
#include <stdint.h>

/* The open documents, one of them active, and where their tabs lie in a bar.
 * It has no window dependency. */

typedef struct {
    editor *ed;
    ide_file file;
    highlight *colors;         /* NULL while colouring is off. */
    problems *found;
    disk_memory disk;
    disk_state notice;         /* What the status line says about the file. */
    uint64_t notice_version;
    uint64_t seen_version;     /* The text last scheduled for analysis. */
    bool discard;              /* Not to be saved, answered while quitting. */
    uint64_t backup_id;        /* Names its kept text, zero until then. */
    editor_view back;          /* Where a jump to a definition started, */
    bool has_back;             /* once there was one. */
    double x, width;           /* In the bar, before scrolling. */
    uint64_t measured;         /* A hash of the label last measured, */
    double label_width;        /* and its width. */
} tab;

typedef struct tabs tabs;

tabs *tabs_create(void);
/* Destroys every tab and what it holds. */
void tabs_destroy(tabs *list);

/* Adds a tab after the active one without activating it, except for the first.
 * It owns the editor and the problems from then on. NULL on failure, when the
 * caller keeps them. */
tab *tabs_add(tabs *list, editor *ed, problems *found);
size_t tabs_count(const tabs *list);
tab *tabs_at(const tabs *list, size_t index);
tab *tabs_active(const tabs *list);
void tabs_activate(tabs *list, tab *which);
/* Destroys a tab. If it was active, the one to its right becomes active, or
 * the one to its left for the last. */
void tabs_close(tabs *list, tab *which);
/* The tab step places from the active one, going round. */
tab *tabs_next(const tabs *list, int step);
/* The tab showing a resolved path, or NULL. */
tab *tabs_find(const tabs *list, const char *path);
/* Untitled, unedited and empty, so that opening a file may take its place. */
bool tab_blank(const tab *which);
/* The file's name, followed by its folder when another tab has the same name. */
void tabs_label(const tabs *list, const tab *which, char *out, size_t size);

/* Sets x and width of every tab for a bar this wide, from the widths of their
 * labels, and keeps the active tab in view after it changed. */
void tabs_arrange(tabs *list, double width, double (*measure)(void *context, const char *label),
                  void *context);
double tabs_offset(const tabs *list); /* How far the bar is scrolled. */
void tabs_scroll(tabs *list, double delta);
/* Moves a dragged tab to where its left edge now is, in the coordinates of the
 * bar before scrolling. It passes a neighbour once it covers that one's middle,
 * so that it does not jump back. Returns whether the order changed. */
bool tabs_drag(tabs *list, tab *which, double left);
/* The tab at a position in the bar, and whether that is on its close button. */
tab *tabs_hit(const tabs *list, double x, bool *close);

#endif
