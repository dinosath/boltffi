/// Helper functions for emitting Java code expressions.

use crate::ir::types::PrimitiveType;

/// Generate a ByteBuffer getter call for a primitive type.
pub fn buffer_getter(prim: PrimitiveType, offset_expr: &str) -> String {
    match prim {
        PrimitiveType::Bool => format!("(buf.get({}) != 0)", offset_expr),
        PrimitiveType::I8 | PrimitiveType::U8 => format!("buf.get({})", offset_expr),
        PrimitiveType::I16 | PrimitiveType::U16 => format!("buf.getShort({})", offset_expr),
        PrimitiveType::I32 | PrimitiveType::U32 => format!("buf.getInt({})", offset_expr),
        PrimitiveType::I64 | PrimitiveType::U64 | PrimitiveType::ISize | PrimitiveType::USize => format!("buf.getLong({})", offset_expr),
        PrimitiveType::F32 => format!("buf.getFloat({})", offset_expr),
        PrimitiveType::F64 => format!("buf.getDouble({})", offset_expr),
    }
}

/// Generate a ByteBuffer putter call for a primitive type.
pub fn buffer_putter(prim: PrimitiveType, offset_expr: &str, value_expr: &str) -> String {
    match prim {
        PrimitiveType::Bool => format!("buf.put({}, (byte) ({} ? 1 : 0))", offset_expr, value_expr),
        PrimitiveType::I8 | PrimitiveType::U8 => {
            format!("buf.put({}, {})", offset_expr, value_expr)
        }
        PrimitiveType::I16 | PrimitiveType::U16 => {
            format!("buf.putShort({}, {})", offset_expr, value_expr)
        }
        PrimitiveType::I32 | PrimitiveType::U32 => {
            format!("buf.putInt({}, {})", offset_expr, value_expr)
        }
        PrimitiveType::I64 | PrimitiveType::U64 | PrimitiveType::ISize | PrimitiveType::USize => {
            format!("buf.putLong({}, {})", offset_expr, value_expr)
        }
        PrimitiveType::F32 => format!("buf.putFloat({}, {})", offset_expr, value_expr),
        PrimitiveType::F64 => format!("buf.putDouble({}, {})", offset_expr, value_expr),
    }
}

/// Generate size expression for a primitive type.
pub fn size_of(prim: PrimitiveType) -> usize {
    match prim {
        PrimitiveType::Bool | PrimitiveType::I8 | PrimitiveType::U8 => 1,
        PrimitiveType::I16 | PrimitiveType::U16 => 2,
        PrimitiveType::I32 | PrimitiveType::U32 | PrimitiveType::F32 => 4,
        PrimitiveType::I64 | PrimitiveType::U64 | PrimitiveType::F64 | PrimitiveType::ISize | PrimitiveType::USize => 8,
    }
}
