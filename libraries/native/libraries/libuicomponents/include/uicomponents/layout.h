#ifndef UICOMPONENTS_LAYOUT_H
#define UICOMPONENTS_LAYOUT_H

#include <uicomponents/core.h>
#ifdef __cplusplus
extern "C" {
#endif

typedef enum { UIC_LEAF, UIC_ROW, UIC_COLUMN, UIC_STACK } UicDirection;
typedef struct { float width, height; } UicSize;
typedef struct UicLayout UicLayout;

/* 入力は呼び出し側が所有する木。子の配列は兄弟順で、共有しない。
 * 主軸は希望寸法から最小寸法まで縮む。余りは grow の比で配る。
 * 交差軸と stack は親の内側に合わせる。スクロールは主軸だけ。 */
struct UicLayout {
    UicDirection direction;
    UicLayout *children;
    size_t count;
    UicSize preferred, minimum;
    float padding, gap, grow;
    bool scroll;
    float offset;

    /* 以下は出力。bounds と clip は原点を含む絶対座標。 */
    UicSize measured;
    UicRect bounds, clip;
    float scroll_limit;
};

/* 非有限値、負の寸法、深さ128を超える木は失敗。失敗時の出力は使わない。 */
bool uic_layout(UicLayout *root, UicRect viewport);

#ifdef __cplusplus
}
#endif
#endif
