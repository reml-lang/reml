//! 専用の Sway、Fcitx 5 と Mozc で、実際の変換を2窓から受ける。
use super::*;

fn open(app: &mut Application, title: &str) -> Window {
    let view = window(
        app,
        &WindowOptions {
            title: title.into(),
            width: 360,
            height: 160,
            visible: true,
        },
    )
    .unwrap();
    view.configure_renderer(Usage::Game, Some(Renderer::Cpu))
        .unwrap();
    view
}

fn paint(view: &Window, text: &str, x: f32) {
    let (font, label) = view
        .with_resources(|r| {
            let font = r.font(None, 16.)?;
            Ok((font, r.text(font, text)?))
        })
        .unwrap();
    view.with_frame(None, |canvas| {
        canvas.fill(0., 0., 360., 160., 0xffffffff);
        canvas.text(label, x, 26., 0xff182144)
    })
    .unwrap();
    view.with_resources(|r| Ok(r.remove_text(label) && r.remove_font(font)))
        .unwrap();
}

pub(super) fn run(mut app: Application, stream: EventStream) {
    let bounds = frame::Rect {
        x: 10.,
        y: 8.,
        width: 252.,
        height: 30.,
    };
    let other = open(&mut app, "Second");
    paint(&other, "別", 10.);
    let second = edit::Field::new(edit::Document::new("別", 64).unwrap());
    other.set_text_field(Some(&second), bounds, 16.).unwrap();
    let first = open(&mut app, "First");
    paint(&first, "入力", 10.);
    let field = edit::Field::new(edit::Document::new("", 64).unwrap());
    first.set_text_field(Some(&field), bounds, 16.).unwrap();
    let mut before = field.snapshot();
    let deadline = Instant::now() + Duration::from_secs(24);
    let mut marked = false;
    let mut converted = false;
    println!("入力開始");
    while Instant::now() < deadline {
        let Received::Event(event) = stream.receive(Wait::Until(deadline)).unwrap() else {
            break;
        };
        let current = field.snapshot();
        if current != before {
            let visible = current.visible();
            if current.preedit.is_some() && visible == "にほんご" && !marked {
                assert_eq!(current.body_revision, 0);
                first
                    .set_text_field(Some(&field), frame::Rect { x: 16., ..bounds }, 16.)
                    .unwrap();
                assert_eq!(current, field.snapshot());
                marked = true;
                println!("再配置完了");
            }
            if current.preedit.is_some() && visible == "日本語" {
                converted = true;
                println!("候補を確認");
            }
            paint(&first, &visible, if marked { 16. } else { 10. });
            before = current;
        }
        assert_eq!(second.snapshot().text, "別");
        if before.text == "日本語" && before.preedit.is_none() {
            break;
        }
        if matches!(event.input, Input::InputLost { .. }) {
            panic!("入力を喪失しました");
        }
    }
    assert!(marked && converted);
    drain(&stream, Duration::from_millis(300), |_| {});
    assert_eq!(field.snapshot().text, "日本語");
    assert_eq!(field.snapshot().body_revision, 1);
    assert_eq!(second.snapshot().text, "別");
    assert!(first.undo_text().unwrap());
    assert_eq!(field.snapshot().text, "");
    assert!(!first.undo_text().unwrap());
    println!("確定と Undo を確認");
    let mut pending = false;
    let mut moved = false;
    while Instant::now() < deadline {
        let Received::Event(event) = stream.receive(Wait::Until(deadline)).unwrap() else {
            break;
        };
        let current = field.snapshot();
        let target = second.snapshot();
        if !pending && current.preedit.is_some() && current.visible() == "あ" {
            pending = true;
            println!("切替準備");
        }
        if pending && event.window == Some(other.key()) && event.input == Input::Focus(true) {
            moved = true;
            println!("別窓に移動");
        }
        assert!(!target.visible().contains("あ"));
        if target.body_revision != 0 {
            break;
        }
    }
    assert!(pending && moved);
    drain(&stream, Duration::from_millis(250), |_| {});
    let target = second.snapshot();
    assert_eq!(target.body_revision, 1);
    assert_eq!(target.text, "別い");
    assert!(target.preedit.is_none());
    assert!(field.snapshot().preedit.is_none());
    assert_eq!(field.snapshot().text, "");
    println!("2窓の入力を確認");
    close(app).unwrap();
}
