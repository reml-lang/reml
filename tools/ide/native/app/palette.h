#ifndef IDE_PALETTE_H
#define IDE_PALETTE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include <libcocoa/native.h>

/* One input field with a list under it, shown over the editor only while it
 * is used: for going to a line, opening a file and searching the folder. The
 * field is a native control, so that input methods, the clipboard and undo work
 * in it as elsewhere. The list is only data here: the window paints it on its
 * surface, as it does the completion list. The caller decides what the rows are. */

typedef struct palette palette;

typedef struct {
    void (*changed)(void *context);                  /* The text in the field. */
    void (*accept)(void *context, ptrdiff_t row);    /* Return or a click; -1 without a row. */
    void (*close)(void *context);                    /* Escape. */
    void (*moved)(void *context);                    /* The selection or the rows changed. */
} palette_actions;

typedef struct {
    double x, y, width, height;
} palette_rect;

/* Adds a hidden palette to the view, over what is already there. */
palette *palette_create(libcocoa_ref parent, const palette_actions *actions, void *context);
void palette_destroy(palette *box);

/* The background behind the field, as 0xAARRGGBB. */
void palette_set_background(palette *box, uint32_t argb);
/* The height of one row of the list, in points. */
void palette_set_row_height(palette *box, double height);

/* Shows it with an empty field and no rows, and moves to the field. */
void palette_show(palette *box, const char *placeholder);
void palette_hide(palette *box);
bool palette_shown(const palette *box);
/* Centres it at the top of this part of the parent, in points from its top left. */
void palette_place(palette *box, double x, double y, double width);

/* Copies that the caller frees. */
char *palette_copy_text(const palette *box);
void palette_set_text(palette *box, const char *text);
/* Replaces the rows, selecting the first. The status is a line under them. */
void palette_set_rows(palette *box, const char *const *rows, size_t count, const char *status);
ptrdiff_t palette_selected(const palette *box);
void palette_select(palette *box, size_t row);

/* What to paint: the rows that fit and then the status line, below the field.
 * `first` is the index of the top row. The area is empty while it is hidden. */
palette_rect palette_list_area(const palette *box);
size_t palette_first(const palette *box);
size_t palette_visible(const palette *box);
const char *palette_row(const palette *box, size_t index);
const char *palette_status(const palette *box);
/* The row under a point, or -1. */
ptrdiff_t palette_row_at(const palette *box, double x, double y);

#endif
