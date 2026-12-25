//! Displays and compares ParseValue by native tag and borrows source metadata.
use super::{
    reml_adt_t, reml_array_t, reml_get_type_tag, reml_record_t, reml_source_metadata_adt,
    reml_source_metadata_record, reml_string_t, reml_unbox_bool, reml_unbox_char, reml_unbox_float,
    reml_unbox_i64, string_from_value, ParseValue, REML_TAG_ADT, REML_TAG_ARRAY, REML_TAG_BOOL,
    REML_TAG_CHAR, REML_TAG_FLOAT, REML_TAG_INT, REML_TAG_RECORD, REML_TAG_STRING, REML_TAG_TUPLE,
};
use crate::REML_TAG_LIST;
use std::{ffi::c_void, fmt};

pub(super) fn source_metadata(value: *mut c_void, adt: bool) -> Option<String> {
    let mut output = reml_string_t {
        data: std::ptr::null(),
        length: 0,
    };
    let found = unsafe {
        if adt {
            reml_source_metadata_adt(value, &mut output)
        } else {
            reml_source_metadata_record(value, &mut output)
        }
    };
    if !found || output.data.is_null() || output.length < 0 {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(output.data, output.length as usize) };
    Some(String::from_utf8_lossy(bytes).into_owned())
}

impl fmt::Debug for ParseValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_null() {
            return write!(f, "()");
        }
        let tag = unsafe { reml_get_type_tag(self.0) };
        match tag {
            REML_TAG_INT => unsafe { write!(f, "{}", reml_unbox_i64(self.0)) },
            REML_TAG_FLOAT => unsafe { write!(f, "{}", reml_unbox_float(self.0)) },
            REML_TAG_BOOL => unsafe { write!(f, "{}", reml_unbox_bool(self.0)) },
            REML_TAG_CHAR => unsafe {
                match char::from_u32(reml_unbox_char(self.0)) {
                    Some(value) => write!(f, "{value:?}"),
                    None => write!(f, "'\\u{{fffd}}'"),
                }
            },
            REML_TAG_STRING => match string_from_value(self.0) {
                Some(value) => write!(f, "{value:?}"),
                None => write!(f, "\"\""),
            },
            REML_TAG_ARRAY => format_array(self.0, f),
            REML_TAG_LIST => format_items(&list_items(self.0), f),
            REML_TAG_RECORD => format_record(self.0, f),
            REML_TAG_TUPLE => format_tuple(self.0, f),
            REML_TAG_ADT => format_adt(self.0, f),
            _ => write!(f, "ParseValue({:p})", self.0),
        }
    }
}

impl PartialEq for ParseValue {
    fn eq(&self, other: &Self) -> bool {
        if self.0 == other.0 {
            return true;
        }
        if self.0.is_null() || other.0.is_null() {
            return false;
        }
        let lhs_tag = unsafe { reml_get_type_tag(self.0) };
        let rhs_tag = unsafe { reml_get_type_tag(other.0) };
        if lhs_tag != rhs_tag {
            return false;
        }
        match lhs_tag {
            REML_TAG_INT => unsafe { reml_unbox_i64(self.0) == reml_unbox_i64(other.0) },
            REML_TAG_FLOAT => unsafe { reml_unbox_float(self.0) == reml_unbox_float(other.0) },
            REML_TAG_BOOL => unsafe { reml_unbox_bool(self.0) == reml_unbox_bool(other.0) },
            REML_TAG_CHAR => unsafe { reml_unbox_char(self.0) == reml_unbox_char(other.0) },
            REML_TAG_STRING => string_from_value(self.0) == string_from_value(other.0),
            REML_TAG_ARRAY | REML_TAG_TUPLE => equal_array(self.0, other.0),
            REML_TAG_LIST => {
                let (left, right) = (list_items(self.0), list_items(other.0));
                left.len() == right.len()
                    && left
                        .into_iter()
                        .zip(right)
                        .all(|(left, right)| ParseValue(left) == ParseValue(right))
            }
            REML_TAG_RECORD => equal_record(self.0, other.0),
            REML_TAG_ADT => equal_adt(self.0, other.0),
            _ => false,
        }
    }
}

/// Borrows the elements of a list. The list keeps owning them.
fn list_items(value: *mut c_void) -> Vec<*mut c_void> {
    unsafe { crate::runtime_collect_ptr_list(value) }
}

fn format_array(value: *mut c_void, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let array = unsafe { &*(value as *const reml_array_t) };
    let items = (0..array.len.max(0) as usize)
        .map(|index| unsafe { *array.items.add(index) })
        .collect::<Vec<_>>();
    format_items(&items, f)
}

fn format_items(items: &[*mut c_void], f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "[")?;
    for (index, &item) in items.iter().enumerate() {
        if index > 0 {
            write!(f, ", ")?;
        }
        write!(f, "{:?}", ParseValue(item))?;
    }
    write!(f, "]")
}

fn format_record(value: *mut c_void, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let record = unsafe { &*(value as *const reml_record_t) };
    let field_names = source_metadata(value, false)
        .map(|schema| {
            schema
                .split('\u{1f}')
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    write!(f, "{{")?;
    for index in 0..record.field_count.max(0) as usize {
        if index > 0 {
            write!(f, ", ")?;
        }
        let item = unsafe { *record.values.add(index) };
        let field = field_names
            .get(index)
            .cloned()
            .unwrap_or_else(|| index.to_string());
        write!(f, "{field}: {:?}", ParseValue(item))?;
    }
    write!(f, "}}")
}

fn format_tuple(value: *mut c_void, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let tuple = unsafe { &*(value as *const reml_array_t) };
    write!(f, "(")?;
    for index in 0..tuple.len.max(0) as usize {
        if index > 0 {
            write!(f, ", ")?;
        }
        let item = unsafe { *tuple.items.add(index) };
        write!(f, "{:?}", ParseValue(item))?;
    }
    write!(f, ")")
}

fn format_adt(value: *mut c_void, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let adt = unsafe { &*(value as *const reml_adt_t) };
    let constructor = source_metadata(value, true).unwrap_or_else(|| format!("Ctor{}", adt.tag));
    if adt.payload.is_null() {
        return write!(f, "{constructor}");
    }
    if unsafe { reml_get_type_tag(adt.payload) } == REML_TAG_TUPLE {
        let tuple = unsafe { &*(adt.payload as *const reml_array_t) };
        write!(f, "{constructor}(")?;
        for index in 0..tuple.len.max(0) as usize {
            if index > 0 {
                write!(f, ", ")?;
            }
            let item = unsafe { *tuple.items.add(index) };
            write!(f, "{:?}", ParseValue(item))?;
        }
        write!(f, ")")
    } else {
        write!(f, "{constructor}({:?})", ParseValue(adt.payload))
    }
}

fn equal_array(left: *mut c_void, right: *mut c_void) -> bool {
    let lhs = unsafe { &*(left as *const reml_array_t) };
    let rhs = unsafe { &*(right as *const reml_array_t) };
    lhs.len == rhs.len
        && (0..lhs.len.max(0) as usize).all(|index| unsafe {
            ParseValue(*lhs.items.add(index)) == ParseValue(*rhs.items.add(index))
        })
}

fn equal_record(left: *mut c_void, right: *mut c_void) -> bool {
    let lhs = unsafe { &*(left as *const reml_record_t) };
    let rhs = unsafe { &*(right as *const reml_record_t) };
    lhs.field_count == rhs.field_count
        && (0..lhs.field_count.max(0) as usize).all(|index| unsafe {
            ParseValue(*lhs.values.add(index)) == ParseValue(*rhs.values.add(index))
        })
}

fn equal_adt(left: *mut c_void, right: *mut c_void) -> bool {
    let lhs = unsafe { &*(left as *const reml_adt_t) };
    let rhs = unsafe { &*(right as *const reml_adt_t) };
    lhs.tag == rhs.tag && ParseValue(lhs.payload) == ParseValue(rhs.payload)
}

#[cfg(test)]
mod tests {
    use super::ParseValue;
    use crate::{dec_ref, reml_box_i64, runtime_owned_list};

    fn list(values: &[i64]) -> ParseValue {
        let items = values.iter().map(|&value| unsafe { reml_box_i64(value) });
        ParseValue(unsafe { runtime_owned_list(items.collect()) })
    }

    #[test]
    fn lists_compare_and_print_by_element() {
        let values = [list(&[1, 2]), list(&[1, 2]), list(&[1, 3]), list(&[1])];
        assert!(values[0] == values[1]);
        assert!(values[0] != values[2]);
        assert!(values[0] != values[3]);
        assert_eq!(format!("{:?}", values[0]), "[1, 2]");
        for value in values {
            unsafe { dec_ref(value.0) };
        }
    }
}
