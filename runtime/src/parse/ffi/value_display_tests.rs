//! Compares ParseValue output and equality with the original. Each native value releases only its local owner.
use super::*;
use std::fmt::{self, Write};

extern "C" {
    #[link_name = "reml_array_from"]
    fn native_array(len: i64, items: *mut *mut c_void) -> *mut c_void;
    fn reml_source_metadata_register_adt(value: *mut c_void, name: *const u8, length: i64);
}

struct Before(*mut c_void);
impl fmt::Debug for Before {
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
            REML_TAG_ARRAY => {
                let array = unsafe { &*(self.0 as *const reml_array_t) };
                write!(f, "[")?;
                for index in 0..array.len.max(0) as usize {
                    if index > 0 {
                        write!(f, ", ")?;
                    }
                    let item = unsafe { *array.items.add(index) };
                    write!(f, "{:?}", Before(item))?;
                }
                write!(f, "]")
            }
            REML_TAG_RECORD => {
                let record = unsafe { &*(self.0 as *const reml_record_t) };
                let field_names = source_metadata(self.0, false)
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
                    write!(f, "{field}: {:?}", Before(item))?;
                }
                write!(f, "}}")
            }
            REML_TAG_TUPLE => {
                let tuple = unsafe { &*(self.0 as *const reml_array_t) };
                write!(f, "(")?;
                for index in 0..tuple.len.max(0) as usize {
                    if index > 0 {
                        write!(f, ", ")?;
                    }
                    let item = unsafe { *tuple.items.add(index) };
                    write!(f, "{:?}", Before(item))?;
                }
                write!(f, ")")
            }
            REML_TAG_ADT => {
                let adt = unsafe { &*(self.0 as *const reml_adt_t) };
                let constructor =
                    source_metadata(self.0, true).unwrap_or_else(|| format!("Ctor{}", adt.tag));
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
                        write!(f, "{:?}", Before(item))?;
                    }
                    write!(f, ")")
                } else {
                    write!(f, "{constructor}({:?})", Before(adt.payload))
                }
            }
            _ => write!(f, "ParseValue({:p})", self.0),
        }
    }
}

impl PartialEq for Before {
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
            REML_TAG_ARRAY | REML_TAG_TUPLE => {
                let lhs = unsafe { &*(self.0 as *const reml_array_t) };
                let rhs = unsafe { &*(other.0 as *const reml_array_t) };
                lhs.len == rhs.len
                    && (0..lhs.len.max(0) as usize).all(|index| unsafe {
                        Before(*lhs.items.add(index)) == Before(*rhs.items.add(index))
                    })
            }
            REML_TAG_RECORD => {
                let lhs = unsafe { &*(self.0 as *const reml_record_t) };
                let rhs = unsafe { &*(other.0 as *const reml_record_t) };
                lhs.field_count == rhs.field_count
                    && (0..lhs.field_count.max(0) as usize).all(|index| unsafe {
                        Before(*lhs.values.add(index)) == Before(*rhs.values.add(index))
                    })
            }
            REML_TAG_ADT => {
                let lhs = unsafe { &*(self.0 as *const reml_adt_t) };
                let rhs = unsafe { &*(other.0 as *const reml_adt_t) };
                lhs.tag == rhs.tag && Before(lhs.payload) == Before(rhs.payload)
            }
            _ => false,
        }
    }
}

struct Values(Vec<*mut c_void>);
impl Drop for Values {
    fn drop(&mut self) {
        for value in self.0.drain(..).rev() {
            unsafe { dec_ref(value) };
        }
    }
}

fn values() -> Values {
    let mut owned = Values(vec![std::ptr::null_mut()]);
    for value in [-1, 0, 42] {
        owned.0.push(unsafe { reml_box_i64(value) });
    }
    for value in [-0.0, 1.25, f64::NAN] {
        owned.0.push(unsafe { reml_box_float(value) });
    }
    for value in [0, 1] {
        owned.0.push(unsafe { reml_box_bool(value) });
    }
    for value in [0x61, 0x1f600, 0x110000] {
        // Fixture payload for testing invalid scalars that the native constructor would reject.
        let boxed = unsafe { reml_box_char(0x61) };
        unsafe { *boxed.cast::<u32>() = value };
        owned.0.push(boxed);
    }
    for value in ["", "a\n\"é"] {
        owned.0.push(box_string_from_str(value).ptr());
    }
    let mut items = [owned.0[3], owned.0[13], std::ptr::null_mut()];
    owned
        .0
        .push(unsafe { native_array(0, std::ptr::null_mut()) });
    owned.0.push(unsafe { native_array(3, items.as_mut_ptr()) });
    owned
        .0
        .push(unsafe { reml_tuple_from(0, std::ptr::null_mut()) });
    let tuple = unsafe { reml_tuple_from(3, items.as_mut_ptr()) };
    owned.0.push(tuple);
    for schema in [None, Some(&b"answer\x1ftext"[..]), Some(&b"\xff"[..])] {
        let record = unsafe { reml_record_from(3, items.as_mut_ptr()) };
        if let Some(schema) = schema {
            unsafe {
                reml_source_metadata_register_record(record, schema.as_ptr(), schema.len() as i64)
            };
        }
        owned.0.push(record);
    }
    owned
        .0
        .push(unsafe { reml_adt_new(7, std::ptr::null_mut()) });
    owned.0.push(unsafe { reml_adt_new(7, owned.0[3]) });
    let adt = unsafe { reml_adt_new(7, tuple) };
    unsafe { reml_source_metadata_register_adt(adt, b"Named".as_ptr(), 5) };
    owned.0.push(adt);
    owned
        .0
        .push(unsafe { reml_closure_new(std::ptr::null_mut(), std::ptr::null_mut()) });
    owned
}

struct Trace {
    remaining: usize,
    writes: Vec<String>,
}
impl Write for Trace {
    fn write_str(&mut self, value: &str) -> fmt::Result {
        self.writes.push(value.to_owned());
        if self.remaining == 0 {
            return Err(fmt::Error);
        }
        self.remaining -= 1;
        Ok(())
    }
}

#[test]
fn native_value_display_matches_legacy_bytes_comparison_and_formatter_error_order() {
    let a = values();
    let b = values();
    for &value in &a.0 {
        assert_eq!(
            format!("{:?}", Before(value)),
            format!("{:?}", ParseValue(value))
        );
        for remaining in 0..16 {
            let mut before = Trace {
                remaining,
                writes: Vec::new(),
            };
            let mut current = Trace {
                remaining,
                writes: Vec::new(),
            };
            assert_eq!(
                write!(before, "{:?}", Before(value)),
                write!(current, "{:?}", ParseValue(value))
            );
            assert_eq!(before.writes, current.writes);
        }
        for &other in a.0.iter().chain(&b.0) {
            assert_eq!(
                Before(value) == Before(other),
                ParseValue(value) == ParseValue(other)
            );
        }
    }
}

#[test]
fn deep_tuple_display_and_comparison_match_legacy_on_fixed_stack() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let mut a = Values(vec![unsafe { reml_box_i64(42) }]);
            let mut b = Values(vec![unsafe { reml_box_i64(42) }]);
            for _ in 0..256 {
                let mut left = [*a.0.last().unwrap()];
                let mut right = [*b.0.last().unwrap()];
                a.0.push(unsafe { reml_tuple_from(1, left.as_mut_ptr()) });
                b.0.push(unsafe { reml_tuple_from(1, right.as_mut_ptr()) });
            }
            let left = *a.0.last().unwrap();
            let right = *b.0.last().unwrap();
            assert_eq!(
                format!("{:?}", Before(left)),
                format!("{:?}", ParseValue(left))
            );
            assert!(Before(left) == Before(right));
            assert!(ParseValue(left) == ParseValue(right));
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn display_and_comparison_timing_alternates_legacy_and_current_paths() {
    let a = values();
    let b = values();
    let measure = |before: bool| {
        let start = std::time::Instant::now();
        let mut bytes = 0_usize;
        let mut equal = 0_usize;
        for _ in 0..2000 {
            for (&left, &right) in a.0.iter().zip(&b.0) {
                let left = std::hint::black_box(left);
                let right = std::hint::black_box(right);
                let text = if before {
                    format!("{:?}", Before(left))
                } else {
                    format!("{:?}", ParseValue(left))
                };
                bytes += std::hint::black_box(text).len();
                equal += usize::from(std::hint::black_box(if before {
                    Before(left) == Before(right)
                } else {
                    ParseValue(left) == ParseValue(right)
                }));
            }
        }
        (start.elapsed().as_nanos(), bytes, equal)
    };
    for round in 0..5 {
        let (before, current) = if round % 2 == 0 {
            (measure(true), measure(false))
        } else {
            let current = measure(false);
            (measure(true), current)
        };
        assert_eq!((before.1, before.2), (current.1, current.2));
        println!(
            "CMR_VALUE_DISPLAY_PERF round={round} before_ns={} current_ns={} bytes={} equal={}",
            before.0, current.0, current.1, current.2
        );
    }
}
