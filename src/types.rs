use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Type {
    Unit,
    Bool,
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    F32,
    F64,
    Str,
    OwnedString,
    Ref { is_mut: bool, inner: Box<Type> },
    Struct(String),
    Enum(String),
    Option(Box<Type>),
    Result(Box<Type>, Box<Type>),
    /// Used internally for unreachable / diverging expressions (`return`, `break`, `continue`)
    Never,
}

impl Type {
    pub fn is_copy(&self) -> bool {
        match self {
            Type::Unit
            | Type::Bool
            | Type::I8
            | Type::I16
            | Type::I32
            | Type::I64
            | Type::U8
            | Type::U16
            | Type::U32
            | Type::U64
            | Type::F32
            | Type::F64
            | Type::Str
            | Type::Never => true,
            Type::Ref { is_mut, .. } => !is_mut,
            Type::OwnedString | Type::Struct(_) | Type::Enum(_) => false,
            Type::Option(inner) => inner.is_copy(),
            Type::Result(ok, err) => ok.is_copy() && err.is_copy(),
        }
    }

    pub fn is_integer(&self) -> bool {
        matches!(
            self,
            Type::I8
                | Type::I16
                | Type::I32
                | Type::I64
                | Type::U8
                | Type::U16
                | Type::U32
                | Type::U64
        )
    }

    pub fn is_signed_integer(&self) -> bool {
        matches!(self, Type::I8 | Type::I16 | Type::I32 | Type::I64)
    }

    pub fn is_float(&self) -> bool {
        matches!(self, Type::F32 | Type::F64)
    }

    pub fn is_numeric(&self) -> bool {
        self.is_integer() || self.is_float()
    }

    pub fn needs_drop(&self, structs: &BTreeMap<String, StructInfo>, enums: &BTreeMap<String, EnumInfo>) -> bool {
        match self {
            Type::OwnedString => true,
            Type::Struct(name) => structs
                .get(name)
                .map(|s| s.fields.iter().any(|(_, ty)| ty.needs_drop(structs, enums)))
                .unwrap_or(false),
            Type::Enum(name) => enums
                .get(name)
                .map(|e| {
                    e.variants
                        .iter()
                        .any(|v| v.fields.iter().any(|ty| ty.needs_drop(structs, enums)))
                })
                .unwrap_or(false),
            Type::Option(inner) => inner.needs_drop(structs, enums),
            Type::Result(ok, err) => {
                ok.needs_drop(structs, enums) || err.needs_drop(structs, enums)
            }
            _ => false,
        }
    }

    pub fn mangle_c_ident(&self) -> String {
        match self {
            Type::Unit => "void".to_string(),
            Type::Bool => "bool".to_string(),
            Type::I8 => "i8".to_string(),
            Type::I16 => "i16".to_string(),
            Type::I32 => "i32".to_string(),
            Type::I64 => "i64".to_string(),
            Type::U8 => "u8".to_string(),
            Type::U16 => "u16".to_string(),
            Type::U32 => "u32".to_string(),
            Type::U64 => "u64".to_string(),
            Type::F32 => "f32".to_string(),
            Type::F64 => "f64".to_string(),
            Type::Str => "str".to_string(),
            Type::OwnedString => "String".to_string(),
            Type::Ref { is_mut, inner } => {
                if *is_mut {
                    format!("mutref_{}", inner.mangle_c_ident())
                } else {
                    format!("ref_{}", inner.mangle_c_ident())
                }
            }
            Type::Struct(n) | Type::Enum(n) => n.clone(),
            Type::Option(inner) => format!("Option_{}", inner.mangle_c_ident()),
            Type::Result(ok, err) => {
                format!("Result_{}_{}", ok.mangle_c_ident(), err.mangle_c_ident())
            }
            Type::Never => "never".to_string(),
        }
    }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Type::Unit => write!(f, "()"),
            Type::Bool => write!(f, "bool"),
            Type::I8 => write!(f, "i8"),
            Type::I16 => write!(f, "i16"),
            Type::I32 => write!(f, "i32"),
            Type::I64 => write!(f, "i64"),
            Type::U8 => write!(f, "u8"),
            Type::U16 => write!(f, "u16"),
            Type::U32 => write!(f, "u32"),
            Type::U64 => write!(f, "u64"),
            Type::F32 => write!(f, "f32"),
            Type::F64 => write!(f, "f64"),
            Type::Str => write!(f, "str"),
            Type::OwnedString => write!(f, "String"),
            Type::Ref { is_mut, inner } => {
                if *is_mut {
                    write!(f, "&mut {}", inner)
                } else {
                    write!(f, "&{}", inner)
                }
            }
            Type::Struct(name) | Type::Enum(name) => write!(f, "{}", name),
            Type::Option(inner) => write!(f, "Option[{}]", inner),
            Type::Result(ok, err) => write!(f, "Result[{}, {}]", ok, err),
            Type::Never => write!(f, "!"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct StructInfo {
    pub name: String,
    pub fields: Vec<(String, Type)>,
}

#[derive(Debug, Clone)]
pub struct EnumInfo {
    pub name: String,
    pub variants: Vec<VariantInfo>,
}

#[derive(Debug, Clone)]
pub struct VariantInfo {
    pub name: String,
    pub fields: Vec<Type>,
}

#[derive(Debug, Clone)]
pub struct FnSig {
    pub name: String,
    pub params: Vec<(String, Type)>,
    pub return_type: Type,
}
