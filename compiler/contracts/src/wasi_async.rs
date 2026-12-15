//! Semantics and readiness gate that must be fixed before enabling the WASI 0.3 async profile.

use serde::{Deserialize, Serialize};

pub const WASI_ASYNC_CONTRACT_SCHEMA: &str = "reml.wasi-async/1";
pub const WASI_P3_NOT_READY_DIAGNOSTIC: &str = "execution.target.wasi_p3_not_ready";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WasiAsyncState {
    Pending,
    Ready,
    Cancelled,
    Dropped,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WasiFutureContract<T> {
    state: WasiAsyncState,
    value: Option<T>,
}

impl<T> Default for WasiFutureContract<T> {
    fn default() -> Self {
        Self {
            state: WasiAsyncState::Pending,
            value: None,
        }
    }
}

impl<T> WasiFutureContract<T> {
    pub fn state(&self) -> WasiAsyncState {
        self.state
    }

    pub fn resolve(&mut self, value: T) -> Result<(), &'static str> {
        if self.state != WasiAsyncState::Pending {
            return Err("wasi.async.future.already_terminated");
        }
        self.value = Some(value);
        self.state = WasiAsyncState::Ready;
        Ok(())
    }

    pub fn cancel(&mut self) -> bool {
        if self.state != WasiAsyncState::Pending {
            return false;
        }
        self.state = WasiAsyncState::Cancelled;
        true
    }

    pub fn drop_handle(&mut self) {
        self.value = None;
        self.state = WasiAsyncState::Dropped;
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WasiStreamContract<T> {
    capacity: usize,
    buffered: Vec<T>,
    state: WasiAsyncState,
}

impl<T> WasiStreamContract<T> {
    pub fn new(capacity: usize) -> Result<Self, &'static str> {
        if capacity == 0 {
            return Err("wasi.async.stream.capacity_invalid");
        }
        Ok(Self {
            capacity,
            buffered: Vec::new(),
            state: WasiAsyncState::Pending,
        })
    }

    pub fn push(&mut self, value: T) -> Result<(), &'static str> {
        if self.state != WasiAsyncState::Pending {
            return Err("wasi.async.stream.closed");
        }
        if self.buffered.len() == self.capacity {
            return Err("wasi.async.stream.backpressured");
        }
        self.buffered.push(value);
        Ok(())
    }

    pub fn consume(&mut self) -> Option<T> {
        if self.buffered.is_empty() {
            None
        } else {
            Some(self.buffered.remove(0))
        }
    }

    pub fn cancel(&mut self) {
        self.buffered.clear();
        self.state = WasiAsyncState::Cancelled;
    }

    pub fn drop_handle(&mut self) {
        self.buffered.clear();
        self.state = WasiAsyncState::Dropped;
    }

    pub fn state(&self) -> WasiAsyncState {
        self.state
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WasiP3HostStatus {
    Compatible,
    ExperimentalIncomplete,
    AsyncP2Only,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct WasiP3HostDescriptor {
    pub host: &'static str,
    pub version: &'static str,
    pub status: WasiP3HostStatus,
}

pub const WASI_P3_HOST_MATRIX: &[WasiP3HostDescriptor] = &[
    WasiP3HostDescriptor {
        host: "wasmtime",
        version: "47.0.3",
        status: WasiP3HostStatus::ExperimentalIncomplete,
    },
    WasiP3HostDescriptor {
        host: "jco",
        version: "1.17.9",
        status: WasiP3HostStatus::AsyncP2Only,
    },
];

pub fn wasi_p3_profile_ready() -> bool {
    WASI_P3_HOST_MATRIX
        .iter()
        .filter(|entry| entry.status == WasiP3HostStatus::Compatible)
        .count()
        >= 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancellation_and_drop_are_terminal_and_release_values() {
        let mut future = WasiFutureContract::<u8>::default();
        assert!(future.cancel());
        assert!(!future.cancel());
        assert_eq!(
            future.resolve(1),
            Err("wasi.async.future.already_terminated")
        );
        future.drop_handle();
        assert_eq!(future.state(), WasiAsyncState::Dropped);
    }

    #[test]
    fn bounded_stream_enforces_backpressure_and_order() {
        let mut stream = WasiStreamContract::new(2).unwrap();
        stream.push(1).unwrap();
        stream.push(2).unwrap();
        assert_eq!(stream.push(3), Err("wasi.async.stream.backpressured"));
        assert_eq!(stream.consume(), Some(1));
        stream.push(3).unwrap();
        assert_eq!(stream.consume(), Some(2));
        stream.cancel();
        assert_eq!(stream.consume(), None);
        assert_eq!(stream.state(), WasiAsyncState::Cancelled);
    }

    #[test]
    fn p3_profile_remains_fail_closed_without_two_compatible_hosts() {
        assert!(!wasi_p3_profile_ready());
        assert_eq!(WASI_P3_HOST_MATRIX.len(), 2);
        assert_eq!(
            WASI_P3_NOT_READY_DIAGNOSTIC,
            "execution.target.wasi_p3_not_ready"
        );
    }
}
