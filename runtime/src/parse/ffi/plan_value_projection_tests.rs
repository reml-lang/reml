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
