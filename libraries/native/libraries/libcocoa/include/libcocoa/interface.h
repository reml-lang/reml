#ifndef LIBCOCOA_INTERFACE_H
#define LIBCOCOA_INTERFACE_H

#include "panels.h"
#include "color_well.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef bool (*libcocoa_enabled_callback)(void *context);
typedef void (*libcocoa_confirm_callback)(void *context, bool confirmed);

typedef struct {
    const char *quit_title;
    bool quit_after_last_window;
    libcocoa_callback start;
    libcocoa_callback quit;
    libcocoa_callback shutdown;
    void *context;
} libcocoa_application_callbacks;

typedef enum {
    LIBCOCOA_TERMINATE_CANCEL,
    LIBCOCOA_TERMINATE_NOW,
    LIBCOCOA_TERMINATE_LATER
} libcocoa_termination_decision;

typedef libcocoa_termination_decision (*libcocoa_termination_request)(void *context);

/* Use on the main thread. Callback contexts must outlive their native owner. */
void libcocoa_application_run(const libcocoa_application_callbacks *callbacks);
void libcocoa_application_activate(void);
void libcocoa_application_terminate(void *unused);
/* Register while libcocoa_application_run owns the app delegate, for example
 * from start. Pass NULL to restore normal termination. Keep context alive
 * until registration is cleared or the application exits. Registration cannot
 * change while a decision is in progress. */
bool libcocoa_application_set_termination_callback(libcocoa_termination_request request, void *context);
/* Call once on the main thread after the callback has returned TERMINATE_LATER. */
bool libcocoa_application_reply_to_termination(bool allow);
void libcocoa_menu_command(const char *menu, const char *title, const char *key,
                           libcocoa_callback invoke, libcocoa_enabled_callback enabled, void *context);
/* Adds an item such as Settings to the application menu. Items stay in the
 * order added, above a separator that sets off the last one, which is Quit
 * once libcocoa_application_run has installed it. Call from start. */
void libcocoa_menu_application_command(const char *title, const char *key, libcocoa_callback invoke,
                                       libcocoa_enabled_callback enabled, void *context);
/* Like libcocoa_menu_command, with extra LIBCOCOA_MODIFIER_ bits (from
 * input_view.h) held together with Command. */
void libcocoa_menu_command_modified(const char *menu, const char *title, const char *key, unsigned modifiers,
                                    libcocoa_callback invoke, libcocoa_enabled_callback enabled, void *context);
/* Sets off the items added so far in a menu from those added next. Nothing is
 * added at the start of a menu, or after another separator. Call from start. */
void libcocoa_menu_separator(const char *menu);
void libcocoa_menu_install_window_list(void);
/* An item without a target, sending an action such as "paste:" along the
 * responder chain. Text fields and custom views that implement it receive it,
 * and AppKit disables the item otherwise. */
void libcocoa_menu_responder_action(const char *menu, const char *title, const char *key,
                                    const char *selector);
/* Stop consumes the owned timer reference. */
libcocoa_ref libcocoa_timer_start(double interval, libcocoa_callback tick, void *context);
void libcocoa_timer_stop(libcocoa_ref timer);

/* Constructors return owned references. The editor is borrowed from its scroll view. */
libcocoa_ref libcocoa_control_label(const char *value);
/* A width of zero leaves the entry's width to the caller. */
libcocoa_ref libcocoa_control_entry(const char *placeholder, double width);
libcocoa_ref libcocoa_control_button(const char *title, libcocoa_callback invoke, void *context);
/* Main thread. Copies a UTF-8 title onto an NSButton and keeps its action. */
bool libcocoa_button_set_title(libcocoa_ref button, const char *title);
typedef enum {
    LIBCOCOA_BUTTON_KEY_CONTROL = 1u << 0,
    LIBCOCOA_BUTTON_KEY_OPTION = 1u << 1,
    LIBCOCOA_BUTTON_KEY_COMMAND = 1u << 2
} libcocoa_button_key_modifier;
/* Main thread. Copies a single UTF-16 key character supplied in UTF-8.
 * Combine the modifier flags with bitwise OR. NULL or "" clears the key. */
bool libcocoa_button_set_key_equivalent(libcocoa_ref button, const char *key, unsigned modifiers);
/* Main thread. Sets a button's NSImage, which the button retains. Pass
 * NULL to clear it. Keeps its title, target and action. */
bool libcocoa_button_set_image(libcocoa_ref button, libcocoa_ref image);
typedef enum {
    LIBCOCOA_BUTTON_IMAGE_NONE,
    LIBCOCOA_BUTTON_IMAGE_ONLY,
    LIBCOCOA_BUTTON_IMAGE_LEFT,
    LIBCOCOA_BUTTON_IMAGE_RIGHT,
    LIBCOCOA_BUTTON_IMAGE_BELOW,
    LIBCOCOA_BUTTON_IMAGE_ABOVE,
    LIBCOCOA_BUTTON_IMAGE_LEADING = 7,
    LIBCOCOA_BUTTON_IMAGE_TRAILING,
} libcocoa_button_image_position;
/* Main thread, macOS 10.12+. Positions the image relative to the title.
 * LEADING and TRAILING follow the writing direction. */
bool libcocoa_button_set_image_position(libcocoa_ref button, libcocoa_button_image_position position);
/* Main thread, macOS 10.12.2+. Sets an sRGB RGBA bezel color. Pass NULL
 * for the system appearance. The current AppKit style determines rendering. */
bool libcocoa_button_set_bezel_color(libcocoa_ref button, const libcocoa_rgba *color);
/* Main thread. Shows or hides the frame around a button while preserving
 * its action and content. */
bool libcocoa_button_set_bordered(libcocoa_ref button, bool bordered);
typedef enum {
    LIBCOCOA_BUTTON_BEZEL_PUSH,
    LIBCOCOA_BUTTON_BEZEL_FLEXIBLE_PUSH,
    LIBCOCOA_BUTTON_BEZEL_TOOLBAR,
    LIBCOCOA_BUTTON_BEZEL_ACCESSORY,
} libcocoa_button_bezel_style;
/* Main thread. Sets a supported bezel style without changing the button type. */
bool libcocoa_button_set_bezel_style(libcocoa_ref button, libcocoa_button_bezel_style style);
/* Main thread, macOS 10.14+. Sets the sRGB RGBA tint for the text and
 * template image of a borderless button. NULL restores the system tint. */
bool libcocoa_button_set_content_tint(libcocoa_ref button, const libcocoa_rgba *color);
/* Main thread, macOS 10.12+. Places the image next to the title as a
 * single unit. Pass false to position it toward the bezel edge. */
bool libcocoa_button_set_image_hugs_title(libcocoa_ref button, bool adjacent);
/* Main thread, macOS 10.12+. Returns an owned toggle button with copied
 * UTF-8 titles for its off and on states. Its C action runs on user clicks. */
libcocoa_ref libcocoa_control_toggle_button(const char *off_title, const char *on_title, bool on,
                                           libcocoa_callback invoke, void *context);
/* Main thread. Sets the image for an on state on button types that show
 * alternate content. The button retains the image. NULL clears it. */
bool libcocoa_button_set_alternate_image(libcocoa_ref button, libcocoa_ref image);
/* Main thread. Configures whether an NSControl responds to user actions.
 * Returns false for an invalid control. */
bool libcocoa_control_set_enabled(libcocoa_ref control, bool enabled);
typedef enum {
    LIBCOCOA_CONTROL_SIZE_REGULAR,
    LIBCOCOA_CONTROL_SIZE_SMALL,
    LIBCOCOA_CONTROL_SIZE_MINI
} libcocoa_control_size;
/* Changes the native size of an NSControl (macOS 10.10+). */
bool libcocoa_control_set_size(libcocoa_ref control, libcocoa_control_size size);
/* macOS 10.12+. Owned checkbox with a copied UTF-8 title. When supplied,
 * invoke runs on user action. Keep context alive until the callback is
 * cleared or the control is destroyed. */
libcocoa_ref libcocoa_control_checkbox(const char *title, bool checked, libcocoa_callback invoke, void *context);
bool libcocoa_checkbox_checked(libcocoa_ref checkbox);
/* Setting the checked state programmatically does not invoke the action. */
void libcocoa_checkbox_set_checked(libcocoa_ref checkbox, bool checked);
void libcocoa_checkbox_clear_callback(libcocoa_ref checkbox);
typedef enum {
    LIBCOCOA_CHECK_MIXED = -1,
    LIBCOCOA_CHECK_OFF = 0,
    LIBCOCOA_CHECK_ON = 1,
} libcocoa_check_state;
/* Main thread. Enables the native mixed state. Disabling it resets a
 * mixed checkbox to off. Programmatic changes do not invoke the action. */
bool libcocoa_checkbox_set_allows_mixed(libcocoa_ref checkbox, bool allowed);
bool libcocoa_checkbox_set_state(libcocoa_ref checkbox, libcocoa_check_state state);
/* Writes the state on success. An invalid checkbox or NULL output fails. */
bool libcocoa_checkbox_get_state(libcocoa_ref checkbox, libcocoa_check_state *state);
void libcocoa_control_text(libcocoa_ref control, const char *value);
libcocoa_ref libcocoa_text_log(const char *label, double font_size, double inset, libcocoa_ref *editor);
void libcocoa_text_log_write(libcocoa_ref editor, const char *value, bool append);
libcocoa_ref libcocoa_stack_create(bool vertical, double spacing, const libcocoa_ref *items, size_t count);

/* Restore the stack's default spacing after a child. */
#define LIBCOCOA_STACK_DEFAULT_SPACING (-1.0)
/* Main thread, macOS 10.11+. Overrides the gap following an arranged view.
 * Set a finite nonnegative point distance below FLT_MAX, or
 * LIBCOCOA_STACK_DEFAULT_SPACING. Both references are borrowed. */
bool libcocoa_stack_set_spacing_after(libcocoa_ref stack, libcocoa_ref view, double points);

typedef enum {
    LIBCOCOA_STACK_ALIGN_START,
    LIBCOCOA_STACK_ALIGN_CENTER,
    LIBCOCOA_STACK_ALIGN_END,
    LIBCOCOA_STACK_ALIGN_FIRST_BASELINE,
} libcocoa_stack_alignment;
/* Main thread, macOS 10.9+. Aligns items across the stack's orientation.
 * Start and end are leading and trailing for vertical stacks, and top
 * and bottom for horizontal stacks. FIRST_BASELINE is valid only for
 * horizontal stacks and aligns the first text baselines.
 * The stack's distribution and spacing are preserved. */
bool libcocoa_stack_set_alignment(libcocoa_ref stack, libcocoa_stack_alignment alignment);
/* Main thread, macOS 10.11+. Moves an existing arranged view to its final
 * zero-based index, keeping its parent and custom spacing. References are borrowed. */
bool libcocoa_stack_move_view(libcocoa_ref stack, libcocoa_ref view, size_t index);
/* Main thread, macOS 10.11+. Inserts and retains an unparented view at a
 * zero-based index. Pass the current item count to append. Invalid input leaves
 * both the stack and view untouched. */
bool libcocoa_stack_insert_view(libcocoa_ref stack, libcocoa_ref view, size_t index);
/* Main thread, macOS 10.11+. Removes an arranged view from the stack's
 * layout and view hierarchy. Keep an owned reference if it will be reused. */
bool libcocoa_stack_remove_view(libcocoa_ref stack, libcocoa_ref view);
/* Main thread, macOS 10.11+. Returns an owned array of the arranged views in
 * layout order, or NULL for an invalid stack. The snapshot retains its views
 * and keeps its order when the stack changes. Release it with libcocoa_release. */
libcocoa_ref libcocoa_stack_copy_arranged_views(libcocoa_ref stack);
/* Main thread, macOS 10.9+. Sets padding inside the stack, measured in
 * finite, nonnegative points at the physical edges. Item gaps are preserved. */
bool libcocoa_stack_set_padding(libcocoa_ref stack, double top, double right, double bottom, double left);
typedef enum {
    LIBCOCOA_STACK_DISTRIBUTE_FILL,
    LIBCOCOA_STACK_DISTRIBUTE_EQUAL_SIZE,
    LIBCOCOA_STACK_DISTRIBUTE_PROPORTIONAL_SIZE,
    LIBCOCOA_STACK_DISTRIBUTE_EQUAL_GAPS,
    LIBCOCOA_STACK_DISTRIBUTE_EQUAL_CENTERS,
} libcocoa_stack_distribution;
/* Main thread, macOS 10.11+. Changes size and spacing along the stacking
 * axis. Explicit minimum gaps and cross-axis alignment still apply. */
bool libcocoa_stack_set_distribution(libcocoa_ref stack, libcocoa_stack_distribution distribution);
void libcocoa_stack_fill_equally(libcocoa_ref stack, double margin);
void libcocoa_window_layout(libcocoa_ref window, libcocoa_ref top, libcocoa_ref fill,
                            double margin, double spacing);
void libcocoa_window_minimum(libcocoa_ref window, double width, double height);
void libcocoa_window_center(libcocoa_ref window);
void libcocoa_window_place(libcocoa_ref window, libcocoa_ref relative, double x, double y);
void libcocoa_window_place_from_left(libcocoa_ref window, libcocoa_ref relative, double x, double y);
bool libcocoa_window_focus_view(libcocoa_ref window, libcocoa_ref view);
/* The responder is borrowed. If editing field, returns field. */
libcocoa_ref libcocoa_window_responder(libcocoa_ref window, libcocoa_ref field);
void libcocoa_window_confirm(libcocoa_ref window, const char *title, const char *detail,
                             const char *cancel, const char *confirm,
                             libcocoa_confirm_callback completed, void *context);

typedef enum {
    LIBCOCOA_SAVE_CANCEL,
    LIBCOCOA_SAVE_WRITE,
    LIBCOCOA_SAVE_DISCARD,
} libcocoa_save_decision;
typedef void (*libcocoa_save_decision_callback)(void *context, libcocoa_save_decision decision);
/* Main thread, macOS 10.9+. Presents a sheet on a visible window without
 * another attached sheet. Copies the UTF-8 title, detail and the three
 * button labels in Save, Discard, Cancel order. Keep context alive until
 * the callback returns. A false return means no callback was installed. */
bool libcocoa_window_confirm_save(libcocoa_ref window, const char *title, const char *detail,
                                  const char *const buttons[3], libcocoa_save_decision_callback completed,
                                  void *context);

/* Main thread. Allows text selection in a noneditable, unbordered
 * NSTextField label. The text remains noneditable. */
bool libcocoa_label_set_selectable(libcocoa_ref label, bool selectable);

/* Main thread, macOS 10.12+. Creates an owned, noneditable label that
 * wraps at the width provided by its layout. Copies the UTF-8 text. */
libcocoa_ref libcocoa_control_wrapping_label(const char *value);

/* Main thread, macOS 10.11+. Limits visible lines in a wrapping label.
 * Use zero for no limit. A limit does not change the underlying text. */
bool libcocoa_label_set_line_limit(libcocoa_ref label, size_t lines);

/* Main thread, macOS 10.10+. Sets the sRGB RGBA foreground of a noneditable label.
 * Pass NULL to restore the semantic label color. */
bool libcocoa_label_set_text_color(libcocoa_ref label, const libcocoa_rgba *color);

typedef enum {
    LIBCOCOA_LABEL_TRUNCATE_HEAD,
    LIBCOCOA_LABEL_TRUNCATE_MIDDLE,
    LIBCOCOA_LABEL_TRUNCATE_TAIL,
} libcocoa_label_truncation;

/* Main thread, macOS 10.10+. Sets where a noneditable, unbordered
 * NSTextField label truncates text that exceeds its available width.
 * Sets a truncating line break mode in place of any wrapping mode.
 * The underlying string stays intact. */
bool libcocoa_label_set_truncation(libcocoa_ref label, libcocoa_label_truncation position);

typedef enum {
    LIBCOCOA_LABEL_WRAP_WORD,
    LIBCOCOA_LABEL_WRAP_CHARACTER,
} libcocoa_label_wrapping;

/* Main thread, macOS 10.10+. Sets a noneditable, unbordered NSTextField
 * label to wrap at word or character boundaries. Provide enough layout
 * height for multiple lines. The string and any line limit stay intact. */
bool libcocoa_label_set_wrapping(libcocoa_ref label, libcocoa_label_wrapping wrapping);

/* Main thread, macOS 10.5+. Controls whether text that exceeds the
 * available lines ends with an ellipsis on the last visible line.
 * AppKit applies this in word and character wrapping modes. The text,
 * wrapping mode, and line limit of the borrowed label stay intact. */
bool libcocoa_label_set_last_line_ellipsis(libcocoa_ref label, bool enabled);

/* Main thread, macOS 10.8+. Sets the maximum intrinsic width of a
 * noneditable, unbordered NSTextField label in finite, nonnegative points.
 * Pass zero to clear the preference. On macOS 10.11+, wrapping labels
 * compute their intrinsic height at this width, subject to the line limit.
 * Auto Layout constraints govern the actual frame. */
bool libcocoa_label_set_preferred_width(libcocoa_ref label, double points);

/* Main thread, macOS 10.10+. Measures a borrowed label's height in points
 * at the given finite, positive width. Uses its current wrapping and line
 * limit and leaves its layout intact. Returns false without writing height
 * on invalid input or when measurement is unavailable. */
bool libcocoa_label_measure_height(libcocoa_ref label, double width, double *height);

/* Main thread. Sets and draws an sRGB RGBA background for a noneditable,
 * unbordered label. Pass NULL for a transparent background. */
bool libcocoa_label_set_background_color(libcocoa_ref label, const libcocoa_rgba *color);

typedef enum {
    LIBCOCOA_LABEL_ALIGN_LEFT,
    LIBCOCOA_LABEL_ALIGN_RIGHT,
    LIBCOCOA_LABEL_ALIGN_CENTER,
    LIBCOCOA_LABEL_ALIGN_JUSTIFIED,
    LIBCOCOA_LABEL_ALIGN_NATURAL,
} libcocoa_label_alignment;

/* Main thread. Aligns text within a noneditable, unbordered label.
 * Sets the alignment of its rows without changing its wrapping mode. */
bool libcocoa_label_set_alignment(libcocoa_ref label, libcocoa_label_alignment alignment);

/* Main thread. Reads the label's current point size, or NaN if unavailable.
 * Resizing preserves the font's traits and requires finite positive points. */
double libcocoa_label_font_size(libcocoa_ref label);
bool libcocoa_label_set_font_size(libcocoa_ref label, double points);

#ifdef __cplusplus
}
#endif

#endif
