//! 描画先ごとに保持するメッシュと、C へ渡す場面。OpenGL の資源は C 側が ID で管理する。
use super::{resources, FrameError};
use std::{any::Any, rc::Rc};

pub use crate::profile_gui::space::*;

impl From<Invalid> for FrameError {
    fn from(_: Invalid) -> Self {
        Self::InvalidScene
    }
}

/// 同じ値を指し続ける参照元。`hold` が生きている間、`key` は別の値に使われない。
pub struct Source<'a> {
    pub key: (usize, usize),
    pub hold: Rc<dyn Any>,
    pub load: &'a dyn Fn() -> Result<Geometry, FrameError>,
}

/// 1つのメッシュと、その配置。配置は [`INSTANCE_FLOATS`] 個ずつ並べる。
pub struct Item<'a> {
    pub source: Source<'a>,
    pub instances: &'a [f32],
}

struct Mesh {
    id: u64,
    geometry: Geometry,
}
struct Entry {
    key: (usize, usize),
    _hold: Rc<dyn Any>,
    mesh: Rc<Mesh>,
}

/// 直前の描画で使ったメッシュ。喪失からの復旧に備えて頂点の原本も持つ。
#[derive(Default)]
pub(super) struct Meshes {
    entries: Vec<Entry>,
    previous: Vec<Entry>,
    released: Vec<u64>,
}
impl Meshes {
    fn resolve(&mut self, source: &Source<'_>) -> Result<Rc<Mesh>, FrameError> {
        if let Some(entry) = self.entries.iter().find(|e| e.key == source.key) {
            return Ok(entry.mesh.clone());
        }
        let mesh = match self.previous.iter().find(|e| e.key == source.key) {
            Some(entry) => entry.mesh.clone(),
            None => {
                let geometry = (source.load)()?;
                let same = self.previous.iter().chain(&self.entries);
                match same.map(|e| &e.mesh).find(|m| m.geometry == geometry) {
                    Some(mesh) => mesh.clone(),
                    None => Rc::new(Mesh {
                        id: resources::next_id()?,
                        geometry,
                    }),
                }
            }
        };
        self.entries.push(Entry {
            key: source.key,
            _hold: source.hold.clone(),
            mesh: mesh.clone(),
        });
        Ok(mesh)
    }

    pub fn begin(&mut self) {
        self.previous.append(&mut self.entries);
    }

    /// 今回使わなかったメッシュの ID を返す。描画に失敗した回は次に持ち越す。
    pub fn finish(&mut self) -> &[u64] {
        let entries = &self.entries;
        for old in self.previous.drain(..) {
            let id = old.mesh.id;
            if !entries.iter().any(|e| e.mesh.id == id) && !self.released.contains(&id) {
                self.released.push(id);
            }
        }
        &self.released
    }
    pub fn forgotten(&mut self) {
        self.released.clear();
    }
    /// 描画先を捨てるときに解放する全 ID。
    #[cfg(reml_gui_gpu)]
    pub fn ids(&self) -> Vec<u64> {
        let entries = self.entries.iter().chain(&self.previous);
        let live = entries.map(|e| e.mesh.id);
        live.chain(self.released.iter().copied()).collect()
    }
}

#[repr(C)]
struct NativeMesh {
    id: u64,
    vertices: *const f32,
    instances: *const f32,
    indices: *const u32,
    vertex_count: u32,
    index_count: u32,
    instance_count: u32,
}
#[repr(C)]
struct NativeScene {
    view: [f32; 16],
    fov_y: f32,
    near: f32,
    far: f32,
    ambient: f32,
    background: [f32; 3],
    light_count: u32,
    mesh_count: u32,
    lights: *const f32,
    meshes: *const NativeMesh,
    uploads: u32,
}

/// C へ渡す1場面。参照先を所有し、実行が終わるまで動かさない。
pub(super) struct Prepared {
    native: Box<NativeScene>,
    _lights: Vec<f32>,
    _meshes: Vec<NativeMesh>,
    _instances: Vec<Vec<f32>>,
    _geometry: Vec<Rc<Mesh>>,
}
impl Prepared {
    pub fn new(meshes: &mut Meshes, view: &View, items: &[Item<'_>]) -> Result<Self, FrameError> {
        check(view, items.iter().map(|item| item.instances))?;
        // 同じメッシュは離れていても1回の描画にまとめる。不透明なので順序は結果に影響しない。
        let mut order = std::collections::BTreeMap::new();
        let mut geometry: Vec<Rc<Mesh>> = Vec::new();
        let mut instances: Vec<Vec<f32>> = Vec::new();
        for item in items {
            if item.instances.is_empty() {
                continue;
            }
            let mesh = meshes.resolve(&item.source)?;
            let at = *order.entry(mesh.id).or_insert_with(|| {
                geometry.push(mesh);
                instances.push(Vec::new());
                instances.len() - 1
            });
            instances[at].extend_from_slice(item.instances);
        }
        let native = geometry
            .iter()
            .zip(&instances)
            .map(|(mesh, places)| {
                let count = |n: usize| u32::try_from(n).map_err(|_| FrameError::InvalidScene);
                Ok(NativeMesh {
                    id: mesh.id,
                    vertices: mesh.geometry.vertices().as_ptr(),
                    instances: places.as_ptr(),
                    indices: mesh.geometry.indices().as_ptr(),
                    vertex_count: count(mesh.geometry.vertices().len() / VERTEX_FLOATS)?,
                    index_count: count(mesh.geometry.indices().len())?,
                    instance_count: count(places.len() / INSTANCE_FLOATS)?,
                })
            })
            .collect::<Result<Vec<_>, FrameError>>()?;
        let lights = view.lights.clone();
        Ok(Self {
            native: Box::new(NativeScene {
                view: view.matrix,
                fov_y: view.fov_y,
                near: view.near,
                far: view.far,
                ambient: view.ambient,
                background: view.background,
                light_count: (lights.len() / LIGHT_FLOATS) as u32,
                mesh_count: native.len() as u32,
                lights: lights.as_ptr(),
                meshes: native.as_ptr(),
                uploads: 0,
            }),
            _lights: lights,
            _meshes: native,
            _instances: instances,
            _geometry: geometry,
        })
    }
    /// C 側は `uploads` にだけ書く。
    pub fn as_ptr(&mut self) -> *const std::ffi::c_void {
        std::ptr::from_mut(self.native.as_mut()).cast_const().cast()
    }
    pub fn uploads(&self) -> usize {
        self.native.uploads as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geometry(x: f32) -> Result<Geometry, FrameError> {
        let mut vertices = vec![0.; 18];
        vertices[0] = x;
        Ok(Geometry::new(vertices, vec![0, 1, 2])?)
    }
    fn use_mesh(meshes: &mut Meshes, key: usize, x: f32) -> u64 {
        let source = Source {
            key: (key, 0),
            hold: Rc::new(()),
            load: &|| geometry(x),
        };
        meshes.resolve(&source).unwrap().id
    }

    #[test]
    fn keeps_equal_meshes_and_releases_unused_ones() {
        let mut meshes = Meshes::default();
        meshes.begin();
        let first = use_mesh(&mut meshes, 1, 1.);
        let second = use_mesh(&mut meshes, 2, 2.);
        assert_ne!(first, second);
        // 別の値でも中身が同じなら、送ったものを使う。
        assert_eq!(use_mesh(&mut meshes, 3, 1.), first);
        assert!(meshes.finish().is_empty());

        meshes.begin();
        assert_eq!(use_mesh(&mut meshes, 4, 1.), first);
        assert_eq!(meshes.finish(), [second]);
        // 描画に失敗した回は解放を持ち越す。
        meshes.begin();
        meshes.begin();
        assert_eq!(use_mesh(&mut meshes, 4, 1.), first);
        assert_eq!(meshes.finish(), [second]);
        meshes.forgotten();

        meshes.begin();
        assert_eq!(meshes.finish(), [first]);
    }

    #[test]
    fn reuses_a_known_source_without_loading_it_again() {
        let mut meshes = Meshes::default();
        meshes.begin();
        let id = use_mesh(&mut meshes, 1, 1.);
        meshes.finish();
        meshes.begin();
        let source = Source {
            key: (1, 0),
            hold: Rc::new(()),
            load: &|| panic!("読み直した"),
        };
        assert_eq!(meshes.resolve(&source).unwrap().id, id);
    }
}
