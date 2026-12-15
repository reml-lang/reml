#include <uicomponents/widgets.h>

static void notify(UicContext *ui, UicEvent event, void *data)
{
    (void)ui;
    unsigned *calls = data;
    if (event.kind == UIC_CHECKBOX_CHANGED && event.checked) ++*calls;
}

int main(void)
{
    UicContext *ui = uic_create(200, 100);
    if (!ui) return 1;
    unsigned calls = 0;
    UicId box = uic_checkbox(ui, (UicWidgetSpec){UIC_NONE, {10, 10, 120, 24}, "Check", 0},
                            false, notify, &calls);
    uic_pointer(ui, UIC_POINTER_DOWN, 20, 20);
    uic_pointer(ui, UIC_POINTER_UP, 20, 20);
    bool checked = false;
    const bool ok = box && uic_checkbox_get(ui, box, &checked) && checked && calls == 1;
    uic_destroy(ui);
    return ok ? 0 : 1;
}
