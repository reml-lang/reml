//! Wire contracts for standard I/O methods with a direct runtime entry point.

use super::{
    MirDictRef, MirQualifiedCall, MirQualifiedCallKind, MirTraitWitness, MirTraitWitnessSlot,
    MirWireExpr, MirWireExprKind,
};
use reml_analysis_model::TRAIT_WITNESS_SCHEMA;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeIoMethod {
    Read,
    ReadExact,
    Write,
    Flush,
    FileRead,
    FileReadExact,
    FileWrite,
    FileFlush,
}

impl NativeIoMethod {
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Read => "reml_std_io_reader_read_buffer_v2",
            Self::ReadExact => "reml_std_io_reader_read_exact_v1",
            Self::Write => "reml_std_io_writer_write_v1",
            Self::Flush => "reml_std_io_writer_flush_v1",
            Self::FileRead => "reml_std_io_file_reader_read_buffer_v2",
            Self::FileReadExact => "reml_std_io_file_reader_read_exact_v1",
            Self::FileWrite => "reml_std_io_file_writer_write_v1",
            Self::FileFlush => "reml_std_io_file_writer_flush_v1",
        }
    }

    pub fn operation(self) -> &'static str {
        match self {
            Self::Read => "std.io.Reader.read",
            Self::ReadExact => "std.io.Reader.read_exact",
            Self::Write => "std.io.Writer.write",
            Self::Flush => "std.io.Writer.flush",
            Self::FileRead => "std.io.File.read",
            Self::FileReadExact => "std.io.File.read_exact",
            Self::FileWrite => "std.io.File.write",
            Self::FileFlush => "std.io.File.flush",
        }
    }

    pub fn arity(self) -> usize {
        match self {
            Self::Flush | Self::FileFlush => 1,
            _ => 2,
        }
    }

    fn trait_name(self) -> &'static str {
        match self {
            Self::Read | Self::ReadExact | Self::FileRead | Self::FileReadExact => "Reader",
            Self::Write | Self::Flush | Self::FileWrite | Self::FileFlush => "Writer",
        }
    }

    fn receiver(self) -> &'static str {
        match self {
            Self::Read | Self::ReadExact | Self::Write | Self::Flush => self.trait_name(),
            Self::FileRead | Self::FileReadExact | Self::FileWrite | Self::FileFlush => "File",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Read | Self::FileRead => "read",
            Self::ReadExact | Self::FileReadExact => "read_exact",
            Self::Write | Self::FileWrite => "write",
            Self::Flush | Self::FileFlush => "flush",
        }
    }

    fn implementation(self) -> String {
        let carrier = if self.receiver() == "File" {
            "file"
        } else {
            "resource"
        };
        format!("std.io.{}.native_{carrier}", self.trait_name())
    }

    fn identity(self) -> String {
        let name = self.trait_name();
        format!("stdlib::std.io::{name}#std.io::{name}@1")
    }

    fn matches_witness(self, reference: &MirDictRef) -> bool {
        let trait_name = self.trait_name();
        let receiver = self.receiver();
        let implementation = self.implementation();
        let identity = self.identity();
        let name = self.name();
        let witness = MirTraitWitness {
            schema: TRAIT_WITNESS_SCHEMA.into(),
            trait_definition_package: "stdlib".into(),
            trait_module_path: "std.io".into(),
            trait_declaration_name: trait_name.into(),
            trait_declaration_id: format!("std.io::{trait_name}"),
            trait_schema_version: 1,
            trait_identity: identity.clone(),
            impl_identity: implementation.clone(),
            self_type: receiver.into(),
            explicit_args: Vec::new(),
            substitution: Vec::new(),
            method_slots: vec![MirTraitWitnessSlot {
                id: format!("{identity}::method::{name}"),
                name: name.into(),
                implementation: self.symbol().into(),
            }],
            const_slots: Vec::new(),
            associated_type_slots: Vec::new(),
            nested_witnesses: Vec::new(),
        };
        reference.ty.as_deref() == Some(receiver)
            && reference.impl_id.as_deref() == Some(&implementation)
            && reference.requirements.is_empty()
            && reference.witness.as_ref() == Some(&witness)
    }

    pub fn matches_qualified_call(self, call: &MirQualifiedCall) -> bool {
        let receiver = self.receiver();
        let implementation = self.implementation();
        call.kind == MirQualifiedCallKind::TraitMethod
            && call.owner.as_deref() == Some(self.trait_name())
            && call.name.as_deref() == Some(self.name())
            && call.receiver_ty.as_deref() == Some(receiver)
            && call.impl_id.as_deref() == Some(&implementation)
            && call.impl_candidates == [implementation.as_str()]
            && call.identity.as_ref().is_some_and(|identity| {
                identity.owner_kind == "trait"
                    && identity.item_kind == "trait_method"
                    && identity.package_id == "stdlib"
                    && identity.def_id == self.symbol()
                    && identity.declaring_trait_id.as_deref() == Some(&self.identity())
                    && identity.trait_arguments.is_empty()
                    && identity.self_type.as_deref() == Some(receiver)
                    && identity.witness_id.as_deref() == Some(&implementation)
            })
            && call.evaluation.as_ref().is_some_and(|plan| {
                plan.receiver_evaluations == 1
                    && plan
                        .argument_order
                        .iter()
                        .copied()
                        .eq(0..self.arity() as u32)
            })
    }

    pub fn validate_call<'a>(
        call: &MirWireExpr,
        expr: impl Fn(usize) -> Option<&'a MirWireExpr>,
        reference: impl Fn(usize) -> Option<&'a MirDictRef>,
    ) -> Result<Option<(Self, usize)>, &'static str> {
        let MirWireExprKind::Call {
            callee,
            args,
            extern_binding,
        } = &call.kind
        else {
            return Ok(None);
        };
        let Some(callee) = expr(*callee) else {
            return Ok(None);
        };
        let MirWireExprKind::Identifier { ident } = &callee.kind else {
            return Ok(None);
        };
        let method = match ident.get("name").and_then(|name| name.as_str()) {
            Some("reml_std_io_reader_read_buffer_v2") => Self::Read,
            Some("reml_std_io_reader_read_exact_v1") => Self::ReadExact,
            Some("reml_std_io_writer_write_v1") => Self::Write,
            Some("reml_std_io_writer_flush_v1") => Self::Flush,
            Some("reml_std_io_file_reader_read_buffer_v2") => Self::FileRead,
            Some("reml_std_io_file_reader_read_exact_v1") => Self::FileReadExact,
            Some("reml_std_io_file_writer_write_v1") => Self::FileWrite,
            Some("reml_std_io_file_writer_flush_v1") => Self::FileFlush,
            _ => return Ok(None),
        };
        let implementation = method.implementation();
        // A local identifier with the same spelling remains an ordinary callable.
        if !call.dict_ref_ids.iter().copied().any(|id| {
            reference(id).and_then(|reference| reference.impl_id.as_deref())
                == Some(implementation.as_str())
        }) {
            return Ok(None);
        }
        let invalid = "標準 I/O メソッドの呼び出し契約が不正です";
        let result_ty = call.ty.split_whitespace().collect::<String>();
        let signature = match method {
            Self::ReadExact | Self::FileReadExact => {
                result_ty == "Result<Bytes,IoError>"
                    && args
                        .get(1)
                        .and_then(|id| expr(*id))
                        .is_some_and(|arg| matches!(arg.ty.as_str(), "Int" | "Int64" | "i64"))
            }
            Self::Read | Self::FileRead | Self::Write | Self::FileWrite => {
                let writable = matches!(method, Self::Read | Self::FileRead);
                matches!(
                    result_ty.as_str(),
                    "Result<Int,IoError>" | "Result<Int64,IoError>" | "Result<i64,IoError>"
                ) && args.get(1).and_then(|id| expr(*id)).is_some_and(|arg| {
                    let ty = arg.ty.split_whitespace().collect::<String>();
                    if writable {
                        matches!(
                            ty.strip_prefix("&write").unwrap_or(&ty),
                            "Buffer<UInt8>" | "Buffer<u8>"
                        )
                    } else {
                        matches!(ty.as_str(), "Bytes" | "&Bytes")
                    }
                })
            }
            Self::Flush | Self::FileFlush => matches!(
                result_ty.as_str(),
                "Result<(),IoError>" | "Result<Unit,IoError>"
            ),
        };
        if !signature
            || extern_binding.is_some()
            || call.std_api_id.is_some()
            || callee.std_api_id.is_some()
            || call.runtime_call_id.is_some()
            || callee.runtime_call_id.is_some()
            || args.len() != method.arity()
            || args
                .first()
                .and_then(|id| expr(*id))
                .map(|arg| arg.ty.as_str())
                != Some(method.receiver())
        {
            return Err(invalid);
        }
        let mut witnesses = call
            .dict_ref_ids
            .iter()
            .copied()
            .filter(|id| reference(*id).is_some_and(|witness| method.matches_witness(witness)));
        let id = witnesses.next().ok_or(invalid)?;
        if witnesses.any(|other| other != id) {
            return Err(invalid);
        }
        Ok(Some((method, id)))
    }
}
