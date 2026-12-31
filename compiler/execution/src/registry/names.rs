//! 配布名を解釈し、公開時の予約語を判定する。

pub(crate) fn component(name: &str) -> bool {
    !name.is_empty()
        && !matches!(name, "." | "..")
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn lowercase_component(name: &str) -> bool {
    component(name) && !name.bytes().any(|byte| byte.is_ascii_uppercase())
}

pub(crate) fn namespace_name(name: &str) -> bool {
    lowercase_component(name) && name.strip_prefix("org.").is_none_or(lowercase_component)
}

pub(crate) fn distribution_namespace(name: &str) -> Result<Option<&str>, String> {
    if let Some((namespace, package)) = name.split_once('/') {
        if namespace_name(namespace) && lowercase_component(package) {
            return Ok(Some(namespace));
        }
    } else if component(name) {
        return Ok(None);
    }
    Err("registry.name.invalid".into())
}

pub(crate) fn publication_namespace(name: &str) -> Result<Option<&str>, String> {
    let first = name.split('/').next().unwrap_or_default();
    if ["base", "core", "std", "vendor", "experimental"]
        .iter()
        .any(|reserved| first.eq_ignore_ascii_case(reserved))
    {
        return Err("registry.namespace.reserved".into());
    }
    distribution_namespace(name)
}
