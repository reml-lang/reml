//! Tests builtin routes by family.
use super::lifecycle::TypeLifecycleAbi;

use super::*;

#[path = "tests/collections.rs"]
mod collections;
#[path = "tests/concurrency.rs"]
mod concurrency;
#[path = "tests/contract_priority.rs"]
mod contract_priority;
#[path = "tests/errors.rs"]
mod errors;
#[path = "tests/interop.rs"]
mod interop;
#[path = "tests/io.rs"]
mod io;
#[path = "tests/lifecycle.rs"]
mod lifecycle;
#[path = "tests/math.rs"]
mod math;
#[path = "tests/other.rs"]
mod other;
#[path = "tests/packages.rs"]
mod packages;
#[path = "tests/parse.rs"]
mod parse;
#[path = "tests/system.rs"]
mod system;
#[path = "tests/text.rs"]
mod text;
#[path = "tests/time.rs"]
mod time;
