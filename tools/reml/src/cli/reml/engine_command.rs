//! Parses engine inspection arguments and renders v1 or v2 output from owned descriptors.
mod arguments;
mod inspection;

pub(super) fn run(args: &[String]) {
    let Some(contract_version) = arguments::parse(args) else {
        return;
    };
    let descriptors = inspection::inspect();
    let json = if contract_version == 1 {
        serde_json::to_string_pretty(&descriptors.project_v1())
    } else {
        serde_json::to_string_pretty(&descriptors)
    };
    println!("{}", json.expect("engine descriptors must serialize"));
}
