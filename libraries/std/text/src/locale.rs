pub use reml_text_core::locale::{LocaleId, LocaleScope, LocaleSupportStatus};

pub(crate) fn ensure_locale_supported(locale: &LocaleId, scope: LocaleScope) -> super::UnicodeResult<()> {
    reml_text_core::locale::ensure_locale_supported(locale, scope)
        .map_err(|error| error.with_source_type())
}
