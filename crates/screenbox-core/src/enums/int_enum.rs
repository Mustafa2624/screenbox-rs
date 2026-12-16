//! Shared plumbing for the ported C# enums.
//!
//! Every enum in this module tree is declared with [`csharp_enum!`], which generates the same surface each time:
//!
//! - `#[repr(i32)]` with explicit discriminants in C# declaration order,
//! - [`ALL`](csharp_enum) (declaration order) and `COUNT`,
//! - `as_i32` / `from_i32` — the integer form used by SQLite columns and settings storage,
//! - `as_str` / `from_str` — the C# member name, which is the JSON form,
//! - `Default` = the first variant, matching `default(SomeEnum)` in C#,
//! - `Display`, and `serde` impls that write the name and read a name or an integer (the behaviour of
//!   `System.Text.Json`'s `JsonStringEnumConverter`).
//!
//! Writing it once means a discriminant can never drift between the integer path and the string path.

/// Declares a C#-compatible enum.
///
/// ```ignore
/// csharp_enum! {
///     /// Doc comment for the type.
///     pub enum Colour {
///         /// Doc comment for the variant.
///         Red = 0,
///         Green = 1,
///     }
/// }
/// ```
macro_rules! csharp_enum {
    (
        $(#[$type_meta:meta])*
        $vis:vis enum $name:ident {
            $(
                $(#[$variant_meta:meta])*
                $variant:ident = $discriminant:expr
            ),* $(,)?
        }
    ) => {
        $(#[$type_meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(i32)]
        $vis enum $name {
            $(
                $(#[$variant_meta])*
                $variant = $discriminant,
            )*
        }

        impl $name {
            /// Every variant, in C# declaration order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),*];

            /// The number of variants.
            pub const COUNT: usize = Self::ALL.len();

            /// The persisted integer value (SQLite column, settings entry, `QueueOrigin` entry id).
            #[must_use]
            pub const fn as_i32(self) -> i32 {
                self as i32
            }

            /// Decodes a persisted integer; `None` for a value that is not a member.
            ///
            /// Unknown values are rejected rather than clamped: a row written by a newer app version should surface
            /// as an error, not as a silent `Unknown`.
            #[must_use]
            pub const fn from_i32(value: i32) -> Option<Self> {
                match value {
                    $($discriminant => Some(Self::$variant),)*
                    _ => None,
                }
            }

            /// The C# member name, which is also the JSON form.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => stringify!($variant),)*
                }
            }

            /// Parses a C# member name (case-insensitive, like `JsonStringEnumConverter`).
            #[must_use]
            pub fn from_str_exact(text: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|value| value.as_str().eq_ignore_ascii_case(text))
            }
        }

        impl Default for $name {
            /// The first declared variant, matching `default(T)` for a C# enum.
            fn default() -> Self {
                Self::ALL[0]
            }
        }

        impl $crate::enums::PersistedEnum for $name {
            fn to_i32(self) -> i32 {
                self.as_i32()
            }

            fn from_i32(value: i32) -> Option<Self> {
                Self::from_i32(value)
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl std::str::FromStr for $name {
            type Err = $crate::enums::int_enum::EnumParseError;

            /// Accepts a member name (case-insensitive) or its integer value, like `JsonStringEnumConverter`.
            fn from_str(text: &str) -> Result<Self, Self::Err> {
                if let Some(value) = Self::from_str_exact(text) {
                    return Ok(value);
                }
                if let Ok(number) = text.parse::<i32>() {
                    if let Some(value) = Self::from_i32(number) {
                        return Ok(value);
                    }
                    return Err($crate::enums::int_enum::EnumParseError::UnknownNumber {
                        enum_name: stringify!($name),
                        value: number,
                    });
                }
                Err($crate::enums::int_enum::EnumParseError::UnknownName {
                    enum_name: stringify!($name),
                    name: text.to_string(),
                })
            }
        }

        impl serde::Serialize for $name {
            /// Writes the C# member name, as `JsonStringEnumConverter` does.
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }

        impl<'de> serde::Deserialize<'de> for $name {
            /// Reads a member name or an integer; both appear in the wild (legacy files, hand-written fixtures).
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                struct Visitor;

                impl serde::de::Visitor<'_> for Visitor {
                    type Value = $name;

                    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                        write!(formatter, "a {} name or integer", stringify!($name))
                    }

                    fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
                        value.parse().map_err(serde::de::Error::custom)
                    }

                    fn visit_i64<E: serde::de::Error>(self, value: i64) -> Result<Self::Value, E> {
                        let value = i32::try_from(value).map_err(serde::de::Error::custom)?;
                        $name::from_i32(value).ok_or_else(|| {
                            serde::de::Error::custom($crate::enums::int_enum::EnumParseError::UnknownNumber {
                                enum_name: stringify!($name),
                                value,
                            })
                        })
                    }

                    fn visit_u64<E: serde::de::Error>(self, value: u64) -> Result<Self::Value, E> {
                        let value = i64::try_from(value).map_err(serde::de::Error::custom)?;
                        self.visit_i64(value)
                    }
                }

                deserializer.deserialize_any(Visitor)
            }
        }
    };
}

pub(crate) use csharp_enum;

/// Error returned when text or an integer does not name a member of a ported enum.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EnumParseError {
    /// The integer is not a member of the enum.
    #[error("{enum_name} has no variant with value {value}")]
    UnknownNumber {
        /// The enum's Rust name.
        enum_name: &'static str,
        /// The offending integer.
        value: i32,
    },
    /// The name is not a member of the enum.
    #[error("{enum_name} has no variant named {name:?}")]
    UnknownName {
        /// The enum's Rust name.
        enum_name: &'static str,
        /// The offending text.
        name: String,
    },
}
