#ifndef LIBCOCOA_APPKIT_OPEN_PANEL_H
#define LIBCOCOA_APPKIT_OPEN_PANEL_H

#include "save_panel.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Returns an unowned open panel. Use it on the main thread. */
id NSOpenPanel_openPanel(void);
void NSOpenPanel_setCanChooseFiles(id panel, BOOL allowed);
void NSOpenPanel_setCanChooseDirectories(id panel, BOOL allowed);
void NSOpenPanel_setAllowsMultipleSelection(id panel, BOOL allowed);

#ifdef __cplusplus
}
#endif

#endif
