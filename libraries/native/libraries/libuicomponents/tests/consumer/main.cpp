#include <uicomponents/core.h>
#include <uicomponents/widgets.h>

int main()
{
    UicContext *ui = uic_create(200, 100);
    if (!ui) return 1;
    const UicId group = uic_radio_group(ui, {UIC_NONE, {10, 10, 140, 80}, "Format", nullptr},
                                        nullptr, nullptr);
    const UicId option = uic_radio_option(ui, {group, {0, 25, 140, 24}, "Summary", nullptr});
    const bool ok = option && uic_activate(ui, option) && uic_radio_selected(ui, group) == option;
    uic_destroy(ui);
    return ok ? 0 : 1;
}
