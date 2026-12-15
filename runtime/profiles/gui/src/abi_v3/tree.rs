//! 先行順で渡した木を検証し、呼び出し中に文字列と寸法を複製する。
use super::*;
use crate::profile_gui::ui::{Content, Direction, Size, View};

const MAX_NODES: usize = 4096;

use std::collections::BTreeSet;

pub(super) fn read(nodes: Value) -> Result<View<u64>, GuiError> {
    let (view, layers) = decode(nodes)?;
    if layers.is_empty() {
        Ok(view)
    } else {
        Err(invalid())
    }
}

pub(super) fn decode(nodes: Value) -> Result<(View<u64>, BTreeSet<u64>), GuiError> {
    // SAFETY: 呼び出し中に限り、検査済みのリストから要素を借りる。
    let values = unsafe {
        if nodes.is_null()
            || !matches!(
                crate::reml_get_type_tag(nodes),
                crate::REML_TAG_ARRAY | crate::REML_TAG_LIST
            )
        {
            return Err(invalid());
        }
        crate::collections_list_abi::runtime_collect_ptr_list(nodes)
    };
    if values.len() > MAX_NODES {
        return Err(GuiError::new(
            GuiErrorKind::LimitExceeded,
            "profile.gui.tree_limit",
            "部品数が上限を超えています。",
        ));
    }
    let mut rest = values.as_slice();
    let mut layers = BTreeSet::new();
    let root = read_node(&mut rest, 1, &mut layers)?;
    if !rest.is_empty() {
        return Err(invalid());
    }
    Ok((root, layers))
}

fn read_node(
    rest: &mut &[Value],
    depth: usize,
    layers: &mut BTreeSet<u64>,
) -> Result<View<u64>, GuiError> {
    if depth > 128 {
        return Err(invalid());
    }
    let (&item, tail) = rest.split_first().ok_or_else(invalid)?;
    *rest = tail;
    if item.is_null() {
        return Err(invalid());
    }
    // SAFETY: 上位の read が保持するレコードのフィールドを参照し、値だけを持ち出す。
    let field = |name: &std::ffi::CStr| unsafe { crate::reml_field_access(item, name.as_ptr()) };
    let number = |name| unsafe { int(field(name)).ok_or_else(invalid) };
    let dimension =
        |name| number(name).and_then(|n| u32::try_from(n).map(|v| v as f32).map_err(|_| invalid()));
    let kind = number(c"kind")?;
    let count = number(c"children")?;
    let align = number(c"align")?;
    let size = Size {
        width: dimension(c"width")?,
        height: dimension(c"height")?,
    };
    let grow = dimension(c"grow")?;
    let gap = dimension(c"gap")?;
    let padding = dimension(c"padding")?;
    let offset = dimension(c"offset")?;
    if count > rest.len()
        || align > 2
        || (kind != 6 && offset != 0.)
        || (!matches!(kind, 2 | 3) && align != 0)
    {
        return Err(invalid());
    }
    let mut node = match kind {
        0 | 1 | 7 | 8 | 9 if count == 0 => {
            let key = number(c"key")? as u64;
            let label = unsafe { string(field(c"label")) }.ok_or_else(invalid)?;
            if label.contains(['\r', '\n', '\0']) {
                return Err(invalid());
            }
            if matches!(kind, 8 | 9) && (key == 0 || label.trim().is_empty() || !layers.insert(key))
            {
                return Err(invalid());
            }
            let enabled = unsafe { boolean(field(c"enabled")) }.ok_or_else(invalid)?;
            let mut leaf = View::item(key, label, (kind == 1).then_some(key), size);
            if kind == 7 && key == 0 {
                return Err(invalid());
            }
            leaf.text_input = kind == 7;
            if let Content::Item { enabled: flag, .. } = &mut leaf.content {
                *flag = enabled;
            }
            leaf
        }
        5 if count == 0 => View::spacer(size, grow),
        2 | 3 | 4 | 6 => {
            let direction = match kind {
                2 => Direction::Row,
                4 => Direction::Stack,
                _ => Direction::Column,
            };
            let mut children = Vec::new();
            for _ in 0..count {
                children.push(read_node(rest, depth + 1, layers)?);
            }
            // 中央・末尾揃えの余りは外側で吸収し、指定した間隔は部品間だけに入れる。
            let mut group = View::group(direction, children);
            group.gap = gap;
            if align != 0 {
                let mut aligned = vec![View::spacer(Size::default(), 1.), group];
                if align == 1 {
                    aligned.push(View::spacer(Size::default(), 1.));
                }
                group = View::group(direction, aligned);
            }
            if kind == 6 {
                let key = number(c"key")? as u64;
                if key == 0 {
                    return Err(invalid());
                }
                group.scroll_key = Some(key);
                group.scroll = Some(offset);
            }
            group
        }
        _ => return Err(invalid()),
    };
    node.preferred = size;
    node.grow = grow;
    node.padding = padding;
    Ok(node)
}
