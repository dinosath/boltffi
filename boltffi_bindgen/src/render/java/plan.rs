use crate::ir::ids::CallbackId;
use crate::render::java::JavaBackend;

#[derive(Clone)]
pub struct JavaModule {
    pub package_name: String,
    pub prefix: String,
    pub backend: JavaBackend,
    pub extra_imports: Vec<String>,
    pub custom_types: Vec<JavaCustomType>,
    pub enums: Vec<JavaEnum>,
    pub data_enum_codecs: Vec<JavaDataEnumCodec>,
    pub records: Vec<JavaRecord>,
    pub record_readers: Vec<JavaRecordReader>,
    pub record_writers: Vec<JavaRecordWriter>,
    pub function_interfaces: Vec<JavaFunctionInterface>,
    pub functions: Vec<JavaFunction>,
    pub classes: Vec<JavaClass>,
    pub callbacks: Vec<JavaCallbackInterface>,
    pub native: JavaNative,
    pub api_style: JavaApiStyle,
    pub module_class_name: Option<String>,
    pub has_streams: bool,
}

#[derive(Clone, Copy)]
pub enum JavaApiStyle {
    TopLevel,
    ModuleClass,
}

#[derive(Clone)]
pub struct JavaCustomType {
    pub class_name: String,
    pub repr_java_type: String,
    pub repr_size_expr: String,
    pub repr_encode_expr: String,
    pub repr_decode_expr: String,
    pub has_native_mapping: bool,
}

#[derive(Clone)]
pub struct JavaEnum {
    pub class_name: String,
    pub variants: Vec<JavaEnumVariant>,
    pub kind: JavaEnumKind,
    pub doc: Option<String>,
}

#[derive(Clone, Copy)]
pub enum JavaEnumKind {
    Basic,
    Sealed,
    Error,
}

impl JavaEnum {
    pub fn is_basic(&self) -> bool {
        matches!(self.kind, JavaEnumKind::Basic)
    }

    pub fn is_error(&self) -> bool {
        matches!(self.kind, JavaEnumKind::Error)
    }
}

#[derive(Clone)]
pub struct JavaEnumVariant {
    pub name: String,
    pub tag: i64,
    pub fields: Vec<JavaEnumField>,
    pub doc: Option<String>,
}

#[derive(Clone)]
pub struct JavaEnumField {
    pub name: String,
    pub java_type: String,
    pub wire_decode_expr: String,
    pub wire_size_expr: String,
    pub wire_encode: String,
}

#[derive(Clone)]
pub struct JavaDataEnumCodec {
    pub class_name: String,
    pub codec_name: String,
    pub struct_size: usize,
    pub payload_offset: usize,
    pub variants: Vec<JavaDataEnumVariant>,
}

#[derive(Clone)]
pub struct JavaDataEnumVariant {
    pub name: String,
    pub const_name: String,
    pub tag_value: i64,
    pub fields: Vec<JavaDataEnumField>,
}

#[derive(Clone)]
pub struct JavaDataEnumField {
    pub param_name: String,
    pub value_expr: String,
    pub offset: usize,
    pub getter: String,
    pub putter: String,
    pub conversion: String,
}

#[derive(Clone)]
pub struct JavaRecord {
    pub class_name: String,
    pub fields: Vec<JavaRecordField>,
    pub is_blittable: bool,
    pub struct_size: usize,
    pub doc: Option<String>,
}

#[derive(Clone)]
pub struct JavaRecordField {
    pub name: String,
    pub java_type: String,
    pub default_value: Option<String>,
    pub wire_decode_expr: String,
    pub wire_size_expr: String,
    pub wire_encode: String,
    pub padding_after: usize,
    pub doc: Option<String>,
}

impl JavaRecordField {
    pub fn has_default(&self) -> bool {
        self.default_value.is_some()
    }

    pub fn default_expr(&self) -> &str {
        self.default_value.as_deref().unwrap_or("")
    }

    /// Returns the FFM `ValueLayout` expression for this field (e.g. `ValueLayout.JAVA_DOUBLE`).
    /// Used in `StructLayout` definitions and `VarHandle` casts in the FFM template.
    pub fn ffm_layout(&self) -> &'static str {
        java_type_to_ffm_layout(&self.java_type)
    }

    /// Returns the Java cast expression used when reading this field via a VarHandle.
    /// VarHandle.get() returns Object, so a cast is needed (e.g. `(double)`).
    pub fn ffm_cast(&self) -> &'static str {
        java_type_to_ffm_cast(&self.java_type)
    }
}

#[derive(Clone)]
pub struct JavaRecordReader {
    pub reader_name: String,
    pub class_name: String,
    pub struct_size: usize,
    pub fields: Vec<JavaRecordReaderField>,
}

#[derive(Clone)]
pub struct JavaRecordReaderField {
    pub name: String,
    pub const_name: String,
    pub offset: usize,
    pub getter: String,
    pub conversion: String,
}

#[derive(Clone)]
pub struct JavaRecordWriter {
    pub writer_name: String,
    pub class_name: String,
    pub struct_size: usize,
    pub fields: Vec<JavaRecordWriterField>,
}

#[derive(Clone)]
pub struct JavaRecordWriterField {
    pub const_name: String,
    pub offset: usize,
    pub putter: String,
    pub value_expr: String,
}

#[derive(Clone)]
pub struct JavaFunctionInterface {
    pub interface_name: String,
    pub params: Vec<JavaSignatureParam>,
    pub return_type: Option<String>,
}

impl JavaFunctionInterface {
    pub fn is_void_return(&self) -> bool {
        self.return_type.is_none()
    }

    pub fn return_type(&self) -> &str {
        self.return_type.as_deref().unwrap_or("void")
    }
}

#[derive(Clone)]
pub struct JavaFunction {
    pub func_name: String,
    pub signature_params: Vec<JavaSignatureParam>,
    pub return_type: Option<String>,
    pub wire_writers: Vec<JavaWireWriter>,
    pub wire_writer_closes: Vec<String>,
    pub native_args: Vec<String>,
    pub native_call: String,
    pub wire_readers: Vec<JavaWireReader>,
    pub result_expr: Option<String>,
    pub doc: Option<String>,
    pub is_async: bool,
}

impl JavaFunction {
    pub fn is_void_return(&self) -> bool {
        self.return_type.is_none()
    }

    pub fn return_type(&self) -> &str {
        self.return_type.as_deref().unwrap_or("void")
    }

    /// Returns the FFM layout for the return type (used in `FunctionDescriptor`).
    pub fn return_ffm_layout(&self) -> String {
        match &self.return_type {
            None => String::new(), // void — caller uses `ofVoid`
            Some(t) => {
                let basic = java_type_to_ffm_layout(t);
                if basic == "ValueLayout.ADDRESS" {
                    // Pointers (handles, strings) use ADDRESS
                    "ValueLayout.ADDRESS".to_string()
                } else {
                    basic.to_string()
                }
            }
        }
    }

    /// True if any parameter needs arena allocation (i.e. is a record passed by value).
    pub fn needs_arena(&self) -> bool {
        self.signature_params.iter().any(|p| p.is_record())
    }
}

#[derive(Clone)]
pub struct JavaSignatureParam {
    pub name: String,
    pub java_type: String,
    pub doc: Option<String>,
}

impl JavaSignatureParam {
    /// Returns the FFM layout expression for this parameter.
    /// For primitives, returns the `ValueLayout` constant.
    /// For record/struct types, returns `ClassName.LAYOUT` (the `StructLayout`).
    pub fn ffm_layout(&self) -> String {
        let basic = java_type_to_ffm_layout(&self.java_type);
        if basic == "ValueLayout.ADDRESS" && self.is_record() {
            format!("{}.LAYOUT", self.java_type)
        } else {
            basic.to_string()
        }
    }

    /// Returns true if this parameter is a struct/record type (not a primitive or String).
    /// Such params must be marshalled to `MemorySegment` before the FFM downcall.
    pub fn is_record(&self) -> bool {
        !matches!(
            self.java_type.as_str(),
            "boolean" | "byte" | "short" | "int" | "long" | "float" | "double"
                | "String" | "MemorySegment"
        ) && self.java_type.chars().next().map(|c| c.is_uppercase()).unwrap_or(false)
    }

    /// Returns the local variable name used for the pre-marshalled `MemorySegment` for records,
    /// or the parameter name itself for primitive types.
    pub fn native_name(&self) -> String {
        if self.is_record() {
            format!("seg_{}", self.name)
        } else {
            self.name.clone()
        }
    }
}

#[derive(Clone)]
pub struct JavaWireWriter {
    pub wire_name: String,
    pub wire_alloc: String,
}

#[derive(Clone)]
pub struct JavaWireReader {
    pub local_name: String,
    pub wire_decode_expr: String,
}

#[derive(Clone)]
pub struct JavaClass {
    pub class_name: String,
    pub factory_methods: Vec<JavaFactoryMethod>,
    pub methods: Vec<JavaMethod>,
    pub streams: Vec<JavaStream>,
    pub doc: Option<String>,
}

#[derive(Clone)]
pub struct JavaFactoryMethod {
    pub method_name: String,
    pub signature_params: Vec<JavaSignatureParam>,
    pub wire_writers: Vec<JavaWireWriter>,
    pub wire_writer_closes: Vec<String>,
    pub native_args: Vec<String>,
    pub native_call: String,
    pub doc: Option<String>,
}

#[derive(Clone)]
pub struct JavaMethod {
    pub method_name: String,
    pub signature_params: Vec<JavaSignatureParam>,
    pub return_type: Option<String>,
    pub wire_writers: Vec<JavaWireWriter>,
    pub wire_writer_closes: Vec<String>,
    pub native_args: Vec<String>,
    pub native_call: String,
    pub wire_readers: Vec<JavaWireReader>,
    pub result_expr: Option<String>,
    pub doc: Option<String>,
    pub is_async: bool,
}

impl JavaMethod {
    pub fn is_void_return(&self) -> bool {
        self.return_type.is_none()
    }

    pub fn return_type(&self) -> &str {
        self.return_type.as_deref().unwrap_or("void")
    }

    /// Returns the FFM layout for the return type (used in `FunctionDescriptor`).
    pub fn return_ffm_layout(&self) -> String {
        match &self.return_type {
            None => String::new(),
            Some(t) => java_type_to_ffm_layout(t).to_string(),
        }
    }

    /// True if any parameter needs arena allocation (record passed by value).
    pub fn needs_arena(&self) -> bool {
        self.signature_params.iter().any(|p| p.is_record())
    }
}

#[derive(Clone)]
pub struct JavaStream {
    pub method_name: String,
    pub item_type: String,
    pub native_call: String,
}

#[derive(Clone)]
pub struct JavaCallbackInterface {
    pub interface_name: String,
    pub methods: Vec<JavaCallbackMethod>,
    pub registry_class: String,
    pub callback_id: CallbackId,
    pub doc: Option<String>,
}

#[derive(Clone)]
pub struct JavaCallbackMethod {
    pub method_name: String,
    pub params: Vec<JavaSignatureParam>,
    pub return_type: Option<String>,
    pub wire_readers: Vec<JavaWireReader>,
    pub result_wire_writers: Vec<JavaWireWriter>,
    pub result_native_args: Vec<String>,
    pub doc: Option<String>,
}

impl JavaCallbackMethod {
    pub fn is_void_return(&self) -> bool {
        self.return_type.is_none()
    }

    pub fn return_type_str(&self) -> &str {
        self.return_type.as_deref().unwrap_or("void")
    }
}

#[derive(Clone)]
pub struct JavaNative {
    pub library_load: String,
    pub declarations: Vec<JavaNativeDeclaration>,
}

#[derive(Clone)]
pub struct JavaNativeDeclaration {
    pub signature: String,
    pub doc: Option<String>,
}

#[derive(Clone)]
pub struct JavaWireOp {
    pub writes: Vec<JavaWireWrite>,
    pub reads: Vec<JavaWireRead>,
}

#[derive(Clone)]
pub struct JavaWireWrite {
    pub expr: String,
}

#[derive(Clone)]
pub struct JavaWireRead {
    pub target: String,
    pub expr: String,
}

// ==================== FFM layout helpers ====================

/// Maps a Java type name to its FFM `ValueLayout` constant.
/// Returns `ValueLayout.ADDRESS` for pointer/struct/unknown types.
pub fn java_type_to_ffm_layout(java_type: &str) -> &'static str {
    match java_type {
        "boolean" => "ValueLayout.JAVA_BYTE",  // C bool is a byte
        "byte" => "ValueLayout.JAVA_BYTE",
        "short" => "ValueLayout.JAVA_SHORT",
        "int" => "ValueLayout.JAVA_INT",
        "long" => "ValueLayout.JAVA_LONG",
        "float" => "ValueLayout.JAVA_FLOAT",
        "double" => "ValueLayout.JAVA_DOUBLE",
        _ => "ValueLayout.ADDRESS",
    }
}

/// Returns the Java cast expression for a VarHandle read of the given Java type.
/// `VarHandle.get()` returns `Object`, so an explicit cast is required.
pub fn java_type_to_ffm_cast(java_type: &str) -> &'static str {
    match java_type {
        "boolean" => "(byte)",  // read as byte, compare != 0 at call site
        "byte" => "(byte)",
        "short" => "(short)",
        "int" => "(int)",
        "long" => "(long)",
        "float" => "(float)",
        "double" => "(double)",
        _ => "(MemorySegment)",
    }
}
