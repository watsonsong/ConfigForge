// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Shared value vocabulary for defaults, validator arguments and export options.
//! Keep the existing Rust type identity, integer precision, date/time support and
//! option deserializer. Frontends construct these values directly without a
//! text or JSON round trip. Changing the storage type is a public API change.
pub(crate) use toml::de::Error as ConfigValueError;
pub use toml::{Table as ConfigTable, Value as ConfigValue};

// Serde's derived struct visitor also accepts a positional tuple. Config objects
// must have named properties, including when nested inside an array.
use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, Visitor, value::MapAccessDeserializer},
};
struct Named<T>(T);
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Named<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        object(d).map(Self)
    }
}
pub(crate) fn object<'de, T: Deserialize<'de>, D: Deserializer<'de>>(d: D) -> Result<T, D::Error> {
    struct Properties<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Properties<T> {
        type Value = T;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("an object with named properties")
        }
        fn visit_map<M: MapAccess<'de>>(self, map: M) -> Result<T, M::Error> {
            T::deserialize(MapAccessDeserializer::new(map))
        }
    }
    d.deserialize_map(Properties(std::marker::PhantomData))
}
pub(crate) fn objects<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    d: D,
) -> Result<Vec<T>, D::Error> {
    Vec::<Named<T>>::deserialize(d).map(|items| items.into_iter().map(|v| v.0).collect())
}
pub(crate) fn optional_object<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    Option::<Named<T>>::deserialize(d).map(|item| item.map(|v| v.0))
}
