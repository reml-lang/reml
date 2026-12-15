#ifndef LIBCOCOA_PATH_CONTROL_H
#define LIBCOCOA_PATH_CONTROL_H

#include "panels.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main thread, macOS 10.10+. Creates an owned, non-editable NSPathControl
 * showing the file URL. Pass NULL for an empty control. */
libcocoa_ref libcocoa_path_control_create(libcocoa_ref file_url);
/* The control copies the URL. NULL clears it. Invalid input leaves it unchanged. */
bool libcocoa_path_control_set_file(libcocoa_ref control, libcocoa_ref file_url);
/* Copies a UTF-8 placeholder displayed when the path is empty
 * (macOS 10.10+). Pass NULL to clear it. */
bool libcocoa_path_control_set_placeholder(libcocoa_ref control, const char *placeholder);
typedef enum {
    LIBCOCOA_PATH_STYLE_COMPONENTS,
    LIBCOCOA_PATH_STYLE_POPUP
} libcocoa_path_style;
/* Changes how the existing path is presented while preserving the URL
 * and the selection callback. Available from macOS 10.10. */
bool libcocoa_path_control_set_style(libcocoa_ref control, libcocoa_path_style style);
/* Registers a user action callback. NULL clears it. Keep context alive
 * while registered and until any current callback returns. */
bool libcocoa_path_control_set_callback(libcocoa_ref control, libcocoa_callback callback, void *context);
/* Read during the action callback. Returns a borrowed file URL or NULL. */
libcocoa_ref libcocoa_path_control_clicked_file(libcocoa_ref control);

#ifdef __cplusplus
}
#endif

#endif
