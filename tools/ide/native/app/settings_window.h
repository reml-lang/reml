#ifndef IDE_SETTINGS_WINDOW_H
#define IDE_SETTINGS_WINDOW_H

#include "settings.h"

/* The settings window, with native controls. Main thread only. */

typedef struct settings_window settings_window;
typedef void (*settings_changed)(void *context, ide_settings settings);

/* The callback runs as soon as a choice changes. */
settings_window *settings_window_create(ide_settings settings, settings_changed changed, void *context);
/* Reflects a change made elsewhere, such as from a menu. */
void settings_window_set_line_numbers(settings_window *window, bool shown);
void settings_window_set_font_size(settings_window *window, int size);
/* Closes the window if it has the keyboard, and says whether it did. NULL has
 * no window. */
bool settings_window_close_if_key(settings_window *window);
/* Shows the window, or brings it forward. */
void settings_window_show(settings_window *window);

#endif
