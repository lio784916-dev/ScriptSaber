use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use serde::Serialize;

// Split so that this source file does not itself contain the checked tokens.
const SKIP_TOKENS: [&str; 5] = [
    concat!("#[", "ignore"),
    concat!(".", "skip("),
    concat!(".", "only("),
    concat!("[", "Ignore"),
    concat!("Skip", " ="),
];
const MARKERS: [&str; 2] = [concat!("TO", "DO"), concat!("FIX", "ME")];

#[derive(Debug, Serialize)]
pub struct Violation {
    pub rule: String,
    pub path: String,
    pub line: Option<u32>,
    pub text: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DiffResult {
    pub base: String,
    pub ok: bool,
    pub violations: Vec<Violation>,
}

pub struct Options {
    pub base: String,
    pub scope: Vec<String>,
    pub allow_test_change: Vec<String>,
    pub allow_deps: Vec<String>,
}

#[derive(Default)]
struct Change {
    path: String,
    status: char,
    binary: bool,
    added: Vec<(u32, String)>,
    deleted: Vec<(u32, String)>,
}

pub fn inspect(root: &Path, options: &Options) -> Result<DiffResult, String> {
    let scope = compile(&options.scope)?;
    let allow_test_change = compile(&options.allow_test_change)?;
    let allow_deps = compile(&options.allow_deps)?;

    let mut changes = tracked_changes(root, &options.base)?;
    let mut index: BTreeMap<String, usize> = changes
        .iter()
        .enumerate()
        .map(|(position, change)| (change.path.clone(), position))
        .collect();
    parse_patch(root, &options.base, &mut changes, &index)?;
    for path in untracked_files(root)? {
        if !index.contains_key(&path) {
            index.insert(path.clone(), changes.len());
            changes.push(read_untracked(root, &path)?);
        }
    }

    let mut violations = Vec::new();
    for change in &changes {
        inspect_change(
            root,
            &options.base,
            change,
            scope.as_ref(),
            allow_test_change.as_ref(),
            allow_deps.as_ref(),
            &mut violations,
        )?;
    }
    Ok(DiffResult {
        base: options.base.clone(),
        ok: violations.is_empty(),
        violations,
    })
}

fn compile(patterns: &[String]) -> Result<Option<GlobSet>, String> {
    if patterns.is_empty() {
        return Ok(None);
    }
    let mut builder = GlobSetBuilder::new();
    for pattern in patterns {
        let glob = GlobBuilder::new(pattern)
            .literal_separator(true)
            .build()
            .map_err(|error| format!("invalid glob {pattern}: {error}"))?;
        builder.add(glob);
    }
    builder
        .build()
        .map(Some)
        .map_err(|error| format!("cannot build the glob set: {error}"))
}

fn inspect_change(
    root: &Path,
    base: &str,
    change: &Change,
    scope: Option<&GlobSet>,
    allow_test_change: Option<&GlobSet>,
    allow_deps: Option<&GlobSet>,
    violations: &mut Vec<Violation>,
) -> Result<(), String> {
    let path = change.path.as_str();
    let test_change_allowed = allow_test_change.is_some_and(|globs| globs.is_match(path));

    if scope.is_some_and(|globs| !globs.is_match(path)) {
        violations.push(violation("scope", path, None, None));
    }
    if is_dependency_file(path) && !allow_deps.is_some_and(|globs| globs.is_match(path)) {
        violations.push(violation("deps", path, None, None));
    }
    if change.status == 'A' && !path.contains('/') {
        violations.push(violation("top-level", path, None, None));
    }
    if change.binary {
        return Ok(());
    }

    if is_test_file(path) && !test_change_allowed {
        if change.status == 'D' {
            violations.push(violation("test-change", path, None, None));
        } else {
            for (line, text) in &change.deleted {
                violations.push(violation("test-change", path, Some(*line), Some(text)));
            }
        }
    }
    if !is_test_file(path) && extension(path) == Some("rs") && !test_change_allowed {
        for (line, text) in &change.deleted {
            if text.contains("assert") {
                violations.push(violation("assert-removed", path, Some(*line), Some(text)));
            }
        }
    }
    if matches!(extension(path), Some("rs" | "cs" | "ts" | "mjs" | "js")) {
        for (line, text) in &change.added {
            if SKIP_TOKENS.iter().any(|token| text.contains(token)) {
                violations.push(violation("test-skip", path, Some(*line), Some(text)));
            }
        }
    }
    if extension(path) != Some("md") {
        for (line, text) in &change.added {
            if MARKERS.iter().any(|marker| text.contains(marker)) {
                violations.push(violation("marker", path, Some(*line), Some(text)));
            }
        }
    }
    if change.status == 'A' {
        if has_bom(&read_worktree(root, path)) {
            violations.push(violation("bom", path, None, None));
        }
    } else if change.status == 'M'
        && has_bom(&read_worktree(root, path))
        && !has_bom(&read_base(root, base, path)?)
    {
        violations.push(violation("bom", path, None, None));
    }
    Ok(())
}

fn violation(rule: &str, path: &str, line: Option<u32>, text: Option<&str>) -> Violation {
    Violation {
        rule: rule.to_string(),
        path: path.to_string(),
        line,
        text: text.map(|value| value.chars().take(200).collect()),
    }
}

fn is_test_file(path: &str) -> bool {
    path.split('/').any(|segment| segment == "tests") || file_name(path).contains(".test.")
}

fn is_dependency_file(path: &str) -> bool {
    let name = file_name(path);
    matches!(
        name,
        "Cargo.toml"
            | "Cargo.lock"
            | "package.json"
            | "package-lock.json"
            | "Directory.Build.props"
    ) || name.ends_with(".csproj")
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn extension(path: &str) -> Option<&str> {
    file_name(path)
        .rsplit_once('.')
        .map(|(_, extension)| extension)
}

fn has_bom(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xEF, 0xBB, 0xBF])
}

fn read_worktree(root: &Path, path: &str) -> Vec<u8> {
    std::fs::read(root.join(path)).unwrap_or_default()
}

fn read_base(root: &Path, base: &str, path: &str) -> Result<Vec<u8>, String> {
    run_git(root, &["show", &format!("{base}:{path}")])
}

fn tracked_changes(root: &Path, base: &str) -> Result<Vec<Change>, String> {
    let output = run_git(
        root,
        &["diff", "--name-status", "-z", "--no-renames", base, "--"],
    )?;
    let mut changes = Vec::new();
    let mut parts = output.split(|byte| *byte == 0);
    while let Some(status) = parts.next() {
        if status.is_empty() {
            continue;
        }
        let status = String::from_utf8_lossy(status);
        let Some(path) = parts.next() else {
            break;
        };
        let Some(status) = status.chars().next() else {
            continue;
        };
        changes.push(Change {
            path: String::from_utf8_lossy(path).to_string(),
            status,
            ..Change::default()
        });
    }
    Ok(changes)
}

fn untracked_files(root: &Path) -> Result<Vec<String>, String> {
    let output = run_git(root, &["ls-files", "--others", "--exclude-standard", "-z"])?;
    Ok(output
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| String::from_utf8_lossy(path).to_string())
        .collect())
}

fn read_untracked(root: &Path, path: &str) -> Result<Change, String> {
    let bytes =
        std::fs::read(root.join(path)).map_err(|error| format!("cannot read {path}: {error}"))?;
    let mut change = Change {
        path: path.to_string(),
        status: 'A',
        ..Change::default()
    };
    match String::from_utf8(bytes) {
        Ok(text) => {
            change.added = text
                .lines()
                .enumerate()
                .map(|(number, line)| (number as u32 + 1, line.to_string()))
                .collect();
        }
        Err(_) => change.binary = true,
    }
    Ok(change)
}

fn parse_patch(
    root: &Path,
    base: &str,
    changes: &mut [Change],
    index: &BTreeMap<String, usize>,
) -> Result<(), String> {
    let output = run_git(
        root,
        &[
            "diff",
            "--unified=0",
            "--no-renames",
            "--no-color",
            base,
            "--",
        ],
    )?;
    let text = String::from_utf8_lossy(&output);
    let mut current: Option<usize> = None;
    let mut old_line = 0u32;
    let mut new_line = 0u32;
    for raw in text.lines() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if line.starts_with("diff --git ") {
            current = None;
        } else if let Some(header) = line.strip_prefix("--- ") {
            if let Some(path) = header_path(header) {
                current = index.get(&path).copied().or(current);
            }
        } else if let Some(header) = line.strip_prefix("+++ ") {
            if let Some(path) = header_path(header) {
                current = index.get(&path).copied().or(current);
            }
        } else if line.starts_with("@@") {
            if let Some((old, new)) = hunk_start(line) {
                old_line = old;
                new_line = new;
            }
        } else if line.starts_with("Binary files ") || line.starts_with("GIT binary patch") {
            if let Some(position) = current {
                changes[position].binary = true;
            }
        } else if let Some(position) = current {
            if let Some(text) = line.strip_prefix('+') {
                changes[position].added.push((new_line, text.to_string()));
                new_line += 1;
            } else if let Some(text) = line.strip_prefix('-') {
                changes[position].deleted.push((old_line, text.to_string()));
                old_line += 1;
            } else if line.starts_with(' ') {
                old_line += 1;
                new_line += 1;
            }
        }
    }
    Ok(())
}

fn header_path(header: &str) -> Option<String> {
    let path = header.split('\t').next().unwrap_or(header);
    let path = path
        .strip_prefix("a/")
        .or_else(|| path.strip_prefix("b/"))
        .unwrap_or(path);
    if path == "/dev/null" {
        None
    } else {
        Some(path.to_string())
    }
}

fn hunk_start(header: &str) -> Option<(u32, u32)> {
    let rest = header.strip_prefix("@@ -")?;
    let (old, rest) = rest.split_once(' ')?;
    let new = rest.strip_prefix('+')?;
    let old_start = old.split(',').next()?.parse().ok()?;
    let new_start = new.split(',').next()?.parse().ok()?;
    Some((old_start, new_start))
}

fn run_git(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(output.stdout)
}
