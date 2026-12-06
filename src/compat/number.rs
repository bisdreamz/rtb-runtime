use serde::de::Visitor;
use std::str::FromStr;

/// Used to parse a number from either a string or its raw representation
pub(crate) struct NumberDeserialize<T>(pub T);

impl<'de, T> serde::Deserialize<'de> for NumberDeserialize<T>
where
    T: FromStr + serde::Deserialize<'de>,
    <T as FromStr>::Err: std::error::Error,
{
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        use serde::de::{Error, IntoDeserializer};
        struct NumberVisitor<T>(std::marker::PhantomData<T>);
        impl<'de, T> Visitor<'de> for NumberVisitor<T>
        where
            T: FromStr + serde::Deserialize<'de>,
            <T as FromStr>::Err: std::error::Error,
        {
            type Value = T;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("number or numeric string")
            }
            fn visit_str<E: Error>(self, s: &str) -> Result<T, E> {
                s.parse().map_err(E::custom)
            }
            fn visit_i64<E: Error>(self, x: i64) -> Result<T, E> {
                T::deserialize(x.into_deserializer())
            }
            fn visit_u64<E: Error>(self, x: u64) -> Result<T, E> {
                T::deserialize(x.into_deserializer())
            }
            fn visit_f64<E: Error>(self, x: f64) -> Result<T, E> {
                T::deserialize(x.into_deserializer())
            }
        }
        deserializer
            .deserialize_any(NumberVisitor(std::marker::PhantomData))
            .map(NumberDeserialize)
    }
}
