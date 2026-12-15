#ifndef LIBCOCOA_INPUT_VIEW_H
#define LIBCOCOA_INPUT_VIEW_H

#include "text_input.h"

#ifdef __cplusplus
extern "C" {
#endif

/* A transparent first-responder view for hosts that draw their own content,
 * such as editors. Draw underneath it with raster_view or another sibling.
 * All coordinates are logical points with a top-left origin. */

enum {
    LIBCOCOA_MODIFIER_SHIFT = 1u << 0,
    LIBCOCOA_MODIFIER_CONTROL = 1u << 1,
    LIBCOCOA_MODIFIER_OPTION = 1u << 2,
    LIBCOCOA_MODIFIER_COMMAND = 1u << 3
};

typedef struct {
    uint16_t key_code;        /* Hardware virtual key code. */
    unsigned modifiers;
    const char *characters;   /* UTF-8, ignoring modifiers. Borrowed during the callback. */
    bool repeat;
} libcocoa_input_key;

typedef enum {
    LIBCOCOA_INPUT_POINTER_DOWN, LIBCOCOA_INPUT_POINTER_DRAG, LIBCOCOA_INPUT_POINTER_UP
} libcocoa_input_pointer_kind;

/* The primary, middle and secondary (right) buttons, and a control-click as the
 * secondary one. Other buttons stay with the view's default handling. */
typedef enum {
    LIBCOCOA_INPUT_BUTTON_PRIMARY, LIBCOCOA_INPUT_BUTTON_MIDDLE, LIBCOCOA_INPUT_BUTTON_SECONDARY
} libcocoa_input_button;

typedef struct {
    libcocoa_input_pointer_kind kind;
    double x, y;
    unsigned modifiers;
    int click_count;
    libcocoa_input_button button;
} libcocoa_input_pointer;

typedef struct {
    double x, y;
    double delta_x, delta_y;  /* Positive values move toward the document start. */
    bool precise;             /* Points when true, otherwise wheel lines. */
    unsigned modifiers;
} libcocoa_input_scroll;

/* Every callback is optional. */
typedef struct {
    /* Offered key equivalents, and key presses that the text input client left
     * unhandled. Return true to consume. */
    bool (*key)(void *context, const libcocoa_input_key *key);
    /* An AppKit key binding action such as "moveUp:" or "deleteForward:".
     * The name is borrowed. Return true when handled. */
    bool (*command)(void *context, const char *selector);
    void (*pointer)(void *context, const libcocoa_input_pointer *pointer);
    void (*scroll)(void *context, const libcocoa_input_scroll *scroll);
    /* True only while this view is first responder of the key window. */
    void (*focus)(void *context, bool focused);
} libcocoa_input_view_callbacks;

/* Main-thread functions. The caller owns the view. Invalidate it before
 * freeing the callback context. */
libcocoa_ref libcocoa_input_view_create(const libcocoa_input_view_callbacks *callbacks, void *context);
/* Fills the parent above its other subviews. */
bool libcocoa_input_view_attach(libcocoa_ref view, libcocoa_ref parent);
/* A client from libcocoa_text_input_create or a bridge built on it. It sees
 * key and mouse events first. Held weakly. NULL removes it. */
void libcocoa_input_view_set_text_input(libcocoa_ref view, libcocoa_ref input);
bool libcocoa_input_view_take_focus(libcocoa_ref view);
/* A constructed press, drag or release at a point in the window's content, for
 * tests. Send it with libcocoa_window_send_event. The caller owns the event. */
libcocoa_ref libcocoa_pointer_event(libcocoa_ref window, double x, double y, libcocoa_input_pointer_kind kind,
                                    libcocoa_input_button button, unsigned modifiers);
/* With two positive times in seconds, the view repeats a held key itself: it
 * drops the system's repeats and delivers new presses to the text input client,
 * the first after the delay and then at the interval. The key callback reports
 * them as repeats. Repetition ends when the key is released, another key or a
 * modifier changes, the pointer is pressed, a menu opens or focus is lost.
 * Keys held with Command stay with the system. Two zeros, the initial state,
 * leave all repetition to the system. Returns false, changing nothing, for
 * other values. */
bool libcocoa_input_view_set_key_repeat(libcocoa_ref view, double delay, double interval);
/* With true the key callback is offered every key before the text input, so
 * that a key it uses never becomes text. It is false at first: the text input
 * takes the keys it understands and the callback gets the rest. */
bool libcocoa_input_view_set_key_priority(libcocoa_ref view, bool first);

/* キー解放をテキスト入力に渡さずに通知する。NULL で解除。context は作成時と同じ。 */
typedef void (*libcocoa_key_release)(void *context, const libcocoa_input_key *key);
bool libcocoa_input_view_set_key_release(libcocoa_ref view, libcocoa_key_release release);
typedef enum {
    LIBCOCOA_CURSOR_ARROW,
    LIBCOCOA_CURSOR_TEXT,
    LIBCOCOA_CURSOR_POINTING_HAND,
    LIBCOCOA_CURSOR_RESIZE_LEFT_RIGHT,
    LIBCOCOA_CURSOR_RESIZE_UP_DOWN
} libcocoa_cursor;

typedef struct {
    double x, y, width, height;
    libcocoa_cursor cursor;
} libcocoa_cursor_area;

/* Chooses the pointer shown over parts of the view. The areas are copied and
 * replace earlier ones. Later areas lie over earlier ones, and the arrow shows
 * outside them all. AppKit changes the pointer, so no events arrive for it.
 * With a count of zero the text pointer covers the whole view again, as it
 * does at first. Returns false, changing nothing, for invalid input. */
bool libcocoa_input_view_set_cursor_areas(libcocoa_ref view, const libcocoa_cursor_area *areas, size_t count);
/* The pointer these areas give a point in the view. */
libcocoa_cursor libcocoa_input_view_cursor_at(libcocoa_ref view, double x, double y);

/* Stops callbacks and removes the view from its parent. */
void libcocoa_input_view_invalidate(libcocoa_ref view);

#ifdef __cplusplus
}
#endif
#endif
