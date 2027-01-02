//! `std.image` の型検査。権限も効果もなしで使え、型の名前は利用者も使えることを確かめる。
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn check(source: &str) -> TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
}

#[test]
fn decoding_has_no_effect_and_keeps_the_input() {
    let report = check(
        "use std.image as Image\n\
         fn twice(input: bytes) -> Result<(Image, Image), ImageError> !{} {\n\
           let first = try Image.decode(input, 16)\n\
           let second = try Image.decode(input, max_pixels: 16)\n\
           Ok((first, second))\n\
         }\n\
         fn size(image: Image) -> (int, int, bytes) { (image.width, image.height, image.pixels) }\n",
    );
    assert!(report.is_success(), "{:?}", report.violations);
}

#[test]
fn a_program_can_reuse_the_type_names() {
    for import in ["", "use std.image as Picture\n"] {
        let report = check(&format!(
            "{import}type Image = {{ sums: List<int> }}\n\
             type ImageError = | Missing\n\
             fn read(image: Image) -> Result<int, ImageError> {{\n\
               match base.builtin.list.head(image.sums) with | Some(sum) -> Ok(sum) | None -> Err(Missing)\n\
             }}\n"
        ));
        assert!(report.is_success(), "{import:?}: {:?}", report.violations);
    }
}
