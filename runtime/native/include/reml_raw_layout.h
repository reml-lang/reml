#ifndef REML_RAW_LAYOUT_H
#define REML_RAW_LAYOUT_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/** ターゲットのサイズ・アラインメントと値の受け渡し方を保持する v2 レイアウト。 */
typedef struct {
    uint64_t schema_version;
    uint64_t size;
    uint64_t align;
    uint8_t copyable;
    uint8_t carrier_kind;
    uint8_t reserved[6];
} reml_raw_type_layout_v2_t;

enum {
    REML_RAW_TYPE_LAYOUT_SCHEMA_V2 = 2,
    REML_RAW_LAYOUT_BUNDLE_MAX_ENTRIES = 1024,
    REML_RAW_CARRIER_BOOL_V2 = 0,
    REML_RAW_CARRIER_I64_V2 = 1,
    REML_RAW_CARRIER_F64_V2 = 2,
    REML_RAW_CARRIER_HANDLE_V2 = 3,
    REML_RAW_CARRIER_I32_V2 = 4,
    REML_RAW_CARRIER_UNIT_V2 = 5,
    /** 箱で渡す値。size と align は中身の配置で、メモリ上の配置がない型は size を 0 にする。 */
    REML_RAW_CARRIER_BOXED_V2 = 6,
    REML_RAW_CARRIER_UNSUPPORTED_V2 = 255,
};

static inline bool reml_raw_layout_init_v2(
    reml_raw_type_layout_v2_t* layout,
    uint64_t size,
    uint64_t align,
    bool copyable,
    uint8_t carrier_kind
) {
    if (align == 0 || (align & (align - 1)) != 0 || carrier_kind == REML_RAW_CARRIER_UNSUPPORTED_V2) {
        return false;
    }
    layout->schema_version = REML_RAW_TYPE_LAYOUT_SCHEMA_V2;
    layout->size = size;
    layout->align = align;
    layout->copyable = copyable ? 1 : 0;
    layout->carrier_kind = carrier_kind;
    for (unsigned index = 0; index < sizeof(layout->reserved); index++) {
        layout->reserved[index] = 0;
    }
    return true;
}

/** 指定した個数のレイアウトを保持する参照カウント付きの表を作る。 */
void* reml_raw_layout_bundle_new_v2(int64_t count);
bool reml_raw_layout_bundle_set_v2(
    void* bundle, int64_t index, uint64_t size, uint64_t align, bool copyable, uint8_t carrier_kind
);
bool reml_raw_layout_bundle_get_v2(
    void* bundle, int64_t index, reml_raw_type_layout_v2_t* out_layout
);
/** 初期化済みのレイアウトを別の位置へ複製する。両方の表を借用する。 */
bool reml_raw_layout_bundle_copy_v2(
    void* destination, int64_t destination_index, void* source, int64_t source_index
);

/** 生成時と呼び出し時の片方だけが各位置を埋めていることを検査し、出力先があればコピーする。 */
static inline bool reml_raw_layout_merge_v2(
    reml_raw_type_layout_v2_t* destination,
    const reml_raw_type_layout_v2_t* creator,
    const reml_raw_type_layout_v2_t* invocation,
    int64_t count
) {
    for (int64_t index = 0; index < count; index++) {
        bool fixed = creator[index].schema_version == REML_RAW_TYPE_LAYOUT_SCHEMA_V2;
        bool supplied = invocation != NULL
            && invocation[index].schema_version == REML_RAW_TYPE_LAYOUT_SCHEMA_V2;
        if (fixed == supplied) {
            return false;
        }
        if (destination != NULL) {
            destination[index] = fixed ? creator[index] : invocation[index];
        }
    }
    return true;
}

/** 生成側の表と同じ長さの呼び出し側の表を解決し、完成した表の所有参照を返す。 */
void* reml_raw_layout_bundle_resolve_v2(void* creator, void* invocation);

#endif
