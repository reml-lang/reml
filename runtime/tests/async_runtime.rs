use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use reml_runtime::dsl::actor::{
    ActorDefinition, ActorError, ActorErrorKind, ActorResult, MailboxBridge,
};
use reml_runtime::runtime::async_bridge::ActorSystem;
use reml_runtime::runtime::std_concurrency_runtime::{
    block_on, in_memory_actor_system, join, link, monitor, retry, send, sleep_async, spawn,
    spawn_actor, timeout, timeout_cancelable, with_task_scope, with_task_scope_options,
    AsyncErrorKind, AsyncErrorLink, AsyncErrorOrigin, AsyncStream, BackoffStrategy,
    BackpressurePolicy, CpuQuota, ErrorPropagationPolicy, Future, ManagedScheduler, MemoryLimit,
    ResourceLimitError, ResourceLimitSet, RestartStrategy, RetryPolicy, SchedulerHandle,
    SchedulingPolicy, StreamBackpressurePolicy, TaskScopeOptions,
};

#[test]
fn runtime_exposes_all_fifteen_canonical_async_error_kinds() {
    let kinds = [
        AsyncErrorKind::TaskFailure,
        AsyncErrorKind::Cancelled,
        AsyncErrorKind::Timeout,
        AsyncErrorKind::RuntimeUnavailable,
        AsyncErrorKind::InvalidConfiguration,
        AsyncErrorKind::CodecFailure,
        AsyncErrorKind::Backpressure,
        AsyncErrorKind::ChannelEmpty,
        AsyncErrorKind::ChannelClosed,
        AsyncErrorKind::InvalidChannelState,
        AsyncErrorKind::ActorStopped,
        AsyncErrorKind::InvalidTaskState,
        AsyncErrorKind::InvalidStreamState,
        AsyncErrorKind::ResourceLimitExceeded,
        AsyncErrorKind::CleanupIncomplete,
    ];
    assert_eq!(kinds.len(), 15);
    assert_eq!(
        kinds.map(|kind| kind as u32),
        core::array::from_fn(|i| i as u32)
    );
}

#[test]
fn runtime_payload_sum_tags_follow_contract_order() {
    assert_eq!(AsyncErrorOrigin::Task.tag(), 0);
    assert_eq!(AsyncErrorOrigin::Capability("clock".into()).tag(), 5);
    assert_eq!(AsyncErrorOrigin::External("host".into()).tag(), 8);
    assert_eq!(BackpressurePolicy::Drop.tag(), 0);
    assert_eq!(BackpressurePolicy::DropOldest.tag(), 1);
    assert_eq!(BackpressurePolicy::Block.tag(), 2);
    assert_eq!(BackoffStrategy::Linear(Duration::ZERO).tag(), 0);
    assert_eq!(
        BackoffStrategy::Exponential {
            base: Duration::ZERO,
            max: Duration::ZERO,
        }
        .tag(),
        1
    );
    assert_eq!(ErrorPropagationPolicy::FailFast.tag(), 0);
    assert_eq!(ErrorPropagationPolicy::Isolate(None).tag(), 1);
    assert_eq!(
        ErrorPropagationPolicy::Retry(RetryPolicy::new(1, Duration::ZERO)).tag(),
        2
    );
}

#[test]
fn spawn_join_and_timeout_are_reachable() {
    let task = spawn(|| 21_i64);
    let value = join(task).expect("join should succeed");
    assert_eq!(value, 21);

    let timeout_value = timeout(Duration::from_millis(50), || 7_i64).expect("timeout should pass");
    assert_eq!(timeout_value, 7);
}

#[test]
fn block_on_and_sleep_async_are_reachable() {
    let value = block_on(|| 5_i64).expect("block_on should succeed");
    assert_eq!(value, 5);
    sleep_async(Duration::from_millis(1)).expect("sleep_async should succeed");
}

#[test]
fn bounded_stream_exposes_demand_capacity_drops_and_closure() {
    let mut stream = AsyncStream::from_iter(1..=5, StreamBackpressurePolicy::DropOldest);
    let paused = stream
        .request(0, 2)
        .expect("zero demand is an observable pause");
    assert!(paused.items().is_empty());
    assert_eq!(paused.dropped(), 3);
    assert_eq!(paused.pending(), 2);
    assert_eq!(paused.max_buffered(), 2);

    let batch = stream.request(2, 2).expect("remaining demand should drain");
    assert_eq!(batch.items(), &[4, 5]);
    assert!(batch.completed());
    assert_eq!(batch.max_buffered(), 2);

    stream.close().expect("first close should succeed");
    let error = stream.request(1, 2).expect_err("closed stream must fail");
    assert_eq!(error.kind, AsyncErrorKind::InvalidStreamState);
}

#[test]
fn bounded_stream_handles_zero_capacity_and_preserves_block_order() {
    let mut stream = AsyncStream::from_iter([1, 2, 3], StreamBackpressurePolicy::Block);
    let error = stream.request(1, 0).expect_err("zero capacity must fail");
    assert_eq!(error.kind, AsyncErrorKind::Backpressure);

    let first = stream.request(1, 2).expect("first batch");
    let second = stream.request(2, 2).expect("second batch");
    assert_eq!(first.items(), &[1]);
    assert_eq!(second.items(), &[2, 3]);
    assert_eq!(second.dropped(), 0);
    assert!(second.completed());
}

#[test]
fn public_drop_policy_maps_to_internal_drop_newest() {
    let mut stream = AsyncStream::from_public_iter([1, 2, 3], BackpressurePolicy::Drop);
    let batch = stream.request(2, 2).expect("public Drop policy");
    assert_eq!(batch.items(), &[1, 2]);
    assert_eq!(batch.dropped(), 1);
    assert!(batch.completed());
}

#[test]
fn normalized_cpu_quota_retains_the_declared_owner_after_parent_drop() {
    let quota = CpuQuota::milli_cores(1500).expect("typed quota");
    let normalized = quota.normalize(4, 8).expect("normalize quota");
    assert_eq!(normalized.scheduler_slots, 3);
    assert_eq!(normalized.share, 0.375);

    let declaration = normalized.declaration.clone();
    drop(normalized);
    let again = declaration.normalize(4, 8).expect("retained declaration");
    assert_eq!(again.scheduler_slots, 3);

    assert_eq!(
        CpuQuota::fraction(0.01).expect_err("fraction lower bound"),
        ResourceLimitError::PercentageOutOfRange {
            min: 0.05,
            max: 1.0,
        }
    );
    assert_eq!(
        CpuQuota::cores(5)
            .expect("fixed quota")
            .normalize(4, 8)
            .expect_err("physical overflow"),
        ResourceLimitError::SchedulingOverflow {
            requested: 5,
            available: 4,
        }
    );
}

#[test]
fn memory_limit_normalizes_four_variants_into_typed_snapshots() {
    let gib = std::num::NonZeroU64::new(1024 * 1024 * 1024).expect("1 GiB");
    let physical = std::num::NonZeroU64::new(8 * gib.get()).expect("8 GiB");

    let hard = MemoryLimit::hard(gib);
    assert_eq!(
        hard.resolve(Some(physical)).expect("hard").hard_bytes,
        gib.get()
    );

    let relative = MemoryLimit::relative(0.25).expect("relative");
    assert_eq!(
        relative
            .resolve(Some(physical))
            .expect("relative snapshot")
            .hard_bytes,
        2 * gib.get()
    );
    assert_eq!(
        relative.resolve(None).expect_err("missing baseline"),
        ResourceLimitError::MissingBaseline
    );

    let soft = MemoryLimit::soft(gib, None);
    let snapshot = soft.resolve(Some(physical)).expect("soft snapshot");
    assert_eq!(snapshot.hard_bytes, physical.get());
    assert_eq!(snapshot.soft_bytes, Some(gib.get()));

    assert_eq!(
        MemoryLimit::hard(physical)
            .resolve(std::num::NonZeroU64::new(gib.get()))
            .expect_err("physical overflow"),
        ResourceLimitError::ExceedsPhysicalMemory {
            requested: physical.get(),
            available: gib.get(),
        }
    );
}

#[test]
fn resource_limit_error_tags_follow_contract_order() {
    let errors = [
        ResourceLimitError::ZeroOrNegative,
        ResourceLimitError::PercentageOutOfRange {
            min: 0.01,
            max: 1.0,
        },
        ResourceLimitError::MissingBaseline,
        ResourceLimitError::ExceedsPhysicalMemory {
            requested: 2,
            available: 1,
        },
        ResourceLimitError::SchedulingOverflow {
            requested: 2,
            available: 1,
        },
    ];
    assert_eq!(errors.map(|error| error.tag()), [0, 1, 2, 3, 4]);
}

#[test]
fn resource_limit_set_and_future_retain_nested_owners() {
    let memory = MemoryLimit::mebibytes(std::num::NonZeroU64::new(128).expect("128 MiB"))
        .expect("typed memory");
    let cpu = CpuQuota::cores(2).expect("typed cpu");
    let limits = ResourceLimitSet::new(Some(memory.clone()), Some(cpu.clone()));
    drop(memory);
    drop(cpu);
    assert!(limits.annotations.is_empty());
    assert!(limits
        .memory
        .as_ref()
        .expect("retained memory")
        .resolve(std::num::NonZeroU64::new(1024 * 1024 * 1024))
        .is_ok());

    let future = Future::ready(String::from("ready"));
    let retained = future.clone();
    assert_eq!(future.owner_count(), 2);
    drop(future);
    assert_eq!(retained.owner_count(), 1);
    assert_eq!(retained.take_ready().as_deref(), Some("ready"));
    assert_eq!(retained.take_ready(), None);
}

#[test]
fn managed_scheduler_bounds_admission_and_joins_on_shutdown() {
    let scheduler = ManagedScheduler::new(1, 1).expect("scheduler config");
    let entered = Arc::new(std::sync::Barrier::new(2));
    let release = Arc::new(std::sync::Barrier::new(2));
    let order = Arc::new(std::sync::Mutex::new(Vec::new()));

    scheduler
        .submit({
            let entered = Arc::clone(&entered);
            let release = Arc::clone(&release);
            let order = Arc::clone(&order);
            move || {
                entered.wait();
                release.wait();
                order.lock().expect("order lock").push(1);
            }
        })
        .expect("first running job");
    entered.wait();
    scheduler
        .submit({
            let order = Arc::clone(&order);
            move || order.lock().expect("order lock").push(2)
        })
        .expect("one queued job");
    let error = scheduler
        .submit(|| {})
        .expect_err("third job must exceed queue capacity");
    assert_eq!(error.kind, AsyncErrorKind::Backpressure);
    assert_eq!(scheduler.pending_count(), 2);

    release.wait();
    scheduler.shutdown();
    assert_eq!(scheduler.pending_count(), 0);
    assert_eq!(*order.lock().expect("order lock"), vec![1, 2]);
    let error = scheduler
        .submit(|| {})
        .expect_err("shutdown scheduler must reject admission");
    assert_eq!(error.kind, AsyncErrorKind::InvalidTaskState);
}

#[test]
fn scheduler_handles_share_registry_identity_and_preserve_tags() {
    let handle = SchedulerHandle::register(1, 1).expect("registered scheduler");
    let retained = handle.clone();
    assert!(handle.is_live());
    assert_eq!(SchedulingPolicy::Auto.tag(), 0);
    assert_eq!(SchedulingPolicy::Explicit(handle).tag(), 1);

    let completed = Arc::new(AtomicBool::new(false));
    retained
        .submit({
            let completed = Arc::clone(&completed);
            move || completed.store(true, Ordering::Release)
        })
        .expect("registered handle admission");
    retained.shutdown().expect("registered handle shutdown");
    assert!(completed.load(Ordering::Acquire));
}

#[test]
fn restart_strategy_preserves_values_and_enforces_invariants() {
    let strategy = RestartStrategy::permanent(3, Duration::from_secs(5)).expect("valid policy");
    assert_eq!(strategy.max_restarts(), 3);
    assert_eq!(strategy.within(), Duration::from_secs(5));

    for result in [
        RestartStrategy::permanent(-1, Duration::from_secs(1)),
        RestartStrategy::permanent(1, Duration::ZERO),
    ] {
        let error = result.expect_err("invalid policy must fail closed");
        assert_eq!(error.kind, AsyncErrorKind::InvalidConfiguration);
    }
}

#[test]
fn stream_batch_owns_nested_items_after_source_drop() {
    let mut stream = AsyncStream::from_iter(
        [String::from("a"), String::from("b")],
        StreamBackpressurePolicy::Block,
    );
    let batch = stream.request(2, 2).expect("owned snapshot");
    drop(stream);
    assert_eq!(batch.items(), &[String::from("a"), String::from("b")]);
    assert_eq!(batch.pending(), 0);
    assert!(batch.completed());
}

#[test]
fn joining_after_scope_cleanup_returns_a_one_shot_violation() {
    let task = with_task_scope(|scope| Ok(scope.spawn(|| 42_i64))).expect("scope result");
    let error = join(task).expect_err("scope cleanup already consumed child task");
    assert_eq!(error.kind, AsyncErrorKind::InvalidTaskState);
}

#[test]
fn task_scope_rejects_using_a_borrow_after_the_callback_returns() {
    let escaped = with_task_scope(|scope| Ok(scope.clone())).expect("scope callback");
    let error = escaped
        .join_all()
        .expect_err("escaped scope must no longer be active");
    assert_eq!(error.kind, AsyncErrorKind::InvalidTaskState);
}

#[test]
fn with_task_scope_is_reachable() {
    let value = with_task_scope(|scope| {
        let task = scope.spawn(|| 10_i64);
        let joined = join(task)?;
        scope.join_all()?;
        Ok(joined + 1)
    })
    .expect("task scope should succeed");
    assert_eq!(value, 11);
}

#[test]
fn task_scope_timeout_notifies_children_and_leaves_none_running() {
    let stopped = Arc::new(AtomicBool::new(false));
    let result = with_task_scope_options(
        TaskScopeOptions {
            join_timeout: Some(Duration::from_millis(5)),
            cancel_on_timeout: true,
            origin: Some("tests.task_scope.timeout".into()),
        },
        {
            let stopped = Arc::clone(&stopped);
            move |scope| {
                scope.spawn_cancelable(move |token| {
                    while !token.is_cancelled() {
                        std::thread::yield_now();
                    }
                    assert_eq!(token.reason().as_deref(), Some("task scope join timeout"));
                    stopped.store(true, Ordering::Release);
                });
                Ok(())
            }
        },
    );
    let error = result.expect_err("pending child must cause scope timeout");
    assert_eq!(error.kind, AsyncErrorKind::Timeout);
    assert!(stopped.load(Ordering::Acquire));
}

#[test]
fn task_scope_cancels_and_joins_children_after_body_panics() {
    let stopped = Arc::new(AtomicBool::new(false));
    let result = std::panic::catch_unwind({
        let stopped = Arc::clone(&stopped);
        move || {
            let _ = with_task_scope::<(), _>(|scope| {
                scope.spawn_cancelable(move |token| {
                    while !token.is_cancelled() {
                        std::thread::yield_now();
                    }
                    stopped.store(true, Ordering::Release);
                });
                panic!("body panic")
            });
        }
    });
    assert!(result.is_err(), "body panic must propagate");
    assert!(
        stopped.load(Ordering::Acquire),
        "child must be joined first"
    );
}

#[test]
fn actor_minimum_api_is_reachable() {
    let system = in_memory_actor_system::<String>();
    let definition = ActorDefinition::new(
        "echo",
        Arc::new(|_message: String| -> ActorResult<()> { Ok(()) }),
    );
    let actor = spawn_actor(&system, definition).expect("spawn_actor should succeed");
    send(&actor, "ping".to_string()).expect("send should succeed");
    let link_error = link(&actor, &actor).expect_err("unconnected link must fail closed");
    assert_eq!(link_error.kind, AsyncErrorKind::RuntimeUnavailable);
    let monitor_error = monitor(&actor).expect_err("unconnected monitor must fail closed");
    assert_eq!(monitor_error.kind, AsyncErrorKind::RuntimeUnavailable);
}

#[test]
fn full_actor_mailbox_rejects_messages_without_blocking() {
    let system = ActorSystem::in_memory_with_capacity(1);
    let definition = ActorDefinition::new(
        "bounded",
        Arc::new(|_message: String| -> ActorResult<()> { Ok(()) }),
    );
    let mailbox = system.spawn(definition, None).unwrap();
    mailbox.send("first".to_string()).unwrap();
    let error = mailbox
        .send("overflow".to_string())
        .expect_err("full mailbox must fail closed");
    assert_eq!(error.kind, ActorErrorKind::MailboxUnavailable);
    assert!(error.message.contains("capacity"));
    assert_eq!(mailbox.receive().unwrap(), "first");
}

#[test]
fn actor_receive_serializes_waiters_without_holding_the_core_mutex() {
    let system = ActorSystem::in_memory_with_capacity(2);
    let definition = ActorDefinition::new(
        "concurrent-receive",
        Arc::new(|_message: usize| -> ActorResult<()> { Ok(()) }),
    );
    let mailbox = system.spawn(definition, None).unwrap();
    let first = mailbox.clone();
    let second = mailbox.clone();
    let barrier = Arc::new(std::sync::Barrier::new(3));
    let first_barrier = Arc::clone(&barrier);
    let first_waiter = std::thread::spawn(move || {
        first_barrier.wait();
        first.receive().unwrap()
    });
    let second_barrier = Arc::clone(&barrier);
    let second_waiter = std::thread::spawn(move || {
        second_barrier.wait();
        second.receive().unwrap()
    });
    barrier.wait();
    mailbox.send(10).unwrap();
    mailbox.send(20).unwrap();
    let mut received = vec![first_waiter.join().unwrap(), second_waiter.join().unwrap()];
    received.sort();
    assert_eq!(received, vec![10, 20]);
}

#[test]
fn timeout_reports_metadata_on_expiry() {
    let finished = Arc::new(AtomicBool::new(false));
    let started = Instant::now();
    let err = timeout(Duration::from_millis(5), {
        let finished = Arc::clone(&finished);
        move || {
            std::thread::sleep(Duration::from_millis(20));
            finished.store(true, Ordering::Release);
            0_i64
        }
    })
    .expect_err("timeout should fail");
    assert_eq!(err.kind, AsyncErrorKind::Timeout);
    assert_eq!(err.metadata["async.timeout.origin"], "user_deadline");
    assert_eq!(err.metadata["async.timeout.limit"], 5);
    assert!(err.metadata["async.timeout.waited"].as_u64().unwrap() >= 5);
    assert!(started.elapsed() >= Duration::from_millis(20));
    assert!(
        finished.load(Ordering::Acquire),
        "worker must not remain detached"
    );
}

#[test]
fn cancelable_timeout_terminates_when_the_token_is_cancelled() {
    let stopped = Arc::new(AtomicBool::new(false));
    let error = timeout_cancelable(Duration::from_millis(5), {
        let stopped = Arc::clone(&stopped);
        move |token| {
            while !token.is_cancelled() {
                std::thread::yield_now();
            }
            stopped.store(true, Ordering::Release);
        }
    })
    .expect_err("deadline must cancel work");
    assert_eq!(error.kind, AsyncErrorKind::Timeout);
    assert!(stopped.load(Ordering::Acquire));
}

#[test]
fn send_maps_mailbox_unavailable_to_runtime_unavailable() {
    let spawner = Arc::new(
        |_def: ActorDefinition<String>, _supervision| -> ActorResult<MailboxBridge<String>> {
            let send_fn = Arc::new(|_msg: String| -> ActorResult<()> {
                Err(ActorError::new(
                    ActorErrorKind::MailboxUnavailable,
                    "mailbox unavailable",
                ))
            });
            let recv_fn = Arc::new(|| -> ActorResult<String> {
                Err(ActorError::new(
                    ActorErrorKind::MailboxUnavailable,
                    "mailbox unavailable",
                ))
            });
            Ok(MailboxBridge::new(send_fn, recv_fn))
        },
    );
    let system = ActorSystem::new(spawner);
    let definition = ActorDefinition::new(
        "unavailable",
        Arc::new(|_message: String| -> ActorResult<()> { Ok(()) }),
    );
    let actor = spawn_actor(&system, definition).expect("spawn_actor should succeed");
    let err = send(&actor, "ping".to_string()).expect_err("send should fail");
    assert_eq!(err.kind, AsyncErrorKind::RuntimeUnavailable);
    assert_eq!(err.metadata["async.origin"], "scheduler");
}

#[test]
fn spawn_join_timeout_retry_minimum_integration_is_reachable() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let result = retry(RetryPolicy::new(3, Duration::from_millis(1)), {
        let attempts = attempts.clone();
        move || {
            let current = attempts.fetch_add(1, Ordering::SeqCst) + 1;
            let task = spawn(|| 21_i64);
            let joined = join(task)?;
            timeout(Duration::from_millis(5), move || {
                if current == 1 {
                    std::thread::sleep(Duration::from_millis(20));
                }
                joined * 2
            })
        }
    })
    .expect("retry should recover after timeout");

    assert_eq!(result, 42);
    assert_eq!(
        attempts.load(Ordering::SeqCst),
        2,
        "first timeout then second success"
    );
}

#[test]
fn retry_exhausted_timeout_returns_timeout_error() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let err = retry(RetryPolicy::new(2, Duration::from_millis(1)), {
        let attempts = attempts.clone();
        move || {
            attempts.fetch_add(1, Ordering::SeqCst);
            timeout(Duration::from_millis(5), || {
                std::thread::sleep(Duration::from_millis(20));
                1_i64
            })
        }
    })
    .expect_err("retry should fail after timeout exhaustion");

    assert_eq!(err.kind, AsyncErrorKind::Timeout);
    assert_eq!(err.metadata["async.timeout.limit"], 5);
    assert_eq!(err.metadata["async.timeout.origin"], "user_deadline");
    assert!(err.metadata["async.timeout.waited"].as_u64().unwrap() >= 5);
    assert_eq!(attempts.load(Ordering::SeqCst), 2, "retry should exhaust");
}

#[test]
fn retry_stops_and_preserves_the_first_error_when_predicate_returns_false() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let policy = RetryPolicy::with_predicate(
        3,
        BackoffStrategy::Exponential {
            base: Duration::ZERO,
            max: Duration::ZERO,
        },
        |_| false,
    );
    let err = retry(policy, {
        let attempts = Arc::clone(&attempts);
        move || {
            attempts.fetch_add(1, Ordering::SeqCst);
            timeout(Duration::from_millis(1), || {
                std::thread::sleep(Duration::from_millis(3));
            })
        }
    })
    .expect_err("predicate must reject retry");
    assert_eq!(err.kind, AsyncErrorKind::Timeout);
    assert_eq!(attempts.load(Ordering::SeqCst), 1);
}

#[test]
fn async_error_cause_can_outlive_its_parent_error() {
    // Windows の待機は約 15.6ms 刻みのため、期限と処理時間の差を十分に取る。
    let mut error = timeout(Duration::from_millis(1), || {
        std::thread::sleep(Duration::from_millis(100));
    })
    .expect_err("timeout");
    error.cause.push(AsyncErrorLink {
        kind: AsyncErrorKind::TaskFailure,
        message: "child failed".into(),
        origin: AsyncErrorOrigin::Task,
        span: None,
        metadata: serde_json::Map::new(),
    });
    let retained = error.cause[0].clone();
    drop(error);
    assert_eq!(retained.message, "child failed");
    assert_eq!(retained.origin, AsyncErrorOrigin::Task);
}

#[test]
fn retry_rejects_zero_attempt_policy() {
    let err = retry(RetryPolicy::new(0, Duration::from_millis(0)), || {
        Ok::<_, _>(1_i64)
    })
    .expect_err("zero-attempt retry policy must fail");
    assert_eq!(err.kind, AsyncErrorKind::InvalidConfiguration);
    assert_eq!(err.metadata["async.origin"], "config");
}
