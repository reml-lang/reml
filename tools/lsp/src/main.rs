use std::io;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    reml_lsp::server::run_stdio_server(&mut io::stdin().lock(), &mut io::stdout().lock())?;
    Ok(())
}
