//! Native duration decoder for actors, processes, and signals. Validates borrowed fields.
use super::{net_field_ptr, reml_get_type_tag, reml_unbox_i64, REML_TAG_INT, REML_TAG_RECORD};
use std::{ffi::c_void, time::Duration as StdDuration};
pub(super) fn actor_duration_from_value(value: *mut c_void) -> Option<StdDuration> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_RECORD {
        return None;
    }
    let seconds = net_field_ptr(value, 0);
    let nanos = net_field_ptr(value, 1);
    if seconds.is_null()
        || nanos.is_null()
        || unsafe { reml_get_type_tag(seconds) } != REML_TAG_INT
        || unsafe { reml_get_type_tag(nanos) } != REML_TAG_INT
    {
        return None;
    }
    let seconds = unsafe { reml_unbox_i64(seconds) };
    let nanos = unsafe { reml_unbox_i64(nanos) };
    if seconds < 0 || !(0..1_000_000_000).contains(&nanos) {
        return None;
    }
    Some(StdDuration::new(seconds as u64, nanos as u32))
}

#[cfg(test)]
mod duration_boundary_tests {
    use super::*;
    use crate::{dec_ref, reml_box_i64, reml_record_from};
    #[test]
    fn duration_checks_second_and_nanosecond_fields_and_preserves_extras_and_borrows() {
        assert_eq!(actor_duration_from_value(std::ptr::null_mut()), None);
        for (seconds, nanos, valid) in [
            (0, 0, true),
            (2, 999_999_999, true),
            (i64::MAX, 0, true),
            (-1, 0, false),
            (0, -1, false),
            (0, 1_000_000_000, false),
        ] {
            let mut fields =
                unsafe { [reml_box_i64(seconds), reml_box_i64(nanos), reml_box_i64(9)] };
            let duration = unsafe { reml_record_from(3, fields.as_mut_ptr()) };
            let result = actor_duration_from_value(duration);
            assert_eq!(result.is_some(), valid);
            if valid {
                assert_eq!(
                    result.unwrap(),
                    StdDuration::new(seconds as u64, nanos as u32)
                );
            }
            assert_eq!(unsafe { reml_unbox_i64(fields[2]) }, 9);
            for field in fields {
                unsafe { dec_ref(field) };
            }
            unsafe { dec_ref(duration) };
        }
        let wrong = unsafe { reml_box_i64(1) };
        let mut fields = [wrong, std::ptr::null_mut()];
        let missing = unsafe { reml_record_from(2, fields.as_mut_ptr()) };
        assert_eq!(actor_duration_from_value(missing), None);
        assert_eq!(actor_duration_from_value(wrong), None);
        unsafe {
            dec_ref(missing);
            dec_ref(wrong);
        }
    }
}
