#ifndef WINDOWHOST_INPUT_H
#define WINDOWHOST_INPUT_H

#include <stddef.h>
#include <windowhost/windowhost.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Keyboard, pointer, wheel and focus input for hosts that draw their own
 * content. Text and composition arrive through an IME bridge. Link
 * windowhost::input. */

enum {
    WH_MOD_SHIFT = 1u << 0,
    WH_MOD_CONTROL = 1u << 1,
    WH_MOD_ALT = 1u << 2,
    WH_MOD_SUPER = 1u << 3     /* Command on macOS. */
};

/* Editing intents resolved by the platform's key bindings. Movement commands
 * set `extend` instead of having separate selecting variants. */
typedef enum {
    WH_COMMAND_NONE,
    WH_COMMAND_MOVE_LEFT, WH_COMMAND_MOVE_RIGHT, WH_COMMAND_MOVE_UP, WH_COMMAND_MOVE_DOWN,
    WH_COMMAND_MOVE_WORD_LEFT, WH_COMMAND_MOVE_WORD_RIGHT,
    WH_COMMAND_MOVE_LINE_START, WH_COMMAND_MOVE_LINE_END,
    WH_COMMAND_MOVE_DOCUMENT_START, WH_COMMAND_MOVE_DOCUMENT_END,
    WH_COMMAND_PAGE_UP, WH_COMMAND_PAGE_DOWN,
    WH_COMMAND_SELECT_ALL, WH_COMMAND_CANCEL,
    WH_COMMAND_NEWLINE, WH_COMMAND_TAB, WH_COMMAND_BACKTAB,
    WH_COMMAND_DELETE_BACKWARD, WH_COMMAND_DELETE_FORWARD,
    WH_COMMAND_DELETE_WORD_BACKWARD, WH_COMMAND_DELETE_WORD_FORWARD,
    WH_COMMAND_DELETE_TO_LINE_START, WH_COMMAND_DELETE_TO_LINE_END,
    WH_COMMAND_CUT, WH_COMMAND_COPY, WH_COMMAND_PASTE, WH_COMMAND_UNDO, WH_COMMAND_REDO
} wh_command;

typedef struct {
    uint16_t native_code;     /* Platform virtual key code. */
    unsigned modifiers;
    const char *characters;   /* UTF-8, ignoring modifiers. Borrowed. */
    bool repeat;
} wh_key;

typedef enum { WH_POINTER_DOWN, WH_POINTER_DRAG, WH_POINTER_UP } wh_pointer_kind;

/* The button held for this press, drag or release. */
/* The secondary button is the right one, or a control-click. */
typedef enum { WH_BUTTON_PRIMARY, WH_BUTTON_MIDDLE, WH_BUTTON_SECONDARY } wh_pointer_button;

typedef struct {
    wh_pointer_kind kind;
    double x, y;              /* Logical content units from the top left. */
    unsigned modifiers;
    int click_count;
    wh_pointer_button button;
} wh_pointer;

typedef struct {
    double x, y;
    double delta_x, delta_y;  /* Positive values move toward the document start. */
    bool precise;             /* Logical units when true, otherwise lines. */
    unsigned modifiers;
} wh_scroll;

/* Every callback is optional and runs on the UI thread. */
typedef struct {
    bool (*key)(void *userdata, const wh_key *key);
    bool (*command)(void *userdata, wh_command command, bool extend);
    void (*pointer)(void *userdata, const wh_pointer *pointer);
    void (*scroll)(void *userdata, const wh_scroll *scroll);
    void (*focus)(void *userdata, bool focused);
} wh_input_callbacks;

typedef struct wh_input wh_input;

/* One input per window. Destroy it before closing or destroying the window.
 * The callback table is copied. */
wh_result wh_input_create(wh_window *window, const wh_input_callbacks *callbacks, void *userdata, wh_input **out);
wh_result wh_input_take_focus(wh_input *input);
/* With two positive times in seconds, a held key is repeated by the library
 * instead of the platform: new presses go to the text input after the delay and
 * then at the interval, and wh_key reports them as repeats. Two zeros, the
 * initial state, leave repetition to the platform. */
/* Windows は OS の反復を使う。独自の正の間隔指定には WH_INVALID_ARGUMENT を返す。 */
wh_result wh_input_set_key_repeat(wh_input *input, double delay, double interval);
/* With true the key callback sees every key before the text input does, so a
 * key it consumes never becomes text. Off in the initial state, where the text
 * input takes the keys it understands first. */
wh_result wh_input_set_key_priority(wh_input *input, bool first);

/* キー解放の通知を追加する。NULL で解除。フォーカス喪失時は押下を取り消す。 */
typedef void (*wh_key_release)(void *userdata, const wh_key *key);
wh_result wh_input_set_key_release(wh_input *input, wh_key_release release);

typedef enum {
    WH_CURSOR_ARROW,
    WH_CURSOR_TEXT,
    WH_CURSOR_POINTING_HAND,
    WH_CURSOR_RESIZE_LEFT_RIGHT,
    WH_CURSOR_RESIZE_UP_DOWN
} wh_cursor;

typedef struct {
    double x, y, width, height; /* Logical content units from the top left. */
    wh_cursor cursor;
} wh_cursor_area;

/* Chooses the pointer shown over parts of the window. The areas are copied and
 * replace earlier ones. Later areas lie over earlier ones, and the arrow shows
 * outside them all. With a count of zero the text pointer covers everything,
 * as it does at first. */
wh_result wh_input_set_cursor_areas(wh_input *input, const wh_cursor_area *areas, size_t count);
void wh_input_destroy(wh_input *input);

#ifdef __cplusplus
}
#endif
#endif
