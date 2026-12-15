use std::{env, fs, path::PathBuf};

pub struct Work(pub PathBuf);

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Work {
    pub fn new() -> Self {
        let path = env::temp_dir().join(format!("reml GUI リンク {}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    pub fn source(&self) -> PathBuf {
        let source = self.0.join("main.c");
        // ABI のエントリを参照するだけで、窓や GUI 権限は要求しない。
        fs::write(
            &source,
            r#"
extern void *reml_profile_gui_receive_v3(void *, void *);
extern void *reml_profile_gui_controls_v3(void *, void *);
extern void *reml_profile_gui_tree_v4(void *, void *);
extern void *reml_profile_gui_fill_v3(void *, void *);
extern void *reml_profile_gui_stop_game_v3(void *);
int main(void) {
    void *(*volatile receive)(void *, void *) = reml_profile_gui_receive_v3;
    void *(*volatile fill)(void *, void *) = reml_profile_gui_fill_v3;
    void *(*volatile stop)(void *) = reml_profile_gui_stop_game_v3;
    void *(*volatile controls)(void *, void *) = reml_profile_gui_controls_v3;
    void *(*volatile tree)(void *, void *) = reml_profile_gui_tree_v4;
    return !(receive && fill && stop && controls && tree);
}
"#,
        )
        .unwrap();
        source
    }
}
