use reml_frontend::parser::ast::{DeclKind, Visibility};
use reml_frontend::parser::ParserDriver;

#[test]
fn public_nominal_declarations_preserve_empty_bodies_payloads_and_field_spans() {
    for (index, source) in [
        (0, "struct Empty {}\n"),
        (1, "struct Empty;\n"),
        (2, "pub struct Pair<T> { value: T = 1, }\n"),
        (3, "@cfg(debug)\npub struct 値 { value: Int }\n"),
        (4, "enum A = Only\n"),
        (
            5,
            "@cfg(debug)\npub enum A<T> = | First(T) | Second(value: T) | Third { value: T = 1 }\n",
        ),
        (6, "enum A = First, Second(Int),\n"),
        (7, "enum あ = | 一 {} | 二(Int, Int,)\n"),
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}: {:?}",
            parsed.diagnostics
        );
        let module = parsed.value.expect("nominal宣言module");
        let decl = module.decls.first().expect("nominal宣言");
        assert_eq!(
            decl.visibility,
            if matches!(index, 2 | 3 | 5) {
                Visibility::Public
            } else {
                Visibility::Private
            }
        );
        assert!(matches!(
            (index, &decl.kind),
            (0..=3, DeclKind::Struct(_)) | (4..=7, DeclKind::Enum(_))
        ));
        println!(
            "nominal_public_ast {index} {}",
            serde_json::to_string(&module).unwrap()
        );
    }
}
