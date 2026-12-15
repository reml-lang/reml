//! 同じ窓の同じキーだけに入力状態を引き継ぐ。木の検査中は前の表を変更しない。
use super::*;
use crate::profile_gui::edit::{Document, Field};

#[derive(Clone)]
struct Editor {
    model: String,
    field: Field,
    delivered: u64,
}

#[derive(Clone, Copy, Default)]
struct Scroll {
    initial: f32,
    offset: f32,
    limit: f32,
    clip: Rect,
}

#[derive(Default)]
pub(in crate::profile_gui) struct Interaction {
    editors: BTreeMap<u64, Editor>,
    scrolls: BTreeMap<u64, Scroll>,
    order: Vec<u64>,
    pub(in crate::profile_gui) caret_request: Option<(u64, f64, bool)>,
}

impl Interaction {
    pub(super) fn prepare<M>(&self, view: &mut View<M>, next: &mut Self) -> Result<(), Error> {
        if let (Some(key), Some(initial)) = (view.scroll_key, view.scroll) {
            let state = self
                .scrolls
                .get(&key)
                .copied()
                .filter(|s| s.initial == initial)
                .unwrap_or(Scroll {
                    initial,
                    offset: initial,
                    ..Default::default()
                });
            view.scroll = Some(state.offset);
            next.scrolls.insert(key, state);
        }
        match &mut view.content {
            Content::Group(_, children) => {
                for child in children {
                    self.prepare(child, next)?;
                }
            }
            Content::Item { key, label, .. } if view.text_input => {
                let mut editor = match self.editors.get(key) {
                    Some(old) if old.model == *label || old.field.snapshot().text == *label => {
                        old.clone()
                    }
                    _ => Editor {
                        model: String::new(),
                        field: Field::new(
                            Document::new(label.as_str(), 65536)
                                .map_err(|_| Error::InvalidLabel)?,
                        ),
                        delivered: 0,
                    },
                };
                editor.model = std::mem::replace(label, editor.field.snapshot().visible());
                next.editors.insert(*key, editor);
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn place_scroll(&mut self, key: u64, layout: &Layout) {
        if let Some(scroll) = self.scrolls.get_mut(&key) {
            scroll.clip = layout.clip;
            scroll.limit = layout.scroll_limit;
            scroll.offset = scroll.offset.clamp(0., scroll.limit);
            self.order.push(key);
        }
    }

    pub(in crate::profile_gui) fn scroll(&mut self, x: f32, y: f32, delta: f32) -> bool {
        if !delta.is_finite() {
            return false;
        }
        for key in self.order.iter().rev() {
            let Some(state) = self.scrolls.get_mut(key) else {
                continue;
            };
            let r = state.clip;
            if x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height {
                let offset = (state.offset - delta).clamp(0., state.limit);
                if state.offset != offset {
                    state.offset = offset;
                    return true;
                }
            }
        }
        false
    }

    pub(in crate::profile_gui) fn field(&self, key: u64) -> Option<&Field> {
        self.editors.get(&key).map(|editor| &editor.field)
    }

    // windowhost/input.h の wh_command。未確定範囲がある間は IME に任せる。
    pub(in crate::profile_gui) fn command(&self, key: u64, code: i32, extend: bool) -> bool {
        use crate::profile_gui::edit::{Edit, Selection};
        let Some(field) = self.field(key) else {
            return false;
        };
        let mut doc = field.0.borrow_mut();
        let state = doc.state();
        if state.preedit.is_some() {
            return false;
        }
        if code == 27 {
            return doc.undo().unwrap_or(false);
        }
        let Selection { anchor, cursor } = state.selection;
        let start = anchor.min(cursor);
        let end = anchor.max(cursor);
        use unicode_segmentation::UnicodeSegmentation;
        let text = state.text.as_str();
        let left = if matches!(code, 5 | 20) {
            text[..cursor]
                .unicode_word_indices()
                .next_back()
                .map_or(0, |(at, _)| at)
        } else {
            text[..cursor]
                .grapheme_indices(true)
                .next_back()
                .map_or(0, |(at, _)| at)
        };
        let right = if matches!(code, 6 | 21) {
            text[cursor..]
                .unicode_word_indices()
                .next()
                .map_or(text.len(), |(at, word)| cursor + at + word.len())
        } else {
            text[cursor..]
                .graphemes(true)
                .next()
                .map_or(cursor, |cluster| cursor + cluster.len())
        };
        let selection = |pos| {
            Edit::Select(Selection {
                anchor: if extend { anchor } else { pos },
                cursor: pos,
            })
        };
        let edits = match code {
            1 | 5 => vec![selection(if !extend && start < end { start } else { left })],
            2 | 6 => vec![selection(if !extend && start < end { end } else { right })],
            3 | 7 | 9 => vec![selection(0)],
            4 | 8 | 10 => vec![selection(state.text.len())],
            13 => vec![Edit::Select(Selection {
                anchor: 0,
                cursor: state.text.len(),
            })],
            18..=23 => {
                let span = match code {
                    22 => 0..end,
                    23 => start..state.text.len(),
                    _ if start < end => start..end,
                    18 | 20 => left..cursor,
                    _ => cursor..right,
                };
                let pos = span.start;
                vec![
                    Edit::Replace(span, String::new()),
                    Edit::Select(Selection {
                        anchor: pos,
                        cursor: pos,
                    }),
                ]
            }
            _ => return false,
        };
        let before = state.body_revision;
        let revision = state.revision;
        doc.apply(revision, edits).is_ok() && doc.state().body_revision != before
    }

    pub(in crate::profile_gui) fn changes(&mut self) -> Vec<(u64, String)> {
        let mut changes = Vec::new();
        for (&key, editor) in &mut self.editors {
            if let Some(change) = editor.field.take_change() {
                if change.state.body_revision != editor.delivered {
                    editor.delivered = change.state.body_revision;
                    changes.push((key, change.state.text));
                }
            }
        }
        changes
    }
}
