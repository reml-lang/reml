//! Projects schema statistics to metrics and builds owned metric points.
use super::data_value_abi::runtime_timestamp_value;
use super::schema_abi::runtime_column_stats_arc_clone;
use super::{
    reml_box_float, runtime_box_string, runtime_owned_list, runtime_owned_record,
    Map_u002Eempty_map,
};
use std::ffi::c_void;

use super::collections_map_abi::runtime_map_insert_owned_local;

unsafe fn runtime_metric_tags() -> *mut c_void {
    let tags = unsafe { Map_u002Eempty_map() };
    unsafe {
        runtime_map_insert_owned_local(
            tags,
            runtime_box_string("source"),
            runtime_box_string("data"),
        )
    }
}

unsafe fn runtime_metric_point(name: &str, value: f64) -> *mut c_void {
    unsafe {
        runtime_owned_record(vec![
            runtime_box_string(name),
            reml_box_float(value),
            runtime_timestamp_value(),
            runtime_metric_tags(),
            std::ptr::null_mut(),
        ])
    }
}

#[export_name = "reml_std_encode_schema_as_metric_v1"]
pub extern "C" fn reml_std_encode_schema_as_metric_v1(stats: *mut c_void) -> *mut c_void {
    let Some(stats) = (unsafe { runtime_column_stats_arc_clone(stats) }) else {
        return std::ptr::null_mut();
    };
    let mut points =
        vec![unsafe { runtime_metric_point("data.stats.count", stats.value.count as f64) }];
    for (name, value) in optional_metric_values(&stats.value) {
        if let Some(value) = value {
            points.push(unsafe { runtime_metric_point(name, value) });
        }
    }
    unsafe { runtime_owned_list(points) }
}
fn optional_metric_values(stats: &crate::data::ColumnStats) -> [(&'static str, Option<f64>); 5] {
    [
        (
            "data.stats.distinct",
            stats.distinct.map(|value| value as f64),
        ),
        ("data.stats.min", stats.min),
        ("data.stats.max", stats.max),
        ("data.stats.mean", stats.mean),
        ("data.stats.stddev", stats.stddev),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema_abi::{
        runtime_column_stats_arc_clone, runtime_column_stats_into_ptr, RuntimeColumnStatsHandle,
    };
    use crate::{
        dec_ref, inc_ref, net_string_from_value, reml_unbox_float, runtime_collect_ptr_list,
        RemlRecord,
    };

    #[test]
    fn schema_metric_preserves_values_order_omitted_options_and_borrowed_owners() {
        for include in [false, true] {
            let mut value = crate::data::ColumnStats::zero();
            value.count = 9;
            value.distinct = if include { Some(7) } else { None };
            if include {
                value.min = Some(1.0);
                value.max = Some(4.0);
                value.mean = Some(2.0);
                value.stddev = Some(0.5);
            }
            let stats = runtime_column_stats_into_ptr(RuntimeColumnStatsHandle { value });
            let points = reml_std_encode_schema_as_metric_v1(stats);
            assert!(unsafe { runtime_column_stats_arc_clone(stats) }.is_some());
            crate::reml_runtime_column_stats_release(stats);
            unsafe {
                inc_ref(points);
                dec_ref(points);
            }
            let actual = unsafe { runtime_collect_ptr_list(points) }
                .into_iter()
                .map(|point| {
                    let record = unsafe { &*(point as *const RemlRecord) };
                    assert_eq!(record.field_count, 5);
                    assert!(!unsafe { *record.values.add(2) }.is_null());
                    assert!(!unsafe { *record.values.add(3) }.is_null());
                    assert!(unsafe { *record.values.add(4) }.is_null());
                    (
                        unsafe { net_string_from_value(*record.values) }.unwrap(),
                        unsafe { reml_unbox_float(*record.values.add(1)) },
                    )
                })
                .collect::<Vec<_>>();
            let expected = [
                ("data.stats.count", 9.0),
                ("data.stats.distinct", 7.0),
                ("data.stats.min", 1.0),
                ("data.stats.max", 4.0),
                ("data.stats.mean", 2.0),
                ("data.stats.stddev", 0.5),
            ];
            assert_eq!(
                actual,
                expected[..if include { 6 } else { 1 }]
                    .iter()
                    .map(|(name, value)| (name.to_string(), *value))
                    .collect::<Vec<_>>()
            );
            unsafe { dec_ref(points) };
        }
        assert!(reml_std_encode_schema_as_metric_v1(std::ptr::null_mut()).is_null());
    }
}
