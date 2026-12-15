//! MIR の直和型の借用は、所有する束縛とバリアントのフィールドへの経路を保持する。

use crate::{MirDiagnostic, MirValue, Slot};
use std::rc::Rc;

#[derive(Clone)]
pub struct MirSumPlace {
    root: Slot,
    fields: Vec<String>,
}

impl MirSumPlace {
    pub(crate) fn new(root: Slot) -> Self {
        Self {
            root,
            fields: Vec::new(),
        }
    }

    pub(crate) fn field(&self, name: &str) -> Self {
        let mut child = self.clone();
        child.fields.push(name.into());
        child
    }

    pub(crate) fn read<T>(
        &self,
        use_value: impl FnOnce(&MirValue) -> T,
    ) -> Result<T, MirDiagnostic> {
        let root = self.root.try_borrow().map_err(|_| invalid_place())?;
        let mut value = &*root;
        for field in &self.fields {
            let MirValue::Constructor { args, .. } = value else {
                return Err(invalid_place());
            };
            let [MirValue::Record(fields)] = args.as_slice() else {
                return Err(invalid_place());
            };
            value = fields.get(field).ok_or_else(invalid_place)?;
        }
        Ok(use_value(value))
    }

    pub(crate) fn replace(&self, replacement: MirValue) -> Result<(), MirDiagnostic> {
        let mut root = self.root.try_borrow_mut().map_err(|_| invalid_place())?;
        let mut value = &mut *root;
        for field in &self.fields {
            let MirValue::Constructor { args, .. } = value else {
                return Err(invalid_place());
            };
            let [MirValue::Record(fields)] = args.as_mut_slice() else {
                return Err(invalid_place());
            };
            value = fields.get_mut(field).ok_or_else(invalid_place)?;
        }
        *value = replacement;
        Ok(())
    }
}

impl std::fmt::Debug for MirSumPlace {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_tuple("SumPlace")
            .field(&self.fields)
            .finish()
    }
}

impl PartialEq for MirSumPlace {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.root, &other.root) && self.fields == other.fields
    }
}

fn invalid_place() -> MirDiagnostic {
    MirDiagnostic::new("execution.mir.control_invalid", "直和型の借用先が無効です")
}
