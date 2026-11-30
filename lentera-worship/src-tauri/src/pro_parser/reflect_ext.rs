use super::reflect::field;
use prost_reflect::{DynamicMessage, Value};

pub(super) fn int(m: &DynamicMessage, name: &str) -> i32 {
    match field(m, name) {
        Some(Value::I32(v)) => v,
        Some(Value::I64(v)) => v as i32,
        Some(Value::U32(v)) => v as i32,
        Some(Value::U64(v)) => v as i32,
        Some(Value::EnumNumber(v)) => v,
        _ => 0,
    }
}
