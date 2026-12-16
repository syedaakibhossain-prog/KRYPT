//! Standard packages shipped inside kryptc. Source functions are checked like
//! user code. Native calls share a single signature between checking and C emission.
use crate::types::Type;

pub(crate) fn source(module: &str) -> Option<&'static str> {
    match module {
        "math" => Some(include_str!("../stdlib/math.kr")),
        "stats" => Some(include_str!("../stdlib/stats.kr")),
        _ => None,
    }
}

pub(crate) fn known(module: &str) -> bool {
    source(module).is_some() || NATIVES.iter().any(|n| n.module == module)
}

pub(crate) fn native(module: &str, name: &str) -> Option<&'static Native> {
    NATIVES
        .iter()
        .find(|n| n.module == module && n.name == name)
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Param {
    Text,
    Flag,
    TensorRef,
    TensorMut,
    Float,
    Int,
}

#[derive(Debug)]
pub(crate) enum Implementation {
    Function(&'static str, &'static [Param]),
    Stderr { newline: bool },
}

#[derive(Debug)]
pub struct Native {
    pub module: &'static str,
    pub name: &'static str,
    pub(crate) implementation: Implementation,
    pub(crate) result: fn() -> Type,
}

macro_rules! native {
    ($module:ident . $name:ident ($($arg:ident),*) -> $ret:expr) => {
        Native {
            module: stringify!($module),
            name: stringify!($name),
            implementation: Implementation::Function(
                concat!("krypt_", stringify!($module), "_", stringify!($name)),
                &[$(Param::$arg),*],
            ),
            result: || $ret,
        }
    };
}

fn fallible(ok: Type) -> Type {
    Type::Result(Box::new(ok), Box::new(Type::Str))
}

static NATIVES: &[Native] = &[
    native!(fs.exists(Text) -> Type::Bool),
    native!(fs.read_to_string(Text) -> fallible(Type::OwnedString)),
    native!(fs.write_file(Text, Text) -> fallible(Type::Unit)),
    native!(io.read_line() -> fallible(Type::OwnedString)),
    Native {
        module: "io",
        name: "eprint",
        implementation: Implementation::Stderr { newline: false },
        result: || Type::Unit,
    },
    Native {
        module: "io",
        name: "eprintln",
        implementation: Implementation::Stderr { newline: true },
        result: || Type::Unit,
    },
    native!(env.args() -> Type::Vec(Box::new(Type::OwnedString))),
    native!(env.var(Text) -> Type::Option(Box::new(Type::OwnedString))),
    native!(ml.load_csv(Text, Flag) -> fallible(Type::Tensor)),
    native!(ml.slice_train(TensorRef, Float) -> Type::Tensor),
    native!(ml.slice_test(TensorRef, Float) -> Type::Tensor),
    native!(ml.standardize(TensorMut) -> Type::Unit),
    native!(ml.minmax_scale(TensorMut) -> Type::Unit),
    native!(ml.mse(TensorRef, TensorRef) -> Type::F64),
    native!(ml.accuracy(TensorRef, TensorRef) -> Type::F64),
    native!(ml.adam_step(TensorMut, TensorRef, TensorMut, TensorMut, Float, Int) -> Type::Unit),
];
