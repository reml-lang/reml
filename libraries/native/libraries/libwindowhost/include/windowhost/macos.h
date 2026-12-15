#ifndef WINDOWHOST_MACOS_H
#define WINDOWHOST_MACOS_H

#include <windowhost/windowhost.h>

#ifdef __OBJC__
@class NSWindow;
@class NSView;
typedef NSWindow *wh_macos_window_ref;
typedef NSView *wh_macos_view_ref;
#else
typedef void *wh_macos_window_ref;
typedef void *wh_macos_view_ref;
#endif

#ifdef __cplusplus
extern "C" {
#endif

/* Borrow on the main thread until closing begins. The host can attach
   subviews or present a sheet. Window ownership, the content view and the
   delegate stay with the library. Both functions return nil during and after
   close. The C handle must still be valid. */
wh_macos_window_ref wh_macos_window(const wh_window *window);
wh_macos_view_ref wh_macos_content_view(const wh_window *window);

/* Creates a borderless, key-capable palette attached to an existing AppKit
   window. Call on the main thread. options->owner must be NULL. The parent and
   its delegate remain under host ownership. Minimizing the parent temporarily
   hides the palette. Closing the parent closes the palette and sends WH_CLOSED.
   The caller owns the palette handle through wh_window_destroy. */
wh_result wh_macos_palette_create(wh_context *context, wh_macos_window_ref parent,
                                  const wh_window_options *options, wh_window **out);

/* Manages an initially hidden child window whose style, views and delegate
   are supplied by the host. Set releasedWhenClosed to NO before attachment.
   Apply show, focus and close through the returned
   handle. The parent remains under host ownership. The window's delegate
   remains its host delegate throughout. options->owner must be NULL. */
wh_result wh_macos_attach_child(wh_context *context, wh_macos_window_ref parent, wh_macos_window_ref child,
                                const wh_window_options *options, wh_window **out);

/* Moves the content origin in AppKit screen points, measured from the bottom
   left of the primary screen. The live window may be hidden. */
wh_result wh_macos_set_content_origin(wh_window *window, double x, double y);

#ifdef __cplusplus
}
#endif

#endif
