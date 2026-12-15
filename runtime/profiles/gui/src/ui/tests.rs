use super::*;

#[test]
fn editor_and_scroll_keys_survive_rotation_but_not_removal() {
    use crate::profile_gui::edit::{Edit, Preedit, Selection};
    let mut ui = Ui::new().unwrap();
    let size = Size {
        width: 200.,
        height: 96.,
    };
    let list = |ids: &[u64], initial| {
        let mut root = View::group(
            Direction::Column,
            ids.iter()
                .map(|&key| {
                    let mut field = View::<u64>::item(key, "本文", None, BUTTON_SIZE);
                    field.text_input = true;
                    field
                })
                .collect(),
        );
        root.scroll = Some(initial);
        root.scroll_key = Some(20);
        root
    };
    ui.rebuild(size, list(&[1, 2, 3, 4], 0.)).unwrap();
    let field = ui.interaction.field(2).unwrap().clone();
    ui.input(Action::Pointer(Pointer::Down, 20., 72.));
    ui.input(Action::Pointer(Pointer::Up, 20., 72.));
    assert!(ui.components().any(|c| c.focused && c.key == 2));
    let mark = Preedit {
        replacement: 0..6,
        text: "にほん".into(),
        selection: Selection::default(),
        selection_visible: true,
    };
    field.0.borrow_mut().apply(0, [Edit::Mark(mark)]).unwrap();
    assert!(ui.interaction.changes().is_empty());
    assert!(!ui.interaction.scroll(200., 0., -48.));
    assert!(ui.interaction.scroll(30., 20., -48.));
    ui.rebuild(size, list(&[4, 3, 2, 1], 0.)).unwrap();
    assert_eq!(ui.components().map(|c| c.key).collect::<Vec<_>>(), [3, 2]);
    assert_eq!(ui.components().find(|c| c.focused).unwrap().label, "にほん");
    assert_eq!(
        ui.interaction.field(3).unwrap().snapshot().visible(),
        "本文"
    );
    field.0.borrow_mut().apply(0, [Edit::Clear]).unwrap();
    assert!(ui.interaction.changes().is_empty());
    assert!(!ui.interaction.command(2, 13, false));
    assert_eq!(
        field.snapshot().selection,
        Selection {
            anchor: 0,
            cursor: 6
        }
    );
    assert!(ui.interaction.command(2, 18, false));
    assert_eq!(ui.interaction.changes(), [(2, String::new())]);
    assert!(ui.interaction.changes().is_empty());
    assert!(ui.interaction.command(2, 27, false));
    assert_eq!(ui.interaction.changes(), [(2, "本文".to_string())]);
    assert_eq!(
        ui.rebuild(size, list(&[20], 0.)),
        Err(Error::DuplicateKey(20))
    );
    assert!(ui.interaction.field(2).is_some());
    ui.rebuild(size, list(&[1, 3], 0.)).unwrap();
    assert_eq!(ui.components().next().unwrap().bounds.y, 0.);
    assert!(ui.interaction.field(2).is_none());
    ui.rebuild(size, list(&[1, 2, 3], 48.)).unwrap();
    assert_eq!(ui.components().next().unwrap().key, 2);
    assert!(!Rc::ptr_eq(&ui.interaction.field(2).unwrap().0, &field.0));
    assert!(ui.components().all(|c| !c.focused));
}

#[test]
fn stack_order_and_row_spacing_follow_resize_and_reordering() {
    let mut ui = Ui::new().unwrap();
    for (width, top) in [(240., 2), (180., 1), (320., 2)] {
        let size = Size {
            width: 60.,
            height: 36.,
        };
        let mut layers = View::group(
            Direction::Stack,
            vec![
                View::item(3 - top, "奥", Some(3 - top), size),
                View::item(top, "前", Some(top), size),
            ],
        );
        layers.padding = 2.;
        let mut row = View::group(
            Direction::Row,
            vec![
                layers,
                View::spacer(Size::default(), 1.),
                View::item(3, "右端", Some(3), size),
            ],
        );
        row.padding = 8.;
        row.gap = 4.;
        ui.rebuild(Size { width, height: 64. }, row).unwrap();
        let items = ui.components().collect::<Vec<_>>();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].bounds, items[1].bounds);
        assert_eq!(items[1].bounds.x, 10.);
        assert_eq!(items[2].clip.x, width - 68.);
        for (x, expected) in [
            (9., None),
            (10., Some(top)),
            (84., None),
            (width - 68., Some(3)),
        ] {
            ui.input(Action::Pointer(Pointer::Down, x, 24.));
            assert_eq!(
                ui.input(Action::Pointer(Pointer::Up, x, 24.)).message(),
                expected
            );
        }
    }
}

const SIZE: Size = Size {
    width: 300.,
    height: 48.,
};
const BUTTON_SIZE: Size = Size {
    width: 100.,
    height: 48.,
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Msg {
    More,
    Fewer,
}
fn view(n: u32) -> View<Msg> {
    View::group(
        Direction::Row,
        vec![
            View::item(10, "減らす", Some(Msg::Fewer), BUTTON_SIZE),
            View::item(20, format!("{n}枚"), None, BUTTON_SIZE),
            View::item(30, "増やす", Some(Msg::More), BUTTON_SIZE),
        ],
    )
}
fn update(n: u32, msg: Msg) -> u32 {
    match msg {
        Msg::More => (n + 1).min(4),
        Msg::Fewer => (n - 1).max(1),
    }
}
fn key(key: Key, down: bool) -> Action {
    Action::Key {
        key,
        down,
        repeat: false,
    }
}

#[test]
fn ticket_column_delivers_each_action_once() {
    let size = Size {
        width: 340.,
        height: 204.,
    };
    let row = Size {
        width: 0.,
        height: 38.,
    };
    let mut ui = Ui::new().unwrap();
    let mut n = 1;
    let mut updates = 0;
    for (step, price) in [800, 1600, 2400, 2800, 2400].into_iter().enumerate() {
        let mut items = vec![
            View::item(1, format!("星の劇場　{n}枚　合計 {price} 円"), None, row),
            View::item(2, "減らす", Some(Msg::Fewer), row),
            View::item(3, "増やす", Some(Msg::More), row),
        ];
        for (i, active) in [(1, n > 1), (2, n < 4)] {
            if let Content::Item { enabled, .. } = &mut items[i].content {
                *enabled = active;
            }
        }
        if n == 4 {
            items.push(View::item(4, "4枚目は半額です", None, row));
        }
        let mut root = View::group(Direction::Column, items);
        root.padding = 12.;
        root.gap = 6.;
        ui.rebuild(size, root).unwrap();
        assert_eq!(n * 800 - if n == 4 { 400 } else { 0 }, price);
        let ids = ui
            .components()
            .map(|item| {
                assert_eq!(item.actionable, matches!(item.key, 2 | 3));
                assert_eq!(
                    item.enabled,
                    match item.key {
                        2 => n > 1,
                        3 => n < 4,
                        _ => true,
                    }
                );
                item.id
            })
            .collect::<Vec<_>>();
        let msg = match step {
            0 => {
                assert_eq!(ui.input(Action::Activate(ids[1])).message(), None);
                assert_eq!(
                    ui.input(Action::Pointer(Pointer::Down, 80., 116.))
                        .message(),
                    None
                );
                ui.input(Action::Pointer(Pointer::Up, 80., 116.)).message()
            }
            1 => {
                for k in [Key::Tab, Key::Tab] {
                    assert_eq!(ui.input(key(k, true)).message(), None);
                    assert_eq!(ui.input(key(k, false)).message(), None);
                }
                assert_eq!(ui.input(key(Key::Enter, true)).message(), None);
                ui.input(key(Key::Enter, false)).message()
            }
            2 => ui.input(Action::Activate(ids[2])).message(),
            3 => {
                assert_eq!(ui.input(Action::Activate(ids[2])).message(), None);
                ui.input(Action::Activate(ids[1])).message()
            }
            _ => break,
        };
        assert_eq!(msg, Some(if step < 3 { Msg::More } else { Msg::Fewer }));
        n = update(n, msg.unwrap());
        updates += 1;
    }
    assert_eq!((updates, n), (4, 3));
}

#[test]
fn tickets_mouse_keyboard_and_semantic_action() {
    let mut n = 1;
    let mut ui = Ui::new().unwrap();
    for expected in [800, 1600, 2400, 2800] {
        ui.rebuild(SIZE, view(n)).unwrap();
        assert_eq!(n * 800 - if n == 4 { 400 } else { 0 }, expected);
        assert_eq!(ui.components().nth(1).unwrap().label, format!("{n}枚"));
        let more = ui.components().nth(2).unwrap().id;
        let msg = match n {
            1 => {
                assert_eq!(
                    ui.input(Action::Pointer(Pointer::Down, 240., 18.))
                        .message(),
                    None
                );
                ui.rebuild(SIZE, view(n)).unwrap();
                assert!(ui.components().nth(2).unwrap().pressed);
                ui.input(Action::Pointer(Pointer::Up, 240., 18.)).message()
            }
            2 => {
                assert!(ui.components().nth(2).unwrap().focused);
                assert_eq!(ui.input(key(Key::Space, true)).message(), None);
                assert_eq!(
                    ui.input(Action::Key {
                        key: Key::Space,
                        down: true,
                        repeat: true
                    })
                    .message(),
                    None
                );
                ui.input(key(Key::Space, false)).message()
            }
            _ => ui.input(Action::Activate(more)).message(),
        };
        assert_eq!(msg, Some(Msg::More));
        n = update(n, msg.unwrap());
        assert_eq!(
            ui.input(Action::Pointer(Pointer::Up, 240., 18.)).message(),
            None
        );
    }
    assert_eq!(n, 4);
}

#[test]
fn settings_action_is_consumed_once_and_keys_survive_reordering() {
    let mut ui = Ui::new().unwrap();
    let settings = |order: &[u64]| {
        View::group(
            Direction::Column,
            order
                .iter()
                .map(|&k| View::item(k, "保存", Some(()), BUTTON_SIZE))
                .collect(),
        )
    };
    let size = Size {
        width: 100.,
        height: 96.,
    };
    ui.rebuild(size, settings(&[1, 2])).unwrap();
    let id = ui.components().next().unwrap().id;
    ui.input(key(Key::Tab, true));
    ui.input(key(Key::Enter, true));
    ui.rebuild(size, settings(&[2, 1])).unwrap();
    let entry = ui.components().nth(1).unwrap();
    assert_eq!(entry.id, id);
    assert!(entry.focused);
    let mut response = ui.input(key(Key::Enter, false));
    assert!(!response.pressed(2));
    assert!(response.pressed(1));
    ui.rebuild(size, settings(&[2, 1])).unwrap();
    assert!(!response.pressed(1));
    assert_eq!(response.message(), None);
    ui.input(Action::Pointer(Pointer::Down, 20., 60.));
    ui.rebuild(size, settings(&[2])).unwrap();
    assert_eq!(ui.input(Action::Activate(id)).message(), None);
    assert_eq!(
        ui.input(Action::Pointer(Pointer::Up, 20., 30.)).message(),
        None
    );
    ui.rebuild(size, settings(&[1, 2])).unwrap();
    assert_ne!(ui.components().next().unwrap().id, id);
    assert_eq!(
        ui.rebuild(size, settings(&[1, 1])),
        Err(Error::DuplicateKey(1))
    );
    assert_eq!(ui.components().count(), 2);
}

#[test]
fn scroll_clips_paint_hit_and_semantic_bounds_together() {
    let mut ui = Ui::new().unwrap();
    let mut root = View::group(
        Direction::Column,
        (1..=3)
            .map(|i| View::item(i, "行", Some(i), BUTTON_SIZE))
            .collect(),
    );
    root.scroll = Some(72.);
    ui.rebuild(
        Size {
            width: 100.,
            height: 72.,
        },
        root,
    )
    .unwrap();
    let visible = ui.components().collect::<Vec<_>>();
    assert_eq!(visible.len(), 2);
    assert_eq!(visible[0].bounds.y, -24.);
    assert_eq!(visible[0].clip.height, 24.);
    let id = visible[1].id;
    assert_eq!(visible[1].bounds.y, 24.);
    use crate::profile_gui::frame;
    let mut surface = frame::CpuSurface::new(1, 1).unwrap();
    let generation = surface.resize(100., 72., 1.).unwrap();
    surface
        .with_frame(
            generation,
            frame::Rect {
                x: 0.,
                y: 0.,
                width: 100.,
                height: 72.,
            },
            |canvas| {
                ui.paint(canvas, |canvas, item| {
                    let color = if item.key == 2 {
                        0xffff0000
                    } else {
                        0xff0000ff
                    };
                    canvas.fill(0., 0., 100., 72., color);
                    Ok(())
                })
            },
        )
        .unwrap();
    let (pixels, stride) = surface.pixels().unwrap();
    assert_eq!(&pixels[23 * stride..23 * stride + 4], &[255, 0, 0, 255]);
    assert_eq!(&pixels[24 * stride..24 * stride + 4], &[0, 0, 255, 255]);
    let mut order = Vec::new();
    for (y, expected) in [(23., 2), (24., 3)] {
        ui.input(Action::Pointer(Pointer::Down, 20., y));
        order.push(
            ui.input(Action::Pointer(Pointer::Up, 20., y))
                .message()
                .unwrap(),
        );
        assert_eq!(order.last(), Some(&expected));
    }
    assert_eq!(ui.input(Action::Activate(id)).message(), Some(3));
}
