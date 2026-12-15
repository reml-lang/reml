//! `reml` process entry point.

mod build_performance;
mod cli;
mod mir_dap;
mod release_evidence;
mod roadmap_kpi;

fn main() {
    cli::reml::main();
}
