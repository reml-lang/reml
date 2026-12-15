//! Existing native projection rules for scalars, nullability, opaque values, and rejection priority.
use super::*;
use reml_parse_plan::PlanValue;

#[test]
fn plan_value_projection_preserves_nullability_opaque_ownership_and_rejection_codes() {
    let mut handle = primitive_runtime_plan(PlanNode::Eof);
    let opaque = unsafe { reml_box_i64(42) };
    handle.test_state_mut().values.insert(
        "fixture-value".into(),
        OwnedValuePtr::from_owned(opaque).unwrap(),
    );
    let error_cases = [
        (
            PlanValue::Variant {
                tag: "Unknown".into(),
                values: vec![],
            },
            "parse.plan.variant_projection_unsupported",
            "Unknown",
        ),
        (
            PlanValue::Variant {
                tag: "None".into(),
                values: vec![PlanValue::Unit],
            },
            "parse.plan.variant_projection_unsupported",
            "None",
        ),
        (
            PlanValue::Variant {
                tag: "Some".into(),
                values: vec![],
            },
            "parse.plan.variant_projection_unsupported",
            "Some",
        ),
        (
            PlanValue::Opaque {
                identity: "missing".into(),
                capability: "parse.value.opaque".into(),
            },
            "parse.plan.opaque_value_unresolved",
            "missing",
        ),
        (
            PlanValue::Record(BTreeMap::from([
                ("a".into(), PlanValue::Int(7)),
                (
                    "b".into(),
                    PlanValue::Variant {
                        tag: "Unknown".into(),
                        values: vec![],
                    },
                ),
            ])),
            "parse.plan.variant_projection_unsupported",
            "Unknown",
        ),
    ];
    for (value, code, message) in error_cases {
        let error = runtime_plan_value_to_ptr(value, handle.values()).unwrap_err();
        assert_eq!(error.code, code);
        assert_eq!(error.message, message);
    }
    let empty_tuple = runtime_plan_value_to_ptr(PlanValue::Tuple(vec![]), handle.values()).unwrap();
    assert_eq!(format!("{:?}", ParseValue(empty_tuple)), "()");
    unsafe { dec_ref(empty_tuple) };
    let unit_tuple =
        runtime_plan_value_to_ptr(PlanValue::Tuple(vec![PlanValue::Unit]), handle.values())
            .unwrap();
    assert_eq!(format!("{:?}", ParseValue(unit_tuple)), "(())");
    unsafe { dec_ref(unit_tuple) };
    for value in [
        PlanValue::Bool(true),
        PlanValue::Char('é'),
        PlanValue::Int(42),
        PlanValue::Float(1.25),
        PlanValue::Text("text".into()),
        PlanValue::Bytes(vec![0, 255]),
    ] {
        let pointer = runtime_plan_value_to_ptr(value, handle.values()).unwrap();
        assert!(!pointer.is_null());
        unsafe { dec_ref(pointer) };
    }
    assert_eq!(
        runtime_plan_value_to_ptr(PlanValue::Unit, handle.values()).unwrap(),
        unit_value().ptr()
    );
    assert!(runtime_plan_value_to_ptr(
        PlanValue::Variant {
            tag: "None".into(),
            values: vec![]
        },
        handle.values()
    )
    .unwrap()
    .is_null());
    let none = materialize_runtime_plan_result_value(
        PlanValue::Variant {
            tag: "None".into(),
            values: vec![],
        },
        handle.values(),
    )
    .unwrap();
    assert_eq!(unsafe { reml_unbox_char(none) }, OPTION_NONE_CHAR_SENTINEL);
    unsafe { dec_ref(none) };
    let some_unit = materialize_runtime_plan_result_value(
        PlanValue::Variant {
            tag: "Some".into(),
            values: vec![PlanValue::Unit],
        },
        handle.values(),
    )
    .unwrap();
    assert_eq!(unsafe { reml_get_type_tag(some_unit) }, REML_TAG_RECORD);
    assert_eq!(record_field_count(some_unit), 0);
    unsafe { dec_ref(some_unit) };
    let output = runtime_plan_value_to_ptr(
        PlanValue::Opaque {
            identity: "fixture-value".into(),
            capability: "parse.value.opaque".into(),
        },
        handle.values(),
    )
    .unwrap();
    drop(handle);
    assert_eq!(
        unsafe { reml_unbox_i64(output) },
        42,
        "射影のowned cloneはtable解放後もlive"
    );
    unsafe { dec_ref(output) };
}

fn before_runtime_plan_value_to_ptr(
    value: PlanValue,
    handle: &RuntimePlanHandle,
) -> Result<*mut c_void, CallbackError> {
    match value {
        PlanValue::Unit => Ok(unit_value().ptr()),
        PlanValue::Bool(value) => Ok(unsafe { reml_box_bool(u8::from(value)) }),
        PlanValue::Char(value) => Ok(unsafe { reml_box_char(value as u32) }),
        PlanValue::Int(value) => Ok(unsafe { reml_box_i64(value) }),
        PlanValue::Float(value) => Ok(unsafe { reml_box_float(value) }),
        // The native string box owns its buffer. A pointer into a temporary PlanValue string
        // would dangle after return, so move it to a buffer owned by the ABI.
        PlanValue::Text(value) => Ok(box_string_from_str(&value).ptr()),
        // `Bytes` is represented by the native byte-string ABI.  Returning a
        // generic List<Int> here is readable by input adapters, but breaks
        // public Bytes equality and record fields produced by parsers.
        PlanValue::Bytes(values) => Ok(unsafe { crate::net_box_bytes(&values) }),
        PlanValue::Tuple(values) => {
            let mut pointers = values
                .into_iter()
                .map(|value| before_runtime_plan_value_to_ptr(value, handle))
                .collect::<Result<Vec<_>, _>>()?;
            for pointer in &mut pointers {
                *pointer = canonical_parse_value_ptr(ParseValue(*pointer));
            }
            Ok(unsafe { reml_tuple_from(pointers.len() as i64, pointers.as_mut_ptr()) })
        }
        PlanValue::List(values) => {
            let mut list = unsafe { List_u002Eempty() };
            for value in values {
                let value = before_runtime_plan_value_to_ptr(value, handle)?;
                let value = canonical_parse_value_ptr(ParseValue(value));
                list = unsafe { list_push_back_owned_local(list, value) };
                unsafe { dec_ref(value) };
            }
            Ok(list)
        }
        PlanValue::Record(values) => {
            let field_schema = values.keys().cloned().collect::<Vec<_>>().join("\u{1f}");
            let mut pointers = Vec::with_capacity(values.len());
            for value in values.into_values() {
                match before_runtime_plan_value_to_ptr(value, handle) {
                    Ok(pointer) => pointers.push(pointer),
                    Err(error) => {
                        for pointer in pointers {
                            unsafe { dec_ref(pointer) };
                        }
                        return Err(error);
                    }
                }
            }
            for pointer in &mut pointers {
                *pointer = canonical_parse_value_ptr(ParseValue(*pointer));
            }
            let record = unsafe { reml_record_from(pointers.len() as i64, pointers.as_mut_ptr()) };
            unsafe {
                reml_source_metadata_register_record(
                    record,
                    field_schema.as_ptr(),
                    field_schema.len() as i64,
                );
                // record_from retains each field. Release local owners after conversion,
                // or each TokenView or TypedToken nested graph will leak an owner.
                for pointer in pointers {
                    dec_ref(pointer);
                }
            }
            Ok(record)
        }
        PlanValue::Variant { tag, mut values } => match tag.as_str() {
            // LLVM lowering represents Option<T> as nullable T at the language ABI
            // boundary. Keep plan projection aligned with that representation so
            // Option fields inside records are consumable by generated code.
            "None" if values.is_empty() => Ok(std::ptr::null_mut()),
            "Some" if values.len() == 1 => {
                let payload = before_runtime_plan_value_to_ptr(values.remove(0), handle)?;
                Ok(canonical_parse_value_ptr(ParseValue(payload)))
            }
            _ => Err(CallbackError {
                code: "parse.plan.variant_projection_unsupported".into(),
                message: tag,
            }),
        },
        PlanValue::Opaque { identity, .. } => handle
            .values()
            .get(&identity)
            .map(OwnedValuePtr::clone_ptr)
            .ok_or_else(|| CallbackError {
                code: "parse.plan.opaque_value_unresolved".into(),
                message: identity,
            }),
    }
}

fn nested_record(depth: usize) -> PlanValue {
    let mut value = PlanValue::Text("owned-é".into());
    for _ in 0..depth {
        value = PlanValue::Record(BTreeMap::from([("child".into(), value)]));
    }
    value
}

#[test]
fn deep_plan_records_match_legacy_projection_in_fixed_input_comparison() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let handle = primitive_runtime_plan(PlanNode::Eof);
            let input = nested_record(256);
            let before = before_runtime_plan_value_to_ptr(input.clone(), &handle).unwrap();
            let current = runtime_plan_value_to_ptr(input, handle.values()).unwrap();
            assert_eq!(
                format!("{:?}", ParseValue(before)),
                format!("{:?}", ParseValue(current))
            );
            assert!(ParseValue(before) == ParseValue(current));
            unsafe {
                dec_ref(before);
                dec_ref(current);
            }
            let input = nested_record(32);
            let measure = |before: bool| {
                let start = std::time::Instant::now();
                for _ in 0..2000 {
                    let output = if before {
                        before_runtime_plan_value_to_ptr(input.clone(), &handle)
                    } else {
                        runtime_plan_value_to_ptr(input.clone(), handle.values())
                    }
                    .unwrap();
                    assert!(!std::hint::black_box(output).is_null());
                    unsafe { dec_ref(output) };
                }
                start.elapsed().as_nanos()
            };
            for round in 0..5 {
                let (before, current) = if round % 2 == 0 {
                    (measure(true), measure(false))
                } else {
                    let current = measure(false);
                    (measure(true), current)
                };
                println!(
                    "CMR_PLAN_VALUE_PERF round={round} before_ns={before} current_ns={current}"
                );
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
