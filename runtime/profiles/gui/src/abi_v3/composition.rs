//! 木と描画命令はフレームが成功するまで記録だけ行う。Reml の関数値を保持しない。
use super::*;

#[cfg(all(reml_gui_canvas, reml_gui_desktop))]
use std::collections::{BTreeMap, BTreeSet};

#[cfg(all(reml_gui_canvas, reml_gui_desktop))]
#[derive(Debug)]
pub(super) struct Composition {
    view: crate::profile_gui::ui::View<u64>,
    pending: BTreeSet<u64>,
    layers: BTreeMap<u64, Vec<paint::Command>>,
    current: Option<u64>,
}

#[cfg(all(reml_gui_canvas, reml_gui_desktop))]
impl Composition {
    fn select(&mut self, key: u64) -> Result<(), GuiError> {
        if !self.pending.remove(&key) {
            return Err(invalid());
        }
        self.layers.insert(key, Vec::new());
        self.current = Some(key);
        Ok(())
    }

    pub(super) fn append(&mut self, command: paint::Command) -> Result<(), GuiError> {
        let key = self.current.ok_or_else(invalid)?;
        self.layers.get_mut(&key).ok_or_else(invalid)?.push(command);
        Ok(())
    }

    pub(super) fn present(self, window: &Window) -> Result<(), GuiError> {
        if !self.pending.is_empty() {
            return Err(invalid());
        }
        let mut layers = BTreeMap::new();
        let mut resources = paint::Assets::default();
        let result = (|| {
            window.with_resources(|r| {
                for (key, commands) in &self.layers {
                    layers.insert(*key, resources.prepare(r, commands)?);
                }
                Ok(())
            })?;
            controls::with_layers(window, self.view, &layers)
        })();
        let cleanup = resources.release(window);
        result.and(cleanup)
    }
}

fn record(owner: Value, f: impl FnOnce(&mut Recording) -> Result<(), GuiError>) -> Value {
    invoke(
        || {
            // SAFETY: 所有表の登録が有効な間だけ、現在の記録を変更する。
            unsafe {
                with_value_mut(owner, |value| {
                    let GuiAbiValue::Canvas(recording) = value else {
                        return Err(expired());
                    };
                    check_thread(&recording.window.application)?;
                    f(recording)
                })
            }
            .ok_or_else(expired)?
        },
        |_| ptr::null_mut(),
    )
}

#[no_mangle]
pub extern "C" fn reml_profile_gui_compose_v4(owner: Value, nodes: Value) -> Value {
    record(owner, |recording| {
        #[cfg(all(reml_gui_canvas, reml_gui_desktop))]
        {
            if recording.composition.is_some() || !recording.commands.is_empty() {
                return Err(invalid());
            }
            let (view, pending) = tree::decode(nodes)?;
            recording.composition = Some(Composition {
                view,
                pending,
                layers: BTreeMap::new(),
                current: None,
            });
            Ok(())
        }
        #[cfg(not(all(reml_gui_canvas, reml_gui_desktop)))]
        {
            let _ = (recording, nodes);
            Err(availability_error(AvailabilityFailure::ProviderMissing))
        }
    })
}

#[no_mangle]
pub extern "C" fn reml_profile_gui_layer_v4(owner: Value, key: Value) -> Value {
    record(owner, |recording| {
        #[cfg(all(reml_gui_canvas, reml_gui_desktop))]
        {
            let key = unsafe { int(key) }.ok_or_else(invalid)? as u64;
            recording
                .composition
                .as_mut()
                .ok_or_else(invalid)?
                .select(key)
        }
        #[cfg(not(all(reml_gui_canvas, reml_gui_desktop)))]
        {
            let _ = (recording, key);
            Err(availability_error(AvailabilityFailure::ProviderMissing))
        }
    })
}
