use reml_contracts::worker_stack::run_on_compiler_stack;
use std::io;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 編集中の深い式でもサーバーを落とさない。
    run_on_compiler_stack("reml-lsp", || {
        reml_lsp::server::run_stdio_server(&mut io::stdin().lock(), &mut io::stdout().lock())
            .map(|_| ())
    })??;
    Ok(())
}
