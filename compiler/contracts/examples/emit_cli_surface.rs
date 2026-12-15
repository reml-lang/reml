fn main() -> Result<(), Box<dyn std::error::Error>> {
    let surface = reml_contracts::cli_surface::canonical_cli_surface();
    surface.validate()?;
    let encoded = serde_json::to_string_pretty(&surface)? + "\n";
    if let Some(path) = std::env::args_os().nth(1) {
        std::fs::write(path, encoded)?;
    } else {
        print!("{encoded}");
    }
    Ok(())
}
