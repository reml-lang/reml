//! 実窓で同じゲームを単独実行とホスト駆動の両方で表示する。
use reml_runtime::profile_gui::{
    frame::{ImageId, TextId},
    game::{self, Assets, Button, Control, Delegate, Game, Scene, Sprite},
    ui::{Action, Pointer, Size, Ui, View},
    Event, EventStream, GuiError, Input, Window,
};
use std::time::{Duration, Instant};

use super::wav;
#[cfg(not(reml_audio))]
use game::Sound;

#[cfg(reml_audio)]
use reml_runtime::profile_audio::{
    output::{Device, Output},
    Cue, Session,
};

/// ゲームの実窓試験では1秒分の無音を用意し、再描画から独立して消費する。
#[cfg(reml_audio)]
struct Sound {
    output: Output,
    session: Session,
}

#[cfg(reml_audio)]
impl Sound {
    fn new(bytes: &[u8]) -> Option<Self> {
        use reml_contracts::stdlib::v3::AUDIO_SYSTEM_MASK;
        use reml_runtime::with_native_launch_capabilities;
        extern "C" {
            fn reml_capture_graphics_launch_v5(mask: u64) -> u64;
            fn reml_release_launch_capabilities_v1(launch: u64);
        }
        let mut session = Session::offline(48000, 1, 1, 1, 1).ok()?;
        let clip = session.decode_wav(bytes).ok()?;
        session.play(clip, Cue::at(0)).ok()?;
        let launch = with_native_launch_capabilities("audio.output@stable".into(), || unsafe {
            reml_capture_graphics_launch_v5(AUDIO_SYSTEM_MASK)
        });
        let output = Output::open(&session, Device::System, launch, 48000);
        unsafe { reml_release_launch_capabilities_v1(launch) };
        Some(Self {
            session,
            output: output.ok()?,
        })
    }

    fn play(&mut self) -> bool {
        self.output.fill(&mut self.session, 48000) == Ok(48000)
    }

    fn pause(&mut self) -> bool {
        self.output.pause().is_ok()
    }

    fn resume(&mut self) -> bool {
        self.output.resume().is_ok()
    }
}

#[cfg(reml_audio)]
pub fn check_sound(route: &str) {
    let input = wav();
    match route {
        "legacy" => {
            let mut sound = game::LegacySound::new(&input).unwrap();
            assert!(sound.play());
            std::thread::sleep(Duration::from_millis(60));
            assert!(sound.pause());
            std::thread::sleep(Duration::from_millis(30));
            assert!(sound.resume());
            std::thread::sleep(Duration::from_millis(60));
        }
        "session" => {
            let mut sound = Sound::new(&input).unwrap();
            assert!(sound.play());
            std::thread::sleep(Duration::from_millis(60));
            assert!(sound.pause());
            let at = sound.output.delivered();
            std::thread::sleep(Duration::from_millis(30));
            assert_eq!(sound.output.delivered(), at);
            assert!(sound.resume());
            sound.output.wait(Duration::from_secs(3)).unwrap();
            assert_eq!(sound.output.delivered(), 48000);
            assert_eq!(sound.output.clipped(), 0);
            sound.output.stop().unwrap();
            println!("休止位置 {at}、受領 48000 フレーム");
        }
        _ => panic!("legacy または session を指定してください"),
    }
    println!("{route} の開始・休止・再開・解放を確認");
}

struct Demo {
    samples: Vec<Duration>,
    limit: usize,
    ticks: u128,
    frames: usize,
    resumed: bool,
    menu: Ui<bool>,
    image: ImageId,
    score: TextId,
    label: TextId,
    sound: Sound,
    deadline: Instant,
    key: reml_runtime::profile_gui::WindowKey,
}
impl Delegate<u8> for Demo {
    fn event(&mut self, event: &Event) -> Result<Control, GuiError> {
        assert!(Instant::now() < self.deadline, "表示更新通知が届きません");
        if self.frames == 3
            && !self.resumed
            && event.window == Some(self.key)
            && matches!(event.input, Input::Redraw)
        {
            self.menu.input(Action::Pointer(Pointer::Down, 12., 12.));
            assert_eq!(
                self.menu
                    .input(Action::Pointer(Pointer::Up, 12., 12.))
                    .message(),
                Some(true)
            );
            assert!(self.sound.resume());
            self.resumed = true;
            return Ok(Control::Pause(false));
        }
        Ok(Control::Continue)
    }
    fn update(&mut self, n: u128, _: &game::Input<u8>) {
        assert!(Instant::now() < self.deadline, "描画通知の期限を超過");
        self.ticks = n;
    }
    fn draw(&mut self, window: &Window) -> Result<Control, GuiError> {
        let start = Instant::now();
        let mut root = Scene::at(8., 8., None);
        root.add(
            2,
            Scene::at(0., 23., Some(Sprite::Text(self.score, 0xffffffff))),
        );
        let mut player = Scene::at((self.ticks % 32) as f32, 34., None);
        player.transform.scale = (3., 3.);
        player.add(0, Scene::at(1., 1., Some(Sprite::Image(self.image))));
        root.add(1, player);
        self.frames += 1;
        window
            .with_frame(None, |c| {
                c.fill(0., 0., 180., 90., 0xff112544);
                root.draw(c)?;
                if self.frames == 3 {
                    self.menu.paint(c, |c, button| {
                        let b = button.bounds;
                        c.fill(b.x, b.y, b.width, b.height, 0xff863204);
                        c.text(self.label, 12., 20., 0xffffffff)
                    })?;
                }
                Ok(())
            })?
            .unwrap();
        if self.limit > 9 && self.frames > 9 {
            self.samples.push(start.elapsed());
        }
        if self.frames == 3 {
            assert!(self.sound.pause());
            window.redraw()?;
            return Ok(Control::Pause(true));
        }
        Ok(if self.frames >= self.limit && self.ticks >= 5 {
            Control::Stop
        } else {
            Control::Continue
        })
    }
}

pub fn check(window: &Window, stream: &EventStream, embedded: bool) {
    let title = if embedded { "Reml B" } else { "Reml A" };
    let native =
        objc2_app_kit::NSApplication::sharedApplication(objc2::MainThreadMarker::new().unwrap())
            .windows()
            .iter()
            .find(|w| w.title().to_string() == title)
            .unwrap();
    native.makeKeyAndOrderFront(None);
    let mut assets = Assets::new().unwrap();
    assets.request(1, Vec::new).unwrap();
    let image = assets
        .request(1, || [240, 132, 30, 255].repeat(8 * 8))
        .unwrap();
    let sound = assets.request(2, wav).unwrap();
    let measure = super::live::measuring();
    let timeout = Duration::from_secs(if measure { 15 } else { 4 });
    let deadline = Instant::now() + timeout;
    let mut take = |id| loop {
        if let Some((ticket, value)) = assets.poll().unwrap() {
            assert_eq!(ticket, id);
            break value;
        }
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    };
    let bytes = take(image);
    let mut sound = Sound::new(&take(sound)).unwrap();
    let (image, font, score, label) = window
        .with_resources(|r| {
            let font = r.font(None, 14.)?;
            Ok((
                r.image(8, 8, &bytes)?,
                font,
                r.text(font, "得点 42")?,
                r.text(font, "再開")?,
            ))
        })
        .unwrap();
    let mut menu = Ui::new().unwrap();
    let size = Size {
        width: 80.,
        height: 32.,
    };
    menu.rebuild(size, View::item(1, "再開", Some(true), size))
        .unwrap();
    assert!(sound.play());
    let mut demo = Demo {
        limit: if measure { 129 } else { 9 },
        samples: Vec::with_capacity(120),
        ticks: 0,
        frames: 0,
        resumed: false,
        menu,
        image,
        score,
        label,
        sound,
        deadline,
        key: window.key(),
    };
    let mut game = Game::default();
    game.bind(Button::Key(124), 1);
    game.bind(
        Button::Pad {
            device: 1,
            button: 4,
        },
        1,
    );
    let waker = stream.waker();
    let (tx, rx) = std::sync::mpsc::channel();
    let watchdog = std::thread::spawn(move || {
        if rx.recv_timeout(timeout + Duration::from_secs(1)).is_err() {
            let _ = waker.wake();
        }
    });
    let skipped = if embedded {
        let mut runner = game.runner(window, stream).unwrap();
        while runner.poll(&mut demo).unwrap().is_some() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        runner.skipped
    } else {
        game.run(window, stream, &mut demo).unwrap()
    };
    tx.send(()).unwrap();
    watchdog.join().unwrap();
    assert!(demo.resumed && demo.frames >= demo.limit && demo.ticks >= 5);
    println!("{title} 埋め込み={embedded} 描画={} 固定更新={} 超過={skipped} 画像・得点・メニュー・音声の休止と復帰を確認",demo.frames,demo.ticks);
    super::live::report(&format!("ゲーム {title}"), &mut demo.samples);
    drop(demo);
    window
        .with_resources(|r| {
            assert!(r.remove_font(font));
            assert!(r.remove_image(image));
            Ok(())
        })
        .unwrap();
}

/// 有効にしたときだけ、AppKit の実際の全画面遷移を往復する。
pub fn fullscreen(window: &Window, stream: &EventStream) {
    use objc2_app_kit::{NSApplication, NSWindowStyleMask};
    let app = NSApplication::sharedApplication(objc2::MainThreadMarker::new().unwrap());
    let find = |title: &str| {
        app.windows()
            .iter()
            .find(|w| w.title().to_string() == title)
            .unwrap()
    };
    let native = find("Reml A");
    let other = find("Reml B");
    let full = || native.styleMask().contains(NSWindowStyleMask::FullScreen);
    assert!(!full());
    assert!(!window.is_fullscreen().unwrap());
    struct Probe {
        held: bool,
        updates: usize,
        lost: bool,
    }
    impl Delegate<u8> for Probe {
        fn event(&mut self, e: &Event) -> Result<Control, GuiError> {
            self.lost |= e.input == Input::Focus(false);
            Ok(Control::Continue)
        }
        fn update(&mut self, _: u128, input: &game::Input<u8>) {
            self.held = input.held.contains(&1);
            self.updates += 1;
        }
        fn draw(&mut self, _: &Window) -> Result<Control, GuiError> {
            Ok(Control::Continue)
        }
    }
    for (step, target) in [true, false, false].into_iter().enumerate() {
        assert!(native.isKeyWindow());
        let mut game = Game::default();
        let key = Button::Key(124);
        game.bind(key, 1);
        game.schedule(Duration::ZERO, game::Event::Button(key, true))
            .unwrap();
        let mut runner = game.runner(window, stream).unwrap();
        let mut probe = Probe {
            held: false,
            updates: 0,
            lost: false,
        };
        let deadline = Instant::now() + Duration::from_secs(8);
        let mut poll = |probe: &mut Probe| {
            assert!(
                Instant::now() < deadline,
                "切替 {step} の応答を待機中に期限を超過"
            );
            assert!(runner.poll(probe).unwrap().is_some());
            std::thread::sleep(Duration::from_millis(2));
        };
        while !probe.held {
            poll(&mut probe);
        }
        let before = probe.updates;
        if step == 2 {
            other.makeKeyAndOrderFront(None);
            while !probe.lost || !other.isKeyWindow() {
                poll(&mut probe);
            }
            native.makeKeyAndOrderFront(None);
        } else {
            window.request_fullscreen(target).unwrap();
        }
        // styleMask はアニメーションの途中で変わるため、遷移が落ち着くまで受信する。
        let settle = Instant::now() + Duration::from_millis(1200);
        while full() != target
            || !native.isKeyWindow()
            || probe.updates == before
            || Instant::now() < settle
        {
            poll(&mut probe);
        }
        assert_eq!(window.is_fullscreen().unwrap(), target);
        assert!(!probe.held, "切替 {step} で保持入力が残りました");
        println!("切替 {step} 全画面={target} 保持入力の解除を確認");
    }
}
