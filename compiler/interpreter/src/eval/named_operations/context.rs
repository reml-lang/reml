//! Context for value operations. Borrows only the diagnostic location and allocation state.
use super::super::{resource, MirDiagnostic, MirValue, MirWireExpr, ResourceUsage};

pub(in crate::eval) struct ValueOperationContext<'a> {
    pub(in crate::eval) function_name: &'a str,
    pub(in crate::eval) expr: &'a MirWireExpr,
    pub(in crate::eval) usage: &'a mut ResourceUsage,
    pub(in crate::eval) max_allocation_bytes: u64,
}

impl ValueOperationContext<'_> {
    pub(super) fn allocate(&mut self, value: MirValue) -> Result<MirValue, MirDiagnostic> {
        resource::allocate(self.usage, self.max_allocation_bytes, value)
    }
}
