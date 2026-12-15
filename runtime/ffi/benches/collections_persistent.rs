#[cfg(not(feature = "prelude"))]
fn main() {
    eprintln!("collections_persistent bench requires --features prelude");
}

#[cfg(feature = "prelude")]
fn main() {
    use reml_runtime_ffi::collections_metrics::collect_persistent_metrics;
    use std::time::Instant;

    let started = Instant::now();
    let metrics = collect_persistent_metrics();
    let elapsed = started.elapsed();

    println!("collected {} scenarios in {:.2?}", metrics.len(), elapsed);
}
