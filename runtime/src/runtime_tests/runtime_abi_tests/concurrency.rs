//! Tests concurrency results, rejection behavior, and ownership.
use super::*;

pub(super) fn p50_atomic_and_bounded_channel_preserve_ownership_and_state() {
    unsafe {
        let relaxed = reml_adt_new(0, std::ptr::null_mut());
        let acquire = reml_adt_new(1, std::ptr::null_mut());
        let release = reml_adt_new(2, std::ptr::null_mut());
        let seq_cst = reml_adt_new(4, std::ptr::null_mut());

        let initial = reml_box_i64(11);
        let atomic = super::super::reml_std_concurrency_atomic_new(initial);
        dec_ref(initial);
        let loaded = super::super::reml_std_concurrency_atomic_load(atomic, acquire);
        assert_eq!(reml_unbox_i64(loaded), 11);
        dec_ref(loaded);
        assert!(super::super::reml_std_concurrency_atomic_load(atomic, release).is_null());

        let expected = reml_box_i64(11);
        let replacement = reml_box_i64(29);
        let exchanged = super::super::reml_std_concurrency_atomic_compare_exchange(
            atomic,
            expected,
            replacement,
            seq_cst,
            acquire,
        );
        assert!(reml_is_ctor_Ok(exchanged));
        assert_eq!(reml_unbox_i64(reml_ctor_payload_Ok(exchanged)), 11);
        dec_ref(exchanged);
        dec_ref(expected);
        dec_ref(replacement);

        let wrong = reml_box_i64(7);
        let replacement = reml_box_i64(31);
        let rejected = super::super::reml_std_concurrency_atomic_compare_exchange(
            atomic,
            wrong,
            replacement,
            relaxed,
            seq_cst,
        );
        assert!(reml_is_ctor_Err(rejected));
        assert_eq!(reml_unbox_i64(reml_ctor_payload_Err(rejected)), 29);
        dec_ref(rejected);
        dec_ref(wrong);
        dec_ref(replacement);
        dec_ref(atomic);

        let endpoints = super::super::reml_std_concurrency_channel_bounded(1);
        assert!(!endpoints.is_null());
        let sender = reml_tuple_get(endpoints, 0);
        let receiver = reml_tuple_get(endpoints, 1);
        assert_eq!(
            super::super::reml_std_concurrency_channel_capacity(sender),
            1
        );
        assert!(!super::super::reml_std_concurrency_channel_is_closed(
            receiver
        ));

        let first = reml_box_i64(41);
        let sent =
            super::super::reml_std_concurrency_channel_send(sender, first, std::ptr::null_mut());
        assert!(reml_is_ctor_Ok(sent));
        dec_ref(sent);
        dec_ref(first);

        let second = reml_box_i64(43);
        let full =
            super::super::reml_std_concurrency_channel_send(sender, second, std::ptr::null_mut());
        let send_error = decode_err_payload(full) as *const super::super::RemlRecord;
        assert_eq!((*send_error).field_count, 2);
        assert_async_error_kind(*(*send_error).values, 6);
        assert_eq!(reml_unbox_i64(*(*send_error).values.add(1)), 43);
        dec_ref(full);
        dec_ref(second);

        let received =
            super::super::reml_std_concurrency_channel_receive(receiver, std::ptr::null_mut());
        assert!(reml_is_ctor_Ok(received));
        assert_eq!(reml_unbox_i64(reml_ctor_payload_Ok(received)), 41);
        dec_ref(received);

        let empty = super::super::reml_std_concurrency_channel_try_receive(receiver);
        assert!(reml_is_ctor_Ok(empty));
        assert!(reml_is_ctor_tag(reml_ctor_payload_Ok(empty), 1));
        dec_ref(empty);

        super::super::reml_std_concurrency_channel_close(sender);
        assert!(super::super::reml_std_concurrency_channel_is_closed(
            receiver
        ));
        let closed =
            super::super::reml_std_concurrency_channel_receive(receiver, std::ptr::null_mut());
        assert!(reml_is_ctor_Ok(closed));
        assert!(reml_ctor_payload_Ok(closed).is_null());
        dec_ref(closed);
        dec_ref(endpoints);

        for order in [relaxed, acquire, release, seq_cst] {
            dec_ref(order);
        }
    }
}

pub(super) fn p50_try_channel_and_stream_preserve_the_ownership_graph() {
    unsafe extern "C" {
        fn reml_closure_new(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void;
    }
    unsafe extern "C" fn keep_even(
        _env: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        let value = unsafe { super::super::reml_unbox_i64(*argv) };
        unsafe { super::super::reml_box_bool((value % 2 == 0) as u8) }
    }
    unsafe extern "C" fn times_ten(
        _env: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        let value = unsafe { super::super::reml_unbox_i64(*argv) };
        unsafe { super::super::reml_box_i64(value * 10) }
    }
    unsafe {
        let endpoints = super::super::reml_std_concurrency_channel_bounded(4);
        let sender = reml_tuple_get(endpoints, 0);
        let receiver = reml_tuple_get(endpoints, 1);

        let empty = super::super::reml_std_concurrency_channel_try_receive(receiver);
        assert!(reml_is_ctor_Ok(empty));
        assert!(reml_is_ctor_tag(reml_ctor_payload_Ok(empty), 1));
        dec_ref(empty);

        for value in 1..=3 {
            let boxed = reml_box_i64(value);
            let sent = super::super::reml_std_concurrency_channel_try_send(sender, boxed);
            assert!(reml_is_ctor_Ok(sent));
            dec_ref(sent);
            dec_ref(boxed);
        }
        super::super::reml_std_concurrency_channel_close(sender);

        let stream = super::super::reml_std_concurrency_stream_from_receiver(receiver);
        let predicate = reml_closure_new(std::ptr::null_mut(), keep_even as *mut c_void);
        let filtered = super::super::reml_std_concurrency_stream_filter(stream, predicate);
        let transform = reml_closure_new(std::ptr::null_mut(), times_ten as *mut c_void);
        let mapped = super::super::reml_std_concurrency_stream_map(filtered, transform);
        let preserve = reml_adt_new(0, std::ptr::null_mut());
        let buffered = super::super::reml_std_concurrency_stream_buffer(mapped, 2, preserve);

        for owner in [stream, predicate, filtered, transform, mapped, preserve] {
            dec_ref(owner);
        }
        let collected =
            super::super::reml_std_concurrency_stream_collect(buffered, 8, std::ptr::null_mut());
        assert!(reml_is_ctor_Ok(collected));
        assert_eq!(
            super::super::runtime_collect_ptr_list(reml_ctor_payload_Ok(collected))
                .into_iter()
                .map(|value| reml_unbox_i64(value))
                .collect::<Vec<_>>(),
            vec![20]
        );
        dec_ref(collected);
        dec_ref(buffered);

        let closed = super::super::reml_std_concurrency_channel_try_receive(receiver);
        assert!(reml_is_ctor_Ok(closed));
        assert!(reml_is_ctor_tag(reml_ctor_payload_Ok(closed), 2));
        dec_ref(closed);

        let cancelled_stream = super::super::reml_std_concurrency_stream_from_receiver(receiver);
        super::super::reml_std_concurrency_stream_cancel(cancelled_stream, std::ptr::null_mut());
        let cancelled = super::super::reml_std_concurrency_stream_collect(
            cancelled_stream,
            1,
            std::ptr::null_mut(),
        );
        assert_async_error_kind(decode_err_payload(cancelled), 1);
        dec_ref(cancelled);
        dec_ref(cancelled_stream);
        dec_ref(endpoints);
    }
}

pub(super) fn p50_resource_helpers_and_finite_batch_streams_execute() {
    unsafe {
        let memory_result = super::super::reml_std_concurrency_resource_memory_limit_mebibytes(2);
        let memory = decode_ok_payload(memory_result);
        assert!(super::super::concurrency_resource_abi::memory_limit_from_value(memory).is_some());

        let total = reml_box_i64(8 * 1024 * 1024);
        let resolved =
            super::super::reml_std_concurrency_resource_memory_limit_resolve(memory, total);
        let resolved_record = decode_ok_payload(resolved) as *const super::super::RemlRecord;
        assert_eq!((*resolved_record).field_count, 3);
        assert_eq!(
            reml_unbox_i64(*(*resolved_record).values.add(1)),
            2 * 1024 * 1024
        );
        dec_ref(total);
        dec_ref(resolved);

        let invalid = super::super::reml_std_concurrency_resource_memory_limit_relative(1.5);
        assert!(reml_is_ctor_Err(invalid));
        assert!(reml_is_ctor_tag(decode_err_payload(invalid), 1));
        dec_ref(invalid);

        let limits = super::super::reml_std_concurrency_resource_resource_limit_set_new(
            memory,
            std::ptr::null_mut(),
        );
        assert!(!limits.is_null());
        dec_ref(limits);
        dec_ref(memory_result);

        let mut values = [reml_box_i64(10), reml_box_i64(20), reml_box_i64(30)];
        let array = reml_array_from(values.len() as i64, values.as_mut_ptr());
        for value in values {
            dec_ref(value);
        }
        let stream = super::super::reml_std_concurrency_stream_from_iter(array);
        dec_ref(array);
        assert!(!stream.is_null());

        let first = super::super::reml_std_concurrency_stream_request(stream, 2, 2);
        let first_batch = decode_ok_payload(first);
        let first_snapshot = super::super::concurrency_stream_abi::stream_batch_counts(first_batch)
            .expect("finite stream batch owner");
        assert_eq!(first_snapshot.0, 2);
        assert_eq!(first_snapshot.1, 1);
        assert!(!super::super::reml_std_concurrency_stream_stream_batch_completed(first_batch));
        dec_ref(first);

        let second = super::super::reml_std_concurrency_stream_request(stream, 4, 2);
        let second_batch = decode_ok_payload(second);
        let second_snapshot =
            super::super::concurrency_stream_abi::stream_batch_counts(second_batch)
                .expect("completed finite stream batch owner");
        assert_eq!(second_snapshot.0, 1);
        assert_eq!(second_snapshot.1, 0);
        assert!(super::super::reml_std_concurrency_stream_stream_batch_completed(second_batch));
        dec_ref(second);

        let closed = super::super::reml_std_concurrency_stream_close(stream);
        assert!(reml_is_ctor_Ok(closed));
        dec_ref(closed);
        let closed_again = super::super::reml_std_concurrency_stream_close(stream);
        assert_async_error_kind(decode_err_payload(closed_again), 12);
        dec_ref(closed_again);
        let request_after_close = super::super::reml_std_concurrency_stream_request(stream, 1, 1);
        assert_async_error_kind(decode_err_payload(request_after_close), 12);
        dec_ref(request_after_close);
        dec_ref(stream);
    }
}

pub(super) fn p50_stream_projection_policy_preserves_task_ownership() {
    unsafe extern "C" {
        fn reml_closure_new(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void;
    }
    unsafe extern "C" fn identity_mapper(
        _env: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        let value = unsafe { *argv };
        unsafe { super::super::inc_ref(value) };
        value
    }

    unsafe {
        let mut values = [reml_box_i64(1), reml_box_i64(2), reml_box_i64(3)];
        let array = reml_array_from(values.len() as i64, values.as_mut_ptr());
        for value in values {
            dec_ref(value);
        }
        let stream = super::super::reml_std_concurrency_stream_from_iter(array);
        dec_ref(array);

        let policy = super::super::reml_adt_new(1, std::ptr::null_mut());
        let mut plan_fields = [std::ptr::null_mut(); 4];
        plan_fields[1] = policy;
        let plan = super::super::reml_record_from(4, plan_fields.as_mut_ptr());
        dec_ref(policy);
        let planned = super::super::reml_std_concurrency_stream_with_plan(stream, plan);
        assert_eq!(planned, stream);
        dec_ref(plan);

        let request = super::super::reml_std_concurrency_stream_request(planned, 2, 2);
        let batch = decode_ok_payload(request);
        assert_eq!(
            super::super::reml_std_concurrency_stream_stream_batch_dropped(batch),
            1
        );
        assert_eq!(
            super::super::reml_std_concurrency_stream_stream_batch_pending(batch),
            0
        );
        assert_eq!(
            super::super::reml_std_concurrency_stream_stream_batch_max_buffered(batch),
            2
        );
        let items = super::super::reml_std_concurrency_stream_stream_batch_items(batch);
        let project_items = |list| {
            super::super::runtime_collect_ptr_list(list)
                .into_iter()
                .map(|value| reml_unbox_i64(value))
                .collect::<Vec<_>>()
        };
        assert_eq!(project_items(items), vec![2, 3]);
        dec_ref(request);
        assert_eq!(project_items(items), vec![2, 3]);
        dec_ref(items);
        assert_eq!(
            super::super::reml_std_concurrency_stream_stream_batch_pending(std::ptr::null_mut()),
            -1
        );
        dec_ref(planned);
        dec_ref(stream);

        let one = reml_box_i64(7);
        let future = super::super::p50_future_ready_owner(one);
        dec_ref(one);
        let mapper = reml_closure_new(std::ptr::null_mut(), identity_mapper as *mut c_void);
        let mapped = super::super::reml_std_concurrency_task_future_map(future, mapper);
        assert!(super::super::concurrency_task_abi::future_valid(mapped));
        dec_ref(future);
        dec_ref(mapper);
        let mapped_value = super::super::p50_future_take_ready(mapped).expect("mapped ready value");
        assert_eq!(reml_unbox_i64(mapped_value), 7);
        dec_ref(mapped_value);
        dec_ref(mapped);

        let answer = reml_box_i64(42);
        let task = super::super::p50_task_owner(answer, true);
        dec_ref(answer);
        let joined = super::super::reml_std_concurrency_task_join_task(task);
        assert_eq!(reml_unbox_i64(decode_ok_payload(joined)), 42);
        let joined_again = super::super::reml_std_concurrency_task_join_task(task);
        assert_async_error_kind(decode_err_payload(joined_again), 11);
        dec_ref(joined);
        dec_ref(joined_again);
        dec_ref(task);
    }
}

pub(super) fn p50_stream_next_pipeline_and_sync_guards_execute() {
    static ONCE_CALLS: super::super::AtomicUsize = super::super::AtomicUsize::new(0);
    unsafe extern "C" {
        fn reml_closure_new(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void;
    }
    unsafe extern "C" fn initialize_once(
        _env: *mut c_void,
        argc: i64,
        _argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 0);
        ONCE_CALLS.fetch_add(1, super::super::Ordering::SeqCst);
        unsafe { super::super::reml_box_i64(73) }
    }

    unsafe {
        let source_endpoints = super::super::reml_std_concurrency_channel_bounded(3);
        let source_sender = reml_tuple_get(source_endpoints, 0);
        let source_receiver = reml_tuple_get(source_endpoints, 1);
        for value in [11, 13] {
            let boxed = reml_box_i64(value);
            let sent = super::super::reml_std_concurrency_channel_try_send(source_sender, boxed);
            assert!(reml_is_ctor_Ok(sent));
            dec_ref(sent);
            dec_ref(boxed);
        }
        super::super::reml_std_concurrency_channel_close(source_sender);
        let stream = super::super::reml_std_concurrency_stream_from_receiver(source_receiver);
        let first = super::super::reml_std_concurrency_stream_next(stream, std::ptr::null_mut());
        assert!(reml_is_ctor_Ok(first));
        assert_eq!(reml_unbox_i64(reml_ctor_payload_Ok(first)), 11);
        dec_ref(first);

        let destination = super::super::reml_std_concurrency_channel_bounded(2);
        let destination_sender = reml_tuple_get(destination, 0);
        let destination_receiver = reml_tuple_get(destination, 1);
        let piped = super::super::reml_std_concurrency_stream_pipe(
            stream,
            destination_sender,
            std::ptr::null_mut(),
        );
        assert!(reml_is_ctor_Ok(piped));
        dec_ref(piped);
        let received = super::super::reml_std_concurrency_channel_try_receive(destination_receiver);
        assert!(reml_is_ctor_Ok(received));
        let item = reml_ctor_payload_Ok(received);
        assert!(reml_is_ctor_tag(item, 0));
        assert_eq!(reml_unbox_i64(crate::reml_adt_payload(item)), 13);
        dec_ref(received);
        dec_ref(stream);
        dec_ref(source_endpoints);
        dec_ref(destination);

        let value = reml_box_i64(41);
        let mutex = super::super::reml_std_concurrency_sync_mutex(value);
        dec_ref(value);
        let first_guard = super::super::reml_std_concurrency_sync_lock(mutex, std::ptr::null_mut());
        assert!(reml_is_ctor_Ok(first_guard));
        let contended = super::super::reml_std_concurrency_sync_try_lock(mutex);
        assert!(decode_ok_payload(contended).is_null());
        dec_ref(contended);
        dec_ref(first_guard);
        let reacquired = super::super::reml_std_concurrency_sync_lock(mutex, std::ptr::null_mut());
        assert!(reml_is_ctor_Ok(reacquired));
        dec_ref(reacquired);

        let expired = super::super::p50_deadline_owner(std::time::Duration::ZERO);
        let timed_out = super::super::reml_std_concurrency_sync_lock(mutex, expired);
        assert_async_error_kind(decode_err_payload(timed_out), 2);
        dec_ref(timed_out);
        dec_ref(expired);
        dec_ref(mutex);

        let semaphore = super::super::p50_semaphore_owner(2);
        let permit =
            super::super::reml_std_concurrency_sync_acquire(semaphore, 2, std::ptr::null_mut());
        assert!(reml_is_ctor_Ok(permit));
        let unavailable = super::super::reml_std_concurrency_sync_try_acquire(semaphore, 1);
        assert!(decode_ok_payload(unavailable).is_null());
        dec_ref(unavailable);
        dec_ref(permit);
        let restored =
            super::super::reml_std_concurrency_sync_acquire(semaphore, 2, std::ptr::null_mut());
        assert!(reml_is_ctor_Ok(restored));
        dec_ref(restored);
        dec_ref(semaphore);

        let rw_value = reml_box_i64(59);
        let rw_lock = super::super::p50_rw_lock_owner(rw_value);
        dec_ref(rw_value);
        let read1 = super::super::reml_std_concurrency_sync_read(rw_lock, std::ptr::null_mut());
        let read2 = super::super::reml_std_concurrency_sync_read(rw_lock, std::ptr::null_mut());
        assert!(reml_is_ctor_Ok(read1));
        assert!(reml_is_ctor_Ok(read2));
        dec_ref(read1);
        dec_ref(read2);
        dec_ref(rw_lock);

        let barrier = super::super::reml_std_concurrency_sync_barrier(2);
        assert!(!barrier.is_null());
        assert!(super::super::reml_std_concurrency_sync_barrier(0).is_null());
        dec_ref(barrier);

        ONCE_CALLS.store(0, super::super::Ordering::SeqCst);
        let init = reml_closure_new(std::ptr::null_mut(), initialize_once as *mut c_void);
        let once = super::super::reml_std_concurrency_sync_once(init);
        assert!(!once.is_null());
        assert_eq!(ONCE_CALLS.load(super::super::Ordering::SeqCst), 1);
        dec_ref(once);
        dec_ref(init);
    }
}

pub(super) fn p50_sync_producers_and_task_controls_execute() {
    unsafe extern "C" {
        fn reml_closure_new(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void;
    }
    unsafe extern "C" fn deadline_body(
        _env: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
    ) -> *mut c_void {
        assert_eq!(argc, 1);
        let cancellation = unsafe { *argv };
        assert!(!super::super::p50_cancellation_requested(cancellation));
        let value = unsafe { super::super::reml_box_i64(101) };
        unsafe { super::super::reml_result_ok_payload(value) }
    }

    unsafe {
        let value = reml_box_i64(79);
        let lock = super::super::reml_std_concurrency_sync_rw_lock(value);
        dec_ref(value);
        let write = super::super::reml_std_concurrency_sync_write(lock, std::ptr::null_mut());
        assert!(reml_is_ctor_Ok(write));
        let blocked_read = super::super::reml_std_concurrency_sync_try_read(lock);
        assert!(decode_ok_payload(blocked_read).is_null());
        dec_ref(blocked_read);
        dec_ref(write);
        let read = super::super::reml_std_concurrency_sync_read(lock, std::ptr::null_mut());
        assert!(reml_is_ctor_Ok(read));
        dec_ref(read);
        dec_ref(lock);

        let semaphore_result = super::super::reml_std_concurrency_sync_semaphore(2);
        let semaphore = decode_ok_payload(semaphore_result);
        super::super::inc_ref(semaphore);
        dec_ref(semaphore_result);
        let permit =
            super::super::reml_std_concurrency_sync_acquire(semaphore, 2, std::ptr::null_mut());
        assert!(reml_is_ctor_Ok(permit));
        dec_ref(permit);
        dec_ref(semaphore);
        let invalid_semaphore = super::super::reml_std_concurrency_sync_semaphore(-1);
        assert_async_error_kind(decode_err_payload(invalid_semaphore), 4);
        dec_ref(invalid_semaphore);

        let barrier = super::super::reml_std_concurrency_sync_barrier(2);
        let first = super::super::reml_std_concurrency_sync_wait(barrier, std::ptr::null_mut());
        let second = super::super::reml_std_concurrency_sync_wait(barrier, std::ptr::null_mut());
        assert_eq!(reml_unbox_i64(decode_ok_payload(first)), 0);
        assert_eq!(reml_unbox_i64(decode_ok_payload(second)), 1);
        dec_ref(first);
        dec_ref(second);
        dec_ref(barrier);

        let scope = super::super::p50_task_scope_owner();
        let cancellation = super::super::reml_std_concurrency_task_cancellation(scope);
        assert!(!cancellation.is_null());
        let task_value = reml_box_i64(91);
        let task = super::super::p50_task_owner(task_value, true);
        dec_ref(task_value);
        let tasks = super::super::List_u002Epush_back(super::super::List_u002Eempty(), task);
        let winner = super::super::reml_std_concurrency_task_race(tasks, cancellation);
        assert_eq!(reml_unbox_i64(decode_ok_payload(winner)), 91);
        dec_ref(winner);
        let joined_task = super::super::reml_std_concurrency_task_race(tasks, cancellation);
        assert_async_error_kind(decode_err_payload(joined_task), 11);
        dec_ref(joined_task);

        let pending = super::super::p50_task_owner(std::ptr::null_mut(), false);
        let pending_list =
            super::super::List_u002Epush_back(super::super::List_u002Eempty(), pending);
        let immediate = super::super::reml_std_concurrency_task_try_race(pending_list);
        assert!(decode_ok_payload(immediate).is_null());
        dec_ref(immediate);
        super::super::reml_std_concurrency_task_cancel(pending, std::ptr::null_mut());
        let cancelled_task =
            super::super::reml_std_concurrency_task_race(pending_list, cancellation);
        assert_async_error_kind(decode_err_payload(cancelled_task), 1);
        dec_ref(cancelled_task);
        dec_ref(pending_list);
        dec_ref(pending);

        let ready_value = reml_box_i64(42);
        let ready = super::super::p50_task_owner(ready_value, true);
        dec_ref(ready_value);
        let ready_list = super::super::List_u002Epush_back(super::super::List_u002Eempty(), ready);
        let immediate = super::super::reml_std_concurrency_task_try_race(ready_list);
        assert_eq!(reml_unbox_i64(decode_ok_payload(immediate)), 42);
        dec_ref(immediate);
        dec_ref(ready_list);
        dec_ref(ready);

        let first_failed = super::super::p50_task_owner(std::ptr::null_mut(), false);
        let second_failed = super::super::p50_task_owner(std::ptr::null_mut(), false);
        let mut failed_list =
            super::super::List_u002Epush_back(super::super::List_u002Eempty(), first_failed);
        let both = super::super::List_u002Epush_back(failed_list, second_failed);
        dec_ref(failed_list);
        failed_list = super::super::List_u002Epush_back(both, first_failed);
        dec_ref(both);
        for candidate in [first_failed, second_failed] {
            super::super::reml_std_concurrency_task_cancel(candidate, std::ptr::null_mut());
            dec_ref(candidate);
        }
        let result =
            super::super::reml_std_concurrency_task_first_success(failed_list, cancellation);
        let error = decode_err_payload(result);
        assert_async_error_kind(error, 0);
        let fields = crate::native_value_access::p50_errors_record_fields(error, 5).unwrap();
        let causes = crate::collections_list_abi::runtime_collect_ptr_list(fields[3]);
        assert_eq!(causes.len(), 2);
        for cause in causes {
            assert_async_error_kind(cause, 1);
        }
        dec_ref(result);
        dec_ref(failed_list);

        let victor_value = reml_box_i64(42);
        let victor = super::super::p50_task_owner(victor_value, true);
        dec_ref(victor_value);
        let loser = super::super::p50_task_owner(std::ptr::null_mut(), false);
        let one = super::super::List_u002Epush_back(super::super::List_u002Eempty(), victor);
        let candidates = super::super::List_u002Epush_back(one, loser);
        dec_ref(one);
        let timeout = reml_box_i64(0);
        let outcome = super::super::reml_std_concurrency_task_race_cancel_remaining(
            candidates,
            cancellation,
            timeout,
        );
        assert_eq!(reml_unbox_i64(decode_ok_payload(outcome)), 42);
        let joined = super::super::reml_std_concurrency_task_join_task(loser);
        assert_async_error_kind(decode_err_payload(joined), 11);
        for value in [outcome, joined, timeout, candidates, victor, loser] {
            dec_ref(value);
        }

        let deadline = super::super::p50_deadline_owner(std::time::Duration::from_secs(1));
        let body = reml_closure_new(std::ptr::null_mut(), deadline_body as *mut c_void);
        let completed = super::super::reml_std_concurrency_task_with_deadline(deadline, body);
        assert!(reml_is_ctor_Ok(completed));
        assert_eq!(reml_unbox_i64(decode_ok_payload(completed)), 101);
        dec_ref(completed);
        dec_ref(body);
        dec_ref(deadline);
        dec_ref(tasks);
        dec_ref(task);
        dec_ref(cancellation);
        dec_ref(scope);

        super::super::reml_std_concurrency_task_yield_now();
    }
}

pub(super) fn p50_resource_values_validate_ranges_and_retain_nested_owners() {
    unsafe {
        let cores = super::super::reml_std_concurrency_resource_cpu_quota_cores(2);
        let quota = decode_ok_payload(cores);
        super::super::inc_ref(quota);
        dec_ref(cores);
        assert!(super::super::concurrency_resource_abi::cpu_quota_valid(
            quota
        ));

        let normalized =
            super::super::reml_std_concurrency_resource_cpu_quota_normalize(quota, 8, 4);
        let sample = decode_ok_payload(normalized);
        assert_eq!(super::super::net_field_ptr(sample, 0), quota);
        assert_eq!(reml_unbox_i64(super::super::net_field_ptr(sample, 1)), 1);
        assert!(
            (reml_unbox_float(super::super::net_field_ptr(sample, 2)) - 0.25).abs() < f64::EPSILON
        );
        dec_ref(normalized);

        let fraction = super::super::reml_std_concurrency_resource_cpu_quota_fraction(0.5);
        assert!(reml_is_ctor_Ok(fraction));
        dec_ref(fraction);
        let milli = super::super::reml_std_concurrency_resource_cpu_quota_milli_cores(500);
        assert!(reml_is_ctor_Ok(milli));
        dec_ref(milli);
        let hard = super::super::reml_std_concurrency_resource_memory_limit_hard(1024);
        assert!(reml_is_ctor_Ok(hard));
        dec_ref(hard);

        for error in [
            super::super::reml_std_concurrency_resource_cpu_quota_cores(0),
            super::super::reml_std_concurrency_resource_cpu_quota_fraction(f64::NAN),
            super::super::reml_std_concurrency_resource_cpu_quota_milli_cores(-1),
            super::super::reml_std_concurrency_resource_cpu_quota_normalize(quota, 0, 4),
            super::super::reml_std_concurrency_resource_memory_limit_hard(0),
        ] {
            assert!(reml_is_ctor_tag(error, RESULT_TAG_ERR));
            dec_ref(error);
        }
        dec_ref(quota);
    }
}

pub(super) fn std_concurrency_stream_bridge_fails_closed_until_state_owner_is_connected() {
    let list = super::super::reml_runtime_list_range(0, 3);
    assert!(!list.is_null(), "List.range should produce a handle");

    let stream = super::super::reml_runtime_std_concurrency_stream_from_iter(list);
    assert!(
        stream.is_null(),
        "native from_iter must not claim support by preserving the source handle"
    );

    let memory = super::super::reml_runtime_resource_memory_limit_mebibytes(128);
    let cpu = super::super::reml_runtime_resource_cpu_quota_cores(1);
    assert!(!memory.is_null(), "memory limit handle should be boxed");
    assert!(!cpu.is_null(), "cpu quota handle should be boxed");

    let limits = super::super::reml_runtime_resource_limit_set_new(memory, cpu);
    assert!(
        !limits.is_null(),
        "ResourceLimitSet.new should produce a handle"
    );
    let plan = {
        let mut fields = [std::ptr::null_mut(); 4];
        unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) }
    };
    let planned = super::super::reml_runtime_std_concurrency_stream_with_plan(stream, plan);
    assert!(planned.is_null(), "native with_plan must fail closed");

    let bounded =
        super::super::reml_runtime_std_concurrency_stream_with_resource_limits(planned, limits);
    assert!(
        bounded.is_null(),
        "native with_resource_limits must fail closed"
    );
}

pub(super) fn std_concurrency_future_ffi_fails_closed_instead_of_dropping_mapper() {
    let duration = unsafe { reml_box_i64(1) };
    let sleep = super::super::reml_runtime_task_sleep_async(duration);
    assert!(
        sleep.is_null(),
        "unconnected native sleep Future must be null"
    );
    let source = unsafe { reml_box_i64(7) };
    let mapper = unsafe { reml_box_i64(9) };
    let mapped = super::super::reml_runtime_task_future_map(source, mapper);
    assert!(
        mapped.is_null(),
        "native Future.map must not return source while dropping mapper"
    );
}
