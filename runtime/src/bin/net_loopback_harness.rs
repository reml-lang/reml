#[allow(dead_code)]
#[path = "std_net_loopback_harness.rs"]
mod std_net_loopback_harness;

fn main() -> std::io::Result<()> {
    std_net_loopback_harness::entrypoint()
}
