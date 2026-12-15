//! 実際の text-input-v3 通信をローカルソケット上で模擬する。
use crate::profile_gui::{
    edit::{Document, Edit, Field, Selection},
    frame::Rect,
    ime_wayland::Seat,
};
use std::{cell::RefCell, ffi::c_void, rc::Rc};

type Raw = *mut c_void;
#[repr(C)]
struct Connection {
    registry: Raw,
    name: u32,
    version: u32,
    seat: Raw,
    surface: Raw,
}
extern "C" {
    fn reml_text_start(out: *mut Connection) -> Raw;
    fn reml_text_step(test: Raw, step: u32) -> i32;
    fn reml_text_finish(test: Raw);
}

#[test]
fn wayland_preedit_commit_and_undo() {
    let mut doc = Document::new("A漢B", 128).unwrap();
    doc.apply(
        0,
        [Edit::Select(Selection {
            anchor: 4,
            cursor: 4,
        })],
    )
    .unwrap();
    let field = Field::new(doc);
    let events = Rc::new(RefCell::new(Vec::new()));
    let capture = events.clone();
    let bounds = Rect {
        x: 12.,
        y: 24.,
        width: 250.,
        height: 20.,
    };
    let mut c = std::mem::MaybeUninit::<Connection>::uninit();
    // SAFETY: 1本の試験スレッドで実行し、接続を破棄したあとにサーバーを終了する。
    unsafe {
        let server = reml_text_start(c.as_mut_ptr());
        let c = c.assume_init();
        assert!(matches!(Seat::new(c.registry, 0, 0, c.seat), Err(3)));
        let seat = Seat::new(c.registry, c.name, c.version, c.seat).unwrap();
        let binding = seat
            .bind(c.surface, &field, bounds, 16., move |b| {
                capture.borrow_mut().push(b)
            })
            .unwrap();
        assert!(matches!(
            seat.bind(c.surface, &field, bounds, 16., |_| {}),
            Err(4)
        ));
        binding.focus(true).unwrap();
        let x = reml_text_step(server, 0);
        assert!(x > 12);
        let marked = reml_text_step(server, 1);
        assert!(marked > x);
        let snapshot = field.snapshot();
        assert_eq!(snapshot.text, "A漢B");
        assert_eq!(snapshot.visible(), "A漢にほんB");
        assert_eq!(snapshot.body_revision, 0);
        reml_text_step(server, 2);
        assert_eq!(field.snapshot().text, "A日B");
        assert!(field.snapshot().preedit.is_none());
        assert_eq!(field.snapshot().body_revision, 1);
        assert_eq!(*events.borrow(), [false, true]);
        assert!(binding.undo().unwrap());
        assert_eq!(*events.borrow(), [false, true, true]);
        binding.layout(Rect { x: 32., ..bounds }, 16.).unwrap();
        assert_eq!(reml_text_step(server, 3), x + 20);
        assert_eq!(field.snapshot().text, "A漢B");
        binding.commit().unwrap();
        binding.cancel().unwrap();
        binding.focus(false).unwrap();
        drop(binding);
        assert!(!field.1.get());
        drop(seat);
        reml_text_finish(server);
    }
}
