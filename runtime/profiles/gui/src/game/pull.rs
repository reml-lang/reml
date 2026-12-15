//! Reml 側が状態を所有する場合も Rust の固定更新、表示同期、入力を共用する。
use super::*;
use std::collections::VecDeque;

pub(in crate::profile_gui) struct Pump {
    driver: Driver,
    clock: Game<u32>,
    pads: VecDeque<Event>,
    first: bool,
}
#[derive(Default)]
pub(in crate::profile_gui) struct Frame {
    pub stats: Stats,
    pub draw: bool,
    pub running: bool,
    pub reset: bool,
    pub pad: Option<Event>,
    pub poll: u64,
    pub pending: bool,
    pub ticks: Vec<Tick>,
}

pub(in crate::profile_gui) struct Tick {
    pub number: u128,
    pub held: Vec<u32>,
    pub edges: Vec<i64>,
    pub polls: Vec<u64>,
}

struct Capture<'a> {
    frame: &'a mut Frame,
    pads: &'a mut VecDeque<Event>,
}

impl Delegate<u32> for Capture<'_> {
    fn event(&mut self, _: &gui::Event) -> Result<Control, GuiError> {
        Ok(Control::Continue)
    }
    fn pad(&mut self, event: Event) -> Control {
        self.pads.push_back(event);
        Control::Continue
    }
    fn update(&mut self, number: u128, input: &Input<u32>) {
        self.frame.ticks.push(Tick {
            number,
            held: input.held.iter().copied().collect(),
            edges: input
                .edges
                .iter()
                .map(|&(id, down)| {
                    let value = i64::from(id);
                    if down {
                        value
                    } else {
                        -value
                    }
                })
                .collect(),
            polls: input.polls.clone(),
        });
    }
    fn draw(&mut self, _: &Window) -> Result<Control, GuiError> {
        self.frame.draw = true;
        Ok(Control::Continue)
    }
}

impl Pump {
    pub(in crate::profile_gui) fn new(
        native: NativeWindow,
        waker: Waker,
    ) -> Result<Self, GuiError> {
        let driver = Driver::new(native, waker, std::time::Duration::ZERO)?;
        let mut clock = Game::default();
        clock.consume(Event::Focus(driver.focused && !driver.minimized));
        driver.pause(!clock.running());
        Ok(Self {
            driver,
            clock,
            pads: VecDeque::new(),
            first: true,
        })
    }

    pub(in crate::profile_gui) fn configure(
        &mut self,
        mut clock: Game<u32>,
    ) -> Result<(), GuiError> {
        if !self.first {
            return Err(gui::abi_v3::invalid());
        }
        clock.consume(Event::Focus(self.driver.focused && !self.driver.minimized));
        self.clock = clock;
        Ok(())
    }

    pub(in crate::profile_gui) fn next(
        &mut self,
        window: &Window,
        paused: bool,
    ) -> Result<(Received, Frame), GuiError> {
        self.clock.poll = self
            .clock
            .poll
            .checked_add(1)
            .ok_or_else(gui::abi_v3::invalid)?;
        let changed = self.clock.paused != paused;
        if changed {
            self.pads.clear();
            // 再開を呼ぶまでアプリ側で使った時間を追いつき更新から除外する。
            if !paused {
                self.clock.cursor = self.driver.start.elapsed();
            }
            self.clock.consume(Event::Pause(paused));
            self.driver.pause(!self.clock.running());
        }
        // 一度に複数の操作が届いた場合は順に返す。次の OS 受信までは待たない。
        if let Some(pad) = self.pads.pop_front() {
            return Ok((
                Received::Empty,
                Frame {
                    running: self.clock.running(),
                    poll: self.clock.poll,
                    reset: pad == Event::InputLost,
                    pad: Some(pad),
                    ..Frame::default()
                },
            ));
        }
        let wait = if changed || self.first {
            Wait::Poll
        } else {
            self.driver.wait(&self.clock)
        };
        let received = gui::inbox::receive_on(&window.application, wait)?;
        let mut frame = Frame {
            poll: self.clock.poll,
            ..Frame::default()
        };
        let fullscreen = self.driver.fullscreen;
        let was_running = self.clock.running();
        let mut capture = Capture {
            frame: &mut frame,
            pads: &mut self.pads,
        };
        let stats = self
            .driver
            .once(&mut self.clock, window, &received, &mut capture)?;
        if let Some(stats) = stats {
            frame.stats = stats;
            frame.pending = self.clock.pending_poll();
            frame.running = self.clock.running();
            frame.draw |= (changed || self.first) && !self.driver.minimized;
            frame.pad = self.pads.pop_front();
            frame.reset = changed
                || was_running != frame.running
                || self.driver.fullscreen != fullscreen
                || frame.pad == Some(Event::InputLost)
                || matches!(&received, Received::Event(e) if matches!(e.input,gui::Input::InputLost{..}));
            if frame.reset {
                self.pads.clear();
                frame.pad = None;
            }
        }
        self.first = false;
        Ok((received, frame))
    }
}
