//! IDE の試験ペイン専用の静的ライブラリ。コンパイラや AppKit のイベントループは含めない。
#![allow(dead_code, unused_imports)]
mod frame;
mod game {
    pub mod clock;
    pub mod scene;
}
use frame::{CpuSurface, FrameError, ImageId, Rect, TextId};
use game::{
    clock::{Button, Event, Game},
    scene::{Scene, Sprite},
};
use std::{ptr, time::Duration};

struct Preview {
    game: Game<i8>,
    surface: CpuSurface,
    image: ImageId,
    label: TextId,
    position: i32,
    tick: u64,
}

impl Preview {
    fn new() -> Result<Self, FrameError> {
        let mut game = Game::default();
        game.bind(Button::Key(123), -1);
        game.bind(Button::Key(124), 1);
        game.schedule(Duration::ZERO, Event::Focus(false)).unwrap();
        let mut surface = CpuSurface::new(1, 1)?;
        let resources = surface.resources();
        let image = resources.image(8, 8, &[240, 132, 30, 255].repeat(64))?;
        let font = resources.font(None, 14.)?;
        let label = resources.text(font, "得点 42")?;
        Ok(Self {
            game,
            surface,
            image,
            label,
            position: 0,
            tick: 0,
        })
    }
    fn paint(&mut self, width: u32, height: u32, scale: f64) -> Result<(), FrameError> {
        if width == 0 || height == 0 || !scale.is_finite() || scale <= 0. {
            return Err(FrameError::InvalidSize);
        }
        let w = width as f64 / scale;
        let h = height as f64 / scale;
        let g = self.surface.resize(w, h, scale)?;
        let mut scene = Scene::at(8., 8., None);
        scene.add(
            2,
            Scene::at(0., 23., Some(Sprite::Text(self.label, 0xffffffff))),
        );
        let mut player = Scene::at(self.position as f32, 34., None);
        player.transform.scale = (3., 3.);
        player.add(0, Scene::at(1., 1., Some(Sprite::Image(self.image))));
        scene.add(1, player);
        self.surface.with_frame(
            g,
            Rect {
                x: 0.,
                y: 0.,
                width: w,
                height: h,
            },
            |c| {
                c.fill(0., 0., w as f32, h as f32, 0xff112544);
                scene.draw(c)
            },
        )?;
        Ok(())
    }
}

#[repr(C)]
pub struct Output {
    rgba: *const u8,
    stride: usize,
    length: usize,
    tick: u64,
    position: i32,
}

#[no_mangle]
extern "C" fn reml_preview_create() -> *mut Preview {
    Preview::new()
        .map(|p| Box::into_raw(Box::new(p)))
        .unwrap_or(ptr::null_mut())
}
#[no_mangle]
unsafe extern "C" fn reml_preview_destroy(ptr: *mut Preview) {
    if !ptr.is_null() {
        drop(unsafe { Box::from_raw(ptr) })
    }
}
/// UI スレッドから直列に呼び出す。時刻は開始からの経過ナノ秒。
#[no_mangle]
unsafe extern "C" fn reml_preview_event(ptr: *mut Preview, ns: u64, code: u16, down: bool) -> bool {
    let Some(p) = (unsafe { ptr.as_mut() }) else {
        return false;
    };
    let event = if code == 0 {
        Event::Focus(down)
    } else {
        Event::Button(Button::Key(code), down)
    };
    p.game.schedule(Duration::from_nanos(ns), event).is_ok()
}
/// 画素は次の step または destroy まで借用する。OS イベントは取得しない。
#[no_mangle]
unsafe extern "C" fn reml_preview_step(
    ptr: *mut Preview,
    ns: u64,
    width: u32,
    height: u32,
    scale: f64,
    out: *mut Output,
) -> bool {
    let Some(p) = (unsafe { ptr.as_mut() }) else {
        return false;
    };
    if out.is_null() {
        return false;
    }
    let edge = ((width as f64 / scale) as i32).saturating_sub(38).max(0);
    if p.game
        .step(Duration::from_nanos(ns), |n, input| {
            p.tick = n as u64;
            let dx: i32 = input.held.iter().copied().map(i32::from).sum();
            p.position = (p.position + dx).clamp(0, edge);
        })
        .is_err()
        || p.paint(width, height, scale).is_err()
    {
        return false;
    }
    let Some((pixels, stride)) = p.surface.pixels() else {
        return false;
    };
    unsafe {
        out.write(Output {
            rgba: pixels.as_ptr(),
            stride,
            length: pixels.len(),
            tick: p.tick,
            position: p.position,
        })
    };
    true
}
