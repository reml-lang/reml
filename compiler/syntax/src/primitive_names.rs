//! ソースの基本型名と既存の型表現の対応。

pub fn builtin_label(name: &str) -> Option<&'static str> {
    Some(match name {
        "i8" => "Int8",
        "i16" => "Int16",
        "i32" => "Int32",
        "int" => "Int",
        "i64" => "Int64",
        "u8" => "UInt8",
        "u16" => "UInt16",
        "u32" => "UInt32",
        "uint" => "UInt",
        "u64" => "UInt64",
        "f32" => "Float32",
        "float" => "Float",
        "f64" => "Float64",
        "bool" => "Bool",
        "char" => "Char",
        "string" => "Str",
        "bytes" => "Bytes",
        _ => return None,
    })
}
