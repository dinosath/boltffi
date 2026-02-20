use crate::ir::types::PrimitiveType;

/// Maps Rust primitive types to Java types.
pub fn java_type(prim: PrimitiveType) -> &'static str {
    match prim {
        PrimitiveType::Bool => "boolean",
        PrimitiveType::U8 | PrimitiveType::I8 => "byte",
        PrimitiveType::U16 | PrimitiveType::I16 => "short",
        PrimitiveType::U32 | PrimitiveType::I32 => "int",
        PrimitiveType::U64 | PrimitiveType::I64 | PrimitiveType::ISize | PrimitiveType::USize => "long",
        PrimitiveType::F32 => "float",
        PrimitiveType::F64 => "double",
    }
}

/// Maps Rust primitive types to Java boxed types.
pub fn java_boxed_type(prim: PrimitiveType) -> &'static str {
    match prim {
        PrimitiveType::Bool => "Boolean",
        PrimitiveType::U8 | PrimitiveType::I8 => "Byte",
        PrimitiveType::U16 | PrimitiveType::I16 => "Short",
        PrimitiveType::U32 | PrimitiveType::I32 => "Integer",
        PrimitiveType::U64 | PrimitiveType::I64 | PrimitiveType::ISize | PrimitiveType::USize => "Long",
        PrimitiveType::F32 => "Float",
        PrimitiveType::F64 => "Double",
    }
}

/// Returns the default value for a Java primitive type.
pub fn java_default(prim: PrimitiveType) -> &'static str {
    match prim {
        PrimitiveType::Bool => "false",
        PrimitiveType::U8 | PrimitiveType::I8 => "(byte) 0",
        PrimitiveType::U16 | PrimitiveType::I16 => "(short) 0",
        PrimitiveType::U32 | PrimitiveType::I32 => "0",
        PrimitiveType::U64 | PrimitiveType::I64 | PrimitiveType::ISize | PrimitiveType::USize => "0L",
        PrimitiveType::F32 => "0.0f",
        PrimitiveType::F64 => "0.0",
    }
}
