use reml_frontend::parser::ast::{DeclKind, TypeDeclBody, Visibility};
use reml_frontend::parser::ParserDriver;

#[test]
fn public_type_declarations_preserve_bodies_and_classify_structs_and_enums() {
    for (index, source) in [
        (0, "type Value = Int\n"),
        (1, "type alias Value = Int;\n"),
        (2, "type Wrapped = new Int\n"),
        (
            3,
            "type Sum = | First | Second(Int) | Third { value: Int }\n",
        ),
        (4, "@cfg(debug)\npub type Sum<T> = | First | Second(T)\n"),
        (5, "type Abstract<T>\n"),
        (6, "pub struct Pair<T> { value: T }\n"),
        (7, "pub enum Sum<T> = First | Second(T)\n"),
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}: {:?}",
            parsed.diagnostics
        );
        let module = parsed.value.expect("型宣言module");
        let decl = module.decls.first().expect("型宣言");
        assert_eq!(
            decl.visibility,
            if matches!(index, 4 | 6 | 7) {
                Visibility::Public
            } else {
                Visibility::Private
            }
        );
        match (index, &decl.kind) {
            (0 | 1, DeclKind::Type { decl }) => {
                assert!(matches!(decl.body, Some(TypeDeclBody::Alias { .. })))
            }
            (2, DeclKind::Type { decl }) => {
                assert!(matches!(decl.body, Some(TypeDeclBody::Newtype { .. })))
            }
            (3 | 4, DeclKind::Type { decl }) => {
                assert!(matches!(decl.body, Some(TypeDeclBody::Sum { .. })))
            }
            (5, DeclKind::Type { decl }) => assert!(decl.body.is_none()),
            (6, DeclKind::Struct(_)) | (7, DeclKind::Enum(_)) => {}
            _ => panic!("型宣言の種別: {index}"),
        }
        println!(
            "type_public_ast {index} {}",
            serde_json::to_string(&module).unwrap()
        );
    }
}
