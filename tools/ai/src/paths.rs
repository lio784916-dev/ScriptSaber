use std::path::{Path, PathBuf};
use std::process::Command;

/// Absolute paths of the current checkout and of the original checkout.
pub struct Paths {
    pub root: PathBuf,
    pub original_root: PathBuf,
    pub game_dir: PathBuf,
}

pub fn discover() -> Result<Paths, String> {
    let root = git_path(&["rev-parse", "--show-toplevel"])?;
    let common_dir = git_path(&["rev-parse", "--git-common-dir"])?;
    let common_dir = if common_dir.is_absolute() {
        common_dir
    } else {
        std::env::current_dir()
            .map_err(|e| format!("cannot read the current directory: {e}"))?
            .join(common_dir)
    };
    let common_dir = normalize(&common_dir);
    let original_root = common_dir
        .parent()
        .ok_or_else(|| {
            format!(
                "cannot find the original checkout from {}",
                common_dir.display()
            )
        })?
        .to_path_buf();
    Ok(Paths {
        game_dir: original_root
            .join("target")
            .join("harness")
            .join("instance"),
        root,
        original_root,
    })
}

pub fn git_output(cwd: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

fn git_path(args: &[&str]) -> Result<PathBuf, String> {
    let cwd =
        std::env::current_dir().map_err(|e| format!("cannot read the current directory: {e}"))?;
    let text = git_output(&cwd, args)?;
    let text = text.trim();
    if text.is_empty() {
        return Err(format!("git {} returned nothing", args.join(" ")));
    }
    Ok(normalize(Path::new(text)))
}

/// Make a path absolute and drop the extended-length prefix of canonical paths.
fn normalize(path: &Path) -> PathBuf {
    let full = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    match full.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(stripped) => PathBuf::from(stripped),
        None => full,
    }
}
