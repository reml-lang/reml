//! Mutation harness for malformed MIR loader inputs that can run without an external fuzzer.

#![allow(clippy::result_large_err)]

use reml_interpreter::ExecutableMirProgram;

const DEFAULT_ITERATIONS: usize = 10_000;
const DEFAULT_SEED: u64 = 0x9e37_79b9_7f4a_7c15;
const BASE_MIR: &[u8] = br#"{"schema_version":"frontend-mir/0.8","producer":{"name":"reml-frontend","version":"0.0.0"},"target_contract":{"name":"reml-backend-mir","version":"0.4"},"functions":[{"name":"main","return_type":"i64","body":0,"exprs":[{"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":0,"raw":"0","base":"base10"}}}]}]}"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LoaderOutcome {
    Accepted,
    Rejected,
    Panicked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MutationKind {
    Unchanged,
    Truncate,
    ReplaceByte,
    DeleteByte,
    InsertByte,
    UnsupportedSchema,
    InvalidFunctionsShape,
    XorBurst,
}

impl MutationKind {
    fn for_iteration(iteration: usize) -> Self {
        match iteration % 8 {
            0 => Self::Unchanged,
            1 => Self::Truncate,
            2 => Self::ReplaceByte,
            3 => Self::DeleteByte,
            4 => Self::InsertByte,
            5 => Self::UnsupportedSchema,
            6 => Self::InvalidFunctionsShape,
            _ => Self::XorBurst,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Unchanged => "unchanged",
            Self::Truncate => "truncate",
            Self::ReplaceByte => "replace-byte",
            Self::DeleteByte => "delete-byte",
            Self::InsertByte => "insert-byte",
            Self::UnsupportedSchema => "unsupported-schema",
            Self::InvalidFunctionsShape => "invalid-functions-shape",
            Self::XorBurst => "xor-burst",
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct OutcomeCounts {
    accepted: usize,
    rejected: usize,
    panicked: usize,
}

impl OutcomeCounts {
    fn record(&mut self, outcome: LoaderOutcome) {
        match outcome {
            LoaderOutcome::Accepted => self.accepted += 1,
            LoaderOutcome::Rejected => self.rejected += 1,
            LoaderOutcome::Panicked => self.panicked += 1,
        }
    }

    fn total(&self) -> usize {
        self.accepted + self.rejected + self.panicked
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let iterations = args
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(DEFAULT_ITERATIONS);
    let seed = args
        .next()
        .as_deref()
        .and_then(parse_seed)
        .unwrap_or(DEFAULT_SEED);

    let counts = run_campaign(iterations, seed);
    debug_assert_eq!(counts.total(), iterations);
    println!(
        "{{\"schema\":\"reml.execution.mir-fuzz/2\",\"iterations\":{iterations},\"seed\":\"0x{seed:016x}\",\"mutation_kinds\":8,\"accepted\":{},\"rejected\":{},\"panics\":{}}}",
        counts.accepted, counts.rejected, counts.panicked
    );
    assert_eq!(
        counts.panicked, 0,
        "MIR loader panic(s); reproduce with: reml_mir_fuzz {iterations} 0x{seed:016x}"
    );
}

fn parse_seed(value: &str) -> Option<u64> {
    value
        .strip_prefix("0x")
        .map(|hex| u64::from_str_radix(hex, 16).ok())
        .unwrap_or_else(|| value.parse().ok())
}

fn run_campaign(iterations: usize, seed: u64) -> OutcomeCounts {
    let mut state = seed;
    let mut counts = OutcomeCounts::default();
    for iteration in 0..iterations {
        let kind = MutationKind::for_iteration(iteration);
        let input = mutate(BASE_MIR, kind, iteration, &mut state);
        let outcome = classify(&input);
        if outcome == LoaderOutcome::Panicked {
            eprintln!(
                "MIR loader panic: iteration={iteration} seed=0x{seed:016x} mutation={}",
                kind.as_str()
            );
        }
        counts.record(outcome);
    }
    counts
}

fn classify(input: &[u8]) -> LoaderOutcome {
    match std::panic::catch_unwind(|| ExecutableMirProgram::load_json(input)) {
        Ok(Ok(_)) => LoaderOutcome::Accepted,
        Ok(Err(_)) => LoaderOutcome::Rejected,
        Err(_) => LoaderOutcome::Panicked,
    }
}

fn mutate(base: &[u8], kind: MutationKind, iteration: usize, state: &mut u64) -> Vec<u8> {
    advance(state, iteration as u64);
    match kind {
        MutationKind::Unchanged => base.to_vec(),
        MutationKind::Truncate => base[..(*state as usize % base.len())].to_vec(),
        MutationKind::ReplaceByte => {
            let mut input = base.to_vec();
            let index = *state as usize % input.len();
            input[index] = (*state >> 32) as u8;
            input
        }
        MutationKind::DeleteByte => {
            let mut input = base.to_vec();
            let index = *state as usize % input.len();
            input.remove(index);
            input
        }
        MutationKind::InsertByte => {
            let mut input = base.to_vec();
            let index = *state as usize % (input.len() + 1);
            input.insert(index, (*state >> 24) as u8);
            input
        }
        MutationKind::UnsupportedSchema => br#"{"schema_version":"frontend-mir/999","producer":{"name":"fuzz","version":"0"},"target_contract":{"name":"reml-backend-mir","version":"0.4"},"functions":[]}"#.to_vec(),
        MutationKind::InvalidFunctionsShape => br#"{"schema_version":"frontend-mir/0.8","producer":{"name":"fuzz","version":"0"},"target_contract":{"name":"reml-backend-mir","version":"0.4"},"functions":{}}"#.to_vec(),
        MutationKind::XorBurst => {
            let mut input = base.to_vec();
            let mutations = 1 + (*state as usize % 8);
            for offset in 0..mutations {
                advance(state, (iteration + offset) as u64);
                let index = (*state as usize + offset) % input.len();
                input[index] ^= (*state >> 32) as u8;
            }
            input
        }
    }
}

fn advance(state: &mut u64, salt: u64) {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state = state.rotate_left(9).wrapping_add(salt);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn campaign_is_reproducible_and_accounts_for_every_iteration() {
        let first = run_campaign(64, 42);
        let second = run_campaign(64, 42);
        assert_eq!(first, second);
        assert_eq!(first.total(), 64);
        assert_eq!(first.panicked, 0);
    }

    #[test]
    fn structured_corpus_contains_acceptance_and_rejection_oracles() {
        assert_eq!(classify(BASE_MIR), LoaderOutcome::Accepted);
        let mut state = 7;
        let invalid = mutate(BASE_MIR, MutationKind::InvalidFunctionsShape, 6, &mut state);
        assert_eq!(classify(&invalid), LoaderOutcome::Rejected);
    }

    #[test]
    fn seed_parser_accepts_decimal_and_hex() {
        assert_eq!(parse_seed("42"), Some(42));
        assert_eq!(parse_seed("0x2a"), Some(42));
        assert_eq!(parse_seed("invalid"), None);
    }
}
