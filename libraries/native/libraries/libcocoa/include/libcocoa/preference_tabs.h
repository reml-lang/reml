#ifndef LIBCOCOA_PREFERENCE_TABS_H
#define LIBCOCOA_PREFERENCE_TABS_H

#include "native.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
    const char *title;  /* The tab's label, and the window title while shown. */
    const char *symbol; /* An SF Symbol name for the icon, or NULL. */
    libcocoa_ref view;  /* A detached view, sized by Auto Layout. */
} libcocoa_preference_pane;

/* Main thread, macOS 11+. Makes a window a settings window: tabs with icons in
 * the title bar, each showing one pane. The window gets a fixed content width,
 * takes the height of the shown pane while keeping its top edge, and can no
 * longer be resized, zoomed or minimized. The first pane is shown. Titles are
 * copied and views retained for as long as the window lives. Returns false,
 * changing nothing, for invalid input or a window that already has a toolbar. */
bool libcocoa_window_set_preference_tabs(libcocoa_ref window, const libcocoa_preference_pane *panes,
                                         size_t count, double width);
/* Shows a zero-based pane, as clicking its tab does. */
bool libcocoa_window_select_preference_tab(libcocoa_ref window, size_t index);
/* The shown pane, or -1 for a window without these tabs. */
long libcocoa_window_preference_tab(libcocoa_ref window);

#ifdef __cplusplus
}
#endif

#endif
