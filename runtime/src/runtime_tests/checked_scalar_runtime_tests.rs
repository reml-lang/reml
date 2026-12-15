use super::*;

#[test]
fn checked_int64_runtime_abi_preserves_normal_results() {
    assert_eq!(runtime_int_add_checked(40, 2), 42);
    assert_eq!(runtime_int_sub_checked(40, 2), 38);
    assert_eq!(runtime_int_mul_checked(-7, 6), -42);
    assert_eq!(runtime_int_div_checked(-7, 3), -2);
    assert_eq!(runtime_int_rem_checked(-7, 3), -1);
}
