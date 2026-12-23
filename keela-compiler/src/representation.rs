//! How WebAssembly holds each type.

use keela_types::Type;
use wasm_encoder::{ConstExpr, HeapType, ValType};

/// How a value of a type is held, or nothing when there is none.
///
/// Numbers, truth, and enums are plain numbers. Everything else is a reference to something that
/// the runtime keeps, and so is a value of any type inside of a list or a record.
pub(crate) fn held(of: &Type) -> Option<ValType> {
    match of {
        Type::Nothing => None,
        Type::Int => Some(ValType::I64),
        Type::Bool | Type::Enum(..) => Some(ValType::I32),
        _ => Some(ValType::EXTERNREF),
    }
}

pub(crate) fn all_held<'t>(types: impl IntoIterator<Item = &'t Type>) -> Vec<ValType> {
    types.into_iter().filter_map(held).collect()
}

/// What a global holds before it gets its value.
pub(crate) fn of_type(of: ValType) -> ConstExpr {
    match of {
        ValType::I64 => ConstExpr::i64_const(0),
        ValType::I32 => ConstExpr::i32_const(0),
        _ => ConstExpr::ref_null(HeapType::EXTERN),
    }
}
