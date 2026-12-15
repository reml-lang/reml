//! CPU と Ganesh に同じ固定更新・スプライト・部品を渡す。
use super::Metrics;
use crate::profile_gui::{
    frame::{Canvas, FrameError, ImageId, Resources, TextId},
    game::{Button, Event, Game, Scene, Sprite},
    ui::{Action, Pointer, Size, Ui, View},
    Input,
};
use std::time::Duration;

pub(crate) struct Replay {
    game: Game<i32>,
    x: i32,
    sprite: ImageId,
    label: TextId,
    pause: TextId,
    menu: Ui<Event>,
}

impl Replay {
    pub(crate) fn new(resources: &mut Resources) -> Self {
        let mut game = Game::default();
        game.bind(Button::Key(1), 32);
        game.bind(Button::Key(2), -32);
        let font = resources.font(None, 16.).unwrap();
        let mut menu = Ui::new().unwrap();
        let size = Size {
            width: 88.,
            height: 32.,
        };
        menu.rebuild(
            size,
            View::item(1, "一時停止", Some(Event::Pause(true)), size),
        )
        .unwrap();
        Self {
            game,
            x: 8,
            sprite: resources
                .image(16, 16, &[255, 0, 0, 255].repeat(256))
                .unwrap(),
            label: resources.text(font, "得点 42").unwrap(),
            pause: resources.text(font, "一時停止").unwrap(),
            menu,
        }
    }

    pub(crate) fn advance(&mut self, index: usize) -> f32 {
        let now = Duration::from_millis(index as u64 * 17);
        if index != 0 {
            let at = now - Duration::from_millis(8);
            for (code, down) in [(1, index == 1), (2, index == 2)] {
                self.game
                    .gui(
                        at,
                        &Input::Key {
                            code,
                            down,
                            modifiers: 0,
                            repeat: false,
                            characters: String::new(),
                        },
                    )
                    .unwrap();
            }
        }
        let stats = self
            .game
            .step(now, |_, input| self.x += input.held.iter().sum::<i32>())
            .unwrap();
        assert_eq!(stats.updates, u32::from(index != 0));
        assert_eq!(self.x, [8, 40, 8][index]);
        self.x as f32
    }

    pub(crate) fn draw(&self, c: &mut Canvas<'_>, m: &Metrics) -> Result<(), FrameError> {
        c.fill(0., 0., m.width as f32, m.height as f32, 0xff0000ff);
        let mut scene = Scene::at(8., 8., None);
        scene.add(
            0,
            Scene::at((self.x - 8) as f32, 0., Some(Sprite::Image(self.sprite))),
        );
        scene.add(
            1,
            Scene::at(0., 40., Some(Sprite::Text(self.label, 0xffffffff))),
        );
        scene.draw(c)?;
        c.save();
        c.translate(8., 72.);
        self.menu.paint(c, |c, item| {
            let r = item.bounds;
            c.fill(r.x, r.y, r.width, r.height, 0xff008040);
            c.text(self.pause, r.x + 4., r.y + 21., 0xffffffff)
        })?;
        c.restore();
        Ok(())
    }

    pub(crate) fn pause(&mut self) {
        // メニュー原点からの相対位置を渡す。
        self.menu.input(Action::Pointer(Pointer::Down, 8., 8.));
        let pause = self
            .menu
            .input(Action::Pointer(Pointer::Up, 8., 8.))
            .message()
            .unwrap();
        self.game
            .schedule(Duration::from_millis(35), pause)
            .unwrap();
        let stats = self
            .game
            .step(Duration::from_secs(1), |_, _| panic!("休止中に更新"))
            .unwrap();
        assert_eq!(stats.updates, 0);
        assert!(!self.game.running());
    }
}
