//! Runtime regressions for P0 fixes identified in the manuscript.

use std::ffi::c_void;

use reml_runtime::dsl::vm::{Bytecode, VmCore, VmResult, VmState};

extern "C" {
    fn mem_alloc(size: usize) -> *mut c_void;
    fn inc_ref(ptr: *mut c_void);
    fn dec_ref(ptr: *mut c_void);
}

#[test]
fn vm_core_advances_instruction_pointer_without_exec_mutation() {
    let code = Bytecode {
        ops: vec![(), (), ()],
    };
    let state = VmState {
        stack: Vec::<u8>::new(),
        frames: Vec::new(),
    };
    let mut executed = 0_usize;
    let result = VmCore::run(
        code,
        state,
        |state, ()| -> VmResult<_> {
            executed += 1;
            Ok(state)
        },
        None,
    )
    .expect("no-op bytecode should terminate normally");

    assert_eq!(executed, 3);
    assert_eq!(result.frames.last().map(|frame| frame.ip), Some(3));
}

#[test]
fn native_refcount_updates_survive_concurrent_retain_release() {
    const THREADS: usize = 4;
    const ITERATIONS: usize = 25_000;

    let ptr = unsafe { mem_alloc(std::mem::size_of::<u64>()) };
    assert!(!ptr.is_null());
    let address = ptr as usize;

    let workers: Vec<_> = (0..THREADS)
        .map(|_| {
            std::thread::spawn(move || {
                let ptr = address as *mut c_void;
                for _ in 0..ITERATIONS {
                    unsafe {
                        inc_ref(ptr);
                        dec_ref(ptr);
                    }
                }
            })
        })
        .collect();

    for worker in workers {
        worker.join().expect("refcount worker must not panic");
    }
    unsafe { dec_ref(ptr) };
}
