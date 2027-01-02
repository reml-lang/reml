//! 固定更新、入力、描画と実窓の運転。
use std::time::Duration;
mod clock;
pub use clock::{Button, Error, Event, Game, Input, Stats};

#[cfg(all(reml_gui_canvas, reml_gui_desktop))]
mod driver;
#[cfg(all(reml_gui_canvas, reml_gui_desktop))]
pub(super) use driver::Pump;
#[cfg(all(reml_gui_canvas, reml_gui_desktop))]
pub use driver::{Control, Delegate, Runner};
#[cfg(all(reml_gui_canvas, reml_gui_desktop, not(all(target_os = "macos", reml_audio))))]
pub use driver::Sound;
#[cfg(all(reml_gui_canvas, reml_gui_desktop, target_os = "macos", reml_audio))]
pub use driver::Sound as LegacySound;

#[cfg(reml_gui_canvas)]
mod scene;
#[cfg(reml_gui_canvas)]
pub use scene::{Scene, Sprite, Transform};
mod assets;
pub use assets::{Assets, LoadError, LoadId};

impl<A: Copy + Ord> Game<A> {
    /// 非反復のキー入力を変換する。別の領域が受け取った操作は呼び出し側で除く。
    pub fn gui(&mut self, at: Duration, input: &super::Input) -> Result<(), Error> {
        use super::Input as Gui;
        let event = match input {
            Gui::Key {
                code,
                down,
                repeat: false,
                ..
            } => Event::Button(Button::Key(*code), *down),
            Gui::Focus(value) => Event::Focus(*value),
            Gui::InputLost { .. } => Event::InputLost,
            _ => return Ok(()),
        };
        self.schedule(at, event)
    }
}
