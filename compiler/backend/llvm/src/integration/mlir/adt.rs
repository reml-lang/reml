//! 型付き MIR の直和型をネイティブランタイムのタグとペイロードに変換する。

use super::*;
use reml_mir::{MirPattern, MirSumVariant};

pub(super) const RUNTIME_DECLARATIONS: &str = concat!(
    "  llvm.func @reml_adt_new(i32, !llvm.ptr) -> !llvm.ptr\n",
    "  llvm.func @reml_is_ctor_tag(!llvm.ptr, i32) -> i1\n",
    "  llvm.func @reml_adt_payload(!llvm.ptr) -> !llvm.ptr\n",
    "  llvm.func @reml_source_metadata_register_variant(!llvm.ptr, !llvm.ptr, i64, i64)\n",
);

pub(super) struct Variant<'a> {
    sum: &'a MirSumType,
    variant: &'a MirSumVariant,
    tag: usize,
}

impl Variant<'_> {
    fn payload_parser<'a>(
        &'a self,
        ty: &'a ValueType,
        sum_types: &'a [MirSumType],
    ) -> TypeParser<'a> {
        let ValueType::Adt { arguments, .. } = ty else {
            unreachable!("コンストラクタの型は解決済みです");
        };
        TypeParser {
            sum_types,
            parameters: &self.sum.type_parameters,
            arguments,
        }
    }
}

impl<'a> FunctionEmitter<'a, '_> {
    pub(super) fn adt_variant(&self, ty: &ValueType, name: &str) -> Option<Variant<'a>> {
        let ValueType::Adt { index, .. } = ty else {
            return None;
        };
        let sum = &self.sum_types[*index];
        let name = if let Some((owner, variant)) = name.rsplit_once("::") {
            if owner != sum.name {
                return None;
            }
            variant
        } else {
            name
        };
        let (tag, variant) = sum
            .variants
            .iter()
            .enumerate()
            .find(|(_, variant)| variant.name == name)?;
        Some(Variant { sum, variant, tag })
    }

    pub(super) fn adt_constructor(
        &mut self,
        expr: &MirWireExpr,
        ty: &ValueType,
        layout: Variant<'a>,
        args: &[usize],
        locals: &Scope<'a>,
    ) -> Emit<Value> {
        let parameters = &layout.variant.parameters;
        if args.len() != parameters.len() {
            return Err(self.error(expr, "コンストラクタの引数の個数が一致しません"));
        }
        // 引数をすべて評価してから箱を作り、引数評価中の早期退出で箱が残らないようにする。
        let types = layout.payload_parser(ty, self.sum_types);
        let mut items = Vec::with_capacity(args.len());
        for (&argument, label) in args.iter().zip(parameters) {
            let ty = types
                .parse_payload(label)
                .map_err(|message| self.error(expr, message))?;
            items.push(self.constructor_payload(expr, argument, &ty, locals)?);
        }
        self.runtime.adt = true;
        let (payload, owns_payload) = match items.as_slice() {
            [] => {
                let null = self.fresh(ValueType::Unit);
                self.line(format_args!("{null} = llvm.mlir.zero : !llvm.ptr"));
                (null.to_string(), false)
            }
            [item] => self.box_runtime_value(item),
            _ => (self.make_tuple(&items, ValueType::Unit).to_string(), true),
        };
        let tag = self.integer_constant(layout.tag, I32);
        let result = self.fresh(ty.clone());
        self.line(format_args!(
            "{result} = llvm.call @reml_adt_new({tag}, {payload}) : (i32, !llvm.ptr) -> !llvm.ptr"
        ));
        if owns_payload {
            self.line(format_args!(
                "llvm.call @dec_ref({payload}) : (!llvm.ptr) -> ()"
            ));
        }
        let identity = format!("{}\u{1f}{}", layout.sum.name, layout.variant.name);
        let address = self.string_address(&identity);
        let length = self.integer_constant(identity.len(), I64);
        let arity = self.integer_constant(args.len(), I64);
        self.line(format_args!(
            "llvm.call @reml_source_metadata_register_variant({result}, {address}, {length}, {arity}) : (!llvm.ptr, !llvm.ptr, i64, i64) -> ()"
        ));
        Ok(self.track_managed(result))
    }

    pub(super) fn adt_pattern(
        &mut self,
        expr: &MirWireExpr,
        constructor: (&str, &'a [MirPattern]),
        value: &Value,
        miss: BlockLabel,
        bindings: &mut Scope<'a>,
    ) -> Emit<()> {
        let (name, args) = constructor;
        let layout = self.adt_variant(&value.ty, name).ok_or_else(|| {
            self.error(
                expr,
                format!("コンストラクタ {name} が照合対象の型にありません"),
            )
        })?;
        let parameters = &layout.variant.parameters;
        if args.len() != parameters.len() {
            return Err(self.error(expr, "コンストラクタパターンの引数の個数が一致しません"));
        }
        self.runtime.adt = true;
        let tag = self.integer_constant(layout.tag, I32);
        let matched = self.fresh(ValueType::Bool);
        self.line(format_args!(
            "{matched} = llvm.call @reml_is_ctor_tag({value}, {tag}) : (!llvm.ptr, i32) -> i1"
        ));
        self.branch_on_pattern(&matched, true, miss);
        let mut fields = args
            .iter()
            .zip(parameters)
            .enumerate()
            .filter(|(_, (arg, _))| {
                !matches!(
                    arg.kind,
                    MirPatternKind::Tagged(MirTaggedPatternKind::Wildcard)
                )
            })
            .peekable();
        if fields.peek().is_none() {
            return Ok(());
        }
        let payload = self.fresh(ValueType::Unit);
        self.line(format_args!(
            "{payload} = llvm.call @reml_adt_payload({value}) : (!llvm.ptr) -> !llvm.ptr"
        ));
        let types = layout.payload_parser(&value.ty, self.sum_types);
        for (index, (arg, label)) in fields {
            let ty = types
                .parse_payload(label)
                .map_err(|message| self.error(expr, message))?;
            let field = if args.len() == 1 {
                self.unbox_runtime_value(Value {
                    ty,
                    ..payload.clone()
                })
            } else {
                self.tuple_item(&payload.to_string(), index as i64, &ty)
            };
            self.bind_pattern(expr, arg, &field, miss, bindings)?;
        }
        Ok(())
    }
}
