//! 固定更新の時計と入力。単調時計は呼び出し側が読み、再生時も同じ入口を使う。
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    num::NonZeroU32,
    time::Duration,
};

const SECOND: u128 = 1_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Button {
    Key(u16),
    Pad { device: u32, button: u16 },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Button(Button, bool),
    Focus(bool),
    Pause(bool),
    FullScreenChanged,
    Disconnect(u32),
    InputLost,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Input<A> {
    pub held: BTreeSet<A>,
    /// 同じ更新内の押下と解放も受信順で残す。
    pub edges: Vec<(A, bool)>,
    /// 各変化を受けた時点の受信回。更新より先に表示が進んでも対応を保持する。
    pub polls: Vec<u64>,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    pub updates: u32,
    pub skipped: u128,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    NonMonotonic,
    QueueFull,
}

pub struct Game<A> {
    hz: NonZeroU32,
    limit: NonZeroU32,
    pub(super) cursor: Duration,
    /// ナノ秒 × 更新頻度。1秒分ごとに1回進む。60 Hz の丸め誤差を累積させない。
    credit: u128,
    number: u128,
    pub(super) paused: bool,
    focused: bool,
    queue: VecDeque<(Duration, Event)>,
    bindings: BTreeMap<Button, A>,
    pad_bindings: BTreeMap<u16, A>,
    pub(super) poll: u64,
    down: BTreeMap<Button, A>,
    input: Input<A>,
}

impl<A: Copy + Ord> Default for Game<A> {
    fn default() -> Self {
        Self::new(NonZeroU32::new(60).unwrap(), NonZeroU32::new(5).unwrap())
    }
}

impl<A: Copy + Ord> Game<A> {
    pub fn new(hz: NonZeroU32, limit: NonZeroU32) -> Self {
        Self {
            hz,
            limit,
            cursor: Duration::ZERO,
            credit: 0,
            number: 0,
            paused: false,
            focused: true,
            queue: VecDeque::new(),
            bindings: BTreeMap::new(),
            pad_bindings: BTreeMap::new(),
            poll: 0,
            down: BTreeMap::new(),
            input: Input {
                held: BTreeSet::new(),
                edges: Vec::new(),
                polls: Vec::new(),
            },
        }
    }
    pub fn bind(&mut self, button: Button, action: A) {
        self.bindings.insert(button, action);
    }
    /// デバイスごとの割り当てがあれば、そちらを優先する。
    pub fn bind_pad(&mut self, button: u16, action: A) {
        self.pad_bindings.insert(button, action);
    }
    pub fn pending_poll(&self) -> bool {
        self.input.polls.last() == Some(&self.poll)
    }
    pub fn running(&self) -> bool {
        self.focused && !self.paused
    }
    pub fn schedule(&mut self, at: Duration, event: Event) -> Result<(), Error> {
        if at < self.cursor || self.queue.back().is_some_and(|(t, _)| at < *t) {
            return Err(Error::NonMonotonic);
        }
        if self.queue.len() >= 4096 {
            return Err(Error::QueueFull);
        }
        self.queue.push_back((at, event));
        Ok(())
    }

    fn clear(&mut self) {
        self.down.clear();
        self.input.held.clear();
        self.input.edges.clear();
        self.input.polls.clear();
    }
    fn release(&mut self, button: Button) {
        if let Some(action) = self.down.remove(&button) {
            if !self.down.values().any(|a| *a == action) {
                self.input.held.remove(&action);
                self.input.edges.push((action, false));
                self.input.polls.push(self.poll);
            }
        }
    }
    pub(super) fn consume(&mut self, event: Event) {
        match event {
            Event::Focus(value) => {
                self.focused = value;
                if !value {
                    self.clear()
                }
            }
            Event::Pause(value) => {
                self.paused = value;
                if value {
                    self.clear()
                }
            }
            Event::FullScreenChanged | Event::InputLost => self.clear(),
            Event::Disconnect(device) => {
                let keys = self
                    .down
                    .keys()
                    .copied()
                    .filter(|k| matches!(k,Button::Pad{device:d,..} if *d==device))
                    .collect::<Vec<_>>();
                for key in keys {
                    self.release(key)
                }
            }
            Event::Button(button, down) if self.running() => {
                if !down {
                    self.release(button);
                    return;
                }
                if self.down.contains_key(&button) {
                    return;
                }
                if let Some(&action) = self.bindings.get(&button).or_else(|| match button {
                    Button::Pad { button, .. } => self.pad_bindings.get(&button),
                    Button::Key(_) => None,
                }) {
                    self.down.insert(button, action);
                    if self.input.held.insert(action) {
                        self.input.edges.push((action, true));
                        self.input.polls.push(self.poll);
                    }
                }
            }
            Event::Button(..) => {}
        }
    }
    fn advance(
        &mut self,
        to: Duration,
        inclusive: bool,
        stats: &mut Stats,
        update: &mut impl FnMut(u128, &Input<A>),
    ) {
        let dt = to - self.cursor;
        self.cursor = to;
        if !self.running() {
            return;
        }
        self.credit += dt.as_nanos() * u128::from(self.hz.get());
        let due = if inclusive {
            self.credit
        } else {
            self.credit.saturating_sub(1)
        } / SECOND;
        self.credit -= due * SECOND;
        let count = due.min(u128::from(self.limit.get() - stats.updates)) as u32;
        for _ in 0..count {
            self.number += 1;
            update(self.number, &self.input);
            self.input.edges.clear();
            self.input.polls.clear();
        }
        stats.updates += count;
        stats.skipped += due - u128::from(count);
    }

    /// 埋め込み・再生・単独実行で共用する。更新境界と同時刻の入力はその更新に含める。
    pub fn step(
        &mut self,
        to: Duration,
        mut update: impl FnMut(u128, &Input<A>),
    ) -> Result<Stats, Error> {
        if to < self.cursor {
            return Err(Error::NonMonotonic);
        }
        let mut stats = Stats::default();
        while self.queue.front().is_some_and(|(t, _)| *t <= to) {
            let (t, event) = self.queue.pop_front().unwrap();
            self.advance(t, false, &mut stats, &mut update);
            self.consume(event);
        }
        self.advance(to, true, &mut stats, &mut update);
        Ok(stats)
    }

    pub fn next_deadline(&self) -> Option<Duration> {
        let tick = self.running().then(|| {
            let nanos = (SECOND - self.credit).div_ceil(u128::from(self.hz.get())) as u64;
            self.cursor.saturating_add(Duration::from_nanos(nanos))
        });
        tick.into_iter()
            .chain(self.queue.front().map(|(t, _)| *t))
            .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
    enum Action {
        Right,
        Confirm,
    }
    const KEY: Button = Button::Key(124);
    const PAD: Button = Button::Pad {
        device: 0,
        button: 1,
    };
    fn replay(fps: u64, embedded: bool) -> Vec<(u128, i32, u32, u32)> {
        let mut game = Game::default();
        game.bind(KEY, Action::Right);
        game.bind(PAD, Action::Confirm);
        let mut events = VecDeque::from([
            (2, Event::Button(KEY, true)),
            (12, Event::Button(KEY, true)),
            (50, Event::Button(PAD, true)),
            (56, Event::Button(PAD, false)),
            (85, Event::Button(PAD, true)),
            (87, Event::Button(PAD, false)),
            (100, Event::Button(KEY, false)),
            (200, Event::Pause(true)),
            (224, Event::Button(PAD, true)),
            (360, Event::Button(KEY, true)),
            (400, Event::Pause(false)),
            (476, Event::Button(KEY, true)),
            (534, Event::Focus(false)),
            (634, Event::Focus(true)),
            (800, Event::Button(KEY, true)),
            (850, Event::FullScreenChanged),
        ]);
        let mut frames = vec![];
        let (mut pos, mut score, mut clicks, mut seed) = (0, 0, 0, 79u32);
        let mut update = |tick, input: &Input<Action>| {
            if input.held.contains(&Action::Right) {
                pos += 1
            }
            for &(op, down) in &input.edges {
                if op == Action::Confirm && down {
                    clicks += 1;
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    score += 1 + seed % 10;
                }
            }
            frames.push((tick, pos, score, clicks));
        };
        for frame in 1..=fps {
            let t = Duration::from_nanos(frame * 1_000_000_000 / fps);
            while events
                .front()
                .is_some_and(|(ms, _)| Duration::from_millis(*ms) <= t)
            {
                let (ms, event) = events.pop_front().unwrap();
                let at = Duration::from_millis(ms);
                game.schedule(at, event).unwrap();
                if embedded {
                    game.step(at, &mut update).unwrap();
                }
            }
            assert_eq!(game.step(t, &mut update).unwrap().skipped, 0);
        }
        frames
    }

    #[test]
    fn replay_has_the_same_updates_at_three_frame_rates() {
        let reference = replay(60, false);
        assert_eq!(reference.len(), 42);
        assert_eq!(reference[1].3, 0);
        assert_eq!(reference[2].3, 1);
        assert_eq!(reference[4].1, 5);
        assert_eq!(reference[5].1, 5);
        assert_eq!(reference.last().unwrap().3, 2);
        for fps in [30, 60, 120] {
            for embedded in [false, true] {
                assert_eq!(replay(fps, embedded), reference)
            }
        }
    }
    #[test]
    fn catchup_limit_and_paused_time_are_separate() {
        let mut game = Game::<Action>::default();
        let t = Duration::from_secs(2);
        let result = game.step(t, |_, _| {}).unwrap();
        assert_eq!(
            result,
            Stats {
                updates: 5,
                skipped: 115
            }
        );
        game.schedule(t, Event::Pause(true)).unwrap();
        game.step(t, |_, _| unreachable!()).unwrap();
        assert_eq!(game.next_deadline(), None);
        let later = Duration::from_secs(602);
        game.schedule(later, Event::Pause(false)).unwrap();
        assert_eq!(
            game.step(later, |_, _| unreachable!()).unwrap(),
            Stats::default()
        );
        assert_eq!(game.schedule(t, Event::InputLost), Err(Error::NonMonotonic));
        assert_eq!(
            game.next_deadline(),
            Some(later + Duration::from_nanos(16_666_667))
        );
    }
    #[test]
    fn pending_edges_retain_poll_order_and_pad_identity() {
        let mut game = Game::<u32>::default();
        game.bind(Button::Key(9), 1);
        game.bind_pad(1, 1);
        let press = |device| Event::Button(Button::Pad { device, button: 1 }, true);
        for (n, event) in [
            Event::Button(Button::Key(9), true),
            press(1),
            press(2),
            Event::Button(Button::Key(9), false),
            Event::Disconnect(2),
            Event::Disconnect(1),
            press(3),
        ]
        .into_iter()
        .enumerate()
        {
            game.poll = n as u64 + 1;
            let time = Duration::from_millis(game.poll);
            game.schedule(time, event).unwrap();
            game.step(time, |_, _| panic!("更新が早すぎます")).unwrap();
            assert_eq!(game.pending_poll(), matches!(n, 0 | 5 | 6));
        }
        let stats = game
            .step(Duration::from_millis(50), |n, input| {
                assert!(input.held.contains(&1));
                if n == 1 {
                    assert_eq!(input.edges, [(1, true), (1, false), (1, true)]);
                    assert_eq!(input.polls, [1, 6, 7]);
                } else {
                    assert!(input.edges.is_empty() && input.polls.is_empty());
                }
            })
            .unwrap();
        assert_eq!(stats.updates, 3);
        for event in [
            Event::FullScreenChanged,
            Event::InputLost,
            Event::Pause(true),
            Event::Focus(false),
        ] {
            game.consume(event);
            assert!(!game.pending_poll() && game.input.held.is_empty());
            game.consume(Event::Pause(false));
            game.consume(Event::Focus(true));
            game.consume(press(3));
        }
    }

    #[test]
    fn releasing_one_of_two_bindings_preserves_the_other() {
        let mut game = Game::default();
        game.bind(KEY, Action::Right);
        game.bind(PAD, Action::Right);
        for (t, event) in [
            (1, Event::Button(KEY, true)),
            (2, Event::Button(PAD, true)),
            (3, Event::Button(KEY, false)),
            (22, Event::Disconnect(0)),
        ] {
            game.schedule(Duration::from_millis(t), event).unwrap();
        }
        game.step(Duration::from_millis(34), |tick, input| {
            assert_eq!(input.edges, vec![(Action::Right, tick == 1)]);
            assert_eq!(input.held.contains(&Action::Right), tick == 1);
        })
        .unwrap();
    }
}
