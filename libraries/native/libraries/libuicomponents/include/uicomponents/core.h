#ifndef UICOMPONENTS_CORE_H
#define UICOMPONENTS_CORE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct UicContext UicContext;
typedef uint64_t UicId;
#define UIC_NONE ((UicId)0)

typedef struct { float x, y, width, height; } UicRect;

typedef enum {
    UIC_ACTION_ACTIVATE, UIC_ACTION_PREVIOUS, UIC_ACTION_NEXT
} UicAction;

typedef struct {
    bool (*action)(UicContext *ui, UicId id, UicAction action, void *data);
    void (*dispose)(void *data);
} UicBehavior;

typedef struct {
    UicId parent;
    UicRect bounds;             /* Relative to the parent, in logical points (y down). */
    const char *label;         /* UTF-8, copied. NULL is allowed. */
    bool clip_children;
    const UicBehavior *behavior;
    void *data;
} UicNode;

typedef struct {
    UicId id, parent;
    UicRect bounds, clip;      /* Absolute logical points. */
    const char *label;        /* Borrowed until the next tree mutation. */
    bool enabled, hovered, focused, pressed;
} UicEntry;

typedef enum {
    UIC_POINTER_MOVE, UIC_POINTER_DOWN, UIC_POINTER_UP, UIC_POINTER_LEAVE
} UicPointer;

typedef enum {
    UIC_KEY_TAB, UIC_KEY_BACK_TAB, UIC_KEY_SPACE, UIC_KEY_ENTER, UIC_KEY_ESCAPE,
    UIC_KEY_LEFT, UIC_KEY_RIGHT, UIC_KEY_UP, UIC_KEY_DOWN
} UicKey;

/* Single UI thread. IDs remain unique for the lifetime of the context.
 * Keep the context alive until any active action callback has returned. */
UicContext *uic_create(float width, float height);
void uic_destroy(UicContext *ui);
void uic_resize(UicContext *ui, float width, float height);

/* On success the node owns data via behavior->dispose, if provided.
 * The behavior table must outlive the node. An action may mutate the tree or
 * remove its node/ancestors. A dispose callback only releases its own data. */
UicId uic_add(UicContext *ui, UicNode node);
/* 同じ親の中で before の直前へ移動する。UIC_NONE は末尾。ID と入力状態を保持する。 */
bool uic_move_before(UicContext *ui, UicId id, UicId before);
void uic_remove(UicContext *ui, UicId id);
void *uic_node_data(const UicContext *ui, UicId id, const UicBehavior *behavior);
UicId uic_first_child(const UicContext *ui, UicId parent); /* UIC_NONE for the roots. */
UicId uic_next_sibling(const UicContext *ui, UicId id);
void uic_set_bounds(UicContext *ui, UicId id, UicRect bounds);
void uic_set_visible(UicContext *ui, UicId id, bool visible);
void uic_set_enabled(UicContext *ui, UicId id, bool enabled);
bool uic_set_label(UicContext *ui, UicId id, const char *label);

/* Visit visible entries back to front. Do not mutate the context in a visitor.
 * Inspect also returns disabled entries. Fully clipped entries are omitted. */
typedef void (*UicVisit)(void *data, const UicEntry *entry);
void uic_visit(const UicContext *ui, UicVisit visit, void *data);
bool uic_inspect(const UicContext *ui, UicId id, UicEntry *entry);
bool uic_contains(UicRect rect, float x, float y);
/* Returns the topmost actionable node at the point, including disabled nodes. */
UicId uic_hit(const UicContext *ui, float x, float y);

/* A popup panel is a root node positioned in viewport coordinates. Prepare
 * the panel hidden. Open shows it above normal roots and exposes the owner as
 * its semantic parent. A nested popup's owner belongs to the top panel.
 * Outside pointer-down dismisses the chain, Escape dismisses its top panel.
 * The owner and panel must stay visible, enabled and within the viewport.
 * Hiding, clipping or removing either dismisses it and its descendants.
 * Closed panels are hidden. The host retains ownership of their nodes. */
bool uic_open_popup(UicContext *ui, UicId owner, UicId panel);
bool uic_close_popup(UicContext *ui);
size_t uic_popup_depth(const UicContext *ui);

UicId uic_focus(const UicContext *ui);
bool uic_set_focus(UicContext *ui, UicId id); /* UIC_NONE clears focus. */
void uic_cancel_input(UicContext *ui);       /* Capture, pressed keys and hover. */

/* Pointer/key return true when handled. Space/Enter activate on key-up.
 * Forward key-up and repeat information from the host and cancel input on blur. */
bool uic_pointer(UicContext *ui, UicPointer event, float x, float y);
bool uic_key(UicContext *ui, UicKey key, bool down, bool repeat);
/* Semantic activation for host accessibility. Uses the same action as input. */
bool uic_activate(UicContext *ui, UicId id);

#ifdef __cplusplus
}
#endif
#endif
