#ifndef LIBCOCOA_SCROLL_VIEW_H
#define LIBCOCOA_SCROLL_VIEW_H

#include "color_well.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main thread. Returns an owned NSScrollView that retains the detached
 * document view. Size the document larger than the visible area for scrolling.
 * The flags control whether the corresponding scrollbars are provided. */
libcocoa_ref libcocoa_scroll_view_create(libcocoa_ref document, bool horizontal, bool vertical);
/* Configures which scrollbar controls are provided, leaving the document
 * attached and available for programmatic scrolling. */
bool libcocoa_scroll_view_set_scrollers(libcocoa_ref scroll, bool horizontal, bool vertical);
typedef enum {
    LIBCOCOA_SCROLL_STYLE_LEGACY,
    LIBCOCOA_SCROLL_STYLE_OVERLAY
} libcocoa_scroll_style;
/* Requests the scroller style for this view (macOS 10.7+). AppKit can
 * choose another style for system preferences or a custom scroller. */
bool libcocoa_scroll_view_set_scroller_style(libcocoa_ref scroll, libcocoa_scroll_style style);
/* Insets the scrollbars by finite, nonnegative point distances
 * (macOS 10.10+). Pass all zeros to restore edge placement. */
bool libcocoa_scroll_view_set_scroller_insets(libcocoa_ref scroll, double top, double left,
                                             double bottom, double right);

/* Main thread, macOS 10.10+. Applies finite nonnegative content insets in
 * points. Disables automatic adjustment for an overlapping title bar so
 * AppKit uses the supplied values. Pass zeros for manual edge placement. */
bool libcocoa_scroll_view_set_content_insets(libcocoa_ref scroll, double top, double left,
                                            double bottom, double right);
typedef enum {
    LIBCOCOA_SCROLL_BORDER_NONE = 0,
    LIBCOCOA_SCROLL_BORDER_LINE = 1,
    LIBCOCOA_SCROLL_BORDER_BEZEL = 2,
    LIBCOCOA_SCROLL_BORDER_GROOVE = 3
} libcocoa_scroll_border;
/* Sets the visual border around the viewport. Invalid styles return false. */
bool libcocoa_scroll_view_set_border(libcocoa_ref scroll, libcocoa_scroll_border border);
/* Allows legacy-style scrollers to hide when the document fits. AppKit
 * ignores this setting for overlay scrollers (macOS 10.3+). */
bool libcocoa_scroll_view_set_autohides_scrollers(libcocoa_ref scroll, bool autohide);
/* Enables the scroll view's own background fill. Disable it to show the
 * view behind the scroll area. The document can still fill its own background. */
bool libcocoa_scroll_view_set_draws_background(libcocoa_ref scroll, bool draws_background);
typedef struct {
    double x, y, width, height;
} libcocoa_scroll_rect;
/* Writes the portion of the document exposed by the clip view, in the
 * document's own coordinates. On failure, leaves the output untouched. */
bool libcocoa_scroll_view_get_visible_rect(libcocoa_ref scroll, libcocoa_scroll_rect *visible);
/* Places a document-local point at the clip view's origin, subject to
 * AppKit's scroll limits. Returns true when the request is accepted. */
bool libcocoa_scroll_view_scroll_to(libcocoa_ref scroll, double x, double y);
/* Reveals a rectangle in the document's local coordinates. Returns true
 * if AppKit scrolled. Invalid or already visible rectangles return false. */
bool libcocoa_scroll_view_reveal(libcocoa_ref scroll, double x, double y, double width, double height);

/* Main thread, macOS 10.8+. Enables user magnification with finite, positive
 * limits. If necessary, moves the current factor within the new limits. */
bool libcocoa_scroll_view_enable_magnification(libcocoa_ref scroll, double minimum, double maximum);
/* Returns the factor, or NaN when magnification is unavailable. */
double libcocoa_scroll_view_magnification(libcocoa_ref scroll);
/* A factor outside the native limits leaves the current factor unchanged. */
bool libcocoa_scroll_view_set_magnification(libcocoa_ref scroll, double factor);

/* Main thread. Sets arrow-key and line-scroll distances for the horizontal
 * and vertical axes in finite positive points. */
bool libcocoa_scroll_view_set_line_scroll(libcocoa_ref scroll, double horizontal, double vertical);

/* Main thread. Sets the overlap between pages when using page scrolling.
 * Both values are finite, nonnegative point distances. */
bool libcocoa_scroll_view_set_page_overlap(libcocoa_ref scroll, double horizontal, double vertical);

/* Main thread, macOS 10.8+. Sets a factor within the current limits,
 * anchored to a finite document point. AppKit constrains scrolling near edges. */
bool libcocoa_scroll_view_set_magnification_at(libcocoa_ref scroll, double factor, double x, double y);

/* Main thread, macOS 10.8+. Centers and fits a finite document rectangle
 * with positive dimensions, within the current magnification limits. */
bool libcocoa_scroll_view_magnify_to_fit(libcocoa_ref scroll, double x, double y, double width, double height);

/* Main thread, macOS 10.8+. Enables or disables user zoom gestures.
 * Programmatic zoom and the current factor and limits are preserved. */
bool libcocoa_scroll_view_set_magnification_gestures(libcocoa_ref scroll, bool allowed);

/* Main thread, macOS 10.7+. Controls whether AppKit interprets scroll
 * gestures along their predominant axis. Pass false for free two-axis panning. */
bool libcocoa_scroll_view_set_predominant_axis(libcocoa_ref scroll, bool enabled);

/* Main thread. Sets a finite sRGB RGBA background. NULL restores the
 * system text background color. The draws-background setting is preserved. */
bool libcocoa_scroll_view_set_background_color(libcocoa_ref scroll, const libcocoa_rgba *color);

typedef enum {
    LIBCOCOA_SCROLL_KNOB_DEFAULT,
    LIBCOCOA_SCROLL_KNOB_DARK,
    LIBCOCOA_SCROLL_KNOB_LIGHT,
} libcocoa_scroll_knob_style;

/* Main thread, macOS 10.7+. Sets the appearance of overlay scroller knobs.
 * The scroller style and scroll position are preserved. */
bool libcocoa_scroll_view_set_knob_style(libcocoa_ref scroll, libcocoa_scroll_knob_style style);


/* Main thread. Replaces the document view and retains the new one. Use a
 * detached view or NULL to clear the scroll view. Scroller and zoom settings
 * are preserved. AppKit constrains the origin for the new document. */
bool libcocoa_scroll_view_set_document(libcocoa_ref scroll, libcocoa_ref document);


typedef struct { double width, height; } libcocoa_scroll_size;
/* Main thread. Reads the viewport's size in points, even when magnified.
 * This is independent of the rectangle in document coordinates. */
bool libcocoa_scroll_view_get_content_size(libcocoa_ref scroll, libcocoa_scroll_size *size);


typedef enum {
    LIBCOCOA_SCROLL_TOP,
    LIBCOCOA_SCROLL_BOTTOM,
} libcocoa_scroll_vertical_edge;
/* Main thread. Scrolls vertically to the selected document edge, following
 * its coordinate orientation and keeping the current horizontal position. */
bool libcocoa_scroll_view_go_to_edge(libcocoa_ref scroll, libcocoa_scroll_vertical_edge edge);


typedef enum {
    LIBCOCOA_SCROLL_ELASTIC_AUTOMATIC,
    LIBCOCOA_SCROLL_ELASTIC_NONE,
    LIBCOCOA_SCROLL_ELASTIC_ALLOWED,
} libcocoa_scroll_elasticity;
/* Main thread, macOS 10.7+. Sets the elasticity independently for the
 * horizontal and vertical scroll axes. */
bool libcocoa_scroll_view_set_elasticity(libcocoa_ref scroll, libcocoa_scroll_elasticity horizontal,
                                        libcocoa_scroll_elasticity vertical);


/* Main thread, macOS 10.10+. Chooses whether AppKit automatically manages
 * the scroll view's content insets around overlapping window chrome. */
bool libcocoa_scroll_view_set_automatic_content_insets(libcocoa_ref scroll, bool automatic);


/* Main thread, macOS 10.7+. Requests a brief display of overlay scrollers.
 * The scroll position is unchanged. The request succeeds when AppKit
 * handles it; actual visibility depends on the current scroller style. */
bool libcocoa_scroll_view_flash_scrollers(libcocoa_ref scroll);


/* Main thread, macOS 10.7+. Calculates the outer frame for a viewport of
 * the given size in points, with standard regular-size scrollers and the
 * specified style and border. On failure, leaves the output untouched. */
bool libcocoa_scroll_view_frame_size_for_content(libcocoa_scroll_size content, bool horizontal, bool vertical,
                                                 libcocoa_scroll_border border, libcocoa_scroll_style style,
                                                 libcocoa_scroll_size *frame);

#ifdef __cplusplus
}
#endif

#endif
