//! Scalar equality shared by the collection ABI.
use super::{
    reml_collection_value_compare, reml_get_type_tag, reml_unbox_bool, reml_unbox_float,
    reml_unbox_string, REML_TAG_BOOL, REML_TAG_FLOAT, REML_TAG_INT, REML_TAG_STRING,
};
use std::ffi::c_void;

unsafe extern "C" {
    fn string_eq(
        lhs: *const crate::parse::ffi::reml_string_t,
        rhs: *const crate::parse::ffi::reml_string_t,
    ) -> i32;
}

pub(super) unsafe fn runtime_collection_value_equals(lhs: *mut c_void, rhs: *mut c_void) -> bool {
    if lhs == rhs {
        return true;
    }
    if lhs.is_null() || rhs.is_null() {
        return false;
    }
    match unsafe { (reml_get_type_tag(lhs), reml_get_type_tag(rhs)) } {
        (REML_TAG_INT, REML_TAG_INT) => unsafe {
            reml_collection_value_compare(lhs as usize, rhs as usize) == 0
        },
        (REML_TAG_BOOL, REML_TAG_BOOL) => unsafe { reml_unbox_bool(lhs) == reml_unbox_bool(rhs) },
        (REML_TAG_FLOAT, REML_TAG_FLOAT) => unsafe {
            reml_unbox_float(lhs) == reml_unbox_float(rhs)
        },
        (REML_TAG_STRING, REML_TAG_STRING) => unsafe {
            string_eq(&reml_unbox_string(lhs), &reml_unbox_string(rhs)) != 0
        },
        _ => false,
    }
}

#[cfg(test)]
mod collection_value_boundary_tests {
    use super::*;
    use crate::{
        dec_ref, reml_box_bool, reml_box_char, reml_box_float, reml_box_i64, reml_box_u64,
        reml_collection_key_equals, reml_collection_key_order, reml_set_insert_collected,
        reml_set_new, reml_tuple_from, reml_unbox_i64, runtime_box_string, Map_u002Eempty_map,
    };

    #[test]
    fn string_keys_compare_the_original_scalar_sequence() {
        let composed = unsafe { runtime_box_string("é\0") };
        let decomposed = unsafe { runtime_box_string("e\u{301}\0") };
        let distinct = unsafe { runtime_box_string("f\0") };
        unsafe {
            assert!(!reml_collection_key_equals(
                composed as usize,
                decomposed as usize
            ));
            assert!(reml_collection_key_order(composed as usize, decomposed as usize) > 0);
            assert!(reml_collection_key_order(distinct as usize, decomposed as usize) > 0);
            assert!(!runtime_collection_value_equals(composed, decomposed));
            assert!(!runtime_collection_value_equals(composed, distinct));
            for value in [composed, decomposed, distinct] {
                dec_ref(value);
            }
        }
    }

    #[test]
    fn typed_adt_equality_distinguishes_an_outer_some_with_an_empty_payload() {
        use crate::collections_key_abi::reml_adt_value_eq;
        use reml_mir::collection_key::CollectionKeyLayout;
        use std::{collections::BTreeMap, ptr};

        unsafe extern "C" {
            fn reml_option_some(value: *mut c_void) -> *mut c_void;
        }

        let layout =
            CollectionKeyLayout::for_adt_equality("Option<Option<i64>>", &BTreeMap::new(), &[])
                .unwrap();
        let layout = serde_json::to_vec(&layout).unwrap();
        unsafe {
            let left = reml_option_some(ptr::null_mut());
            let right = reml_option_some(ptr::null_mut());
            assert_eq!(
                reml_adt_value_eq(left, right, layout.as_ptr(), layout.len() as i64),
                1
            );
            assert_eq!(
                reml_adt_value_eq(left, ptr::null_mut(), layout.as_ptr(), layout.len() as i64),
                0
            );
            dec_ref(left);
            dec_ref(right);
        }
    }

    #[test]
    fn floating_point_key_equivalence_matches_its_order_and_preserves_value_equality() {
        use crate::collections_key_abi::reml_adt_value_eq;
        use reml_mir::collection_key::CollectionKeyLayout;
        use std::collections::BTreeMap;

        let layout =
            CollectionKeyLayout::for_adt_equality("Option<Float64>", &BTreeMap::new(), &[])
                .unwrap();
        let layout = serde_json::to_vec(&layout).unwrap();
        let values = [
            f64::from_bits(0xfff8_0000_0000_0002),
            f64::from_bits(0xfff0_0000_0000_0001),
            f64::NEG_INFINITY,
            -1.0,
            -0.0,
            0.0,
            1.0,
            f64::INFINITY,
            f64::from_bits(0x7ff0_0000_0000_0001),
            f64::from_bits(0x7ff8_0000_0000_0001),
            f64::from_bits(0x7ff8_0000_0000_0002),
        ];
        let boxed = values.map(|value| unsafe { reml_box_float(value) } as usize);
        for (left_value, left) in values.iter().zip(boxed) {
            for (right_value, right) in values.iter().zip(boxed) {
                let order = unsafe { reml_collection_key_order(left, right) }.cmp(&0);
                let expected = left_value
                    .partial_cmp(right_value)
                    .unwrap_or_else(|| left_value.is_nan().cmp(&right_value.is_nan()));
                assert_eq!(order, expected);
                let equal = unsafe { reml_collection_key_equals(left, right) };
                assert_eq!(equal, expected.is_eq());
                let ordinary_equality = unsafe {
                    reml_adt_value_eq(
                        left as *mut c_void,
                        right as *mut c_void,
                        layout.as_ptr(),
                        layout.len() as i64,
                    )
                };
                assert_eq!(ordinary_equality != 0, left_value == right_value);
            }
        }
        for value in boxed {
            unsafe { dec_ref(value as *mut c_void) };
        }
    }

    #[test]
    fn collecting_a_set_preserves_the_first_float_bits_after_duplicates() {
        use crate::collections_container_abi::reml_iter_collect_set_propagating;
        use crate::collections_set_abi::runtime_set_values;

        let first_nan = f64::from_bits(0x7ff8_0000_0000_0001);
        let second_nan = f64::from_bits(0xfff8_0000_0000_0002);
        for (first, second, expected) in [
            (0.0_f64, -0.0_f64, [0.0_f64, 1.0_f64]),
            (-0.0, 0.0, [-0.0, 1.0]),
            (first_nan, second_nan, [1.0, first_nan]),
            (second_nan, first_nan, [1.0, second_nan]),
        ] {
            unsafe {
                let boxed = [first, second, 1.0].map(|value| reml_box_float(value));
                let iter = crate::runtime_box_iter_values_owned(boxed.into());
                let result = reml_iter_collect_set_propagating(iter);
                dec_ref(iter);
                assert!(crate::reml_is_ctor_tag(result, crate::RESULT_TAG_OK));
                let outcome = crate::reml_adt_payload(result);
                let set = crate::reml_field_access(outcome, c"0".as_ptr());
                let bits = runtime_set_values(set)
                    .expect("set carrier")
                    .iter()
                    .map(|&value| reml_unbox_float(value).to_bits())
                    .collect::<Vec<_>>();
                assert_eq!(bits, expected.map(f64::to_bits));
                dec_ref(result);
            }
        }
    }

    #[test]
    fn tuple_key_update_preserves_distinct_keys_between_equal_keys() {
        use crate::collections_map_abi::{
            runtime_map_entries, runtime_map_insert_borrowed_values_owned_map,
        };
        use crate::collections_set_abi::runtime_set_values;

        let tuple = |sign: f64, suffix: i64| unsafe {
            let mut fields = [reml_box_float(sign), reml_box_i64(suffix)];
            let tuple = reml_tuple_from(fields.len() as i64, fields.as_mut_ptr());
            for field in fields {
                dec_ref(field);
            }
            tuple
        };
        let negative_zero = tuple(-0.0, 1);
        let other_key = tuple(-0.0, 2);
        let positive_zero = tuple(0.0, 1);
        assert!(unsafe {
            reml_collection_key_equals(negative_zero as usize, positive_zero as usize)
        });

        let mut set = unsafe { reml_set_new() };
        let mut map = unsafe { Map_u002Eempty_map() };
        for (key, value) in [(other_key, 2), (positive_zero, 3), (negative_zero, 1)] {
            unsafe {
                let next = reml_set_insert_collected(set, key);
                dec_ref(set);
                set = next;
                let boxed = reml_box_i64(value);
                map = runtime_map_insert_borrowed_values_owned_map(map, key, boxed);
                dec_ref(boxed);
            }
        }
        assert_eq!(
            unsafe { runtime_set_values(set) }.unwrap(),
            [positive_zero, other_key]
        );
        let entries = unsafe { runtime_map_entries(map) }.unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].0, positive_zero);
        assert_eq!(entries[1].0, other_key);
        assert_eq!(unsafe { reml_unbox_i64(entries[0].1) }, 1);
        for value in [set, map, negative_zero, other_key, positive_zero] {
            unsafe { dec_ref(value) };
        }
    }

    #[test]
    fn integer_comparison_preserves_numeric_order_across_the_sign_boundary() {
        let ordered = unsafe {
            [
                reml_box_i64(-1),
                reml_box_u64(0),
                reml_box_i64(i64::MAX),
                reml_box_u64((i64::MAX as u64) + 1),
                reml_box_u64(u64::MAX),
            ]
        };
        for (index, left) in ordered.iter().enumerate() {
            for (other_index, right) in ordered.iter().enumerate() {
                let compared =
                    unsafe { reml_collection_value_compare(*left as usize, *right as usize) };
                assert_eq!(compared.cmp(&0), index.cmp(&other_index));
            }
        }
        for value in ordered {
            unsafe { dec_ref(value) };
        }
    }

    #[test]
    fn equality_prioritizes_identity_and_handles_scalar_tags_nan_and_unsupported_tags() {
        let pairs = [
            (unsafe { reml_box_i64(4) }, unsafe { reml_box_i64(4) }, true),
            (unsafe { reml_box_i64(4) }, unsafe { reml_box_u64(4) }, true),
            (
                unsafe { reml_box_u64(u64::MAX) },
                unsafe { reml_box_u64(u64::MAX) },
                true,
            ),
            (
                unsafe { reml_box_i64(-1) },
                unsafe { reml_box_u64(u64::MAX) },
                false,
            ),
            (
                unsafe { reml_box_bool(1) },
                unsafe { reml_box_bool(1) },
                true,
            ),
            (
                unsafe { reml_box_float(-0.0) },
                unsafe { reml_box_float(0.0) },
                true,
            ),
            (
                unsafe { reml_box_float(f64::NAN) },
                unsafe { reml_box_float(f64::NAN) },
                false,
            ),
            (
                unsafe { runtime_box_string("界") },
                unsafe { runtime_box_string("界") },
                true,
            ),
            (
                unsafe { reml_box_char(65) },
                unsafe { reml_box_char(65) },
                false,
            ),
            (
                unsafe { reml_box_i64(1) },
                unsafe { reml_box_bool(1) },
                false,
            ),
        ];
        assert!(unsafe {
            runtime_collection_value_equals(std::ptr::null_mut(), std::ptr::null_mut())
        });
        for (left, right, expected) in pairs {
            assert!(unsafe { runtime_collection_value_equals(left, left) });
            assert!(!unsafe { runtime_collection_value_equals(left, std::ptr::null_mut()) });
            assert_eq!(
                unsafe { runtime_collection_value_equals(left, right) },
                expected
            );
            unsafe {
                dec_ref(left);
                dec_ref(right);
            }
        }
    }
}
