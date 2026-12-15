//! Wayland と Win32 で、待機・合成入力・描画命令の提出までを計測する。
use reml_contracts::stdlib::v3::GUI_SYSTEM_MASK;
use reml_runtime::{profile_gui::*, with_native_launch_capabilities};
use std::time::{Duration, Instant};
#[cfg(target_os = "linux")]
#[path = "wayland_mozc.rs"]
mod mozc;
#[cfg(windows)]
#[path = "windows_metrics.rs"]
mod windows_metrics;

extern "C" {
    fn reml_capture_graphics_launch_v4(mask: u64) -> u64;
    fn reml_release_launch_capabilities_v1(launch: u64);
}

#[cfg(target_os = "linux")]
fn usage() -> libc::rusage {
    let mut out = std::mem::MaybeUninit::uninit();
    // SAFETY: 成功時にカーネルが初期化した値だけを返す。
    unsafe {
        assert_eq!(libc::getrusage(libc::RUSAGE_SELF, out.as_mut_ptr()), 0);
        out.assume_init()
    }
}

fn report(label: &str, mut values: Vec<Duration>) {
    assert_eq!(values.len(), 120);
    values.sort_unstable();
    let ms = |p: usize| values[(p * values.len()).div_ceil(100) - 1].as_secs_f64() * 1000.;
    println!(
        "計測 {label} n=120 中央値={:.3}ms p95={:.3}ms",
        ms(50),
        ms(95)
    );
}

struct Trial {
    label: frame::TextId,
    ticks: u128,
    samples: Vec<Duration>,
}

impl Trial {
    fn paint(&self, window: &Window, x: u128) -> Result<(), GuiError> {
        self.paint_with(window, x, || ()).map(|_| ())
    }

    fn paint_with<T>(
        &self,
        window: &Window,
        x: u128,
        mut mark: impl FnMut() -> T,
    ) -> Result<(T, T), GuiError> {
        Ok(window
            .with_frame(None, |canvas| {
                let entered = mark();
                canvas.fill(0., 0., 192., 128., 0xff112244);
                canvas.fill((x % 160) as f32, 60., 20., 20., 0xffffcc00);
                canvas.text(self.label, 8., 28., 0xffffffff)?;
                Ok((entered, mark()))
            })?
            .expect("表示中の窓"))
    }
}

impl game::Delegate<()> for Trial {
    fn event(&mut self, _: &Event) -> Result<game::Control, GuiError> {
        Ok(game::Control::Continue)
    }
    fn update(&mut self, tick: u128, _: &game::Input<()>) {
        self.ticks = tick;
    }
    fn draw(&mut self, window: &Window) -> Result<game::Control, GuiError> {
        let start = Instant::now();
        self.paint(window, self.ticks)?;
        self.samples.push(start.elapsed());
        Ok(if self.samples.len() == 128 {
            game::Control::Stop
        } else {
            game::Control::Continue
        })
    }
}

fn drain(stream: &EventStream, duration: Duration, mut observe: impl FnMut(Event)) {
    let until = Instant::now() + duration;
    loop {
        match stream.receive(Wait::Until(until)).unwrap() {
            Received::Empty => break,
            Received::Event(event) => observe(event),
            Received::End => panic!("計測中にイベント列が終了しました"),
        }
    }
}

#[cfg(target_os = "linux")]
fn check_sound(stream: &EventStream) {
    // 測定値とは分離し、仮想出力でのみ再生する。
    assert_eq!(std::env::var("ALSOFT_DRIVERS").as_deref(), Ok("null"));
    let mut sound = game::Sound::new(&super::wav()).expect("OpenAL Soft と PCM の初期化");
    assert!(sound.play());
    drain(stream, Duration::from_millis(100), |_| {});
    assert!(sound.pause());
    drain(stream, Duration::from_millis(1200), |_| {});
    assert!(sound.resume());
    assert!(!sound.resume());
    drain(stream, Duration::from_millis(1400), |_| {});
    assert!(!sound.pause(), "描画がなくても再生が完了する");
    assert!(sound.play());
    drop(sound);
    println!("音声の休止、復帰、自然終了、再生中の破棄を確認");
}

pub(super) fn run() {
    let start = Instant::now();
    let launch = with_native_launch_capabilities("gui@experimental".into(), || unsafe {
        reml_capture_graphics_launch_v4(GUI_SYSTEM_MASK)
    });
    let app = application_from_launch(
        launch,
        ApplicationOptions {
            identifier: "dev.reml.measure".into(),
            display_name: "計測".into(),
            background: false,
        },
    );
    unsafe { reml_release_launch_capabilities_v1(launch) };
    let mut app = app.unwrap();
    let initialized = Instant::now();
    #[cfg(reml_gui_gpu)]
    // SAFETY: 実行物と同じ構成で照合した試験用の描画ライブラリを使う。
    unsafe { app.install_build_egl() }.unwrap();
    let installed = Instant::now();
    let stream = events(&app).unwrap();
    #[cfg(target_os = "linux")]
    if std::env::var("REML_TEST_GUI_MOZC").as_deref() == Ok("1") {
        return mozc::run(app, stream);
    }
    let window = window(
        &mut app,
        &WindowOptions {
            title: "得点".into(),
            width: 192,
            height: 128,
            visible: true,
        },
    )
    .unwrap();
    let opened = Instant::now();
    let wanted = if cfg!(reml_gui_gpu) {
        Renderer::Gpu
    } else {
        Renderer::Cpu
    };
    let actual = window
        .configure_renderer(Usage::Game, Some(wanted))
        .unwrap();
    assert_eq!(actual.renderer, wanted);
    let selected = Instant::now();
    let label = window
        .with_resources(|r| {
            let font = r.font(None, 16.)?;
            r.text(font, "得点 42")
        })
        .unwrap();
    let mut trial = Trial {
        label,
        ticks: 0,
        samples: Vec::with_capacity(128),
    };
    let ready = Instant::now();
    trial.paint(&window, 0).unwrap();
    let presented = Instant::now();
    let ms = |a: Instant, b: Instant| b.duration_since(a).as_secs_f64() * 1000.;
    println!(
        "計測 {:?} 初回提示要求={:.3}ms",
        wanted,
        ms(start, presented)
    );
    println!(
        "計測 初回内訳 アプリ={:.3}ms EGL設定={:.3}ms 窓={:.3}ms 描画方式={:.3}ms 文字={:.3}ms 描画={:.3}ms",
        ms(start, initialized),
        ms(initialized, installed),
        ms(installed, opened),
        ms(opened, selected),
        ms(selected, ready),
        ms(ready, presented)
    );
    let mut size = None;
    drain(&stream, Duration::from_millis(500), |e| {
        if let Input::Resize {
            width,
            height,
            scale,
        } = e.input
        {
            size = Some((width, height, scale));
            trial.paint(&window, 0).unwrap();
        }
    });
    #[cfg(target_os = "linux")]
    assert_eq!(size, Some((384, 256, 2.)));
    #[cfg(windows)]
    windows_metrics::check_size(size);
    #[cfg(target_os = "linux")]
    let before = usage();
    let mut events = 0;
    let mut redraws = 0;
    let mut wakes = 0;
    drain(&stream, Duration::from_secs(2), |e| {
        events += 1;
        if e.input == Input::Redraw {
            redraws += 1;
        }
        if e.input == Input::Wake {
            wakes += 1;
        }
    });
    #[cfg(windows)]
    println!("計測 待機2秒 イベント={events} 再描画={redraws} 起床通知={wakes}");
    #[cfg(target_os = "linux")]
    let after = usage();
    #[cfg(target_os = "linux")]
    println!("計測 待機2秒 イベント={events} 再描画={redraws} 起床通知={wakes} 自発的切替={} 非自発的切替={}",
        after.ru_nvcsw - before.ru_nvcsw, after.ru_nivcsw - before.ru_nivcsw);
    let waker = stream.waker();
    let mut intervals = Vec::with_capacity(120);
    for i in 0..120 {
        let start = Instant::now();
        waker.wake().unwrap();
        let deadline = start + Duration::from_secs(2);
        loop {
            let Received::Event(e) = stream.receive(Wait::Until(deadline)).unwrap() else {
                panic!("起床通知が届きませんでした");
            };
            if e.input == Input::Wake {
                break;
            }
        }
        let received = Instant::now();
        let (entered, recorded) = trial.paint_with(&window, i, Instant::now).unwrap();
        let returned = Instant::now();
        let phases = [
            received - start,
            entered - received,
            recorded - entered,
            returned - recorded,
        ];
        let total = returned - start;
        assert_eq!(phases.iter().sum::<Duration>(), total);
        intervals.push((total, phases));
        drain(&stream, Duration::from_millis(20), |_| {});
    }
    report(
        "合成起床から提示要求",
        intervals.iter().map(|row| row.0).collect(),
    );
    // 提示要求には Reskia の命令実行と Wayland または EGL の処理を含む。
    for (i, label) in [
        "起床から受信",
        "受信から描画開始",
        "命令記録",
        "命令実行から提示要求",
    ]
    .iter()
    .enumerate()
    {
        report(label, intervals.iter().map(|row| row.1[i]).collect());
    }
    // 区間ごとの p95 の合計は全体の p95 と一致しない。該当する1回の内訳も残す。
    intervals.sort_by_key(|row| row.0);
    let (total, phases) = intervals[(95 * intervals.len()).div_ceil(100) - 1];
    let [receive, prepare, record, submit] = phases.map(|v| v.as_secs_f64() * 1000.);
    println!("計測 合成起床p95の内訳 合計={:.3}ms 受信={receive:.3}ms 準備={prepare:.3}ms 記録={record:.3}ms 実行と提示要求={submit:.3}ms", total.as_secs_f64()*1000.);
    window.redraw().unwrap();
    let skipped = game::Game::default()
        .run(&window, &stream, &mut trial)
        .unwrap();
    assert!(trial.ticks > 0);
    #[cfg(target_os = "linux")]
    let peak = usage().ru_maxrss;
    #[cfg(windows)]
    let peak = windows_metrics::peak_kib();
    println!(
        "計測 更新={} 省略={skipped} 最大常駐量={}KiB",
        trial.ticks, peak
    );
    report("ゲーム描画", trial.samples.split_off(8));
    #[cfg(target_os = "linux")]
    if std::env::var("REML_TEST_GUI_AUDIO").as_deref() == Ok("1") {
        check_sound(&stream);
    }
    close(app).unwrap();
}
