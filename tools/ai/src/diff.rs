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
    parse_patch(root, &options.base, &mut changes)?;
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

fn parse_patch(root: &Path, base: &str, changes: &mut [Change]) -> Result<(), String> {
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
    // `git` quotes the paths of files whose names are not ASCII in the patch
    // headers, so sections are matched to `--name-status` entries by their
    // order, which is the same for both outputs.
    let mut next_section = 0usize;
    let mut current: Option<usize> = None;
    let mut old_line = 0u32;
    let mut new_line = 0u32;
    let mut old_left = 0u32;
    let mut new_left = 0u32;
    for raw in text.lines() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if old_left > 0 || new_left > 0 {
            // Inside a hunk the line counts decide what a line is, so that the
            // contents `-- x` and `++ x` are not mistaken for file headers.
            match line.as_bytes().first() {
                Some(b'+') if new_left > 0 => {
                    if let Some(position) = current {
                        changes[position]
                            .added
                            .push((new_line, line[1..].to_string()));
                    }
                    new_line += 1;
                    new_left -= 1;
                    continue;
                }
                Some(b'-') if old_left > 0 => {
                    if let Some(position) = current {
                        changes[position]
                            .deleted
                            .push((old_line, line[1..].to_string()));
                    }
                    old_line += 1;
                    old_left -= 1;
                    continue;
                }
                Some(b' ') => {
                    if old_left > 0 {
                        old_line += 1;
                        old_left -= 1;
                    }
                    if new_left > 0 {
                        new_line += 1;
                        new_left -= 1;
                    }
                    continue;
                }
                // "\ No newline at end of file"
                Some(b'\\') => continue,
                _ => {
                    old_left = 0;
                    new_left = 0;
                }
            }
        }
        if line.starts_with("diff --git ") {
            current = if next_section < changes.len() {
                let position = next_section;
                next_section += 1;
                Some(position)
            } else {
                None
            };
        } else if line.starts_with("@@") {
            if let Some((old, new, old_count, new_count)) = hunk_range(line) {
                old_line = old;
                new_line = new;
                old_left = old_count;
                new_left = new_count;
            }
        } else if (line.starts_with("Binary files ") || line.starts_with("GIT binary patch"))
            && let Some(position) = current
        {
            changes[position].binary = true;
        }
    }
    Ok(())
}

fn hunk_range(header: &str) -> Option<(u32, u32, u32, u32)> {
    let rest = header.strip_prefix("@@ -")?;
    let (old, rest) = rest.split_once(" +")?;
    let (new, _) = rest.split_once(" @@")?;
    let (old_start, old_count) = line_range(old)?;
    let (new_start, new_count) = line_range(new)?;
    Some((old_start, new_start, old_count, new_count))
}

fn line_range(text: &str) -> Option<(u32, u32)> {
    let (start, count) = text.split_once(',').unwrap_or((text, "1"));
    Some((start.parse().ok()?, count.parse().ok()?))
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
