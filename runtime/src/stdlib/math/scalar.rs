//! `float` だけを受け取る数学関数を、MIR と共有する計算へ接続する。

use reml_contracts::float_math::scalar::{Operation, Output};
use std::ffi::c_void;

use crate::{dec_ref, reml_box_float, reml_tuple_from};

macro_rules! float_functions {
    ($($symbol:ident($($argument:ident),+) => $operation:ident;)+) => {
        $(
            #[no_mangle]
            pub(crate) extern "C" fn $symbol($($argument: f64),+) -> f64 {
                match Operation::$operation.evaluate(&[$($argument),+]) {
                    Some(Output::Single(value)) => value,
                    _ => unreachable!("引数の数と結果の形は宣言で決まる"),
                }
            }
        )+
    };
}

float_functions! {
    reml_std_math_floor_f64_v1(value) => Floor;
    reml_std_math_ceil_f64_v1(value) => Ceil;
    reml_std_math_round_f64_v1(value) => Round;
    reml_std_math_fract_f64_v1(value) => Fract;
    reml_std_math_asin_f64_v1(value) => Asin;
    reml_std_math_acos_f64_v1(value) => Acos;
    reml_std_math_atan_f64_v1(value) => Atan;
    reml_std_math_atan2_f64_v1(y, x) => Atan2;
    reml_std_math_radians_f64_v1(value) => Radians;
    reml_std_math_degrees_f64_v1(value) => Degrees;
    reml_std_math_lerp_f64_v1(start, end, t) => Lerp;
}

#[no_mangle]
pub(crate) extern "C" fn reml_std_math_sin_cos_f64_v1(angle: f64) -> *mut c_void {
    let Some(Output::Pair(sin, cos)) = Operation::SinCos.evaluate(&[angle]) else {
        unreachable!("sin_cos は二つの値を返す");
    };
    unsafe {
        let mut fields = [reml_box_float(sin), reml_box_float(cos)];
        let tuple = reml_tuple_from(2, fields.as_mut_ptr());
        // タプルは要素の参照を増やすので、作成時の参照を手放す。
        fields.into_iter().for_each(|field| dec_ref(field));
        tuple
    }
}
