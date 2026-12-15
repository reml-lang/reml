use reml_parse_plan::stream::{
    StreamV2Config, StreamV2Outcome, StreamV2Session, STREAM_V2_WINDOW_OVERHEAD_BYTES,
};
use reml_parse_plan::{
    ExecutionLimits, NodeId, ParserPlan, PlanNode, PlanStatus, RejectCallbacks, VerifyLimits,
    PLAN_FORMAT_VERSION,
};
use std::collections::BTreeMap;
use std::time::Instant;

const RECORD_BYTES: usize = 4096;
const WINDOW_BYTES: usize = 8 * 1024 * 1024;
const MAX_CHUNK_BYTES: usize = 64 * 1024;

fn plan(input_kind: &str) -> ParserPlan {
    let item = match input_kind {
        "text" => PlanNode::Literal {
            text: "x".repeat(RECORD_BYTES),
        },
        "bytes" => PlanNode::TakeBytes {
            length: RECORD_BYTES as u32,
        },
        _ => panic!("input kind must be text or bytes"),
    };
    ParserPlan {
        version: PLAN_FORMAT_VERSION,
        root: NodeId(3),
        nodes: vec![
            item,
            PlanNode::Repeat {
                child: NodeId(0),
                min: 0,
                max: None,
                discard: true,
            },
            PlanNode::Eof,
            PlanNode::SkipRight {
                left: NodeId(1),
                right: NodeId(2),
            },
        ],
        constants: Vec::new(),
        source_map: Vec::new(),
        declared_limits: None,
        metadata: BTreeMap::new(),
    }
}

fn next_chunk(schedule: &str, index: usize, remaining: usize, rng: &mut u64) -> usize {
    let requested = match schedule {
        "fixed-64k" => MAX_CHUNK_BYTES,
        "boundary" => [1, RECORD_BYTES - 1, RECORD_BYTES + 1, MAX_CHUNK_BYTES - 1][index % 4],
        "seeded-random" => {
            *rng ^= *rng << 13;
            *rng ^= *rng >> 7;
            *rng ^= *rng << 17;
            (*rng as usize % MAX_CHUNK_BYTES) + 1
        }
        _ => panic!("unknown schedule"),
    };
    requested.min(remaining)
}

fn percentile_99(values: &mut [u128]) -> u128 {
    values.sort_unstable();
    let index = ((values.len() * 99).saturating_add(99) / 100)
        .saturating_sub(1)
        .min(values.len().saturating_sub(1));
    values[index]
}

fn main() {
    let args = std::env::args().collect::<Vec<_>>();
    if args.len() != 4 {
        eprintln!("usage: ph3_stream_v2_closeout text|bytes SCHEDULE LOGICAL_BYTES");
        std::process::exit(2);
    }
    let input_kind = &args[1];
    let schedule = &args[2];
    let logical_bytes = args[3]
        .parse::<usize>()
        .expect("LOGICAL_BYTES must be usize");
    assert!(logical_bytes > 0 && logical_bytes % RECORD_BYTES == 0);

    let plan = plan(input_kind);
    let verify = VerifyLimits::default();
    let limits = ExecutionLimits {
        max_repeat_items: (logical_bytes / RECORD_BYTES).saturating_add(1),
        ..ExecutionLimits::default()
    };
    let config = StreamV2Config {
        window_bytes: WINDOW_BYTES,
        max_pending_chunk_bytes: MAX_CHUNK_BYTES,
        max_diagnostic_excerpt_bytes: 64 * 1024,
        max_total_bytes: logical_bytes as u64,
    };
    let mut session =
        StreamV2Session::new(&plan, &verify, &limits, config).expect("streamable fixture plan");
    let mut host = RejectCallbacks;
    let mut chunk = vec![b'x'; MAX_CHUNK_BYTES];
    let mut remaining = logical_bytes;
    let mut feed_index = 0usize;
    let mut rng = 0x9e37_79b9_7f4a_7c15u64;
    let mut feed_nanos = Vec::new();
    let mut checksum = 0xcbf2_9ce4_8422_2325u64;
    let started = Instant::now();
    while remaining != 0 {
        let length = next_chunk(schedule, feed_index, remaining, &mut rng);
        if input_kind == "bytes" {
            let absolute_start = logical_bytes - remaining;
            for (index, byte) in chunk[..length].iter_mut().enumerate() {
                *byte = absolute_start.wrapping_add(index) as u8;
            }
        }
        let feed_started = Instant::now();
        let outcome = session
            .feed(&chunk[..length], &mut host)
            .expect("open feed");
        feed_nanos.push(feed_started.elapsed().as_nanos());
        if !matches!(outcome, StreamV2Outcome::NeedMore { .. }) {
            panic!("repeat+EOF must request more until finish");
        }
        for byte in &chunk[..length] {
            checksum ^= u64::from(*byte);
            checksum = checksum.wrapping_mul(0x100_0000_01b3);
        }
        remaining -= length;
        feed_index += 1;
    }
    let StreamV2Outcome::Complete {
        result, metrics, ..
    } = session.finish(&mut host).expect("finish")
    else {
        panic!("complete fixture must succeed");
    };
    assert_eq!(result.status, PlanStatus::Success);
    assert_eq!(result.offset, logical_bytes);
    assert_eq!(metrics.received_bytes, logical_bytes as u64);
    assert_eq!(metrics.reclaimed_bytes, logical_bytes as u64);
    assert!(metrics.peak_retained_bytes <= WINDOW_BYTES + STREAM_V2_WINDOW_OVERHEAD_BYTES);
    let elapsed = started.elapsed();
    let p99_feed_nanos = percentile_99(&mut feed_nanos);
    let throughput_bytes_per_second =
        logical_bytes as f64 / elapsed.as_secs_f64().max(f64::MIN_POSITIVE);

    println!(
        "{{\"schema\":\"reml.std.parse.stream-v2-closeout/1\",\"input_kind\":\"{}\",\"schedule\":\"{}\",\"logical_bytes\":{},\"record_bytes\":{},\"feed_count\":{},\"repeat_count\":{},\"checksum\":\"{:016x}\",\"elapsed_nanos\":{},\"throughput_bytes_per_second\":{:.3},\"p99_feed_nanos\":{},\"peak_retained_bytes\":{},\"reclaimed_bytes\":{},\"reclaim_count\":{},\"result\":\"pass\"}}",
        input_kind,
        schedule,
        logical_bytes,
        RECORD_BYTES,
        metrics.feed_count,
        result.metrics.repeat_item_count,
        checksum,
        elapsed.as_nanos(),
        throughput_bytes_per_second,
        p99_feed_nanos,
        metrics.peak_retained_bytes,
        metrics.reclaimed_bytes,
        metrics.reclaim_count,
    );
}
