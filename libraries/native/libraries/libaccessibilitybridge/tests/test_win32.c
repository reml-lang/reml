#define COBJMACROS
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <objbase.h> /* uiautomation.h needs "interface", which LEAN_AND_MEAN leaves out. */
#include <initguid.h>
#include <uiautomation.h>

#include <stdio.h>
#include <stdlib.h>
#include <wchar.h>
#include <accessibilitybridge/win32.h>

#define CHECK(condition) do { \
    if (!(condition)) { fprintf(stderr, "%d: %s\n", __LINE__, #condition); exit(1); } \
} while (0)

enum { ROOT = 1, TREE, ROW, AVAILABLE, UNAVAILABLE };

typedef struct {
    ab_bridge *bridge;
    ab_id focus;
    unsigned invoked;
} fixture;

static void publish(fixture *test)
{
    const ab_node nodes[] = {
        {ROOT, 0, "AccessKit Windows", AB_GROUP, {0, 0, 270, 150}, 0, 0},
        {TREE, ROOT, "Project Tree", AB_TREE, {8, 8, 230, 30}, 0, 0},
        {ROW, TREE, "Demo Project", AB_TREE_ROW, {14, 10, 210, 22}, AB_SELECTED, AB_FOCUS | AB_SELECT},
        {AVAILABLE, ROOT, "Apply changes", AB_CHECKBOX, {14, 52, 190, 30},
         test->invoked ? AB_CHECKED : 0, AB_PRESS | AB_FOCUS},
        {UNAVAILABLE, ROOT, "Unavailable command", AB_BUTTON, {14, 90, 190, 30}, AB_DISABLED, AB_PRESS},
    };
    CHECK(ab_replace(test->bridge, nodes, sizeof(nodes) / sizeof(*nodes), ROOT, test->focus) == AB_OK);
}

static bool action(void *opaque, ab_id id, ab_action requested)
{
    fixture *test = opaque;
    if (requested == AB_FOCUS) {
        test->focus = id;
    } else if (id == AVAILABLE && requested == AB_PRESS) {
        ++test->invoked;
    } else {
        fprintf(stderr, "Unexpected action %u on node %llu\n",
                (unsigned)requested, (unsigned long long)id);
        return false;
    }
    publish(test);
    return true;
}

static IUIAutomationElement *find(IUIAutomation *automation, IUIAutomationElement *root, const wchar_t *name)
{
    VARIANT value;
    VariantInit(&value);
    V_VT(&value) = VT_BSTR;
    V_BSTR(&value) = SysAllocString(name);
    CHECK(V_BSTR(&value));
    IUIAutomationCondition *condition = NULL;
    CHECK(SUCCEEDED(IUIAutomation_CreatePropertyCondition(automation, UIA_NamePropertyId, value, &condition)));
    VariantClear(&value);
    IUIAutomationElement *item = NULL;
    CHECK(SUCCEEDED(IUIAutomationElement_FindFirst(root, TreeScope_Subtree, condition, &item)) && item);
    IUIAutomationCondition_Release(condition);
    return item;
}

static int probe(HWND hwnd, DWORD owner)
{
    wchar_t title[80];
    DWORD actual_owner;
    CHECK(GetWindowThreadProcessId(hwnd, &actual_owner) && actual_owner == owner);
    CHECK(GetWindowTextW(hwnd, title, 80) > 0 && wcscmp(title, L"AccessKit Windows contract test") == 0);
    CHECK(SUCCEEDED(CoInitializeEx(NULL, COINIT_MULTITHREADED)));
    IUIAutomation *automation = NULL;
    CHECK(SUCCEEDED(CoCreateInstance(&CLSID_CUIAutomation, NULL, CLSCTX_INPROC_SERVER,
                                    &IID_IUIAutomation, (void **)&automation)) && automation);
    IUIAutomationElement *root = NULL;
    CHECK(SUCCEEDED(IUIAutomation_ElementFromHandle(automation, hwnd, &root)) && root);
    IUIAutomationElement *row = find(automation, root, L"Demo Project");
    CONTROLTYPEID role;
    CHECK(SUCCEEDED(IUIAutomationElement_get_CurrentControlType(row, &role)) && role == UIA_TreeItemControlTypeId);
    IUIAutomationElement_Release(row);
    IUIAutomationElement *disabled = find(automation, root, L"Unavailable command");
    BOOL enabled = TRUE;
    CHECK(SUCCEEDED(IUIAutomationElement_get_CurrentIsEnabled(disabled, &enabled)) && !enabled);
    IUIAutomationElement_Release(disabled);

    IUIAutomationElement *item = find(automation, root, L"Apply changes");
    RECT bounds;
    POINT client_origin = {0};
    CHECK(ClientToScreen(hwnd, &client_origin));
    CHECK(SUCCEEDED(IUIAutomationElement_get_CurrentBoundingRectangle(item, &bounds)));
    const UINT dpi = GetDpiForWindow(hwnd);
    CHECK(dpi && labs(bounds.left - (client_origin.x + MulDiv(14, dpi, 96))) <= 1);
    CHECK(labs((bounds.right - bounds.left) - MulDiv(190, dpi, 96)) <= 1);
    IUIAutomationTogglePattern *toggle = NULL;
    CHECK(SUCCEEDED(IUIAutomationElement_GetCurrentPatternAs(item, UIA_TogglePatternId,
                                                            &IID_IUIAutomationTogglePattern, (void **)&toggle)) && toggle);
    enum ToggleState state;
    CHECK(SUCCEEDED(IUIAutomationTogglePattern_get_CurrentToggleState(toggle, &state)) && state == ToggleState_Off);
    CHECK(SUCCEEDED(IUIAutomationTogglePattern_Toggle(toggle)));
    for (unsigned attempt = 0; attempt < 100; ++attempt) {
        CHECK(SUCCEEDED(IUIAutomationTogglePattern_get_CurrentToggleState(toggle, &state)));
        if (state == ToggleState_On) break;
        Sleep(20);
    }
    CHECK(state == ToggleState_On);

    IUIAutomationTogglePattern_Release(toggle);
    IUIAutomationElement_Release(item);
    IUIAutomationElement_Release(root);
    IUIAutomation_Release(automation);
    CoUninitialize();
    printf("External UI Automation: TreeItem, disabled item, %u DPI bounds, and checked state passed\n", dpi);
    return 0;
}

int main(int argc, char **argv)
{
    CHECK(SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2));
    if (argc == 3) return probe((HWND)(UINT_PTR)strtoull(argv[1], NULL, 10), strtoul(argv[2], NULL, 10));

    HINSTANCE module = GetModuleHandleW(NULL);
    const wchar_t window_class[] = L"AccessKitContractFixture";
    const WNDCLASSW cls = {.lpfnWndProc = DefWindowProcW, .hInstance = module, .lpszClassName = window_class};
    CHECK(RegisterClassW(&cls));
    HWND window = CreateWindowExW(0, window_class, L"AccessKit Windows contract test", WS_OVERLAPPEDWINDOW,
        CW_USEDEFAULT, CW_USEDEFAULT, 420, 280, NULL, NULL, module, NULL);
    CHECK(window);
    fixture test = {.bridge = ab_create(action, &test), .focus = ROW};
    CHECK(test.bridge);
    publish(&test);
    ab_win32 *adapter = ab_win32_attach(test.bridge, window);
    CHECK(adapter);
    CHECK(!ab_win32_attach(test.bridge, window));
    ShowWindow(window, SW_SHOWNOACTIVATE);

    wchar_t executable[MAX_PATH], arguments[MAX_PATH + 80];
    const DWORD size = GetModuleFileNameW(NULL, executable, MAX_PATH);
    CHECK(size && size < MAX_PATH);
    CHECK(swprintf(arguments, sizeof(arguments) / sizeof(*arguments), L"\"%ls\" %llu %lu",
        executable, (unsigned long long)(UINT_PTR)window, (unsigned long)GetCurrentProcessId()) > 0);
    STARTUPINFOW startup = {.cb = sizeof(startup)};
    PROCESS_INFORMATION child;
    CHECK(CreateProcessW(executable, arguments, NULL, NULL, TRUE, 0, NULL, NULL, &startup, &child));
    CloseHandle(child.hThread);
    const ULONGLONG deadline = GetTickCount64() + 15000;
    DWORD wait_result;
    do {
        wait_result = MsgWaitForMultipleObjects(1, &child.hProcess, FALSE, 100, QS_ALLINPUT);
        MSG message;
        while (PeekMessageW(&message, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    } while (wait_result != WAIT_OBJECT_0 && wait_result != WAIT_FAILED && GetTickCount64() < deadline);
    if (wait_result != WAIT_OBJECT_0) TerminateProcess(child.hProcess, 1);
    CHECK(wait_result == WAIT_OBJECT_0);
    DWORD status;
    CHECK(GetExitCodeProcess(child.hProcess, &status) && status == 0);
    CloseHandle(child.hProcess);
    CHECK(test.invoked == 1);

    CHECK(DestroyWindow(window));
    CHECK(ab_win32_detach(adapter) == AB_OK);
    CHECK(ab_destroy(test.bridge) == AB_OK);
    return 0;
}
