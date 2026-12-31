//! Emits QBE IL from the shared control flow.

use super::{
    callback, cleanup_marker_symbol, CParameterType, CReturnType, CScalarType, Comparison,
    FloatArithmetic, FloatCast, Operation, Program, ScalarType, SourceMetadataKind, StringRuntime,
    Terminator, FIXED_ARRAY_WRITE,
};
use std::collections::BTreeSet;
use std::fmt::Write;

fn scalar_type(ty: ScalarType) -> &'static str {
    match ty {
        ScalarType::Float32 => "s",
        ScalarType::Float64 => "d",
        ScalarType::Str => ":reml_string",
        _ => "l",
    }
}

fn extern_type(ty: CScalarType) -> &'static str {
    match ty {
        CScalarType::Integer(integer) if integer.bits == 8 && integer.signed => "sb",
        CScalarType::Integer(integer) if integer.bits == 8 => "ub",
        CScalarType::Integer(integer) if integer.bits == 16 && integer.signed => "sh",
        CScalarType::Integer(integer) if integer.bits == 16 => "uh",
        CScalarType::Integer(integer) if integer.bits == 32 => "w",
        CScalarType::Integer(_) => "l",
        CScalarType::Bool => "ub",
        CScalarType::Float32 => "s",
        CScalarType::Float64 => "d",
    }
}

fn extern_return_extension(ty: CScalarType) -> Option<&'static str> {
    match (extern_type(ty), ty) {
        ("sb", _) => Some("extsb"),
        ("ub", _) => Some("extub"),
        ("sh", _) => Some("extsh"),
        ("uh", _) => Some("extuh"),
        ("w", CScalarType::Integer(i)) if i.signed => Some("extsw"),
        ("w", _) => Some("extuw"),
        _ => None,
    }
}

fn callback_descriptor(descriptor: callback::Descriptor) -> String {
    format!(
        "l $reml_pilot_text{}, l {}, ub {}",
        descriptor.data, descriptor.arity, descriptor.result
    )
}

fn emit_extern_call(
    il: &mut String,
    value: usize,
    callee: &str,
    arguments: &str,
    abi: Option<&str>,
    extension: Option<&str>,
) -> std::fmt::Result {
    match (abi, extension) {
        (None, _) => {
            writeln!(il, "  call {callee}({arguments})")?;
            writeln!(il, "  %v{value} =l copy 0")
        }
        (Some(abi), Some(extension)) => {
            writeln!(il, "  %c_result{value} ={abi} call {callee}({arguments})")?;
            writeln!(il, "  %v{value} =l {extension} %c_result{value}")
        }
        (Some(abi), None) => writeln!(il, "  %v{value} ={abi} call {callee}({arguments})"),
    }
}

pub(super) fn emit(program: &Program) -> String {
    let mut il = String::from("type :reml_string = { l, l }\n");
    let extern_addresses = program
        .functions
        .iter()
        .flat_map(|function| &function.blocks)
        .flat_map(|block| &block.operations)
        .filter_map(|operation| match operation {
            Operation::ExternAddress(_, index) => Some(*index),
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    // Runtime-resolved Mach-O external symbols obtain their addresses through data relocations.
    for index in extern_addresses {
        writeln!(
            il,
            "data $reml_pilot_extern_address{index} = align 8 {{ l ${} }}",
            program.externs[index].symbol,
        )
        .unwrap();
    }
    if program.has_panic {
        il.push_str("data $reml_pilot_panic_placeholder = align 8 { z 16 }\n");
    }
    let closure_call = if program.has_panic {
        "reml_call_propagating"
    } else {
        "reml_call"
    };
    for (index, text) in program.strings.iter().enumerate() {
        write!(il, "data $reml_pilot_text{index} = {{ ").unwrap();
        for byte in text.bytes() {
            write!(il, "b {byte}, ").unwrap();
        }
        writeln!(il, "b 0 }}").unwrap();
        writeln!(
            il,
            "data $reml_pilot_view{index} = {{ l $reml_pilot_text{index}, l {} }}",
            text.len()
        )
        .unwrap();
    }
    for (index, table) in program.pattern_tables.iter().enumerate() {
        let bytes = table.iter().map(u8::to_string).collect::<Vec<_>>();
        writeln!(
            il,
            "data $reml_pilot_table{index} = {{ b {} }}",
            bytes.join(" ")
        )
        .unwrap();
    }
    for (index, ty) in program.globals.iter().enumerate() {
        let size = if *ty == ScalarType::Str { 16 } else { 8 };
        writeln!(
            il,
            "data $reml_pilot_global{index} = align 8 {{ z {size} }}"
        )
        .unwrap();
    }
    for (index, function) in program.functions.iter().enumerate() {
        let params = function
            .params
            .iter()
            .enumerate()
            .map(|(param, ty)| format!("{} %v{param}", scalar_type(*ty)))
            .collect::<Vec<_>>()
            .join(", ");
        let result = scalar_type(function.result);
        let value_type = |id: usize| scalar_type(function.values[id]);
        writeln!(il, "\nfunction {result} $reml_pilot_f{index}({params}) {{").unwrap();
        for (id, block) in function.blocks.iter().enumerate() {
            writeln!(il, "@b{id}").unwrap();
            if id == 0 {
                for (slot, ty) in function.slots.iter().enumerate() {
                    let size = if *ty == ScalarType::Str { 16 } else { 8 };
                    writeln!(il, "  %slot{slot} =l alloc8 {size}").unwrap();
                }
                for op in function.blocks.iter().flat_map(|block| &block.operations) {
                    if let Operation::Load(value, slot) = op {
                        if function.slots[*slot] == ScalarType::Str {
                            writeln!(il, "  %v{value} =l alloc8 16").unwrap();
                        }
                    }
                    if let Operation::Aggregate(value, _, items)
                    | Operation::ClosureCall(value, _, items) = op
                    {
                        if !items.is_empty() {
                            writeln!(il, "  %items{value} =l alloc8 {}", items.len() * 8).unwrap();
                        }
                    }
                }
            }
            for op in &block.operations {
                match op {
                    Operation::CheckLaunchCapability { allowed, launch, id, stage } => {
                        writeln!(il, "  %capability{allowed} =ub call $reml_check_launch_capability_v1(l %v{launch}, l $reml_pilot_text{id}, l $reml_pilot_text{stage})").unwrap();
                        writeln!(il, "  %v{allowed} =l extub %capability{allowed}")
                    }
                    Operation::PanicGeneration(value) => {
                        writeln!(il, "  %v{value} =l call $reml_panic_generation()")
                    }
                    Operation::CleanupMarker(enter) => {
                        writeln!(il, "  call ${}()", cleanup_marker_symbol(*enter))
                    }
                    Operation::KeepReturnedError(value, before) => {
                        writeln!(il, "  call $reml_panic_keep_returned_error_v1(l %v{value}, l %v{before})")
                    }
                    Operation::PanicRaise(message) => {
                        writeln!(il, "  %panic_data{message} =l loadl %v{message}").unwrap();
                        writeln!(il, "  %panic_length_ptr{message} =l add %v{message}, 8").unwrap();
                        writeln!(il, "  %panic_length{message} =l loadl %panic_length_ptr{message}").unwrap();
                        writeln!(il, "  call $reml_panic_raise(l %panic_data{message}, l %panic_length{message})")
                    }
                    Operation::Constant(value, number) => {
                        writeln!(il, "  %v{value} =l copy {number}")
                    }
                    Operation::FloatConstant(value, number) => {
                        // QBE interprets integer constants as bit patterns of the type used at the call site.
                        let ty = value_type(*value);
                        let bits = if ty == "s" {
                            i64::from((*number as f32).to_bits())
                        } else {
                            number.to_bits() as i64
                        };
                        writeln!(il, "  %v{value} ={ty} copy {bits}")
                    }
                    Operation::FloatArithmetic(value, op, left, right) => {
                        let ty = value_type(*value);
                        let op = match op {
                            FloatArithmetic::Add => "add",
                            FloatArithmetic::Subtract => "sub",
                            FloatArithmetic::Multiply => "mul",
                            FloatArithmetic::Divide => "div",
                        };
                        writeln!(il, "  %v{value} ={ty} {op} %v{left}, %v{right}")
                    }
                    Operation::FloatCast(value, op, operand) => match op {
                        FloatCast::FromInt => {
                            let ty = value_type(*value);
                            let op = if function.values[*operand].is_unsigned() {
                                "ultof"
                            } else {
                                "sltof"
                            };
                            writeln!(il, "  %v{value} ={ty} {op} %v{operand}")
                        }
                        FloatCast::Resize if value_type(*value) == "d" => {
                            writeln!(il, "  %v{value} =d exts %v{operand}")
                        }
                        FloatCast::Resize => writeln!(il, "  %v{value} =s truncd %v{operand}"),
                        FloatCast::ToBool => {
                            let ty = value_type(*operand);
                            writeln!(il, "  %cmp{value} =w cne{ty} %v{operand}, {ty}_0").unwrap();
                            writeln!(il, "  %v{value} =l extuw %cmp{value}")
                        }
                    },
                    Operation::Load(value, slot) => {
                        let ty = value_type(*value);
                        if function.slots[*slot] == ScalarType::Str {
                            writeln!(il, "  blit %slot{slot}, %v{value}, 16")
                        } else {
                            writeln!(il, "  %v{value} ={ty} load{ty} %slot{slot}")
                        }
                    }
                    Operation::Store(slot, value) => {
                        let ty = scalar_type(function.slots[*slot]);
                        if function.slots[*slot] == ScalarType::Str {
                            writeln!(il, "  blit %v{value}, %slot{slot}, 16")
                        } else {
                            writeln!(il, "  store{ty} %v{value}, %slot{slot}")
                        }
                    }
                    Operation::SlotAddress(value, slot) => {
                        writeln!(il, "  %v{value} =l copy %slot{slot}")
                    }
                    Operation::LoadArrayPlace(value, address) => {
                        writeln!(il, "  %v{value} =l loadl %v{address}")
                    }
                    Operation::GlobalLoad(value, slot) => {
                        let ty = value_type(*value);
                        if program.globals[*slot] == ScalarType::Str {
                            writeln!(il, "  %v{value} =l copy $reml_pilot_global{slot}")
                        } else {
                            writeln!(il, "  %v{value} ={ty} load{ty} $reml_pilot_global{slot}")
                        }
                    }
                    Operation::GlobalStore(slot, value) => {
                        let ty = value_type(*value);
                        if program.globals[*slot] == ScalarType::Str {
                            writeln!(il, "  blit %v{value}, $reml_pilot_global{slot}, 16")
                        } else {
                            writeln!(il, "  store{ty} %v{value}, $reml_pilot_global{slot}")
                        }
                    }
                    Operation::Compare(value, comparison, left, right) => {
                        let category = function.values[*left];
                        let predicate =
                            match (category.is_float() || category.is_unsigned(), comparison) {
                                (_, Comparison::Eq) => "eq",
                                (_, Comparison::Ne) => "ne",
                                (true, Comparison::Lt) => "lt",
                                (true, Comparison::Le) => "le",
                                (true, Comparison::Gt) => "gt",
                                (true, Comparison::Ge) => "ge",
                                (false, Comparison::Lt) => "slt",
                                (false, Comparison::Le) => "sle",
                                (false, Comparison::Gt) => "sgt",
                                (false, Comparison::Ge) => "sge",
                            };
                        let unsigned = if category.is_unsigned()
                            && !matches!(comparison, Comparison::Eq | Comparison::Ne)
                        {
                            "u"
                        } else {
                            ""
                        };
                        let predicate = format!("c{unsigned}{predicate}{}", scalar_type(category));
                        writeln!(il, "  %cmp{value} =w {predicate} %v{left}, %v{right}").unwrap();
                        writeln!(il, "  %v{value} =l extuw %cmp{value}")
                    }
                    Operation::Call(value, target, arguments) => {
                        let arguments = arguments
                            .iter()
                            .map(|argument| format!("{} %v{argument}", value_type(*argument)))
                            .collect::<Vec<_>>()
                            .join(", ");
                        let ty = value_type(*value);
                        writeln!(
                            il,
                            "  %v{value} ={ty} call $reml_pilot_f{target}({arguments})"
                        )
                    }
                    Operation::ExternAddress(value, index) => writeln!(
                        il, "  %v{value} =l loadl $reml_pilot_extern_address{index}"
                    ),
                    Operation::ExternIndirectCall(value, callee, index, arguments) => {
                        let signature = &program.c_function_pointers[*index];
                        let arguments = arguments
                            .iter()
                            .zip(&signature.params)
                            .map(|(argument, ty)| format!("{} %v{argument}", extern_type(*ty)))
                            .collect::<Vec<_>>()
                            .join(", ");
                        emit_extern_call(
                            &mut il,
                            *value,
                            &format!("%v{callee}"),
                            &arguments,
                            signature.result.map(extern_type),
                            signature.result.and_then(extern_return_extension),
                        )
                    }
                    Operation::CheckExternFunctionPointer(value) => writeln!(
                        il, "  call $reml_extern_function_pointer_check_v1(l %v{value})"
                    ),
                    Operation::ExternCall(value, target, arguments, scope) => {
                        let signature = &program.externs[*target];
                        let arguments = arguments
                            .iter()
                            .zip(&signature.params)
                            .map(|(argument, ty)| {
                                let abi = match ty {
                                    CParameterType::Scalar(ty) => extern_type(*ty),
                                    CParameterType::Address(_) | CParameterType::FunctionPointer(_) | CParameterType::NullableFunctionPointer(_) | CParameterType::BorrowedCallback(_) | CParameterType::RetainedCallback
                                    | CParameterType::Borrowed(_) | CParameterType::BorrowedRegion { .. } | CParameterType::BorrowedString | CParameterType::BorrowedStruct(_) | CParameterType::BorrowedStructValue(_) | CParameterType::BorrowedForeign(_)
                                    | CParameterType::BorrowedOpaque { .. } | CParameterType::Transferred(_) => "l",
                                };
                                format!("{abi} %v{argument}")
                            })
                            .collect::<Vec<_>>()
                            .join(", ");
                        let result = match &signature.result {
                            CReturnType::Void => None,
                            CReturnType::Scalar(ty) => Some(extern_type(*ty)),
                            CReturnType::Address(_) | CReturnType::FunctionPointer(_) | CReturnType::NullableFunctionPointer(_) | CReturnType::OwnedForeign(_) => Some("l"),
                        };
                        let extension = match &signature.result {
                            CReturnType::Scalar(ty) => extern_return_extension(*ty),
                            _ => None,
                        };
                        emit_extern_call(
                            &mut il, *value, &format!("${}", signature.symbol), &arguments, result, extension,
                        ).unwrap();
                        if let Some(scope) = scope {
                            writeln!(il, "  call $reml_extern_pointer_call_finish_v1(l %v{scope})").unwrap();
                        }
                        Ok(())
                    }
                    Operation::AdoptForeignPointer(result, address, target, domain) => {
                        let CReturnType::OwnedForeign(owner) = &program.externs[*target].result else {
                            unreachable!("所有戻り値の契約");
                        };
                        let destructor = &owner.destructor;
                        let align = owner.pointee.alignment();
                        let len = program.strings[*domain].len();
                        let mutable = u8::from(owner.mutable);
                        writeln!(il, "  %v{result} =l call $reml_extern_owned_pointer_adopt_v2(l %v{address}, l ${destructor}, l {align}, l $reml_pilot_text{domain}, l {len}, l {mutable})")
                    }
                    Operation::ForeignCallNew(call) => writeln!(
                        il, "  %v{call} =l call $reml_extern_pointer_call_new_v1()"
                    ),
                    Operation::ForeignCallAddCallback(call, owner, descriptor) => writeln!(
                        il, "  call ${}(l %v{call}, l %v{owner}, {})",
                        callback::BORROW_SYMBOL, callback_descriptor(*descriptor)
                    ),
                    Operation::ForeignCallbackFinish(error, scope, owned) => {
                        let (address, release) = if let Some((value, external)) = owned {
                            let CReturnType::OwnedForeign(owner) = &program.externs[*external].result else {
                                unreachable!("所有戻り値の契約");
                            };
                            (format!("%v{value}"), format!("${}", owner.destructor))
                        } else {
                            ("0".into(), "0".into())
                        };
                        writeln!(il, "  %v{error} =l call ${}(l %v{scope}, l {address}, l {release})", callback::FINISH_SYMBOL)
                    }
                    Operation::CallbackRuntime(value, call, arguments) => {
                        let arguments = match (*call, arguments.as_slice()) {
                            (callback::RuntimeCall::Bind(descriptor), [closure, signature, fallback]) => {
                                format!("l %v{closure}, l %v{signature}, l %v{fallback}, {}", callback_descriptor(descriptor))
                            }
                            (callback::RuntimeCall::Free, [owner]) => format!("l %v{owner}"),
                            (callback::RuntimeCall::Signature, [params, result, variadic]) => {
                                format!("l %v{params}, l %v{result}, ub %v{variadic}")
                            }
                            (callback::RuntimeCall::Double | callback::RuntimeCall::Int | callback::RuntimeCall::Void, []) => String::new(),
                            _ => unreachable!("コールバックの型検査済み呼び出し"),
                        };
                        writeln!(il, "  %v{value} =l call ${}({arguments})", call.symbol())
                    }
                    Operation::ForeignCallAdd(call, value, align, transfer) => {
                        let metadata = if let Some(transfer) = transfer {
                            let contract = transfer.contract(&program.externs);
                            let domain = transfer.domain;
                            let len = program.strings[domain].len();
                            let mutable = u8::from(contract.mutable);
                            format!("l ${}, l $reml_pilot_text{domain}, l {len}, l {mutable}", contract.destructor)
                        } else {
                            "l 0, l 0, l 0, l 0".into()
                        };
                        writeln!(il, "  call $reml_extern_pointer_call_add_v1(l %v{call}, l %v{value}, l {align}, {metadata})")
                    }
                    Operation::ForeignCallPrepare(prepared, call) => writeln!(
                        il, "  %v{prepared} =l call $reml_extern_pointer_call_prepare_v1(l %v{call})"
                    ),
                    Operation::ForeignCallAddress(address, call, index) => writeln!(
                        il, "  %v{address} =l call $reml_extern_pointer_call_address_v1(l %v{call}, l {index})"
                    ),
                    Operation::RawAddress(handle, slot, size, scope) => writeln!(
                        il, "  %v{handle} =l call $reml_raw_memory_register_call_borrow_v1(l %slot{slot}, l {size}, l %slot{scope})"
                    ),
                    Operation::BorrowAddress(address, handle, size) => writeln!(
                        il, "  %v{address} =l call $reml_raw_memory_borrow_read_handle_v1(l %v{handle}, l {size}, l {size})"
                    ),
                    Operation::ReleaseRawBorrows(scope) => writeln!(
                        il, "  call $reml_raw_memory_release_call_borrows_v1(l %slot{scope})"
                    ),
                    Operation::ClosureNew(value, env, entry) => writeln!(
                        il, "  %v{value} =l call $reml_closure_new(l %v{env}, l $reml_pilot_f{entry})"
                    ),
                    Operation::ClosureCall(value, callee, args) => {
                        let address = pack_pointers(&mut il, *value, args);
                        writeln!(il, "  %v{value} =l call ${closure_call}(l %v{callee}, l {}, l {address})", args.len())
                    }
                    Operation::ClosureArgument(value, argv, index) => {
                        writeln!(il, "  %arg{value} =l add %v{argv}, {}", index * 8).unwrap();
                        writeln!(il, "  %v{value} =l loadl %arg{value}")
                    }
                    Operation::ScalarRuntimeCall(value, runtime, arguments, flags) => {
                        let arguments = arguments
                            .iter()
                            .map(|argument| format!("{} %v{argument}", value_type(*argument)))
                            .chain(flags.iter().map(|flag| format!("w {flag}")))
                            .collect::<Vec<_>>()
                            .join(", ");
                        let symbol = runtime.symbol();
                        writeln!(il, "  %v{value} ={} call ${symbol}({arguments})", value_type(*value))
                    }
                    Operation::IoCall(value, runtime, arguments) => {
                        let arguments = arguments
                            .iter()
                            .map(|argument| format!("{} %v{argument}", value_type(*argument)))
                            .collect::<Vec<_>>()
                            .join(", ");
                        let symbol = runtime.symbol();
                        writeln!(il, "  %v{value} =l call ${symbol}({arguments})")
                    }
                    Operation::SequenceCall(value, runtime, arguments, layout) => {
                        let mut arguments = arguments
                            .iter()
                            .map(|argument| format!("l %v{argument}"))
                            .collect::<Vec<_>>();
                        let mut symbol = runtime.symbol();
                        if let Some(layout) = layout {
                            arguments.push(format!("l $reml_pilot_text{layout}"));
                            arguments.push(format!("l {}", program.strings[*layout].len()));
                            symbol = reml_mir::collection_key::typed_collection_symbol(symbol)
                                .expect("型付きコレクション ABI");
                        }
                        let arguments = arguments.join(", ");
                        if runtime.returns_bool() {
                            writeln!(il, "  %sequence{value} =ub call ${symbol}({arguments})").unwrap();
                            writeln!(il, "  %v{value} =l extub %sequence{value}")
                        } else {
                            writeln!(il, "  %v{value} =l call ${symbol}({arguments})")
                        }
                    }
                    Operation::Refcount(value, retain) => {
                        let symbol = if *retain { "inc_ref" } else { "dec_ref" };
                        writeln!(il, "  call ${symbol}(l %v{value})")
                    }
                    Operation::Box(result, operand) => {
                        let ty = function.values[*operand];
                        let (symbol, _) = ty.boxing_symbols();
                        let arg = match ty {
                            ScalarType::Float32 => {
                                writeln!(il, "  %wide{result} =d exts %v{operand}").unwrap();
                                format!("d %wide{result}")
                            }
                            ScalarType::Bool => format!("ub %v{operand}"),
                            ScalarType::Char => format!("w %v{operand}"),
                            _ => format!("{} %v{operand}", scalar_type(ty)),
                        };
                        writeln!(il, "  %v{result} =l call ${symbol}({arg})")
                    }
                    Operation::Unbox(result, operand) => {
                        let ty = function.values[*result];
                        let (_, symbol) = ty.boxing_symbols();
                        match ty {
                            ScalarType::Float32 => {
                                writeln!(il, "  %wide{result} =d call ${symbol}(l %v{operand})")
                                    .unwrap();
                                writeln!(il, "  %v{result} =s truncd %wide{result}")
                            }
                            ScalarType::Bool => {
                                writeln!(il, "  %bool{result} =ub call ${symbol}(l %v{operand})")
                                    .unwrap();
                                writeln!(il, "  %v{result} =l extuw %bool{result}")
                            }
                            ScalarType::Char => {
                                writeln!(il, "  %char{result} =w call ${symbol}(l %v{operand})")
                                    .unwrap();
                                writeln!(il, "  %v{result} =l extuw %char{result}")
                            }
                            _ => writeln!(
                                il,
                                "  %v{result} ={} call ${symbol}(l %v{operand})",
                                scalar_type(ty)
                            ),
                        }
                    }
                    Operation::Aggregate(result, kind, items) => {
                        let address = pack_pointers(&mut il, *result, items);
                        writeln!(
                            il,
                            "  %v{result} =l call ${}(l {}, l {address})",
                            kind.constructor(),
                            items.len()
                        )
                    }
                    Operation::AggregateGet(result, kind, value, index) => {
                        writeln!(
                            il,
                            "  %v{result} =l call ${}(l %v{value}, l {index})",
                            kind.getter()
                        )
                    }
                    Operation::SequenceLength(result, sequence, layout) => {
                        writeln!(il, "  %v{result} =l call ${}(l %v{sequence})", layout.length_symbol())
                    }
                    Operation::ArrayGet(result, array, index, access) => {
                        writeln!(il, "  %v{result} =l call ${}(l %v{array}, l %v{index})", access.symbol())
                    }
                    Operation::FixedArrayWrite(place, index, value) => {
                        writeln!(il, "  call ${FIXED_ARRAY_WRITE}(l %v{place}, l %v{index}, l %v{value})")
                    }
                    Operation::SequenceSlice(result, sequence, front, back, layout) => {
                        writeln!(il, "  %v{result} =l call ${}(l %v{sequence}, l {front}, l {back})", layout.slice_symbol())
                    }
                    Operation::RegisterSourceMetadata(value, kind, index) => {
                        let arity = match kind {
                            SourceMetadataKind::Record => String::new(),
                            SourceMetadataKind::Variant(arity) => format!(", l {arity}"),
                        };
                        writeln!(
                            il,
                            "  call ${}(l %v{value}, l $reml_pilot_text{index}, l {}{arity})",
                            kind.symbol(),
                            program.strings[*index].len(),
                        )
                    }
                    Operation::AdtNew(result, tag, payload) => {
                        writeln!(
                            il,
                            "  %v{result} =l call $reml_adt_new(w {tag}, l %v{payload})"
                        )
                    }
                    Operation::AdtTest(result, input, tag) => {
                        writeln!(
                            il,
                            "  %adt_test{result} =ub call $reml_is_ctor_tag(l %v{input}, w {tag})"
                        )
                        .unwrap();
                        writeln!(il, "  %v{result} =l extuw %adt_test{result}")
                    }
                    Operation::AdtPayload(result, input) => {
                        writeln!(il, "  %v{result} =l call $reml_adt_payload(l %v{input})")
                    }
                    Operation::OptionCall(result, runtime, input) => {
                        writeln!(
                            il,
                            "  %v{result} =l call ${}(l %v{input})",
                            runtime.symbol()
                        )
                    }
                    Operation::StringConstant(value, index) => {
                        writeln!(il, "  %v{value} =l copy $reml_pilot_view{index}")
                    }
                    Operation::RegexMatch(result, target, pattern) => {
                        writeln!(
                            il,
                            "  %regex_data{result} =l loadl %v{target}\n  %regex_end{result} =l add %v{target}, 8\n  %regex_length{result} =l loadl %regex_end{result}\n  %regex{result} =ub call $reml_pattern_table_match(l %regex_data{result}, l %regex_length{result}, l $reml_pilot_table{pattern})"
                        )
                        .unwrap();
                        writeln!(il, "  %v{result} =l extub %regex{result}")
                    }
                    Operation::StringCall(result, runtime, arguments) => {
                        // QBE represents aggregates by address and assigns them to the C ABI at the call boundary.
                        let ty = match runtime {
                            StringRuntime::Compare | StringRuntime::RawEqual | StringRuntime::JsonStringify => "l",
                            StringRuntime::FormatFloat => "d",
                            _ => ":reml_string",
                        };
                        let arguments = arguments
                            .iter()
                            .map(|argument| format!("{ty} %v{argument}"))
                            .collect::<Vec<_>>()
                            .join(", ");
                        let symbol = runtime.symbol();
                        match result {
                            Some(value) if *runtime == StringRuntime::Compare => {
                                writeln!(il, "  %order{value} =w call ${symbol}({arguments})")
                                    .unwrap();
                                writeln!(il, "  %v{value} =l extsw %order{value}")
                            }
                            Some(value) if *runtime == StringRuntime::RawEqual => {
                                writeln!(il, "  %equal{value} =w call ${symbol}({arguments})")
                                    .unwrap();
                                writeln!(il, "  %v{value} =l extuw %equal{value}")
                            }
                            Some(value) if runtime.parses_float() => {
                                writeln!(il, "  %v{value} =l call ${symbol}({arguments})")
                            }
                            Some(value) => writeln!(
                                il,
                                "  %v{value} =:reml_string call ${symbol}({arguments})"
                            ),
                            None => writeln!(il, "  call ${symbol}({arguments})"),
                        }
                    }
                }
                .unwrap();
            }
            match block.terminator.as_ref().expect("制御フローには終端がある") {
                Terminator::Jump(target) => writeln!(il, "  jmp @b{target}"),
                Terminator::Branch(test, yes, no) => {
                    writeln!(il, "  jnz %v{test}, @b{yes}, @b{no}")
                }
                Terminator::Return(value) => writeln!(il, "  ret %v{value}"),
                Terminator::PanicReturn => {
                    let value = if function.result == ScalarType::Str {
                        "$reml_pilot_panic_placeholder"
                    } else {
                        "0"
                    };
                    writeln!(il, "  ret {value}")
                }
                Terminator::InitializationCycle(text) => {
                    writeln!(
                        il,
                        "  call $reml_module_initialization_cycle(l $reml_pilot_text{text})"
                    )
                    .unwrap();
                    writeln!(il, "  hlt")
                }
                Terminator::Trap => writeln!(il, "  hlt"),
            }
            .unwrap();
        }
        il.push_str("}\n");
    }
    writeln!(il, "\nexport function w $main(w %argc, l %argv) {{\n@entry\n  %base =l alloc8 8\n  call $reml_effect_stack_set_stack_base(l %base)").unwrap();
    if program.needs_c_borrow_grant() {
        il.push_str("  call $reml_capture_c_borrow_grant_v1()\n");
    }
    if let Some(slot) = program.launch_capabilities_slot {
        il.push_str("  %launch_capabilities =l call $reml_capture_launch_capabilities_v1()\n");
        writeln!(
            il,
            "  storel %launch_capabilities, $reml_pilot_global{slot}"
        )
        .unwrap();
    }
    writeln!(il, "  %result =l call $reml_pilot_f{}()", program.main).unwrap();
    if program.launch_capabilities_slot.is_some() {
        il.push_str("  call $reml_release_launch_capabilities_v1(l %launch_capabilities)\n");
    }
    if program.has_panic {
        il.push_str("  call $reml_panic_finish()\n");
    }
    il.push_str("  %status =w call $reml_stdio_exit_status(w %result)\n  ret %status\n}\n");
    il
}

fn pack_pointers(il: &mut String, result: usize, items: &[usize]) -> String {
    if items.is_empty() {
        return "0".into();
    }
    for (index, item) in items.iter().enumerate() {
        writeln!(
            il,
            "  %item{result}_{index} =l add %items{result}, {}",
            index * 8
        )
        .unwrap();
        writeln!(il, "  storel %v{item}, %item{result}_{index}").unwrap();
    }
    format!("%items{result}")
}
