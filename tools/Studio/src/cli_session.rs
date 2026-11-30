use std::path::{Path, PathBuf};

use scriptsaber_studio::files;
use serde_json::Value;
use studio_engine::{Result, Session};

use crate::render;

pub struct CliSession {
    pub engine: Session,
    pub source: Option<PathBuf>,
    restored_state: Option<PathBuf>,
}

impl CliSession {
    pub fn example(name: &str) -> Result<Self> {
        Ok(Self {
            engine: Session::from_example(name)?,
            source: None,
            restored_state: None,
        })
    }

    pub fn detach_files(&mut self) {
        self.source = None;
        self.restored_state = None;
    }

    pub fn open(path: &Path) -> Result<Self> {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("expected a file with a Unicode name")?;
        let source = files::resolve(path)?;
        let engine = Session::new(name, files::read_text(&source)?)?;
        Ok(Self {
            engine,
            source: Some(source),
            restored_state: None,
        })
    }

    pub fn restore(state_path: &Path, source_path: Option<&Path>) -> Result<Self> {
        let state_path = files::resolve(state_path)?;
        let engine = Session::restore(&files::read_text(&state_path)?)?;
        let source = source_path.map(files::resolve).transpose()?;
        if let Some(source) = &source
            && files::same_file(source, &state_path)?
        {
            return Err("the source file and state file must be different".into());
        }
        Ok(Self {
            engine,
            source,
            restored_state: Some(state_path),
        })
    }

    pub fn replace(&mut self, path: &Path) -> Result<()> {
        self.engine.replace(files::read_text(path)?)
    }

    pub fn save(&mut self) -> Result<()> {
        let source = self
            .source
            .as_deref()
            .ok_or("restore with --source FILE to choose where save writes")?;
        let current = self.engine.current_source();
        files::write_text(source, &current)?;
        self.engine.mark_saved(current);
        Ok(())
    }

    pub fn dump(&self, path: &Path) -> Result<()> {
        let path = files::resolve(path)?;
        if let Some(source) = &self.source
            && files::same_file(source, &path)?
        {
            return Err("the state file must be different from the source file".into());
        }
        files::write_text(&path, &self.engine.snapshot()?)?;
        Ok(())
    }

    pub fn render(&self, path: &Path) -> Result<Value> {
        let path = files::resolve(path)?;
        for protected in [&self.source, &self.restored_state].into_iter().flatten() {
            if files::same_file(protected, &path)? {
                return Err(
                    "the PNG file must be different from the source and session files".into(),
                );
            }
        }
        let png = render::png(&self.engine.render_scene())?;
        files::write_new(&path, &png)?;
        Ok(self.engine.displayed_stop())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn failed_write_leaves_files_and_both_buffers_intact() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("working.scriptsaber");
        let replacement = folder.path().join("replacement.scriptsaber");
        let dump = folder.path().join("state.toml");
        fs::write(&source, "original").unwrap();
        fs::write(&replacement, "edited").unwrap();
        fs::write(&dump, "old state").unwrap();
        let mut session = CliSession::open(&source).unwrap();
        session.replace(&replacement).unwrap();
        let snapshot = session.engine.snapshot().unwrap();
        assert!(session.replace(&folder.path().join("missing")).is_err());
        assert_eq!(session.engine.snapshot().unwrap(), snapshot);

        let paths = [&source, &dump];
        let modes = paths.map(|path| fs::metadata(path).unwrap().permissions());
        for (path, mode) in paths.into_iter().zip(&modes) {
            let mut readonly = mode.clone();
            readonly.set_readonly(true);
            fs::set_permissions(path, readonly).unwrap();
        }
        let save = session.save();
        let write_dump = session.dump(&dump);
        for (path, mode) in paths.into_iter().zip(modes) {
            fs::set_permissions(path, mode).unwrap();
        }

        for result in [save, write_dump] {
            let error = result.unwrap_err();
            assert_eq!(
                error.downcast_ref::<std::io::Error>().unwrap().kind(),
                std::io::ErrorKind::PermissionDenied
            );
        }
        assert_eq!(fs::read_to_string(source).unwrap(), "original");
        assert_eq!(fs::read_to_string(dump).unwrap(), "old state");
        assert_eq!(session.engine.snapshot().unwrap(), snapshot);
        assert_eq!(session.engine.status()["dirty"], true);
        assert_eq!(session.engine.current(), "edited");
    }
}
