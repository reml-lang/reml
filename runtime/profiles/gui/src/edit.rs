//! 1行入力の確定本文・選択・未確定文字。IME の版と保存対象の版を独立に管理する。
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: usize,
    pub cursor: usize,
}
impl Selection {
    fn validate(self, text: &str) -> Result<(), Error> {
        if text.is_char_boundary(self.anchor) && text.is_char_boundary(self.cursor) {
            Ok(())
        } else {
            Err(Error::InvalidText)
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preedit {
    pub replacement: Range<usize>,
    pub text: String,
    pub selection: Selection,
    pub selection_visible: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Replace(Range<usize>, String),
    Select(Selection),
    Mark(Preedit),
    Clear,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Error {
    Busy = 4,
    Stale = 5,
    InvalidText = 6,
    NoLayout = 7,
    Rejected = 8,
    Overflow = 10,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub text: String,
    pub selection: Selection,
    pub preedit: Option<Preedit>,
    pub revision: u64,
    pub body_revision: u64,
}
impl Snapshot {
    pub fn visible(&self) -> String {
        let mut t = self.text.clone();
        if let Some(p) = &self.preedit {
            if t.get(p.replacement.clone()).is_some() {
                t.replace_range(p.replacement.clone(), &p.text)
            }
        }
        t
    }
    fn validate(&self, limit: usize) -> Result<(), Error> {
        self.selection.validate(&self.text)?;
        validate_text(&self.text, limit)?;
        if let Some(p) = &self.preedit {
            p.selection.validate(&p.text)?;
            validate_text(&p.text, limit)?;
            if self.text.get(p.replacement.clone()).is_none() {
                return Err(Error::InvalidText);
            }
            if self.text.len() - p.replacement.len() > limit - p.text.len() {
                return Err(Error::Overflow);
            }
        }
        Ok(())
    }
}
fn validate_text(text: &str, limit: usize) -> Result<(), Error> {
    if text.len() > limit {
        return Err(Error::Overflow);
    }
    if text.contains(['\n', '\r']) {
        return Err(Error::InvalidText);
    }
    Ok(())
}

#[derive(Debug)]
pub struct Change {
    pub state: Snapshot,
    /// 前回の受信以降に最新状態へ集約した通知数。状態自体には欠落がない。
    pub coalesced: usize,
}

pub struct Document {
    current: Snapshot,
    limit: usize,
    editable: bool,
    undo: Option<(String, Selection)>,
    pending: usize,
}
impl Document {
    pub fn new(text: impl Into<String>, max_bytes: usize) -> Result<Self, Error> {
        let text = text.into();
        let end = text.len();
        let current = Snapshot {
            text,
            selection: Selection {
                anchor: end,
                cursor: end,
            },
            ..Snapshot::default()
        };
        current.validate(max_bytes)?;
        Ok(Self {
            current,
            limit: max_bytes,
            editable: true,
            undo: None,
            pending: 0,
        })
    }
    pub fn state(&self) -> &Snapshot {
        &self.current
    }
    pub fn set_editable(&mut self, editable: bool) {
        self.editable = editable
    }
    pub fn take_change(&mut self) -> Option<Change> {
        let n = std::mem::take(&mut self.pending);
        (n != 0).then(|| Change {
            state: self.current.clone(),
            coalesced: n - 1,
        })
    }

    /// 失敗した場合は版、本文、選択、未確定文字と Undo をすべて保持する。
    pub fn apply(
        &mut self,
        base: u64,
        edits: impl IntoIterator<Item = Edit>,
    ) -> Result<u64, Error> {
        if base != self.current.revision {
            return Err(Error::Stale);
        }
        let mut next = self.current.clone();
        for edit in edits {
            match edit {
                Edit::Replace(range, text) => {
                    if !self.editable {
                        return Err(Error::Rejected);
                    }
                    validate_text(&text, self.limit)?;
                    if next.text.get(range.clone()).is_none() {
                        return Err(Error::InvalidText);
                    }
                    if next.text.len() - range.len() > self.limit - text.len() {
                        return Err(Error::Overflow);
                    }
                    next.text.replace_range(range, &text);
                }
                Edit::Select(s) => {
                    s.validate(&next.text)?;
                    next.selection = s;
                }
                Edit::Mark(p) => {
                    if !self.editable {
                        return Err(Error::Rejected);
                    }
                    next.preedit = Some(p);
                    next.validate(self.limit)?;
                }
                Edit::Clear => next.preedit = None,
            }
        }
        next.validate(self.limit)?;
        let old = &self.current;
        if next == *old {
            return Ok(old.revision);
        }
        if next.text != old.text || next.selection != old.selection {
            next.revision = old.revision.checked_add(1).ok_or(Error::Overflow)?;
        }
        if next.text != old.text {
            next.body_revision = old.body_revision.checked_add(1).ok_or(Error::Overflow)?;
            self.undo = Some((old.text.clone(), old.selection));
        }
        self.current = next;
        self.pending = self.pending.saturating_add(1);
        Ok(self.current.revision)
    }
    pub fn undo(&mut self) -> Result<bool, Error> {
        if self.current.preedit.is_some() {
            return Err(Error::Busy);
        }
        let Some((text, selection)) = self.undo.clone() else {
            return Ok(false);
        };
        self.apply(
            self.current.revision,
            [
                Edit::Replace(0..self.current.text.len(), text),
                Edit::Select(selection),
            ],
        )?;
        self.undo = None;
        Ok(true)
    }
}

/// 表示の再構築から独立した1行入力の状態。同時に結び付けられる入力先は1つ。
#[cfg(reml_gui_canvas)]
#[derive(Clone)]
pub struct Field(
    pub(super) std::rc::Rc<std::cell::RefCell<Document>>,
    pub(super) std::rc::Rc<std::cell::Cell<bool>>,
);
#[cfg(reml_gui_canvas)]
impl Field {
    pub fn new(doc: Document) -> Self {
        Self(
            std::rc::Rc::new(std::cell::RefCell::new(doc)),
            Default::default(),
        )
    }
    pub fn snapshot(&self) -> Snapshot {
        self.0.borrow().state().clone()
    }
    pub fn take_change(&self) -> Option<Change> {
        self.0.borrow_mut().take_change()
    }
    pub fn set_editable(&self, enabled: bool) {
        self.0.borrow_mut().set_editable(enabled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_stale_partial_or_excessive_transactions() {
        let mut doc = Document::new("日本", 9).unwrap();
        let start = Selection::default();
        assert_eq!(doc.apply(0, [Edit::Select(start)]), Ok(1));
        assert_eq!(doc.state().body_revision, 0);
        assert_eq!(
            doc.apply(0, [Edit::Replace(0..3, "a".into())]),
            Err(Error::Stale)
        );
        let before = doc.state().clone();
        assert_eq!(
            doc.apply(
                1,
                [
                    Edit::Replace(0..3, "a".into()),
                    Edit::Replace(1..2, "b".into())
                ]
            ),
            Err(Error::InvalidText)
        );
        assert_eq!(
            doc.apply(1, [Edit::Replace(0..0, "大量".into())]),
            Err(Error::Overflow)
        );
        assert_eq!(*doc.state(), before);
        assert!(doc.take_change().is_some());
        assert!(doc.take_change().is_none());
    }
    #[test]
    fn commit_coalesces_notifications_and_one_undo_restores_selection() {
        let mut doc = Document::new("a", 32).unwrap();
        let end = Selection {
            anchor: 3,
            cursor: 3,
        };
        let mark = Preedit {
            text: "日".into(),
            replacement: 0..1,
            selection: end,
            selection_visible: true,
        };
        doc.apply(0, [Edit::Mark(mark)]).unwrap();
        assert_eq!(doc.state().visible(), "日");
        assert_eq!(doc.state().text, "a");
        let commit = [
            Edit::Clear,
            Edit::Replace(0..1, "日".into()),
            Edit::Select(end),
        ];
        doc.set_editable(false);
        assert_eq!(doc.apply(0, commit.clone()), Err(Error::Rejected));
        assert!(doc.state().preedit.is_some());
        doc.set_editable(true);
        doc.apply(0, commit).unwrap();
        let notification = doc.take_change().unwrap();
        assert_eq!(notification.coalesced, 1);
        assert_eq!(notification.state.body_revision, 1);
        assert!(doc.undo().unwrap());
        assert!(!doc.undo().unwrap());
        assert_eq!(doc.state().text, "a");
        assert_eq!(doc.state().selection.cursor, 1);
        assert_eq!(doc.state().body_revision, 2);
    }
}
