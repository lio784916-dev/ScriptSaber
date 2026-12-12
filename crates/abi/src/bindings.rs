//! C、C#、JavaScript の宣言生成に使う型・レイアウト・公開関数の情報。

use crate::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    U8,
    U32,
    F32,
    F64,
    Named {
        name: &'static str,
        managed: Option<&'static str>,
        size: usize,
    },
    Pointer {
        pointee: &'static Type,
        mutable: bool,
    },
    Array {
        element: &'static Type,
        len: usize,
    },
}

impl Type {
    pub fn size(self) -> usize {
        match self {
            Self::U8 => size_of::<u8>(),
            Self::U32 => size_of::<u32>(),
            Self::F32 => size_of::<f32>(),
            Self::F64 => size_of::<f64>(),
            Self::Named { size, .. } => size,
            Self::Pointer { .. } => size_of::<*const ()>(),
            Self::Array { element, len } => element.size() * len,
        }
    }
}

pub(crate) trait AbiType {
    const TYPE: Type;
}

macro_rules! scalar_types {
    ($($rust:ty => $variant:ident),+ $(,)?) => {
        $(impl AbiType for $rust {
            const TYPE: Type = Type::$variant;
        })+
    };
}

scalar_types!(u8 => U8, u32 => U32, f32 => F32, f64 => F64);

impl AbiType for Status {
    const TYPE: Type = Type::Named {
        name: "Status",
        managed: None,
        size: size_of::<Self>(),
    };
}

impl<T: AbiType> AbiType for *const T {
    const TYPE: Type = Type::Pointer {
        pointee: &T::TYPE,
        mutable: false,
    };
}

impl<T: AbiType> AbiType for *mut T {
    const TYPE: Type = Type::Pointer {
        pointee: &T::TYPE,
        mutable: true,
    };
}

impl<T: AbiType, const N: usize> AbiType for [T; N] {
    const TYPE: Type = Type::Array {
        element: &T::TYPE,
        len: N,
    };
}

pub struct Struct {
    pub ty: Type,
    pub align: usize,
    pub fields: &'static [Field],
}

pub struct Field {
    pub name: &'static str,
    pub ty: Type,
    pub offset: usize,
    pub managed_names: Option<&'static str>,
    pub managed_type: Option<&'static str>,
}

pub struct Enum {
    pub managed: Option<&'static str>,
    pub values: &'static [Value],
}

pub struct Value {
    pub name: &'static str,
    pub variant: &'static str,
    pub value: u32,
}

pub struct Constant {
    pub name: &'static str,
    pub value: u32,
}

pub struct Function {
    pub name: &'static str,
    pub managed: &'static str,
    pub import_only: bool,
    pub params: &'static [Param],
    pub result: Type,
}

pub struct Param {
    pub name: &'static str,
    pub ty: Type,
    pub managed_type: Option<&'static str>,
}

pub const STRUCTS: &[Struct] = crate::structs::STRUCTS;
pub const ENUMS: &[Enum] = crate::values::ENUMS;
pub const CONSTANTS: &[Constant] = crate::values::CONSTANTS;

macro_rules! function_metadata {
    ($(
        [$($safety:tt)?] fn $function:ident => $managed:ident $([$import_only:ident])? (
            $($arg:ident : $ty:ty $(=> $managed_ty:literal)?,)*
        ) -> $result:ty;
    )*) => {
        pub const FUNCTIONS: &[Function] = &[
            $(Function {
                name: stringify!($function),
                managed: stringify!($managed),
                import_only: !stringify!($($import_only)?).is_empty(),
                params: &[
                    $(Param {
                        name: stringify!($arg),
                        ty: <$ty as AbiType>::TYPE,
                        managed_type: optional!($($managed_ty)?),
                    },)*
                ],
                result: <$result as AbiType>::TYPE,
            },)*
        ];
    };
}

crate::abi_functions!(function_metadata);
