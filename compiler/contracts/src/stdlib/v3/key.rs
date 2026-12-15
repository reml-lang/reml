use serde::{Deserialize, Serialize};

use crate::stdlib::StdlibCategory;

macro_rules! string_key {
    ($name:ident) => {
        #[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
        #[serde(transparent)]
        pub struct $name(pub String);

        impl $name {
            pub fn new(value: impl Into<String>) -> Self {
                Self(value.into())
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
    };
}

string_key!(SurfaceKey);
string_key!(AbiKey);
string_key!(HookOutputKey);
string_key!(RuntimeOperationKey);
string_key!(InterpreterHookId);
string_key!(InternalOperationKey);

impl SurfaceKey {
    pub fn from_category_path(category: StdlibCategory, canonical_path: &str) -> Self {
        let category = match category {
            StdlibCategory::Value => "value",
            StdlibCategory::Type => "type",
            StdlibCategory::Constructor => "constructor",
        };
        Self(format!("{category}:{canonical_path}"))
    }
}
