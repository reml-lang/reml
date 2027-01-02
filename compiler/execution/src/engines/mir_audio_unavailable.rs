//! miniaudio を組み込まない実行環境の `std.audio`。AOT と同じ `Unavailable` を返す。

use reml_interpreter::{MirDiagnostic, MirValue as V};

pub(super) fn dispatch(_: &str, _: &[V], _: bool) -> Result<V, MirDiagnostic> {
    let variant = |name: &str, args| V::Constructor {
        name: name.to_owned(),
        args,
    };
    let error = [
        ("kind", variant("AudioErrorKind::Unavailable", Vec::new())),
        ("code", V::String("std.audio.unavailable".into())),
        (
            "message",
            V::String("この実行環境では音声を使えません".into()),
        ),
        ("context", V::Map(Vec::new())),
    ];
    let error = error
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect();
    Ok(variant("Err", vec![V::Record(error)]))
}
