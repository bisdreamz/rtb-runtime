//! Read the typed and partner-specific impression extension fields in one pass.
use super::bool_as_int;
use crate::bid_request::imp::Ext;
use crate::extensions::{DynamicExt, ExtWithCustom};
use serde::de::{Error, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::fmt;

pub(crate) struct ImpExt(pub ExtWithCustom<Ext>);

#[derive(Deserialize)]
#[serde(field_identifier, rename_all = "lowercase")]
enum Field {
    Gpid,
    Skadn,
    Intrinsic,
    Tid,
    Igs,
    Custom(String),
}

impl<'de> Deserialize<'de> for ImpExt {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ImpExtVisitor;

        impl<'de> Visitor<'de> for ImpExtVisitor {
            type Value = ImpExt;

            fn expecting(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt.write_str("an impression extension object")
            }

            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let mut gpid = None;
                let mut skadn = None;
                let mut intrinsic = None;
                let mut tid = None;
                let mut igs = None;
                let mut custom = DynamicExt::new();
                while let Some(key) = map.next_key()? {
                    match key {
                        Field::Gpid if gpid.is_some() => {
                            return Err(M::Error::duplicate_field("gpid"));
                        }
                        Field::Gpid => gpid = Some(map.next_value()?),
                        Field::Skadn if skadn.is_some() => {
                            return Err(M::Error::duplicate_field("skadn"));
                        }
                        Field::Skadn => skadn = map.next_value()?,
                        Field::Intrinsic if intrinsic.is_some() => {
                            return Err(M::Error::duplicate_field("intrinsic"));
                        }
                        Field::Intrinsic => {
                            intrinsic = Some(map.next_value::<bool_as_int::De>()?.0)
                        }
                        Field::Tid if tid.is_some() => {
                            return Err(M::Error::duplicate_field("tid"));
                        }
                        Field::Tid => tid = Some(map.next_value()?),
                        Field::Igs if igs.is_some() => {
                            return Err(M::Error::duplicate_field("igs"));
                        }
                        Field::Igs => igs = map.next_value()?,
                        Field::Custom(key) => {
                            custom.insert(key, map.next_value()?);
                        }
                    }
                }
                // Exhaustive so a new proto field requires updating this reader.
                Ok(ImpExt(ExtWithCustom::with_custom(
                    Ext {
                        gpid: gpid.unwrap_or_default(),
                        skadn,
                        intrinsic: intrinsic.unwrap_or_default(),
                        tid: tid.unwrap_or_default(),
                        igs,
                    },
                    custom,
                )))
            }
        }
        deserializer.deserialize_map(ImpExtVisitor)
    }
}
