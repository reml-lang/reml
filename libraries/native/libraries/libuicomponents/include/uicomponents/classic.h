#ifndef UICOMPONENTS_CLASSIC_H
#define UICOMPONENTS_CLASSIC_H

#include <uicomponents/widgets.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Emit a standard text button from a snapshot obtained with uic_widget_info.
 * Roles other than UIC_BUTTON and empty clips produce no commands. Geometry
 * is in logical points and each command carries info->entry.clip. The centered
 * label requests the adapter's default font at 11 pt. As with uic_widgets_paint,
 * consume each command synchronously and keep the snapshot's strings valid. */
void uic_classic_paint_button(const UicWidgetInfo *info, const UicPainter *painter);

/* Emit a two-state checkbox from a UIC_CHECKBOX snapshot. Pass the font size
 * and the intrinsic label width measured with the same font and size that
 * the adapter will draw, in logical points. A zero width suppresses label
 * focus dots. An empty label gets indicator focus dots. Each command carries
 * the widget clip. Consume commands and polyline points during draw. */
void uic_classic_paint_checkbox(const UicWidgetInfo *info, float font_size, float label_width,
                                const UicPainter *painter);

/* Emit one option from a UIC_RADIO snapshot. Pass the font size and intrinsic
 * label width in logical points, measured with the font the adapter will draw.
 * An empty label or zero label width omits focus dots. Each command carries
 * the widget clip. */
void uic_classic_paint_radio(const UicWidgetInfo *info, float font_size, float label_width,
                             const UicPainter *painter);

#ifdef __cplusplus
}
#endif
#endif
