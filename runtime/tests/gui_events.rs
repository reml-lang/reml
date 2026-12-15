//! 実窓の比較用。REML_TEST_GUI_EVENTS=1 のときだけ実際の窓を作る。
#[cfg(all(
    reml_gui_canvas,
    any(
        all(target_os = "linux", target_env = "gnu", target_arch = "aarch64"),
        all(windows, target_env = "msvc", target_arch = "x86_64")
    )
))]
#[path = "gui_events/desktop.rs"]
mod desktop;
#[cfg(all(reml_gui_canvas, target_os = "macos", target_arch = "aarch64"))]
#[path = "gui_events/game.rs"]
mod game_test;
#[cfg(all(
    reml_gui_canvas,
    reml_gui_desktop,
    target_arch = "aarch64",
    any(target_os = "macos", target_env = "gnu")
))]
/// 実際の音量を変えず、1秒間の無音の PCM を再生する。
fn wav() -> Vec<u8> {
    let mut data = b"RIFF".to_vec();
    data.extend(96036u32.to_le_bytes());
    data.extend(b"WAVEfmt ");
    data.extend(16u32.to_le_bytes());
    data.extend([1, 0, 1, 0]);
    data.extend(48000u32.to_le_bytes());
    data.extend(96000u32.to_le_bytes());
    data.extend([2, 0, 16, 0]);
    data.extend(b"data");
    data.extend(96000u32.to_le_bytes());
    data.resize(96044, 0);
    data
}

fn main() {
    #[cfg(all(reml_gui_canvas, reml_audio, target_os = "macos", target_arch = "aarch64"))]
    if let Ok(route) = std::env::var("REML_TEST_GAME_SOUND") {
        objc2::rc::autoreleasepool(|_| game_test::check_sound(&route));
        return;
    }
    if std::env::var("REML_TEST_GUI_EVENTS").as_deref() != Ok("1") {
        eprintln!("実窓イベント試験を省略。REML_TEST_GUI_EVENTS=1 で実行できます");
        return;
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    objc2::rc::autoreleasepool(|_| live::run());
    #[cfg(all(
        reml_gui_canvas,
        any(
            all(target_os = "linux", target_env = "gnu", target_arch = "aarch64"),
            all(windows, target_env = "msvc", target_arch = "x86_64")
        )
    ))]
    desktop::run();
    #[cfg(not(any(
        all(target_os = "macos", target_arch = "aarch64"),
        all(
            reml_gui_canvas,
            any(
                all(target_os = "linux", target_env = "gnu", target_arch = "aarch64"),
                all(windows, target_env = "msvc", target_arch = "x86_64")
            )
        )
    )))]
    panic!("この OS の実窓イベント試験は未対応です");
}
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod live {
    use reml_contracts::stdlib::v3::GUI_SYSTEM_MASK;
    use reml_runtime::{profile_gui::*, with_native_launch_capabilities};
    use std::time::{Duration, Instant};

    extern "C" {
        fn reml_capture_graphics_launch_v4(mask: u64) -> u64;
        fn reml_release_launch_capabilities_v1(launch: u64);
    }
    fn open(grants: &str, mask: u64) -> Result<Application, GuiError> {
        let launch = with_native_launch_capabilities(grants.to_owned(), || unsafe {
            reml_capture_graphics_launch_v4(mask)
        });
        let result = application_from_launch(
            launch,
            ApplicationOptions {
                identifier: "reml.tests.events".into(),
                display_name: "実窓".into(),
                background: !cfg!(reml_gui_canvas),
            },
        );
        unsafe {
            reml_release_launch_capabilities_v1(launch);
        }
        result
    }

    fn until(s: &EventStream, condition: impl Fn(&Event) -> bool) -> Event {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let Received::Event(e) = s.receive(Wait::Until(deadline)).unwrap() else {
                panic!("実窓の通知を受信できません")
            };
            if condition(&e) {
                return e;
            }
            assert!(Instant::now() < deadline);
        }
    }

    // nextEvent の待機中に UI スレッドで発生する通知には、元になる NSEvent がない。
    fn main_queue_wake(stream: &EventStream) {
        use std::ffi::c_void;
        extern "C" {
            static _dispatch_main_q: u8;
            fn dispatch_time(when: u64, delta: i64) -> u64;
            fn dispatch_after_f(
                when: u64,
                queue: *const u8,
                data: *mut c_void,
                callback: extern "C" fn(*mut c_void),
            );
        }
        extern "C" fn post(data: *mut c_void) {
            // SAFETY: dispatch_after_f が一度だけ呼ぶ。通知先のアプリは弱参照。
            let waker = unsafe { Box::from_raw(data.cast::<Waker>()) };
            let _ = waker.wake();
        }
        // 起動時の描画など、待機を偶然解く別のイベントを先に処理する。
        let settle = Instant::now() + Duration::from_millis(400);
        while Instant::now() < settle {
            assert_ne!(stream.receive(Wait::Until(settle)).unwrap(), Received::End);
        }
        let start = Instant::now();
        // SAFETY: 静的なメインキューに Box を移し、借用は残さない。
        unsafe {
            dispatch_after_f(
                dispatch_time(0, 50_000_000),
                std::ptr::addr_of!(_dispatch_main_q),
                Box::into_raw(Box::new(stream.waker())).cast(),
                post,
            );
        }
        until(stream, |e| e.input == Input::Wake);
        let delay = start.elapsed();
        println!("メインキューからの起床 {delay:?}");
        assert!(
            delay < Duration::from_secs(2),
            "通知後も AppKit が受信期限まで待機しました"
        );
    }

    #[cfg(reml_gui_canvas)]
    pub(super) fn measuring() -> bool {
        std::env::var("REML_GUI_MEASURE").as_deref() == Ok("1")
    }

    #[cfg(reml_gui_canvas)]
    pub(super) fn report(label: &str, times: &mut [Duration]) {
        if times.is_empty() {
            return;
        }
        times.sort_unstable();
        let us = |p: usize| times[(times.len() * p).div_ceil(100) - 1].as_secs_f64() * 1e6;
        println!(
            "計測 {label} n={} p50={:.1}us p95={:.1}us",
            times.len(),
            us(50),
            us(95)
        );
    }

    #[cfg(reml_gui_canvas)]
    fn usage() -> libc::rusage_info_v0 {
        let mut info = std::mem::MaybeUninit::<libc::rusage_info_v0>::uninit();
        // SAFETY: V0 用の領域を確保し、同じプロセスの照会に成功したときだけ読む。
        unsafe {
            let status = libc::proc_pid_rusage(
                libc::getpid(),
                libc::RUSAGE_INFO_V0,
                info.as_mut_ptr().cast(),
            );
            assert_eq!(
                status,
                0,
                "起床の計測に失敗 {}",
                std::io::Error::last_os_error()
            );
            info.assume_init()
        }
    }

    #[cfg(reml_gui_canvas)]
    fn idle(stream: &EventStream) {
        let settle = Instant::now() + Duration::from_millis(250);
        while Instant::now() < settle {
            assert_ne!(stream.receive(Wait::Until(settle)).unwrap(), Received::End);
        }
        let before = usage();
        let start = Instant::now();
        let deadline = start + Duration::from_secs(2);
        let (mut events, mut redraws, mut wakes) = (0, 0, 0);
        while Instant::now() < deadline {
            match stream.receive(Wait::Until(deadline)).unwrap() {
                Received::Event(e) => {
                    events += 1;
                    redraws += usize::from(e.input == Input::Redraw);
                    wakes += usize::from(e.input == Input::Wake);
                }
                Received::Empty => (),
                Received::End => panic!("待機中に終了しました"),
            }
        }
        let elapsed = start.elapsed();
        let after = usage();
        println!("計測 待機={elapsed:?} イベント={events} 再描画={redraws} 明示起床={wakes}");
        // 期限到達時を含むプロセス全体の値。イベント処理回数とは別に記録する。
        println!(
            "計測 割り込み起床={} パッケージ休止からの起床={} 待機後の常駐バイト={}",
            after.ri_interrupt_wkups - before.ri_interrupt_wkups,
            after.ri_pkg_idle_wkups - before.ri_pkg_idle_wkups,
            after.ri_resident_size,
        );
    }

    #[cfg(reml_gui_canvas)]
    fn input(s: &EventStream, window: &Window, measure: bool) {
        use objc2::{rc::Retained, MainThreadMarker};
        use objc2_app_kit::NSApplication;
        use std::ffi::{c_char, c_void};
        extern "C" {
            fn libcocoa_key_event(
                window: *const c_void,
                characters: *const c_char,
                code: u16,
                down: bool,
                repeat: bool,
            ) -> *mut c_void;
            fn libcocoa_window_send_event(window: *const c_void, event: *mut c_void) -> bool;
            fn libcocoa_release(value: *mut c_void);
        }
        let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
        let windows = app.windows();
        let native = windows
            .iter()
            .find(|w| w.title().to_string() == "Reml A")
            .unwrap();
        extern "C" {
            fn libcocoa_application_activate();
        }
        // AppKit はキーウィンドウ内の firstResponder だけで文字入力を認める。
        unsafe {
            libcocoa_application_activate();
        }
        native.makeKeyAndOrderFront(None);
        let deadline = Instant::now() + Duration::from_secs(3);
        while !native.isKeyWindow() {
            assert!(Instant::now() < deadline, "試験窓にフォーカスを移せません");
            s.receive(Wait::Until(Instant::now() + Duration::from_millis(20)))
                .unwrap();
        }
        let ptr = Retained::as_ptr(&native).cast();
        // SAFETY: 保持中の窓へ試験イベントを送る。解放後にキューの所有文字列を検査する。
        let mut samples = Vec::new();
        for pressed in [true, false]
            .into_iter()
            .cycle()
            .take(if measure { 100 } else { 2 })
        {
            let start = Instant::now();
            unsafe {
                let event = libcocoa_key_event(ptr, c"あ".as_ptr(), 0, pressed, false);
                assert!(!event.is_null());
                assert!(libcocoa_window_send_event(ptr, event));
                libcocoa_release(event);
            }
            let e = until(s, |e| matches!(e.input, Input::Key { .. }));
            assert_eq!(e.window, Some(window.key()));
            assert!(
                matches!(e.input,Input::Key{characters,down,..} if characters=="あ" && down == pressed)
            );
            if measure {
                window
                    .with_frame(None, |c| {
                        c.fill(
                            0.,
                            0.,
                            180.,
                            90.,
                            if pressed { 0xff112544 } else { 0xff193060 },
                        );
                        Ok(())
                    })
                    .unwrap()
                    .unwrap();
                samples.push(start.elapsed());
            }
        }
        report("合成キー生成から CPU 提示要求まで", &mut samples);
    }

    #[cfg(reml_gui_canvas)]
    fn paint(app: &Application, a: &Window, b: &Window, stream: &EventStream) {
        // 同じ位置に生成した2窓が互いを覆うと AppKit は背後の描画を延期する。
        let windows = objc2_app_kit::NSApplication::sharedApplication(
            objc2::MainThreadMarker::new().unwrap(),
        )
        .windows();
        let second = windows
            .iter()
            .find(|w| w.title().to_string() == "Reml B")
            .unwrap();
        let mut origin = second.frame().origin;
        origin.x += 220.;
        second.setFrameOrigin(origin);
        let presented = |previous| {
            let deadline = Instant::now() + Duration::from_secs(2);
            loop {
                let value = a.cpu_presentation().unwrap().unwrap();
                if value.count > previous || Instant::now() >= deadline {
                    break value;
                }
                stream
                    .receive(Wait::Until(Instant::now() + Duration::from_millis(16)))
                    .unwrap();
            }
        };
        use reml_runtime::profile_gui::frame::{Canvas, FrameError, Rect};
        assert_eq!(
            b.configure_renderer(Usage::Game, None).unwrap_err().code,
            "profile.gui.gpu_unavailable"
        );
        let bundled = option_env!("REML_GUI_EGL").is_some_and(|s| s.starts_with("bundle:"));
        #[cfg(reml_gui_gpu)]
        if bundled {
            // SAFETY: 移設試験の固定版だけを使い、試験中は同梱物を変更しない。
            unsafe { app.install_build_egl() }.unwrap();
        } else if let Some(path) = std::env::var_os("REML_GUI_EGL") {
            // SAFETY: 実窓試験で開発者が検証して指定した EGL を使う。
            unsafe {
                app.install_egl(std::path::Path::new(&path)).unwrap();
            }
        }
        #[cfg(not(reml_gui_gpu))]
        let _ = app;
        let selected = b
            .configure_renderer(Usage::Game, Some(Renderer::Auto))
            .unwrap();
        if cfg!(reml_gui_gpu) && (bundled || std::env::var_os("REML_GUI_EGL").is_some()) {
            assert_eq!(
                selected,
                Selection {
                    renderer: Renderer::Gpu,
                    reason: Reason::AutoGpu
                }
            );
        } else {
            assert_eq!(
                selected,
                Selection {
                    renderer: Renderer::Cpu,
                    reason: Reason::GpuUnavailable
                }
            );
        }
        let mut samples = Vec::new();
        for window in [a, b] {
            let text = window
                .with_resources(|r| {
                    let font = r.font(None, 15.)?;
                    r.text(font, "得点 42")
                })
                .unwrap();
            let scene = |canvas: &mut Canvas<'_>| {
                canvas.fill(0., 0., 180., 90., 0xff0000ff);
                canvas.fill(8., 8., 16., 16., 0xffff0000);
                canvas.text(text, 8., 56., 0xffffffff)
            };
            assert_eq!(window.with_frame(None, scene), Ok(Some(())));
            if measuring() {
                for _ in 0..120 {
                    let now = Instant::now();
                    assert_eq!(window.with_frame(None, scene), Ok(Some(())));
                    samples.push(now.elapsed());
                }
                report(
                    if window.key() == a.key() {
                        "矩形と文字 A"
                    } else {
                        "矩形と文字 B"
                    },
                    &mut samples,
                );
                samples.clear();
            }
            assert_eq!(
                window
                    .with_frame(None, |_| -> Result<(), FrameError> {
                        Err(FrameError::Cancelled)
                    })
                    .unwrap_err()
                    .code,
                "profile.gui.cancelled"
            );
            assert_eq!(window.with_frame(None, scene), Ok(Some(())));
            assert_eq!(
                window
                    .configure_renderer(Usage::Game, Some(Renderer::Cpu))
                    .unwrap_err()
                    .code,
                "profile.gui.busy"
            );
        }
        // 長い描画試験では AppKit が途中の全画面更新を表示済みの場合がある。
        // 最後に提出した全体更新の通知を待ってから、部分更新の範囲を調べる。
        let previous = a.cpu_presentation().unwrap().unwrap().count;
        a.with_frame(None, |c| {
            c.fill(0., 0., 180., 90., 0xff0000ff);
            Ok(())
        })
        .unwrap()
        .unwrap();
        let first = presented(previous);
        assert!(first.count > 0, "CPU 画素の表示が必要です");
        let area = Rect {
            x: 8.,
            y: 8.,
            width: 16.,
            height: 16.,
        };
        assert_eq!(
            a.with_frame(Some(area), |c| {
                c.fill(8., 8., 16., 16., 0xff00ff00);
                Ok(())
            }),
            Ok(Some(()))
        );
        let last = presented(first.count);
        println!("CPU の提示 {first:?} 部分更新 {last:?} ゲーム窓 {selected:?}");
        assert!(last.count > first.count && last.pixels.width < first.pixels.width);
        #[cfg(reml_gui_gpu)]
        if selected.renderer == Renderer::Gpu {
            assert!(b.cpu_presentation().unwrap().is_none());
            app.recover_gpu().unwrap();
            assert_eq!(
                b.with_frame(None, |c| {
                    c.fill(0., 0., 180., 90., 0xff0000ff);
                    Ok(())
                }),
                Ok(Some(()))
            );
        }
    }

    #[cfg(reml_gui_ax)]
    fn ticket(window: &Window, stream: &EventStream) {
        use objc2::{msg_send, rc::Retained, runtime::AnyObject, sel, MainThreadMarker};
        use objc2_app_kit::NSApplication;
        use objc2_foundation::{NSArray, NSString};
        use ui::{Action, Direction, Key, Pointer, Size, Ui, View};
        let size = Size {
            width: 180.,
            height: 90.,
        };
        let mut ui = Ui::new().unwrap();
        let mut count = 1;
        let mut totals = vec![800];
        let mut samples = Vec::new();
        for step in 0..4 {
            let start = Instant::now();
            let total = count * 800 - if count == 4 { 400 } else { 0 };
            let row = Size {
                width: 180.,
                height: 45.,
            };
            ui.rebuild(
                size,
                View::group(
                    Direction::Column,
                    vec![
                        View::item(1, format!("{count}枚 {total}円"), None, row),
                        View::item(2, "増やす", Some(1), row),
                    ],
                ),
            )
            .unwrap();
            let labels = window
                .with_resources(|r| {
                    let font = r.font(None, 15.)?;
                    let labels = ui
                        .components()
                        .map(|c| r.text(font, c.label))
                        .collect::<Result<Vec<_>, _>>()?;
                    Ok((font, labels))
                })
                .unwrap();
            window
                .with_frame(None, |canvas| {
                    ui.paint(canvas, |canvas, c| {
                        let r = c.bounds;
                        canvas.fill(
                            r.x,
                            r.y,
                            r.width,
                            r.height,
                            if c.actionable { 0xff283978 } else { 0xfffffaf0 },
                        );
                        canvas.text(
                            labels.1[c.key as usize - 1],
                            10.,
                            r.y + 26.,
                            if c.actionable { 0xffffffff } else { 0xff182144 },
                        )
                    })
                })
                .unwrap()
                .unwrap();
            window
                .with_resources(|r| Ok(r.remove_font(labels.0)))
                .unwrap();
            window.publish("星の劇場", &ui).unwrap();
            if measuring() {
                samples.push(start.elapsed());
            }
            let action = match step {
                0 => {
                    ui.input(Action::Pointer(Pointer::Down, 40., 62.));
                    Action::Pointer(Pointer::Up, 40., 62.)
                }
                1 => {
                    ui.input(Action::Key {
                        key: Key::Enter,
                        down: true,
                        repeat: false,
                    });
                    Action::Key {
                        key: Key::Enter,
                        down: false,
                        repeat: false,
                    }
                }
                2 => {
                    let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
                    let native = app
                        .windows()
                        .iter()
                        .find(|w| w.title().to_string() == "Reml A")
                        .unwrap();
                    let mut pending =
                        vec![unsafe { Retained::cast_unchecked::<AnyObject>(native) }];
                    let mut names = Vec::new();
                    let mut pressed = false;
                    // SAFETY: 自プロセスの試験用 NSWindow の公開子だけをたどる。
                    while let Some(node) = pending.pop() {
                        assert!(names.len() < 256);
                        unsafe {
                            let name: Option<Retained<NSString>> =
                                if node.class().responds_to(sel!(accessibilityLabel)) {
                                    msg_send![&*node, accessibilityLabel]
                                } else {
                                    None
                                };
                            let title: Option<Retained<NSString>> =
                                name.filter(|s| !s.is_empty()).or_else(|| {
                                    if node.class().responds_to(sel!(accessibilityTitle)) {
                                        msg_send![&*node, accessibilityTitle]
                                    } else {
                                        None
                                    }
                                });
                            let role: Option<Retained<NSString>> =
                                if node.class().responds_to(sel!(accessibilityRole)) {
                                    msg_send![&*node, accessibilityRole]
                                } else {
                                    None
                                };
                            names.push((
                                node.class().name().to_owned(),
                                role.map(|s| s.to_string()),
                                title.map(|s| s.to_string()),
                            ));
                            if names.last().unwrap().2.as_deref() == Some("増やす")
                                && names.last().unwrap().1.as_deref() == Some("AXButton")
                                && node.class().responds_to(sel!(accessibilityPerformPress))
                            {
                                pressed = msg_send![&*node, accessibilityPerformPress];
                                break;
                            }
                            if node.class().responds_to(sel!(accessibilityChildren)) {
                                let children: Option<Retained<NSArray<AnyObject>>> =
                                    msg_send![&*node, accessibilityChildren];
                                if let Some(children) = children {
                                    pending.extend(children.to_vec())
                                }
                            }
                        }
                    }
                    assert!(pressed, "公開ボタンが必要です {names:?}");
                    let end = Instant::now() + Duration::from_secs(3);
                    loop {
                        if let Some(action) = window.accessibility_action(&ui).unwrap() {
                            break action;
                        }
                        assert!(Instant::now() < end, "AX 操作が届きません");
                        stream
                            .receive(Wait::Until(Instant::now() + Duration::from_millis(15)))
                            .unwrap();
                    }
                }
                _ => break,
            };
            count += ui.input(action).message().unwrap();
            totals.push(count * 800 - if count == 4 { 400 } else { 0 });
            assert!(window.accessibility_action(&ui).unwrap().is_none());
        }
        assert_eq!(totals, [800, 1600, 2400, 2800]);
        report("チケット再構築から支援ツリー公開まで", &mut samples);
        println!("チケット画面のポインター・キー・AppKit の AXPress を確認 {totals:?}");
    }

    pub fn run() {
        assert_eq!(
            open("", GUI_SYSTEM_MASK).unwrap_err().kind,
            GuiErrorKind::Denied
        );
        assert_eq!(
            open("gui@experimental", 0).unwrap_err().kind,
            GuiErrorKind::ProviderMissing
        );
        #[cfg(reml_gui_canvas)]
        let start = Instant::now();
        let mut app = open("gui@experimental", GUI_SYSTEM_MASK).unwrap();
        let s = events(&app).unwrap();
        assert_eq!(events(&app).unwrap_err().kind, GuiErrorKind::LimitExceeded);
        let mut options = WindowOptions {
            title: "Reml A".into(),
            width: 180,
            height: 90,
            visible: true,
        };
        let a = window(&mut app, &options).unwrap();
        #[cfg(reml_gui_canvas)]
        {
            assert_eq!(
                a.configure_renderer(Usage::Gui, None).unwrap(),
                Selection {
                    renderer: Renderer::Cpu,
                    reason: Reason::Default
                }
            );
            if measuring() {
                a.with_frame(None, |c| {
                    c.fill(0., 0., 180., 90., 0xff112544);
                    Ok(())
                })
                .unwrap()
                .unwrap();
                println!(
                    "計測 アプリ初期化から CPU 初回提示要求まで={:?}",
                    start.elapsed()
                );
            }
        }
        options.title = "Reml B".into();
        let b = window(&mut app, &options).unwrap();
        let mut invalid = options.clone();
        invalid.width = 0;
        assert_eq!(
            window(&mut app, &invalid).unwrap_err().kind,
            GuiErrorKind::InvalidOptions
        );
        let other = b.clone();
        assert_eq!(
            std::thread::spawn(move || accessibility(&other).unwrap_err().kind)
                .join()
                .unwrap(),
            GuiErrorKind::WrongThread
        );
        assert!(!accessibility(&a).unwrap().root_role.is_empty());
        clipboard(&app).unwrap();
        until(&s, |e| matches!(e.input, Input::Redraw));
        let waker = s.waker();
        let task = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            waker.wake().unwrap();
        });
        let start = Instant::now();
        let wake = until(&s, |e| e.input == Input::Wake);
        assert_eq!(wake.window, None);
        assert!(start.elapsed() < Duration::from_secs(2));
        task.join().unwrap();
        main_queue_wake(&s);
        println!("2窓・権限・別スレッド・支援技術の照会・クリップボード・起床を確認");
        #[cfg(reml_gui_canvas)]
        {
            paint(&app, &a, &b, &s);
            // フォーカスを取得できない実行環境でも描画検査だけを独立して再現する。
            if std::env::var("REML_TEST_GUI_PAINT_ONLY").as_deref() == Ok("1") {
                if measuring() {
                    idle(&s);
                }
                drop((a, b));
                close(app).unwrap();
                assert_eq!(s.receive(Wait::Poll), Ok(Received::End));
                println!("描画、再作成と終了を確認。実キーの試験は対象外");
                return;
            }
            input(&s, &a, measuring());
            if measuring() {
                idle(&s);
            }
            if std::env::var("REML_TEST_GUI_FULLSCREEN").as_deref() == Ok("1") {
                crate::game_test::fullscreen(&a, &s);
            }
            crate::game_test::check(&a, &s, false);
            crate::game_test::check(&b, &s, true);
            input(&s, &a, false);
            let bounds = frame::Rect {
                x: 10.,
                y: 8.,
                width: 152.,
                height: 26.,
            };
            let field = edit::Field::new(edit::Document::new("", 64).unwrap());
            let other = edit::Field::new(edit::Document::new("別", 64).unwrap());
            a.set_text_field(Some(&field), bounds, 16.).unwrap();
            a.mark_text("にほんご").unwrap();
            a.set_text_field(Some(&field), frame::Rect { x: 12., ..bounds }, 16.)
                .unwrap();
            assert_eq!(field.snapshot().visible(), "にほんご");
            assert_eq!(field.snapshot().body_revision, 0);
            field.set_editable(false);
            assert!(a.set_text_field(Some(&other), bounds, 16.).is_err());
            assert!(field.snapshot().preedit.is_some());
            field.set_editable(true);
            a.cancel_text().unwrap();
            assert_eq!(field.snapshot().visible(), "");
            a.mark_text("日本語").unwrap();
            a.commit_text().unwrap();
            a.commit_text().unwrap();
            let saved = field.take_change().unwrap();
            assert_eq!(saved.state.body_revision, 1);
            assert_eq!(saved.state.text, "日本語");
            assert!(a.undo_text().unwrap() && !a.undo_text().unwrap());
            assert_eq!(field.snapshot().text, "");
            a.mark_text("日本語").unwrap();
            a.set_text_field(Some(&other), bounds, 16.).unwrap();
            assert_eq!(field.snapshot().text, "日本語");
            assert_eq!(other.snapshot().text, "別");
            a.set_text_field(None, bounds, 16.).unwrap();
            println!(
                "IME の未確定文字、再配置、確定拒否、取消、確定、Undo、入力欄の切り替えを確認"
            );
            #[cfg(reml_gui_ax)]
            ticket(&a, &s);
            a.set_revision(7).unwrap();
            let r = a.request_close().unwrap();
            assert_eq!(a.request_close().unwrap(), r);
            assert_eq!(
                until(&s, |e| e.input == Input::Close(r)).window,
                Some(a.key())
            );
            assert_eq!(b.reply(r, true), Ok(CloseAction::Ignore));
            for stale in [
                CloseRequest {
                    window: WindowKey {
                        generation: 2,
                        ..a.key()
                    },
                    ..r
                },
                CloseRequest {
                    serial: r.serial + 1,
                    ..r
                },
                CloseRequest { revision: 6, ..r },
            ] {
                assert_eq!(a.reply(stale, true), Ok(CloseAction::Ignore));
            }
            a.set_revision(8).unwrap();
            assert_eq!(a.reply(r, true), Ok(CloseAction::Cancel));
            let r2 = a.request_close().unwrap();
            assert_ne!(r.serial, r2.serial);
            assert_eq!(a.reply(r, true), Ok(CloseAction::Ignore));
            assert_eq!(a.reply(r2, true), Ok(CloseAction::Accept));
            assert_eq!(a.reply(r2, true), Ok(CloseAction::Ignore));
            assert_eq!(
                until(&s, |e| e.input == Input::Closed).window,
                Some(a.key())
            );
            assert_eq!(accessibility(&a).unwrap_err().kind, GuiErrorKind::Closed);
            assert!(!accessibility(&b).unwrap().root_role.is_empty());
            let rb = b.request_close().unwrap();
            assert_eq!(b.reply(rb, false), Ok(CloseAction::Cancel));
            b.redraw().unwrap();
            assert_eq!(
                until(&s, |e| e.input == Input::Redraw).window,
                Some(b.key())
            );
            println!("入力のコピー、閉鎖要求の照合、確定と取消を確認");
        }
        drop(a);
        drop(b);
        close(app).unwrap();
        assert_eq!(s.receive(Wait::Poll), Ok(Received::End));
        println!("終了通知を確認");
    }
}
