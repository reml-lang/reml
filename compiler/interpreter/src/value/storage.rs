//! 明示共有できる格納位置と、呼び出し中の借用権限。

use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::Rc;

pub struct MirStorage<T> {
    location: Rc<Location<T>>,
    loan: Option<Rc<Loan>>,
}

struct Location<T> {
    value: RefCell<T>,
    loans: Rc<Loans>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StorageError {
    Conflict,
    ReadOnly,
    OwnerRequired,
    InvalidElement,
}

impl StorageError {
    pub(crate) fn diagnostic(self) -> (&'static str, &'static str) {
        match self {
            Self::Conflict => (
                "ownership.storage.borrow_conflict",
                "同じ格納位置への借用が競合しました。",
            ),
            Self::ReadOnly => (
                "ownership.storage.read_only",
                "読み取り借用から書き込み権限を取得できません。",
            ),
            Self::OwnerRequired => (
                "ownership.storage.share_requires_owner",
                "格納位置の共有には所有するハンドルが必要です。",
            ),
            Self::InvalidElement => (
                "ownership.storage.element_borrow_type",
                "短期借用できる格納要素がありません。",
            ),
        }
    }
}

#[derive(Default)]
struct Loans {
    readers: Cell<usize>,
    writer: Cell<bool>,
}

impl Loans {
    fn permits(&self, write: bool) -> bool {
        !self.writer.get() && (!write || self.readers.get() == 0)
    }
}

enum LoanSource {
    Owned(Rc<Loans>),
    Borrowed(Rc<Loan>),
}

impl LoanSource {
    fn state(&self) -> &Loans {
        match self {
            Self::Owned(loans) => loans,
            Self::Borrowed(loan) => &loan.children,
        }
    }
}

struct Loan {
    source: LoanSource,
    children: Loans,
    write: bool,
    // 要素を借りている間、要素を保持する格納領域の読み取り権限も保持する。
    container: Option<Rc<Loan>>,
}

impl Drop for Loan {
    fn drop(&mut self) {
        let state = self.source.state();
        if self.write {
            state.writer.set(false);
        } else {
            state.readers.set(state.readers.get() - 1);
        }
    }
}

impl<T> MirStorage<T> {
    pub(crate) fn new(value: T) -> Self {
        Self {
            location: Rc::new(Location {
                value: RefCell::new(value),
                loans: Rc::default(),
            }),
            loan: None,
        }
    }

    pub(crate) fn borrow_for_call(&self, write: bool) -> Result<Self, StorageError> {
        self.borrow_with_container(write, None)
    }

    pub(crate) fn borrow_element<U>(
        &self,
        container: &MirStorage<U>,
    ) -> Result<Self, StorageError> {
        let container = container.loan.clone().ok_or(StorageError::InvalidElement)?;
        self.borrow_with_container(false, Some(container))
    }

    fn borrow_with_container(
        &self,
        write: bool,
        container: Option<Rc<Loan>>,
    ) -> Result<Self, StorageError> {
        self.check_access(write)?;
        let source = match &self.loan {
            Some(loan) => LoanSource::Borrowed(Rc::clone(loan)),
            None => LoanSource::Owned(Rc::clone(&self.location.loans)),
        };
        let state = source.state();
        if write {
            state.writer.set(true);
        } else {
            state.readers.set(
                state
                    .readers
                    .get()
                    .checked_add(1)
                    .ok_or(StorageError::Conflict)?,
            );
        }
        Ok(Self {
            location: Rc::clone(&self.location),
            loan: Some(Rc::new(Loan {
                source,
                children: Loans::default(),
                write,
                container,
            })),
        })
    }

    pub(crate) fn share(&self) -> Result<Self, StorageError> {
        self.retain(true)
    }

    pub(crate) fn read_view(&self) -> Result<Self, StorageError> {
        self.retain(false)
    }

    fn retain(&self, writable: bool) -> Result<Self, StorageError> {
        // 現在の呼び出しが所有ハンドルから得た借用だけを認める。
        if self.loan.as_ref().is_some_and(|loan| {
            loan.container.is_some() || matches!(loan.source, LoanSource::Borrowed(_))
        }) {
            return Err(StorageError::OwnerRequired);
        }
        self.check_access(writable)?;
        Ok(Self {
            location: Rc::clone(&self.location),
            loan: None,
        })
    }

    pub(crate) fn read<R>(&self, read: impl FnOnce(&T) -> R) -> Result<R, StorageError> {
        self.check_access(false)?;
        let value = self
            .location
            .value
            .try_borrow()
            .map_err(|_| StorageError::Conflict)?;
        Ok(read(&value))
    }

    pub(crate) fn write<R>(&self, write: impl FnOnce(&mut T) -> R) -> Result<R, StorageError> {
        self.check_access(true)?;
        let mut value = self
            .location
            .value
            .try_borrow_mut()
            .map_err(|_| StorageError::Conflict)?;
        Ok(write(&mut value))
    }

    fn check_access(&self, write: bool) -> Result<(), StorageError> {
        let state = match &self.loan {
            Some(loan) if write && !loan.write => return Err(StorageError::ReadOnly),
            Some(loan) => &loan.children,
            None => &self.location.loans,
        };
        if state.permits(write) {
            Ok(())
        } else {
            Err(StorageError::Conflict)
        }
    }
}

impl<T> Clone for MirStorage<T> {
    fn clone(&self) -> Self {
        Self {
            location: Rc::clone(&self.location),
            loan: self.loan.clone(),
        }
    }
}

impl<T> PartialEq for MirStorage<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.location, &other.location)
    }
}

impl<T> fmt::Debug for MirStorage<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("MirStorage(..)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_holds_the_parent_loan_until_the_last_reborrow_drops() {
        let owner = MirStorage::new(1);
        let shared = owner.share().unwrap();
        let writer = owner.borrow_for_call(true).unwrap();
        let reader = writer.borrow_for_call(false).unwrap();

        assert_eq!(reader.read(|value| *value), Ok(1));
        assert_eq!(reader.borrow_for_call(true), Err(StorageError::ReadOnly));
        assert_eq!(
            writer.write(|value| *value = 2),
            Err(StorageError::Conflict)
        );
        drop(writer);
        assert_eq!(shared.read(|value| *value), Err(StorageError::Conflict));
        drop(reader);

        assert_eq!(shared.write(|value| *value = 42), Ok(()));
        assert_eq!(owner.read(|value| *value), Ok(42));
    }

    #[test]
    fn storage_releases_readers_one_at_a_time_and_rejects_sharing_from_a_reborrow() {
        let owner = MirStorage::new(1);
        let first_reader = owner.borrow_for_call(false).unwrap();
        let second_reader = owner.borrow_for_call(false).unwrap();
        drop(first_reader);
        assert_eq!(owner.borrow_for_call(true), Err(StorageError::Conflict));
        assert_eq!(second_reader.read(|value| *value), Ok(1));
        drop(second_reader);

        let writer = owner.borrow_for_call(true).unwrap();
        let nested = writer.borrow_for_call(true).unwrap();
        assert_eq!(nested.share(), Err(StorageError::OwnerRequired));
        drop(nested);
        assert_eq!(writer.write(|value| *value = 42), Ok(()));
    }

    #[test]
    fn element_loan_blocks_writes_to_both_locations_until_the_last_reborrow_ends() {
        let element = MirStorage::new(7);
        let container = MirStorage::new(vec![element.clone()]);
        let read = container.borrow_for_call(false).unwrap();
        let projected = element.borrow_element(&read).unwrap();
        let nested = projected.borrow_for_call(false).unwrap();
        drop(read);
        drop(projected);

        assert_eq!(nested.read(|value| *value), Ok(7));
        assert_eq!(container.write(Vec::clear), Err(StorageError::Conflict));
        assert_eq!(
            element.write(|value| *value = 0),
            Err(StorageError::Conflict)
        );
        drop(nested);

        assert_eq!(element.write(|value| *value = 9), Ok(()));
        assert_eq!(container.write(Vec::clear), Ok(()));
    }
}
