//! The `api_table!` macro that turns a list of C prototypes into a resolved symbol table.
//!
//! Each backend writes its table once, in declaration order, and gets three things: a struct of plain function
//! pointers (cheap to call, no `Symbol` guard), the list of symbol names it requires, and a loader that reports
//! **every** missing symbol at once instead of failing on the first one.
//!
//! The symbol name is the field name: every field is named exactly after the C function it binds, so there is no
//! second place to keep in sync.

/// Declare a resolved libvlc symbol table.
///
/// ```text
/// api_table! {
///     /// doc
///     pub struct Example {
///         /// `int libvlc_abi_version(void)`
///         pub libvlc_abi_version: unsafe extern "C" fn() -> c_int,
///     }
/// }
/// ```
///
/// Generates `Example { .. }`, `Example::SYMBOLS` and `Example::load(&libloading::Library)`.
macro_rules! api_table {
    (
        $(#[$meta:meta])*
        pub struct $name:ident {
            $(
                $(#[$field_meta:meta])*
                pub $field:ident : $ty:ty,
            )*
        }
    ) => {
        $(#[$meta])*
        pub struct $name {
            $(
                $(#[$field_meta])*
                pub $field: $ty,
            )*
        }

        impl $name {
            /// Every symbol this table requires, in declaration order.
            pub const SYMBOLS: &'static [&'static str] = &[$(stringify!($field)),*];

            /// Resolve all symbols against an already-loaded library.
            ///
            /// Returns every missing symbol name (sorted) so a diagnostic can name them all at once.
            pub fn load(
                lib: &::libloading::Library,
            ) -> ::core::result::Result<Self, ::std::vec::Vec<::std::string::String>> {
                let missing = $crate::abi::missing_symbols(lib, Self::SYMBOLS);
                if !missing.is_empty() {
                    return ::core::result::Result::Err(missing);
                }

                ::core::result::Result::Ok(Self {
                    $(
                        $field: match $crate::abi::resolve::<$ty>(lib, stringify!($field)) {
                            ::core::result::Result::Ok(f) => f,
                            // Unreachable: `missing_symbols` just checked this exact list.
                            ::core::result::Result::Err(()) => {
                                return ::core::result::Result::Err(
                                    ::std::vec![stringify!($field).to_owned()],
                                );
                            }
                        },
                    )*
                })
            }
        }
    };
}

pub(crate) use api_table;
