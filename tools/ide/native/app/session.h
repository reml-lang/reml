#ifndef IDE_SESSION_H
#define IDE_SESSION_H

#include "tabs.h"

#include <stdbool.h>
#include <stddef.h>

/* Keeps the open tabs and the text not yet saved on disk, so that the next
 * start brings them back even after a crash. It has no window dependency.
 *
 * Every running instance writes to its own folder under the given one and holds
 * a lock there, so only what instances that have ended left behind is taken
 * over. Writes survive the process being killed, not a loss of power. */

typedef struct session session;

/* Creates the folders as needed, readable by the user only. */
session *session_open(const char *directory);
/* Releases the lock and leaves what was written for the next start. */
void session_close(session *s);

/* Takes over what ended instances left: every unsaved text, and the other tabs,
 * the folder and the active tab of the most recently written one. add makes an
 * empty tab for each. With a folder asked for that is not the remembered one,
 * only unsaved text returns. Returns the number of tabs made, activating the
 * remembered one; *folder receives a copy that the caller frees, or NULL.
 *
 * What was taken over is removed by the next successful write. What cannot be
 * restored is moved to the "unrecovered" folder instead. */
size_t session_restore(session *s, tabs *list, tab *(*add)(void *context), void *context,
                       const char *asked_folder, char **folder);

/* Whether a write would change anything. Cheap enough to ask after every
 * change. */
bool session_stale(const session *s, const tabs *list, const tab *active, const char *folder);
/* Writes what changed. When quitting, tabs marked to be discarded lose their
 * unsaved text. False when something could not be written, which leaves the
 * previous state in place. */
bool session_write(session *s, const tabs *list, const tab *active, const char *folder, bool quitting);

#endif
