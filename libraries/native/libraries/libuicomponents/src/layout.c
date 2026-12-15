#include <uicomponents/layout.h>
#include <float.h>
#include <math.h>

static float smaller(float a, float b) { return a < b ? a : b; }
static float larger(float a, float b) { return a > b ? a : b; }
static float extent(UicSize size, bool row) { return row ? size.width : size.height; }
static bool dimension(float n) { return isfinite(n) && n >= 0; }
static bool valid(UicSize s) { return dimension(s.width) && dimension(s.height); }

static UicRect intersect(UicRect a, UicRect b)
{
    const float x = larger(a.x, b.x), y = larger(a.y, b.y);
    return (UicRect){x, y, larger(0, smaller(a.x + a.width, b.x + b.width) - x),
        larger(0, smaller(a.y + a.height, b.y + b.height) - y)};
}

static bool measure(UicLayout *node, UicSize limit, unsigned depth)
{
    if (depth > 128 || !valid(node->preferred) || !valid(node->minimum) ||
        !dimension(node->gap) || !dimension(node->padding) || !dimension(node->grow) ||
        !isfinite(node->offset) || (node->count && !node->children) ||
        node->direction < UIC_LEAF || node->direction > UIC_STACK ||
        (node->direction == UIC_LEAF && node->count)) return false;
    const bool row = node->direction == UIC_ROW, col = node->direction == UIC_COLUMN;
    if (node->scroll && !(row || col)) return false;
    const float inset = 2 * node->padding;
    const UicSize available = {
        row && node->scroll ? FLT_MAX : larger(0, limit.width - inset),
        col && node->scroll ? FLT_MAX : larger(0, limit.height - inset)
    };
    float width = 0, height = 0;
    for (size_t i = 0; i < node->count; ++i) {
        UicLayout *child = &node->children[i];
        if (!measure(child, available, depth + 1)) return false;
        float gap = i ? node->gap : 0;
        width = row ? width + gap + child->measured.width : larger(width, child->measured.width);
        height = col ? height + gap + child->measured.height : larger(height, child->measured.height);
    }
    width = larger(width, node->preferred.width) + inset;
    height = larger(height, node->preferred.height) + inset;
    if (!dimension(width) || !dimension(height)) return false;
    node->measured = (UicSize){
        larger(node->minimum.width, smaller(limit.width, width)),
        larger(node->minimum.height, smaller(limit.height, height))
    };
    return true;
}

static bool place(UicLayout *node, UicRect box, UicRect clip)
{
    if (!isfinite(box.x) || !isfinite(box.y) || !isfinite(box.x + box.width) ||
        !isfinite(box.y + box.height)) return false;
    node->bounds = box;
    node->clip = intersect(clip, box);
    node->scroll_limit = 0;
    if (!node->count) return true;
    const float p = node->padding;
    const UicRect inner = {box.x + p, box.y + p, larger(0, box.width - 2*p), larger(0, box.height - 2*p)};
    clip = intersect(node->clip, inner);
    const bool row = node->direction == UIC_ROW;
    if (node->direction == UIC_STACK) {
        for (size_t i = 0; i < node->count; ++i)
            if (!place(&node->children[i], inner, clip)) return false;
        return true;
    }
    double used = (node->count - 1) * (double)node->gap, grow = 0, shrink = 0;
    for (size_t i = 0; i < node->count; ++i) {
        const UicLayout *child = &node->children[i];
        used += extent(child->measured, row);
        grow += child->grow;
        shrink += extent(child->measured, row) - extent(child->minimum, row);
    }
    if (used > FLT_MAX) return false;
    double extra = (row ? inner.width : inner.height) - used;
    if (node->scroll && extra < 0) {
        node->scroll_limit = (float)-extra;
        extra = 0;
    }
    double cursor = -smaller(node->scroll_limit, larger(0, node->offset));
    for (size_t i = 0; i < node->count; ++i) {
        UicLayout *child = &node->children[i];
        double size = extent(child->measured, row);
        const double minimum = extent(child->minimum, row);
        if (extra > 0 && grow > 0) size += extra * child->grow / grow;
        if (extra < 0 && shrink > 0) size = (-extra >= shrink) ? minimum :
            size + extra * (size - minimum) / shrink;
        UicRect bounds = inner;
        if (row) { bounds.x += (float)cursor; bounds.width = (float)size; }
        else { bounds.y += (float)cursor; bounds.height = (float)size; }
        if (!place(child, bounds, clip)) return false;
        cursor += size + node->gap;
    }
    return true;
}

bool uic_layout(UicLayout *root, UicRect viewport)
{
    const UicSize limit = {viewport.width, viewport.height};
    return root && valid(limit) && measure(root, limit, 1) && place(root, viewport, viewport);
}
