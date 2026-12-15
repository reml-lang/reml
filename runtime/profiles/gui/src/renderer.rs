//! 描画方式を起動時に決め、稼働中の故障は同じ方式で復旧する。
#[cfg(any(test, all(reml_gui_desktop, reml_gui_canvas)))]
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Renderer {
    Cpu,
    Gpu,
    Auto,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Usage {
    Gui,
    Game,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Default,
    Requested,
    AutoGpu,
    GpuUnavailable,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub renderer: Renderer,
    pub reason: Reason,
}

#[cfg(any(test, all(reml_gui_desktop, reml_gui_canvas)))]
pub(super) fn select(
    usage: Usage,
    preference: Option<Renderer>,
    mut start: impl FnMut(Renderer) -> Result<(), GuiError>,
) -> Result<Selection, GuiError> {
    let choice = preference.unwrap_or(match usage {
        Usage::Gui => Renderer::Cpu,
        Usage::Game => Renderer::Gpu,
    });
    if choice == Renderer::Auto {
        return match start(Renderer::Gpu) {
            Ok(()) => Ok(Selection {
                renderer: Renderer::Gpu,
                reason: Reason::AutoGpu,
            }),
            Err(error)
                if error.kind == GuiErrorKind::Unavailable
                    && error.code == "profile.gui.gpu_unavailable" =>
            {
                start(Renderer::Cpu)?;
                Ok(Selection {
                    renderer: Renderer::Cpu,
                    reason: Reason::GpuUnavailable,
                })
            }
            Err(error) => Err(error),
        };
    }
    start(choice)?;
    Ok(Selection {
        renderer: choice,
        reason: if preference.is_some() {
            Reason::Requested
        } else {
            Reason::Default
        },
    })
}

#[cfg(any(test, all(reml_gui_desktop, reml_gui_canvas)))]
pub(super) fn gpu_unavailable() -> GuiError {
    GuiError::new(
        GuiErrorKind::Unavailable,
        "profile.gui.gpu_unavailable",
        "この実行環境では GPU 描画を開始できません。",
    )
}

#[cfg(any(test, reml_gui_gpu))]
const ANGLE_LIBRARIES: &[&str] = if cfg!(target_os = "linux") {
    &["libEGL.so", "libGLESv2.so", "libvulkan.so.1"]
} else if cfg!(windows) {
    &["libEGL.dll", "libGLESv2.dll"]
} else {
    &["libEGL.dylib", "libGLESv2.dylib"]
};

/// 開発用の絶対パス、または実行物に固定した各ファイルの SHA-256 を使う。
/// 検証後にファイルを変更できないことは配布側の署名と配置で保証する。
#[cfg(any(test, reml_gui_gpu))]
pub(super) fn egl_path(
    config: &str,
    executable: impl FnOnce() -> std::io::Result<std::path::PathBuf>,
) -> Result<std::path::PathBuf, GuiError> {
    use sha2::{Digest, Sha256};
    use std::{fs, path::Path};
    let Some(pins) = config.strip_prefix("bundle:") else {
        return Path::new(config)
            .is_absolute()
            .then(|| config.into())
            .ok_or_else(gpu_unavailable);
    };
    let invalid = || {
        GuiError::new(
            GuiErrorKind::ProviderFailure,
            "profile.gui.angle_integrity",
            "同梱した描画ライブラリ の配置または SHA-256 がビルド時の指定と一致しません。",
        )
    };
    let mut hashes = pins.split(':');
    let exe = executable()
        .and_then(fs::canonicalize)
        .map_err(|_| invalid())?;
    let dir = exe.parent().ok_or_else(invalid)?.join("lib");
    if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err(invalid());
    }
    for name in ANGLE_LIBRARIES {
        let expected = hashes.next().ok_or_else(invalid)?;
        let path = dir.join(name);
        if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
            return Err(invalid());
        }
        let mut file = fs::File::open(path).map_err(|_| invalid())?;
        let mut digest = Sha256::new();
        std::io::copy(&mut file, &mut digest).map_err(|_| invalid())?;
        if format!("{:x}", digest.finalize()) != expected {
            return Err(invalid());
        }
    }
    if hashes.next().is_some() {
        return Err(invalid());
    }
    Ok(dir.join(ANGLE_LIBRARIES[0]))
}

#[cfg(test)]
#[test]
fn bundled_angle_requires_all_pinned_files() {
    use sha2::{Digest, Sha256};
    use std::fs;
    let tmp = tempfile::tempdir().unwrap();
    let exe = tmp.path().join("program");
    fs::write(&exe, []).unwrap();
    let dir = tmp.path().join("lib");
    fs::create_dir(&dir).unwrap();
    let egl = dir.join(ANGLE_LIBRARIES[0]);
    let gles = dir.join(ANGLE_LIBRARIES[1]);
    let config = format!(
        "bundle:{:x}:{:x}",
        Sha256::digest(b"egl"),
        Sha256::digest(b"gles")
    );
    #[cfg(target_os = "linux")]
    let config = format!("{config}:{:x}", Sha256::digest(b"vulkan"));
    let check = || egl_path(&config, || Ok(exe.clone()));
    fs::write(&egl, b"egl").unwrap();
    assert_eq!(check().unwrap_err().code, "profile.gui.angle_integrity");
    fs::write(&gles, b"gles").unwrap();
    #[cfg(target_os = "linux")]
    {
        let loader = dir.join(ANGLE_LIBRARIES[2]);
        assert!(check().is_err());
        fs::write(&loader, b"other").unwrap();
        assert!(check().is_err());
        fs::write(&loader, b"vulkan").unwrap();
    }
    assert_eq!(check().unwrap(), egl.canonicalize().unwrap());
    assert!(egl_path(&format!("{config}:other"), || Ok(exe.clone())).is_err());
    fs::write(&gles, b"other").unwrap();
    assert!(check().is_err());
    #[cfg(unix)]
    {
        fs::rename(&gles, tmp.path().join("other")).unwrap();
        fs::write(tmp.path().join("other"), b"gles").unwrap();
        std::os::unix::fs::symlink("../other", &gles).unwrap();
        assert!(check().is_err());
    }
    assert!(egl_path(ANGLE_LIBRARIES[0], || unreachable!()).is_err());
}

#[cfg(all(reml_gui_desktop, reml_gui_canvas))]
mod system {
    use super::*;
    use crate::profile_gui::frame::{Canvas, FrameError, Presentation, Rect, Resources};

    #[cfg(reml_gui_gpu)]
    impl Application {
        /// AOT と移設後の実窓試験で同じ組の描画ライブラリ を照合する。
        ///
        /// # Safety
        /// ビルド時の設定を信頼でき、照合からアプリ終了まで実体を固定できること。
        pub unsafe fn install_build_egl(&self) -> Result<(), GuiError> {
            if let Some(config) = option_env!("REML_GUI_EGL") {
                let path = egl_path(config, std::env::current_exe)?;
                // SAFETY: 絶対パスまたは検証済み同梱物。固定は呼出側の責務。
                unsafe { self.install_egl(&path) }?;
            }
            Ok(())
        }

        /// # Safety
        /// ホストが検証した EGL の絶対パスを渡し、復旧を含むアプリの実行中は実体を固定する。
        pub unsafe fn install_egl(&self, path: &std::path::Path) -> Result<(), GuiError> {
            check_thread(&self.0)?;
            if !path.is_absolute() {
                return Err(gpu_unavailable());
            }
            with_native(&self.0, |native| native.surfaces.install(path))
        }
        pub fn recover_gpu(&self) -> Result<(), GuiError> {
            check_thread(&self.0)?;
            with_native(&self.0, |native| native.surfaces.recover())
        }
    }

    impl Window {
        /// 切替を要求する。完了はイベントを処理した後に is_fullscreen で確認する。
        pub fn request_fullscreen(&self, enabled: bool) -> Result<(), GuiError> {
            check_thread(&self.application)?;
            if self.application.provider != GraphicsProfileProvider::System {
                return Err(availability_error(AvailabilityFailure::ProviderMissing));
            }
            with_native(&self.application, |host| {
                host.request_fullscreen(self.key(), enabled)
            })
        }

        /// OS が確定した全画面状態を返す。
        pub fn is_fullscreen(&self) -> Result<bool, GuiError> {
            check_thread(&self.application)?;
            if self.application.provider != GraphicsProfileProvider::System {
                return Err(availability_error(AvailabilityFailure::ProviderMissing));
            }
            with_native(&self.application, |host| host.fullscreen(self.key()))
        }

        pub fn configure_renderer(
            &self,
            usage: Usage,
            preference: Option<Renderer>,
        ) -> Result<Selection, GuiError> {
            check_thread(&self.application)?;
            if self.application.provider != GraphicsProfileProvider::System {
                return Err(availability_error(AvailabilityFailure::ProviderMissing));
            }
            with_native(&self.application, |native| {
                native.configure(self.key(), usage, preference)
            })
        }

        pub fn with_frame<T>(
            &self,
            damage: Option<Rect>,
            paint: impl FnOnce(&mut Canvas<'_>) -> Result<T, FrameError>,
        ) -> Result<Option<T>, GuiError> {
            check_thread(&self.application)?;
            with_native(&self.application, |native| {
                native.paint(self.key(), damage, paint)
            })
        }

        pub fn with_resources<T>(
            &self,
            prepare: impl FnOnce(&mut Resources) -> Result<T, FrameError>,
        ) -> Result<T, GuiError> {
            check_thread(&self.application)?;
            with_native(&self.application, |native| {
                native.prepare(self.key(), prepare)
            })
        }

        pub fn cpu_presentation(&self) -> Result<Option<Presentation>, GuiError> {
            check_thread(&self.application)?;
            with_native(&self.application, |native| {
                native.surfaces.presentation(self.key())
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_and_explicit_selection() {
        for (usage, expect) in [(Usage::Gui, Renderer::Cpu), (Usage::Game, Renderer::Gpu)] {
            assert_eq!(
                select(usage, None, |_| Ok(())).unwrap(),
                Selection {
                    renderer: expect,
                    reason: Reason::Default
                }
            );
        }
        let mut attempts = Vec::new();
        let result = select(Usage::Gui, Some(Renderer::Auto), |r| {
            attempts.push(r);
            if r == Renderer::Gpu {
                Err(gpu_unavailable())
            } else {
                Ok(())
            }
        })
        .unwrap();
        assert_eq!(attempts, [Renderer::Gpu, Renderer::Cpu]);
        assert_eq!(result.reason, Reason::GpuUnavailable);
        assert_eq!(
            select(Usage::Game, None, |_| Err(gpu_unavailable())),
            Err(gpu_unavailable())
        );
    }

    #[test]
    fn never_retry_a_denial_missing_provider_unsupported_target_or_device_loss() {
        for error in [
            availability_error(AvailabilityFailure::Denied),
            availability_error(AvailabilityFailure::ProviderMissing),
            availability_error(AvailabilityFailure::Unsupported),
            availability_error(AvailabilityFailure::Unavailable),
            GuiError::new(
                GuiErrorKind::ProviderFailure,
                "profile.gui.context_lost",
                "描画先を喪失しました。",
            ),
        ] {
            let result = select(Usage::Gui, Some(Renderer::Auto), |r| {
                assert_eq!(r, Renderer::Gpu);
                Err(error.clone())
            });
            assert_eq!(result, Err(error));
        }
    }
}
