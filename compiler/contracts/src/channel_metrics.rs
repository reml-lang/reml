//! チャネルの計測契約をネイティブとMIRで共有する。
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, Weak};

pub const MEASURED_TAG: i32 = 0;
pub const DISABLED_TAG: i32 = 1;
pub const NO_SAMPLES_TAG: i32 = 2;
const LATENCY_SAMPLE_LIMIT: usize = 256;

pub fn valid_label(label: &str) -> bool {
    !label.is_empty() && label.len() <= 1024 && !label.as_bytes().contains(&0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Measurement<T> {
    Measured(T),
    Disabled,
    NoSamples,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MetricOptions {
    pub dropped: bool,
    pub producer_latency: bool,
    pub consumer_latency: bool,
    pub throughput: bool,
}

pub struct ChannelMeasurements {
    pub dropped: Measurement<u64>,
    pub producer_latency_ns: Measurement<u128>,
    pub consumer_latency_ns: Measurement<u128>,
    pub throughput: Measurement<f64>,
}

pub type Subscription = Arc<Mutex<Observation>>;

#[derive(Default)]
pub struct ChannelObservations {
    subscribers: Vec<Weak<Mutex<Observation>>>,
}

pub struct Observation {
    started: i128,
    dropped: Option<u64>,
    producer: Option<VecDeque<u128>>,
    consumer: Option<VecDeque<u128>>,
    received: Option<u64>,
}

impl ChannelObservations {
    pub fn is_collecting(&self) -> bool {
        self.subscribers
            .iter()
            .any(|entry| entry.strong_count() != 0)
    }

    pub fn subscribe(&mut self, options: MetricOptions, now: i128) -> Subscription {
        self.subscribers.retain(|entry| entry.strong_count() != 0);
        let subscription = Arc::new(Mutex::new(Observation {
            started: now,
            dropped: options.dropped.then_some(0),
            producer: options.producer_latency.then(VecDeque::new),
            consumer: options.consumer_latency.then(VecDeque::new),
            received: options.throughput.then_some(0),
        }));
        self.subscribers.push(Arc::downgrade(&subscription));
        subscription
    }

    pub fn sent(&mut self, start: Option<i128>, end: Option<i128>) {
        self.record(|observation| {
            record_latency(&mut observation.producer, observation.started, start, end);
        });
    }

    pub fn received(&mut self, start: Option<i128>, end: Option<i128>) {
        self.record(|observation| {
            record_latency(&mut observation.consumer, observation.started, start, end);
            if let Some(count) = &mut observation.received {
                *count = count.saturating_add(1);
            }
        });
    }

    pub fn discarded(&mut self, count: usize) {
        self.record(|observation| {
            if let Some(total) = &mut observation.dropped {
                *total = total.saturating_add(count as u64);
            }
        });
    }

    fn record(&mut self, mut record: impl FnMut(&mut Observation)) {
        self.subscribers.retain(|entry| {
            let Some(subscription) = entry.upgrade() else {
                return false;
            };
            record(&mut subscription.lock().unwrap());
            true
        });
    }
}

impl Observation {
    pub fn snapshot(&self, now: i128) -> ChannelMeasurements {
        let elapsed = now.saturating_sub(self.started);
        ChannelMeasurements {
            dropped: self
                .dropped
                .map_or(Measurement::Disabled, Measurement::Measured),
            producer_latency_ns: p95(&self.producer),
            consumer_latency_ns: p95(&self.consumer),
            throughput: match self.received {
                None => Measurement::Disabled,
                Some(_) if elapsed <= 0 => Measurement::NoSamples,
                Some(count) => Measurement::Measured(count as f64 / (elapsed as f64 / 1e9)),
            },
        }
    }
}

fn record_latency(
    samples: &mut Option<VecDeque<u128>>,
    subscribed: i128,
    start: Option<i128>,
    end: Option<i128>,
) {
    let (Some(samples), Some(start), Some(end)) = (samples, start, end) else {
        return;
    };
    let Ok(elapsed) = u128::try_from(end.saturating_sub(start.max(subscribed))) else {
        return;
    };
    if samples.len() == LATENCY_SAMPLE_LIMIT {
        samples.pop_front();
    }
    samples.push_back(elapsed);
}

fn p95(samples: &Option<VecDeque<u128>>) -> Measurement<u128> {
    let Some(samples) = samples else {
        return Measurement::Disabled;
    };
    if samples.is_empty() {
        return Measurement::NoSamples;
    }
    let mut ordered: Vec<u128> = samples.iter().copied().collect();
    let rank = (ordered.len() * 95).div_ceil(100) - 1;
    let (_, value, _) = ordered.select_nth_unstable(rank);
    Measurement::Measured(*value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observations_distinguish_disabled_no_samples_and_zero() {
        let mut channel = ChannelObservations::default();
        let sub = channel.subscribe(
            MetricOptions {
                dropped: true,
                producer_latency: true,
                consumer_latency: false,
                throughput: true,
            },
            10,
        );
        let sample = sub.lock().unwrap().snapshot(10);
        assert_eq!(sample.producer_latency_ns, Measurement::NoSamples);
        assert_eq!(sample.consumer_latency_ns, Measurement::Disabled);
        assert_eq!(sample.throughput, Measurement::NoSamples);
        assert_eq!(sample.dropped, Measurement::Measured(0));
        let zero = sub.lock().unwrap().snapshot(20);
        assert_eq!(zero.throughput, Measurement::Measured(0.0));
        channel.sent(Some(15), Some(20));
        channel.received(Some(20), Some(21));
        channel.discarded(2);
        let sample = sub.lock().unwrap().snapshot(1_000_000_010);
        assert_eq!(sample.producer_latency_ns, Measurement::Measured(5));
        assert_eq!(sample.consumer_latency_ns, Measurement::Disabled);
        assert_eq!(sample.throughput, Measurement::Measured(1.0));
        assert_eq!(sample.dropped, Measurement::Measured(2));
    }

    #[test]
    fn latency_keeps_the_latest_samples_and_independent_subscriptions() {
        let mut channel = ChannelObservations::default();
        let options = MetricOptions {
            consumer_latency: true,
            ..MetricOptions::default()
        };
        let first = channel.subscribe(options, 0);
        for _ in 0..LATENCY_SAMPLE_LIMIT {
            channel.received(Some(10), Some(110));
        }
        let later = channel.subscribe(options, 200);
        channel.received(Some(150), Some(207));
        assert_eq!(
            first.lock().unwrap().snapshot(207).consumer_latency_ns,
            Measurement::Measured(100)
        );
        assert_eq!(
            later.lock().unwrap().snapshot(207).consumer_latency_ns,
            Measurement::Measured(7)
        );
        for _ in 0..LATENCY_SAMPLE_LIMIT {
            channel.received(Some(500), Some(501));
        }
        assert_eq!(
            first.lock().unwrap().snapshot(501).consumer_latency_ns,
            Measurement::Measured(1)
        );
    }
}
