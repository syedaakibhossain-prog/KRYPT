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
    Isize,
    U8,
    U16,
    U32,
    U64,
    Usize,
    F32,
    F64,
    Str,
    OwnedString,
    Ref {
        is_mut: bool,
        inner: Box<Type>,
    },
    RawPtr {
        is_mut: bool,
        inner: Box<Type>,
    },
    Slice(Box<Type>),
    Vec(Box<Type>),
    Box(Box<Type>),
    HashMap(Box<Type>, Box<Type>),
    JoinHandle(Box<Type>),
    Channel(Box<Type>),
    Mutex(Box<Type>),
    Tensor,
    DenseModel,
    Tape,
    Var,
    DynTrait(String),
    Struct(String),
    Enum(String),
    Option(Box<Type>),
    Result(Box<Type>, Box<Type>),
    Fn {
        params: Vec<Type>,
        ret: Box<Type>,
    },
    /// Used internally inside generic templates before monomorphization
    TypeParam(String),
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
            | Type::Isize
            | Type::U8
            | Type::U16
            | Type::U32
            | Type::U64
            | Type::Usize
            | Type::F32
            | Type::F64
            | Type::Str
            | Type::RawPtr { .. }
            | Type::Slice(_)
            | Type::Var
            | Type::Fn { .. }
            | Type::Never => true,
            Type::Ref { is_mut, .. } => !is_mut,
            Type::OwnedString
            | Type::Vec(_)
            | Type::Box(_)
            | Type::HashMap(_, _)
            | Type::JoinHandle(_)
            | Type::Channel(_)
            | Type::Mutex(_)
            | Type::Tensor
            | Type::DenseModel
            | Type::Tape
            | Type::DynTrait(_)
            | Type::Struct(_)
            | Type::Enum(_)
            | Type::TypeParam(_) => false,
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
                | Type::Isize
                | Type::U8
                | Type::U16
                | Type::U32
                | Type::U64
                | Type::Usize
        )
    }

    pub fn is_signed_integer(&self) -> bool {
        matches!(
            self,
            Type::I8 | Type::I16 | Type::I32 | Type::I64 | Type::Isize
        )
    }

    pub fn is_float(&self) -> bool {
        matches!(self, Type::F32 | Type::F64)
    }

    pub fn is_numeric(&self) -> bool {
        self.is_integer() || self.is_float()
    }

    pub fn needs_drop(
        &self,
        structs: &BTreeMap<String, StructInfo>,
        enums: &BTreeMap<String, EnumInfo>,
    ) -> bool {
        match self {
            Type::OwnedString
            | Type::Vec(_)
            | Type::Box(_)
            | Type::HashMap(_, _)
            | Type::JoinHandle(_)
            | Type::Channel(_)
            | Type::Mutex(_)
            | Type::Tensor
            | Type::DenseModel
            | Type::Tape => true,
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
            Type::Isize => "isize".to_string(),
            Type::U8 => "u8".to_string(),
            Type::U16 => "u16".to_string(),
            Type::U32 => "u32".to_string(),
            Type::U64 => "u64".to_string(),
            Type::Usize => "usize".to_string(),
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
            Type::RawPtr { is_mut, inner } => {
                if *is_mut {
                    format!("mutptr_{}", inner.mangle_c_ident())
                } else {
                    format!("ptr_{}", inner.mangle_c_ident())
                }
            }
            Type::Slice(inner) => format!("Slice_{}", inner.mangle_c_ident()),
            Type::Vec(inner) => format!("Vec_{}", inner.mangle_c_ident()),
            Type::Box(inner) => format!("Box_{}", inner.mangle_c_ident()),
            Type::HashMap(k, v) => format!("HashMap_{}_{}", k.mangle_c_ident(), v.mangle_c_ident()),
            Type::JoinHandle(inner) => format!("JoinHandle_{}", inner.mangle_c_ident()),
            Type::Channel(inner) => format!("Channel_{}", inner.mangle_c_ident()),
            Type::Mutex(inner) => format!("Mutex_{}", inner.mangle_c_ident()),
            Type::Tensor => "Tensor".to_string(),
            Type::DenseModel => "DenseModel".to_string(),
            Type::Tape => "Tape".to_string(),
            Type::Var => "Var".to_string(),
            Type::DynTrait(t) => format!("Dyn_{}", sanitize_c_ident(t)),
            Type::Struct(n) | Type::Enum(n) => sanitize_c_ident(n),
            Type::Option(inner) => format!("Option_{}", inner.mangle_c_ident()),
            Type::Result(ok, err) => {
                format!("Result_{}_{}", ok.mangle_c_ident(), err.mangle_c_ident())
            }
            Type::Fn { params, ret } => {
                let pstr = if params.is_empty() {
                    "void".to_string()
                } else {
                    params
                        .iter()
                        .map(|p| p.mangle_c_ident())
                        .collect::<Vec<_>>()
                        .join("_")
                };
                format!("Fn_{}_to_{}", pstr, ret.mangle_c_ident())
            }
            Type::TypeParam(p) => format!("T_{}", p),
            Type::Never => "never".to_string(),
        }
    }

    pub fn substitute(&self, map: &BTreeMap<String, Type>) -> Type {
        match self {
            Type::TypeParam(name) => map.get(name).cloned().unwrap_or_else(|| self.clone()),
            Type::Ref { is_mut, inner } => Type::Ref {
                is_mut: *is_mut,
                inner: Box::new(inner.substitute(map)),
            },
            Type::RawPtr { is_mut, inner } => Type::RawPtr {
                is_mut: *is_mut,
                inner: Box::new(inner.substitute(map)),
            },
            Type::Slice(inner) => Type::Slice(Box::new(inner.substitute(map))),
            Type::Vec(inner) => Type::Vec(Box::new(inner.substitute(map))),
            Type::Box(inner) => Type::Box(Box::new(inner.substitute(map))),
            Type::HashMap(k, v) => {
                Type::HashMap(Box::new(k.substitute(map)), Box::new(v.substitute(map)))
            }
            Type::JoinHandle(inner) => Type::JoinHandle(Box::new(inner.substitute(map))),
            Type::Channel(inner) => Type::Channel(Box::new(inner.substitute(map))),
            Type::Mutex(inner) => Type::Mutex(Box::new(inner.substitute(map))),
            Type::Option(inner) => Type::Option(Box::new(inner.substitute(map))),
            Type::Result(ok, err) => {
                Type::Result(Box::new(ok.substitute(map)), Box::new(err.substitute(map)))
            }
            Type::Fn { params, ret } => Type::Fn {
                params: params.iter().map(|p| p.substitute(map)).collect(),
                ret: Box::new(ret.substitute(map)),
            },
            _ => self.clone(),
        }
    }
}

pub fn sanitize_c_ident(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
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
            Type::Isize => write!(f, "isize"),
            Type::U8 => write!(f, "u8"),
            Type::U16 => write!(f, "u16"),
            Type::U32 => write!(f, "u32"),
            Type::U64 => write!(f, "u64"),
            Type::Usize => write!(f, "usize"),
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
            Type::RawPtr { is_mut, inner } => {
                if *is_mut {
                    write!(f, "*mut {}", inner)
                } else {
                    write!(f, "*{}", inner)
                }
            }
            Type::Slice(inner) => write!(f, "&[{}]", inner),
            Type::Vec(inner) => write!(f, "Vec[{}]", inner),
            Type::Box(inner) => write!(f, "Box[{}]", inner),
            Type::HashMap(k, v) => write!(f, "HashMap[{}, {}]", k, v),
            Type::JoinHandle(inner) => write!(f, "JoinHandle[{}]", inner),
            Type::Channel(inner) => write!(f, "Channel[{}]", inner),
            Type::Mutex(inner) => write!(f, "Mutex[{}]", inner),
            Type::Tensor => write!(f, "Tensor"),
            Type::DenseModel => write!(f, "DenseModel"),
            Type::Tape => write!(f, "Tape"),
            Type::Var => write!(f, "Var"),
            Type::DynTrait(t) => write!(f, "dyn {}", t),
            Type::Struct(name) | Type::Enum(name) => write!(f, "{}", name),
            Type::Option(inner) => write!(f, "Option[{}]", inner),
            Type::Result(ok, err) => write!(f, "Result[{}, {}]", ok, err),
            Type::Fn { params, ret } => {
                let pstr = params
                    .iter()
                    .map(|p| p.to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                if **ret == Type::Unit {
                    write!(f, "fn({})", pstr)
                } else {
                    write!(f, "fn({}) -> {}", pstr, ret)
                }
            }
            Type::TypeParam(name) => write!(f, "{}", name),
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
    pub is_unsafe: bool,
    pub is_extern: bool,
    pub params: Vec<(String, Type)>,
    pub return_type: Type,
}
