//! 複数のタスクが共有する `Atomic<T>` の値を持つ。
use crate::MirValue;
use reml_analysis_model::fixed_integer_semantics::FixedIntegerType;
use std::{cell::RefCell, rc::Rc};

/// 写しても同じ値を指す。
#[derive(Clone, Debug)]
pub struct MirAtomic(Rc<Cell>);

#[derive(Debug)]
struct Cell {
    value: RefCell<MirValue>,
    /// 整数を折り返す幅。整数でないか、作成時に決まっていなければ `None`。
    integer: Option<FixedIntegerType>,
}

impl MirAtomic {
    pub(crate) fn new(value: MirValue, integer: Option<FixedIntegerType>) -> Self {
        Self(Rc::new(Cell {
            value: RefCell::new(value),
            integer,
        }))
    }

    pub(crate) fn get(&self) -> MirValue {
        self.0.value.borrow().clone()
    }

    pub(crate) fn replace(&self, value: MirValue) -> MirValue {
        self.0.value.replace(value)
    }

    pub(crate) fn integer(&self) -> Option<FixedIntegerType> {
        self.0.integer
    }
}

impl PartialEq for MirAtomic {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}
