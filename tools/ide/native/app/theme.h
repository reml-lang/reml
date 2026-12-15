#ifndef IDE_THEME_H
#define IDE_THEME_H

#include "highlight.h"

#include <stdbool.h>
#include <stdint.h>

/* Every colour the window paints, as 0xAARRGGBB. Each theme has a light and a
 * dark form, so the appearance and the theme are chosen separately. */
typedef struct {
    /* The editor. */
    uint32_t background, foreground, selection, caret;
    uint32_t found; /* Behind other matches of a search. */
    uint32_t tokens[HIGHLIGHT_COLORS];
    /* The file list, status line, output and completion list around it. */
    uint32_t tree, status, panel, separator, current, popup, popup_selected;
    uint32_t dim, error, warning, location;
} ide_theme;

enum { THEME_COUNT = 3 };

/* An unknown theme gives the first one. */
const ide_theme *theme_get(int theme, bool dark);
const char *theme_title(int theme);   /* Shown to the user. */
const char *theme_name(int theme);    /* Stored in the preferences. */
int theme_find(const char *name);     /* The first theme when unknown. */

#endif
