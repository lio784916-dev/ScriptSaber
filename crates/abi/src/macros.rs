macro_rules! optional {
    ($value:expr) => {
        Some($value)
    };
    () => {
        None
    };
}

macro_rules! abi_structs {
    ($(
        $(#[managed($managed:ident)])?
        #[derive($($derive:ident),+)]
        struct $name:ident {
            $($field:ident: $ty:ty $(=> $names:literal $(as $managed_ty:ident)?)?,)*
        }
    )*) => {
        $(
            #[repr(C)]
            #[derive($($derive),+)]
            pub struct $name {
                $(pub $field: $ty,)*
            }

            impl crate::bindings::AbiType for $name {
                const TYPE: crate::bindings::Type = crate::bindings::Type::Named {
                    name: stringify!($name),
                    managed: optional!($(stringify!($managed))?),
                    size: core::mem::size_of::<Self>(),
                };
            }
        )*

        pub(crate) const STRUCTS: &[crate::bindings::Struct] = &[
            $(crate::bindings::Struct {
                ty: <$name as crate::bindings::AbiType>::TYPE,
                align: core::mem::align_of::<$name>(),
                fields: &[
                    $(crate::bindings::Field {
                        name: stringify!($field),
                        ty: <$ty as crate::bindings::AbiType>::TYPE,
                        offset: core::mem::offset_of!($name, $field),
                        managed_names: optional!($($names)?),
                        managed_type: optional!($($(stringify!($managed_ty))?)?),
                    },)*
                ],
            },)*
        ];
    };
}

macro_rules! abi_values {
    (
        $(enum $name:ident $(as $managed:ident)? {
            $($variant:ident: $constant:ident = $value:expr,)+
        })*
        $(const $limit:ident: $ty:ty = $amount:expr;)*
    ) => {
        $(
            $(pub const $constant: u32 = $value;)+

            #[repr(u32)]
            #[derive(Clone, Copy, Debug, PartialEq, Eq)]
            pub enum $name {
                $($variant = $constant,)+
            }

            impl TryFrom<u32> for $name {
                type Error = u32;

                fn try_from(code: u32) -> Result<Self, u32> {
                    match code {
                        $($constant => Ok(Self::$variant),)+
                        _ => Err(code),
                    }
                }
            }
        )*

        #[test]
        fn declared_codes_round_trip_and_unknown_codes_are_rejected() {
            $(
                $(assert_eq!($name::try_from($constant), Ok($name::$variant));)+
                assert_eq!($name::try_from(u32::MAX), Err(u32::MAX));
            )*
        }
        $(pub const $limit: $ty = $amount;)*

        pub(crate) const ENUMS: &[crate::bindings::Enum] = &[
            $(crate::bindings::Enum {
                managed: optional!($(stringify!($managed))?),
                values: &[
                    $(crate::bindings::Value {
                        name: stringify!($constant),
                        variant: stringify!($variant),
                        value: $constant,
                    },)+
                ],
            },)*
        ];
        pub(crate) const CONSTANTS: &[crate::bindings::Constant] = &[
            $(crate::bindings::Constant {
                name: stringify!($limit),
                value: $limit as u32,
            },)*
        ];
    };
}
