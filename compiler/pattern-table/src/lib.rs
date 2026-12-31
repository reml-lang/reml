//! Compiles regular expression patterns of `match` into transition tables.
//!
//! The type checker reports invalid patterns, the native backends embed the table as constant data,
//! and the interpreter reads the same table with [`is_match`]. The C reader is
//! `runtime/native/src/pattern_table.c`.
//!
//! A table is a little-endian byte string:
//!
//! | Offset | Size | Contents |
//! | --- | --- | --- |
//! | 0 | 2 | Start state |
//! | 2 | 2 | End of the accepting states. States from 1 up to this value accept |
//! | 4 | 256 | Class of each input byte |
//! | 260 | 2 each | Next states, indexed by `state + class` |
//!
//! A state is the index of its first transition plus one, so that 0 is free for the dead state.

mod dialect;

use regex_automata::dfa::{dense, Automaton, StartKind};
use regex_automata::nfa::thompson;
use regex_automata::util::primitives::StateID;
use regex_automata::{Anchored, Input};
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, OnceLock};

const CLASS_OFFSET: usize = 4;
const TRANSITION_OFFSET: usize = CLASS_OFFSET + 256;

/// Largest number of transitions that 16-bit states can address.
const MAX_TRANSITIONS: usize = u16::MAX as usize;

/// Memory limits that keep the conversion of one pattern short.
const NFA_LIMIT: usize = 1 << 20;
const DFA_LIMIT: usize = 1 << 20;

/// The unit that a pattern consumes.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Unit {
    /// Unicode scalar values of a `string`.
    Scalar,
    /// Single bytes of a `bytes` value.
    Byte,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorKind {
    Syntax,
    /// Backreferences and look-around, which a table cannot express.
    Unsupported,
    TooLarge,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Error {
    pub kind: ErrorKind,
    /// Byte range within the pattern, when the parser knows it.
    pub range: Option<(usize, usize)>,
    pub detail: String,
}

impl Error {
    fn too_large(detail: impl fmt::Display) -> Self {
        Self {
            kind: ErrorKind::TooLarge,
            range: None,
            detail: detail.to_string(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.detail)
    }
}

impl std::error::Error for Error {}

type Tables = HashMap<(String, Unit), Result<Arc<[u8]>, Error>>;

/// Returns the table for `pattern`. The type checker and the backend share one conversion.
pub fn compile(pattern: &str, unit: Unit) -> Result<Arc<[u8]>, Error> {
    static TABLES: OnceLock<Mutex<Tables>> = OnceLock::new();
    let tables = TABLES.get_or_init(Mutex::default);
    let key = (pattern.to_owned(), unit);
    if let Some(table) = lock(tables).get(&key) {
        return table.clone();
    }
    let table = build(pattern, unit).map(Arc::from);
    lock(tables).insert(key, table.clone());
    table
}

fn lock(tables: &Mutex<Tables>) -> std::sync::MutexGuard<'_, Tables> {
    tables
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn build(pattern: &str, unit: Unit) -> Result<Vec<u8>, Error> {
    let hir = dialect::parse(pattern, unit)?;
    let nfa = thompson::Compiler::new()
        .configure(
            thompson::Config::new()
                .utf8(unit == Unit::Scalar)
                .shrink(true)
                .which_captures(thompson::WhichCaptures::None)
                .nfa_size_limit(Some(NFA_LIMIT)),
        )
        .build_from_hir(&hir)
        .map_err(Error::too_large)?;
    let dfa = dense::Builder::new()
        .configure(
            dense::Config::new()
                .start_kind(StartKind::Anchored)
                .accelerate(false)
                .minimize(true)
                .determinize_size_limit(Some(DFA_LIMIT))
                .dfa_size_limit(Some(DFA_LIMIT)),
        )
        .build_from_nfa(&nfa)
        .map_err(Error::too_large)?;
    encode(&dfa)
}

fn encode(dfa: &dense::DFA<Vec<u32>>) -> Result<Vec<u8>, Error> {
    let start = dfa
        .start_state_forward(&Input::new(b"").anchored(Anchored::Yes))
        .map_err(Error::too_large)?;
    let mut rows: Vec<(StateID, Box<[StateID; 256]>)> = Vec::new();
    let mut pending = vec![start];
    let mut seen = std::collections::HashSet::from([start]);
    while let Some(state) = pending.pop() {
        if dfa.is_dead_state(state) {
            continue;
        }
        if rows.len() == MAX_TRANSITIONS {
            return Err(Error::too_large("too many states"));
        }
        let row = Box::new(std::array::from_fn(|byte| {
            dfa.next_state(state, byte as u8)
        }));
        pending.extend(row.iter().copied().filter(|next| seen.insert(*next)));
        rows.push((state, row));
    }

    let mut classes = [0u8; 256];
    let mut representatives: Vec<usize> = Vec::new();
    for byte in 0..256 {
        let class = representatives
            .iter()
            .position(|&other| rows.iter().all(|(_, row)| row[byte] == row[other]))
            .unwrap_or_else(|| {
                representatives.push(byte);
                representatives.len() - 1
            });
        classes[byte] = class as u8;
    }

    // Accepting states come first, so one comparison decides the result.
    let accepts = |state| dfa.is_match_state(dfa.next_eoi_state(state));
    rows.sort_by_key(|(state, _)| (!accepts(*state), *state));
    let width = representatives.len();
    if rows.len() * width >= MAX_TRANSITIONS {
        return Err(Error::too_large(format_args!(
            "{} states with {width} byte classes",
            rows.len()
        )));
    }
    let numbers: HashMap<_, _> = rows
        .iter()
        .enumerate()
        .map(|(index, (state, _))| (*state, (index * width + 1) as u16))
        .collect();
    let number = |state: &StateID| numbers.get(state).copied().unwrap_or(0);
    let accepting = rows.iter().filter(|(state, _)| accepts(*state)).count();

    let mut table = Vec::with_capacity(TRANSITION_OFFSET + 2 * (rows.len() * width + 1));
    table.extend(number(&start).to_le_bytes());
    table.extend(((accepting * width + 1) as u16).to_le_bytes());
    table.extend(classes);
    // Index 0 belongs to the dead state and is never read.
    table.extend([0, 0]);
    for (_, row) in &rows {
        for &byte in &representatives {
            table.extend(number(&row[byte]).to_le_bytes());
        }
    }
    Ok(table)
}

/// Reports whether `table` accepts the whole input.
pub fn is_match(table: &[u8], input: &[u8]) -> bool {
    let word = |offset: usize| usize::from(u16::from_le_bytes([table[offset], table[offset + 1]]));
    let mut state = word(0);
    for &byte in input {
        if state == 0 {
            return false;
        }
        let class = usize::from(table[CLASS_OFFSET + usize::from(byte)]);
        state = word(TRANSITION_OFFSET + 2 * (state + class));
    }
    state != 0 && state < word(2)
}

#[cfg(test)]
mod tests;
