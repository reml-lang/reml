//! Pure runtime implementation for `std.encode.json`.

use std::collections::BTreeMap;
use std::ptr::NonNull;
use std::sync::Arc;

/// JSON value with consistent comparison across execution engines.
#[derive(Clone, Debug, PartialEq)]
#[repr(transparent)]
pub struct Json(serde_json::Value);

impl Json {
    pub fn from_serde(value: serde_json::Value) -> Self {
        Self(value)
    }

    pub fn null() -> Self {
        Self(serde_json::Value::Null)
    }

    pub fn string(value: impl Into<String>) -> Self {
        Self(serde_json::Value::String(value.into()))
    }

    pub fn bool(value: bool) -> Self {
        Self(serde_json::Value::Bool(value))
    }

    pub fn integer(value: i64) -> Self {
        Self(serde_json::Value::Number(value.into()))
    }

    pub fn unsigned(value: u64) -> Self {
        Self(serde_json::Value::Number(value.into()))
    }

    pub fn float(value: f64) -> Result<Self, JsonNumberError> {
        serde_json::Number::from_f64(value)
            .map(serde_json::Value::Number)
            .map(Self)
            .ok_or(JsonNumberError::NonFinite)
    }

    pub fn array(values: impl IntoIterator<Item = Self>) -> Self {
        Self(serde_json::Value::Array(
            values.into_iter().map(|value| value.0).collect(),
        ))
    }

    pub fn object(values: BTreeMap<String, Self>) -> Self {
        Self(serde_json::Value::Object(
            values
                .into_iter()
                .map(|(key, value)| (key, value.0))
                .collect(),
        ))
    }

    /// Encodes `None` as JSON `null` under the public `Option<Json>` contract.
    pub fn stringify(value: Option<&Self>) -> String {
        value
            .map(|value| &value.0)
            .unwrap_or(&serde_json::Value::Null)
            .to_string()
    }

    pub fn as_serde(&self) -> &serde_json::Value {
        &self.0
    }

    /// 子の値を写さずに `Json` として見る。
    fn view(value: &serde_json::Value) -> &Self {
        // SAFETY: `Json` は `serde_json::Value` と同じ配置（repr(transparent)）を持つ。
        unsafe { &*std::ptr::from_ref(value).cast::<Self>() }
    }

    /// オブジェクトの値。オブジェクトでないか、キーがなければ `None`。
    pub fn get(&self, key: &str) -> Option<&Self> {
        self.0.as_object()?.get(key).map(Self::view)
    }

    /// 配列の要素。配列でないか、範囲外なら `None`。
    pub fn item(&self, index: i64) -> Option<&Self> {
        self.0
            .as_array()?
            .get(usize::try_from(index).ok()?)
            .map(Self::view)
    }

    pub fn items(&self) -> Option<impl Iterator<Item = &Self>> {
        Some(self.0.as_array()?.iter().map(Self::view))
    }

    pub fn fields(&self) -> Option<impl Iterator<Item = (&str, &Self)>> {
        let fields = self.0.as_object()?;
        Some(
            fields
                .iter()
                .map(|(key, value)| (key.as_str(), Self::view(value))),
        )
    }

    pub fn is_null(&self) -> bool {
        self.0.is_null()
    }

    pub fn as_bool(&self) -> Option<bool> {
        self.0.as_bool()
    }

    pub fn as_str(&self) -> Option<&str> {
        self.0.as_str()
    }

    /// 値を変えずに `i64` にできる数だけを返す。`3.0` は 3 になる。
    pub fn as_int(&self) -> Option<i64> {
        let number = self.0.as_number()?;
        match number.as_i64() {
            Some(value) => Some(value),
            None if number.is_u64() => None,
            None => reml_contracts::value_reads::exact_integer(number.as_f64()?),
        }
    }

    /// 最も近い `f64`。
    pub fn as_float(&self) -> Option<f64> {
        self.0.as_f64()
    }
}

/// 木の全体か、その中の値。中の値を取り出しても木を写さず、元の木を共有する。
#[derive(Clone)]
pub struct SharedJson {
    root: Arc<Json>,
    value: NonNull<Json>,
}

impl From<Json> for SharedJson {
    fn from(value: Json) -> Self {
        let root = Arc::new(value);
        let value = NonNull::from(root.as_ref());
        Self { root, value }
    }
}

impl std::ops::Deref for SharedJson {
    type Target = Json;

    fn deref(&self) -> &Json {
        // SAFETY: `value` は `root` の中を指す。`root` を持つ間、木は動かず、書き換えられない。
        unsafe { self.value.as_ref() }
    }
}

impl PartialEq for SharedJson {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl std::fmt::Debug for SharedJson {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        (**self).fmt(formatter)
    }
}

impl SharedJson {
    /// `value` は `self` から借りた値に限る。
    fn share(&self, value: &Json) -> Self {
        Self {
            root: self.root.clone(),
            value: NonNull::from(value),
        }
    }

    pub fn get(&self, key: &str) -> Option<Self> {
        Json::get(self, key).map(|value| self.share(value))
    }

    pub fn item(&self, index: i64) -> Option<Self> {
        Json::item(self, index).map(|value| self.share(value))
    }

    pub fn items(&self) -> Option<Vec<Self>> {
        Some(Json::items(self)?.map(|value| self.share(value)).collect())
    }

    pub fn fields(&self) -> Option<Vec<(&str, Self)>> {
        Some(
            Json::fields(self)?
                .map(|(key, value)| (key, self.share(value)))
                .collect(),
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JsonNumberError {
    NonFinite,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn p30_020_json_string_owns_text_independently_of_input() {
        let source = String::from("owned-json-text");
        let value = Json::string(source.clone());
        drop(source);

        assert_eq!(Json::stringify(Some(&value)), r#""owned-json-text""#);
    }

    #[test]
    fn children_keep_the_tree_alive_and_share_it() {
        let root = SharedJson::from(Json::from_serde(
            serde_json::json!({"a": [1, 3.0, 2.5, u64::MAX, "x", null, true]}),
        ));
        let items = root.get("a").unwrap().items().unwrap();
        assert_eq!(Arc::strong_count(&root.root), items.len() + 1);
        drop(root);
        assert_eq!(items[0].as_int(), Some(1));
        assert_eq!(items[1].as_int(), Some(3));
        assert_eq!((items[2].as_int(), items[2].as_float()), (None, Some(2.5)));
        assert_eq!(items[3].as_int(), None);
        assert_eq!(items[4].as_str(), Some("x"));
        assert!(items[5].is_null());
        assert_eq!(items[6].as_bool(), Some(true));
        assert!(items[0].items().is_none() && items[0].get("a").is_none());
    }

    #[test]
    fn json_escapes_text_sorts_keys_encodes_none_and_rejects_non_finite_numbers() {
        let object = Json::object(BTreeMap::from([
            ("z".into(), Json::integer(2)),
            ("a".into(), Json::string("line\n\"q\"")),
        ]));
        assert_eq!(
            Json::stringify(Some(&object)),
            r#"{"a":"line\n\"q\"","z":2}"#
        );
        assert_eq!(Json::stringify(None), "null");
        assert_eq!(Json::float(f64::NAN), Err(JsonNumberError::NonFinite));
    }
}
