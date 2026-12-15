/* libwindowhost が作った HWND で、通常キーと確定文字を別々に受け取る。 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <commctrl.h>
#include <imm.h>
#include <ime/ime_win32.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(condition) do { if (!(condition)) { \
    fprintf(stderr, "%s:%d %s\n", __FILE__, __LINE__, #condition); exit(1); } } while (0)

typedef struct {
    char text[64];
    ime_document_info state;
} editor;

static ime_result info(void *data, ime_document_info *out)
{
    *out = ((editor *)data)->state;
    return IME_OK;
}

static ime_result read_text(void *data, uint64_t revision, ime_range range, char *out)
{
    editor *e = data;
    if (revision != e->state.revision) return IME_STALE;
    if (range.start > range.end || range.end > e->state.length) return IME_INVALID_ARGUMENT;
    memcpy(out, e->text + range.start, (size_t)(range.end - range.start));
    return IME_OK;
}

/* この試験では末尾への確定と、直後に続くキャレット移動だけを許す。 */
static ime_result apply(void *data, const ime_transaction *t, uint64_t *revision)
{
    editor *e = data;
    if (t->base_revision != e->state.revision) return IME_STALE;
    if (t->edit_count != 2 || t->edits[0].type != IME_EDIT_REPLACE ||
        t->edits[1].type != IME_EDIT_SET_SELECTION) return IME_REJECTED;
    ime_range range = t->edits[0].data.replace.range;
    ime_string text = t->edits[0].data.replace.text;
    ime_selection next = t->edits[1].data.selection;
    if (range.start != e->state.length || range.end != range.start ||
        !text.length || text.length >= sizeof(e->text)-range.start ||
        next.cursor != range.start + text.length || next.anchor != next.cursor) return IME_REJECTED;
    memcpy(e->text + range.start, text.text, text.length);
    e->text[next.cursor] = 0;
    e->state.length = next.cursor;
    e->state.selection = next;
    *revision = ++e->state.revision;
    return IME_OK;
}

static ime_result position(void *data, ime_range range, ime_range *actual, ime_rect *out)
{
    editor *e = data;
    if (range.start != range.end || range.end != e->state.selection.cursor) return IME_NO_LAYOUT;
    *actual = range;
    *out = (ime_rect){12, 24, 1, 16};
    return IME_OK;
}

static LRESULT CALLBACK filter(HWND hwnd, UINT message, WPARAM w, LPARAM l,
                               UINT_PTR id, DWORD_PTR state)
{
    (void)id;
    LRESULT result;
    if (ime_win32_handle_message((ime_surface *)state, message, w, &l, &result)) return result;
    return DefSubclassProc(hwnd, message, w, l);
}

void check_win32_ime(HWND hwnd)
{
    ime_runtime *runtime = NULL;
    ime_surface *surface = NULL;
    ime_context *context = NULL;
    editor e = {0};
    const ime_config config = {sizeof(config), IME_BACKEND_WIN32_IMM32};
    const ime_client client = {sizeof(client), &e, info, read_text, apply, position, NULL, IME_INPUT_TEXT};
    CHECK(ime_runtime_create(&config, &runtime) == IME_OK);
    CHECK(ime_win32_attach(runtime, hwnd, &surface) == IME_OK);
    CHECK(SetWindowSubclass(hwnd, filter, 1, (DWORD_PTR)surface));
    CHECK(ime_context_create(surface, &client, &context) == IME_OK);
    CHECK(ime_context_focus(context) == IME_OK);

    COMPOSITIONFORM form = {0};
    CHECK(SendMessageW(hwnd, WM_IME_REQUEST, IMR_COMPOSITIONWINDOW, (LPARAM)&form) == 1);
    double scale = GetDpiForWindow(hwnd) / 96.0;
    CHECK(scale > 0 && form.dwStyle == CFS_POINT);
    CHECK(form.ptCurrentPos.x == (LONG)floor(12 * scale));
    CHECK(form.ptCurrentPos.y == (LONG)floor(24 * scale));

    SendMessageW(hwnd, WM_IME_STARTCOMPOSITION, 0, 0);
    SendMessageW(hwnd, WM_IME_CHAR, 0x65e5, 1);
    SendMessageW(hwnd, WM_IME_ENDCOMPOSITION, 0, 0);
    CHECK(e.state.revision == 1 && !strcmp(e.text, "\xe6\x97\xa5"));
    SendMessageW(hwnd, WM_CHAR, 0xd83d, 1);
    CHECK(e.state.revision == 1);
    SendMessageW(hwnd, WM_CHAR, 0xde80, 1);
    CHECK(e.state.revision == 2 && !strcmp(e.text, "\xe6\x97\xa5\xf0\x9f\x9a\x80"));
    SendMessageW(hwnd, WM_CHAR, 0xd83d, 1);
    CHECK(ime_context_blur(context) == IME_OK);
    CHECK(ime_context_focus(context) == IME_OK);
    SendMessageW(hwnd, WM_CHAR, 0xde80, 1);
    CHECK(e.state.revision == 2);
    CHECK(ime_context_destroy(context) == IME_OK);
    CHECK(RemoveWindowSubclass(hwnd, filter, 1));
    CHECK(ime_surface_destroy(surface) == IME_OK);
    CHECK(ime_runtime_destroy(runtime) == IME_OK);
}
