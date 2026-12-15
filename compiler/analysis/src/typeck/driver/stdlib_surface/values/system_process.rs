//! `std.platform.system.process` の公開型と効果を共有カタログから登録する入口。

pub(super) const GENERATED_PLATFORM_PROCESS_VALUES: &[&str] = &[
    "std.platform.system.process.collected_output",
    "std.platform.system.process.from_child",
    "std.platform.system.process.into_child",
    "std.platform.system.process.kill",
    "std.platform.system.process.spawn",
    "std.platform.system.process.spawn_piped",
    "std.platform.system.process.wait",
    "std.platform.system.process.wait_with_options",
];
