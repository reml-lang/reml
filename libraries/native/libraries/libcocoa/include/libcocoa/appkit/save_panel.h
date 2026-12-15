#ifndef LIBCOCOA_APPKIT_SAVE_PANEL_H
#define LIBCOCOA_APPKIT_SAVE_PANEL_H

#include "modal.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Returns an unowned save panel. Use it on the main thread. */
id NSSavePanel_savePanel(void);
/* macOS 10.6+. The save panel copies the non-nil NSString filename. */
void NSSavePanel_setNameFieldStringValue(id panel, id name);
/* macOS 10.6+. Returns the unowned NSString shown in the filename field. */
id NSSavePanel_nameFieldStringValue(id panel);

/* Applies to open and save panels. Configure before running the panel. */
void NSSavePanel_setDirectoryURL(id panel, id url);
/* Runs on the main thread and returns the AppKit modal response. */
NSModalResponse NSSavePanel_runModal(id panel);
/* Borrowed URL for a successful single selection or save destination.
 * Read it after NSModalResponseOK. The save destination may not yet exist. */
id NSSavePanel_URL(id panel);

#ifdef __cplusplus
}
#endif

#endif
