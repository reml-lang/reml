//! MIR DAP process entry point.

mod mir_dap;

fn main() {
    if std::env::args()
        .skip(1)
        .any(|argument| argument == "--help")
    {
        println!("reml_mir_dap: typed MIR Debug Adapter Protocol server over stdin/stdout");
        return;
    }
    mir_dap::run_stdio();
}
