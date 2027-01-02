use super::{c_void, scene, FrameError, ImageId, NonNull, Resources, TextId};
use std::ptr;

// libraries/native/libraries/libdraw/include/draw/draw.h と同じ順序。
#[repr(u32)]
enum Op {
    Fill,
    Stroke,
    Save,
    Restore,
    Translate,
    Scale,
    Rotate,
    Clip,
    Image,
    Text,
    Scene,
    Forget,
}

#[repr(C)]
struct Command {
    op: Op,
    color: u32,
    args: [f32; 5],
    resource: *const c_void,
    fonts: *mut c_void,
}

extern "C" {
    fn dr_execute(draw: *mut c_void, commands: *const Command, count: usize) -> bool;
}

/// Rust から描画命令を送る際の計測。描画エンジン内部の割り当ては含まない。
#[derive(Clone, Copy, Default, Debug)]
pub struct FrameStats {
    pub commands: usize,
    pub submit_calls: usize,
    pub command_growth_bytes: usize,
    pub pixel_growth_bytes: usize,
    /// GPU へ送ったメッシュの数。同じ中身を使い続ける間は増えない。
    pub mesh_uploads: usize,
}

#[derive(Default)]
pub(super) struct Batch {
    commands: Vec<Command>,
    pub resources: Resources,
    pub meshes: scene::Meshes,
    scenes: Vec<scene::Prepared>,
    /// 立体を描けるのは GPU の描画先だけ。
    depth: bool,
    pub stats: FrameStats,
}

/// 一回の描画中のみ命令を追加できる。画像と文字配置を ID で指定する。
pub struct Canvas<'a>(&'a mut Batch);

impl Canvas<'_> {
    fn push(&mut self, op: Op, color: u32, args: [f32; 5]) -> &mut Command {
        self.0.commands.push(Command {
            op,
            color,
            args,
            resource: ptr::null(),
            fonts: ptr::null_mut(),
        });
        self.0.commands.last_mut().unwrap()
    }

    pub fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, argb: u32) {
        self.push(Op::Fill, argb, [x, y, w, h, 0.]);
    }
    pub fn stroke(&mut self, from: (f32, f32), to: (f32, f32), width: f32, argb: u32) {
        self.push(Op::Stroke, argb, [from.0, from.1, to.0, to.1, width]);
    }
    pub fn save(&mut self) {
        self.push(Op::Save, 0, [0.; 5]);
    }
    pub fn restore(&mut self) {
        self.push(Op::Restore, 0, [0.; 5]);
    }
    pub fn translate(&mut self, x: f32, y: f32) {
        self.push(Op::Translate, 0, [x, y, 0., 0., 0.]);
    }
    pub fn scale(&mut self, x: f32, y: f32) {
        self.push(Op::Scale, 0, [x, y, 0., 0., 0.]);
    }
    pub fn rotate(&mut self, degrees: f32) {
        self.push(Op::Rotate, 0, [degrees, 0., 0., 0., 0.]);
    }
    pub fn clip(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.push(Op::Clip, 0, [x, y, w, h, 0.]);
    }

    pub fn image(&mut self, id: ImageId, x: f32, y: f32) -> Result<(), FrameError> {
        let ptr = self.0.resources.raster(id)?;
        self.push(Op::Image, 0, [x, y, 0., 0., 0.]).resource = ptr;
        Ok(())
    }
    /// 描画先全体に立体を描く。先に描いた内容は背景色で隠れる。
    pub fn scene(
        &mut self,
        view: &scene::View,
        items: &[scene::Item<'_>],
    ) -> Result<(), FrameError> {
        if !self.0.depth {
            return Err(FrameError::GpuRequired);
        }
        let prepared = scene::Prepared::new(&mut self.0.meshes, view, items)?;
        self.push(Op::Scene, 0, [0.; 5]);
        self.0.scenes.push(prepared);
        Ok(())
    }
    pub fn text(&mut self, id: TextId, x: f32, baseline: f32, argb: u32) -> Result<(), FrameError> {
        let (ptr, fonts) = self.0.resources.line(id)?;
        let cmd = self.push(Op::Text, argb, [x, baseline, 0., 0., 0.]);
        cmd.resource = ptr;
        cmd.fonts = fonts;
        Ok(())
    }
}

impl Batch {
    #[cfg(reml_gui_gpu)]
    pub fn with_depth() -> Self {
        Self {
            depth: true,
            ..Self::default()
        }
    }
    pub fn paint<T>(
        &mut self,
        draw: NonNull<c_void>,
        paint: impl FnOnce(&mut Canvas<'_>) -> Result<T, FrameError>,
    ) -> Result<T, FrameError> {
        self.commands.clear();
        self.scenes.clear();
        self.meshes.begin();
        self.stats = FrameStats::default();
        let before = self.commands.capacity();
        let value = paint(&mut Canvas(self))?;
        // 記録中は場面の配列が動くので、そろってから参照を渡す。
        let scenes = self
            .commands
            .iter_mut()
            .filter(|c| matches!(c.op, Op::Scene));
        for (command, scene) in scenes.zip(&mut self.scenes) {
            command.resource = scene.as_ptr();
        }
        let released = self.meshes.finish();
        if !released.is_empty() {
            self.commands.push(Command {
                op: Op::Forget,
                color: released.len() as u32,
                args: [0.; 5],
                resource: released.as_ptr().cast(),
                fonts: ptr::null_mut(),
            });
        }
        self.stats.commands = self.commands.len();
        self.stats.command_growth_bytes =
            (self.commands.capacity() - before) * std::mem::size_of::<Command>();
        self.stats.submit_calls += 1;
        // SAFETY: 描画の開始から終了まで Batch を排他借用する。資源を変更する入口は
        // Canvas に持たせず、全ポインターを同期実行の間維持する。
        let ok = unsafe { dr_execute(draw.as_ptr(), self.commands.as_ptr(), self.commands.len()) };
        self.commands.clear();
        self.stats.mesh_uploads = self.scenes.iter().map(scene::Prepared::uploads).sum();
        self.scenes.clear();
        if !ok {
            return Err(FrameError::Drawing);
        }
        self.meshes.forgotten();
        Ok(value)
    }
}
