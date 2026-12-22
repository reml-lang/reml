/* The dark appearance of what Windows draws: the menu bar, the menus and the
 * settings window. Windows publishes only part of what this needs. The rest
 * (two functions of uxtheme.dll found by ordinal, the dark theme names and the
 * menu bar's drawing messages) is used by many programs but may stop working in
 * a later Windows, which then shows these parts in light colours again. */
#include "app.h"

#include <dwmapi.h>
#include <uxtheme.h>

/* Sent to a window to draw its menu bar, and each title in it. */
enum { MESSAGE_DRAW_MENU = 0x0091, MESSAGE_DRAW_MENU_ITEM = 0x0092 };

typedef struct {
    HMENU menu;
    HDC dc;
    DWORD flags;
} menu_bar_drawing;

typedef struct {
    DRAWITEMSTRUCT draw;
    menu_bar_drawing bar;
    int position; /* The first member of what follows; the rest is not used. */
} menu_item_drawing;

enum { APP_MODE_FORCE_DARK = 2, APP_MODE_FORCE_LIGHT = 3, FIRST_BUILD = 18362 /* Windows 10 1903 */ };

static HBRUSH back, field;
static COLORREF back_color, field_color, text_color, dim_color, hot_color, line_color;
static bool dark;

static COLORREF color_of(uint32_t argb) { return RGB((argb >> 16) & 255, (argb >> 8) & 255, argb & 255); }

static bool high_contrast(void)
{
    HIGHCONTRASTW state = {.cbSize = sizeof(state)};
    return SystemParametersInfoW(SPI_GETHIGHCONTRAST, sizeof(state), &state, 0) && (state.dwFlags & HCF_HIGHCONTRASTON);
}

/* The menus themselves follow a mode of the whole program. */
static void menu_mode(HWND window, bool on)
{
    typedef int(WINAPI *set_mode)(int);
    typedef void(WINAPI *flush)(void);
    typedef BOOL(WINAPI *allow)(HWND, BOOL);
    typedef LONG(WINAPI *version)(OSVERSIONINFOW *);
    static set_mode mode;
    static flush refresh;
    static allow allow_window;
    static bool looked;
    if (!looked) {
        looked = true;
        OSVERSIONINFOW info = {.dwOSVersionInfoSize = sizeof(info)};
        const version get = (version)(void *)GetProcAddress(GetModuleHandleW(L"ntdll.dll"), "RtlGetVersion");
        const HMODULE theme = GetModuleHandleW(L"uxtheme.dll");
        /* The ordinals mean something else before this build. */
        if (get && !get(&info) && info.dwBuildNumber >= FIRST_BUILD && theme) {
            allow_window = (allow)(void *)GetProcAddress(theme, MAKEINTRESOURCEA(133));
            mode = (set_mode)(void *)GetProcAddress(theme, MAKEINTRESOURCEA(135));
            refresh = (flush)(void *)GetProcAddress(theme, MAKEINTRESOURCEA(136));
        }
    }
    if (mode) mode(on ? APP_MODE_FORCE_DARK : APP_MODE_FORCE_LIGHT);
    if (allow_window) allow_window(window, on);
    if (refresh) refresh();
}

static void title_bar(HWND window, bool on)
{
    const BOOL value = on;
    DwmSetWindowAttribute(window, 20 /* immersive dark mode */, &value, sizeof(value));
}

static BOOL CALLBACK theme_control(HWND control, LPARAM unused)
{
    (void)unused;
    wchar_t name[32];
    if (!GetClassNameW(control, name, 32)) return TRUE;
    const bool combo = !lstrcmpiW(name, L"ComboBox"), edit = !lstrcmpiW(name, L"Edit");
    if (combo || edit) SetWindowTheme(control, dark ? L"DarkMode_CFD" : NULL, NULL);
    else if (!lstrcmpiW(name, L"Button")) SetWindowTheme(control, dark ? L"DarkMode_Explorer" : NULL, NULL);
    if (combo) {
        COMBOBOXINFO info = {.cbSize = sizeof(info)};
        if (GetComboBoxInfo(control, &info)) SetWindowTheme(info.hwndList, dark ? L"DarkMode_Explorer" : NULL, NULL);
    }
    return TRUE;
}

static void settings_colors(HWND window)
{
    title_bar(window, dark);
    EnumChildWindows(window, theme_control, 0);
    RedrawWindow(window, NULL, NULL, RDW_ERASE | RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_FRAME);
}

void dark_apply(app_state *app)
{
    if (!app->window) return;
    HWND window = wh_win32_window(app->window);
    dark = platform_is_dark() && !high_contrast();
    back_color = color_of(app->theme->status);
    field_color = color_of(app->theme->background);
    text_color = color_of(app->theme->foreground);
    dim_color = color_of(app->theme->dim);
    hot_color = color_of(app->theme->popup_selected);
    line_color = color_of(app->theme->separator);
    if (back) DeleteObject(back);
    if (field) DeleteObject(field);
    back = CreateSolidBrush(back_color);
    field = CreateSolidBrush(field_color);
    menu_mode(window, dark);
    title_bar(window, dark);
    DrawMenuBar(window);
    if (app->preferences) settings_colors(app->preferences);
}

void dark_settings(app_state *app)
{
    if (app->preferences) settings_colors(app->preferences);
}

static void fill_with(HDC dc, const RECT *area, COLORREF color)
{
    SetDCBrushColor(dc, color);
    FillRect(dc, area, GetStockObject(DC_BRUSH));
}

static void draw_menu_bar(HWND window, const menu_bar_drawing *drawing)
{
    MENUBARINFO bar = {.cbSize = sizeof(bar)};
    RECT frame;
    if (!GetMenuBarInfo(window, OBJID_MENU, 0, &bar) || !GetWindowRect(window, &frame)) return;
    OffsetRect(&bar.rcBar, -frame.left, -frame.top);
    fill_with(drawing->dc, &bar.rcBar, back_color);
}

static void draw_menu_item(const menu_item_drawing *item)
{
    wchar_t title[128] = L"";
    MENUITEMINFOW info = {.cbSize = sizeof(info), .fMask = MIIM_STRING, .dwTypeData = title, .cch = 127};
    GetMenuItemInfoW(item->bar.menu, (UINT)item->position, TRUE, &info);
    const UINT state = item->draw.itemState;
    RECT area = item->draw.rcItem;
    fill_with(item->bar.dc, &area, state & (ODS_HOTLIGHT | ODS_SELECTED) ? hot_color : back_color);
    SetBkMode(item->bar.dc, TRANSPARENT);
    SetTextColor(item->bar.dc, state & (ODS_INACTIVE | ODS_GRAYED | ODS_DISABLED) ? dim_color : text_color);
    DrawTextW(item->bar.dc, title, -1, &area,
              DT_CENTER | DT_SINGLELINE | DT_VCENTER | (state & ODS_NOACCEL ? DT_HIDEPREFIX : 0));
}

/* The system leaves a light line between the bar and the content. */
static void cover_menu_line(HWND window)
{
    RECT frame, client;
    if (!GetMenu(window) || !GetClientRect(window, &client) || !GetWindowRect(window, &frame)) return;
    MapWindowPoints(window, NULL, (POINT *)&client, 2);
    OffsetRect(&client, -frame.left, -frame.top);
    const RECT line = {client.left, client.top - 1, client.right, client.top};
    HDC dc = GetWindowDC(window);
    if (!dc) return;
    fill_with(dc, &line, line_color);
    ReleaseDC(window, dc);
}

bool dark_message(HWND window, UINT message, WPARAM wparam, LPARAM lparam, LRESULT *result)
{
    if (!dark) return false;
    switch (message) {
    case MESSAGE_DRAW_MENU:
        draw_menu_bar(window, (const menu_bar_drawing *)lparam);
        *result = TRUE;
        return true;
    case MESSAGE_DRAW_MENU_ITEM:
        draw_menu_item((const menu_item_drawing *)lparam);
        *result = TRUE;
        return true;
    case WM_NCPAINT:
    case WM_NCACTIVATE:
        *result = DefSubclassProc(window, message, wparam, lparam);
        cover_menu_line(window);
        return true;
    default:
        return false;
    }
}

bool dark_settings_message(HWND window, UINT message, WPARAM wparam, LPARAM lparam, LRESULT *result)
{
    (void)lparam;
    if (!dark) return false;
    HDC dc = (HDC)wparam;
    switch (message) {
    case WM_ERASEBKGND: {
        RECT area;
        GetClientRect(window, &area);
        FillRect(dc, &area, back);
        *result = TRUE;
        return true;
    }
    case WM_CTLCOLORSTATIC:
    case WM_CTLCOLORBTN:
    case WM_CTLCOLORDLG:
        SetTextColor(dc, text_color);
        SetBkColor(dc, back_color);
        *result = (LRESULT)back;
        return true;
    case WM_CTLCOLOREDIT:
    case WM_CTLCOLORLISTBOX:
        SetTextColor(dc, text_color);
        SetBkColor(dc, field_color);
        *result = (LRESULT)field;
        return true;
    default:
        return false;
    }
}
