use reml_frontend::parser::ast::{DeclKind, Visibility};
use reml_frontend::parser::ParserDriver;

#[test]
fn public_value_declarations_preserve_attributes_visibility_and_owned_syntax() {
    for (index, source, visibility, attrs) in [
        (0, "pub const 値: Int = 1;\n", Visibility::Public, 0),
        (1, "pub let value: Int = 1\n", Visibility::Public, 0),
        (2, "var value: Int = 1\n", Visibility::Private, 0),
        (
            3,
            "@cfg(debug)\npub const VALUE: Int = 1;\n",
            Visibility::Public,
            1,
        ),
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}: {:?}",
            parsed.diagnostics
        );
        let module = parsed.value.expect("値宣言のmodule");
        let decl = module.decls.first().expect("値宣言");
        assert_eq!(decl.visibility, visibility);
        assert_eq!(decl.attrs.len(), attrs);
        assert!(matches!(
            (index, &decl.kind),
            (0 | 3, DeclKind::Const { .. }) | (1, DeclKind::Let { .. }) | (2, DeclKind::Var { .. })
        ));
        println!(
            "value_public_ast {index} {}",
            serde_json::to_string(&module).unwrap()
        );
    }
}
