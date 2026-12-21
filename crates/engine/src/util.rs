//! Small helpers shared across the engine.

use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;

/// The error every step returns when the user stops the team.
pub(crate) fn cancelled() -> anyhow::Error {
    anyhow::anyhow!("cancelado pelo usuário")
}

/// Write `value` as pretty JSON through a temporary file, so a crash never
/// leaves a half-written file behind.
pub(crate) fn write_json_atomic(path: &Path, value: &impl Serialize) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("criando {}", parent.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(value)?)
        .with_context(|| format!("escrevendo {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("salvando {}", path.display()))
}

/// Whether file contents look binary (a NUL byte near the start).
pub(crate) fn looks_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8000).any(|&b| b == 0)
}

/// Keep child processes from flashing console windows when the app is a GUI.
pub(crate) fn hide_console(command: &mut tokio::process::Command) {
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// Cut `text` to at most `max_chars` characters, keeping its head and tail.
pub fn truncate_middle(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let keep_head = max_chars * 2 / 3;
    let keep_tail = max_chars - keep_head;
    let head: String = text.chars().take(keep_head).collect();
    let tail: String = text.chars().skip(count - keep_tail).collect();
    format!("{head}\n\n[... {} caracteres omitidos ...]\n\n{tail}", count - keep_head - keep_tail)
}

/// Cut `text` to at most `max_chars` characters, adding an ellipsis.
pub fn truncate_end(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push('…');
    out
}

/// First line of `text`, shortened, for one-line summaries.
pub fn one_line(text: &str, max_chars: usize) -> String {
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    truncate_end(line, max_chars)
}

/// Lexically normalise a path (resolve `.` and `..`) without touching the disk.
pub fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Resolve `path` against `base` when it is relative, then normalise it.
pub fn resolve_in(base: &Path, path: &str) -> PathBuf {
    let candidate = Path::new(path.trim());
    if candidate.is_absolute() { normalize_path(candidate) } else { normalize_path(&base.join(candidate)) }
}

/// `path` with symlinks and junctions resolved: the deepest existing ancestor is
/// canonicalized and the not-yet-existing remainder is appended to it. `None`
/// when some component exists but cannot be resolved (e.g. a dangling link),
/// since its real target is unknown.
pub fn resolve_links(path: &Path) -> Option<PathBuf> {
    let path = normalize_path(path);
    let mut existing = path.as_path();
    let mut rest = Vec::new();
    loop {
        if let Ok(mut real) = std::fs::canonicalize(existing) {
            for part in rest.iter().rev() {
                real.push(part);
            }
            return Some(real);
        }
        if std::fs::symlink_metadata(existing).is_ok() {
            return None;
        }
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name.to_os_string());
                existing = parent;
            }
            _ => return Some(path.clone()),
        }
    }
}

/// Like [`is_within`], but on the real locations, so a link inside `root`
/// that points elsewhere (or nowhere) does not count as inside.
pub fn is_within_resolved(root: &Path, path: &Path) -> bool {
    match (resolve_links(root), resolve_links(path)) {
        (Some(root), Some(path)) => is_within(&root, &path),
        _ => false,
    }
}

/// Whether `path` is `root` or lies inside it (case-insensitive on Windows).
pub fn is_within(root: &Path, path: &Path) -> bool {
    let root = normalize_path(root);
    let path = normalize_path(path);
    if cfg!(windows) {
        let root = root.to_string_lossy().to_lowercase().replace('/', "\\");
        let path = path.to_string_lossy().to_lowercase().replace('/', "\\");
        let root = root.trim_end_matches('\\');
        path == root || path.starts_with(&format!("{root}\\"))
    } else {
        path.starts_with(&root)
    }
}

/// A short slug made of lowercase ASCII letters, digits and dashes.
pub fn slugify(text: &str) -> String {
    let mut slug = String::new();
    let mut dash = false;
    for ch in text.chars() {
        let ch = fold_accent(ch);
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            dash = false;
        } else if !dash && !slug.is_empty() {
            slug.push('-');
            dash = true;
        }
    }
    let slug = slug.trim_end_matches('-').to_string();
    if slug.is_empty() { "membro".to_string() } else { slug }
}

fn fold_accent(ch: char) -> char {
    match ch {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
        'ç' | 'Ç' => 'c',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolved_containment_handles_missing_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert!(is_within_resolved(root, &root.join("new").join("file.txt")));
        assert!(is_within_resolved(root, &root.join("a").join("..").join("b.txt")));
        assert!(!is_within_resolved(&root.join("inner"), &root.join("outside.txt")));
    }

    #[test]
    fn truncate_middle_keeps_short_text() {
        assert_eq!(truncate_middle("abc", 10), "abc");
    }

    #[test]
    fn truncate_middle_cuts_long_text() {
        let text = "a".repeat(100) + &"b".repeat(100);
        let cut = truncate_middle(&text, 30);
        assert!(cut.starts_with("aaaa"));
        assert!(cut.ends_with("bbbb"));
        assert!(cut.contains("omitidos"));
    }

    #[test]
    fn resolve_and_contain() {
        let base = if cfg!(windows) { Path::new("C:\\work\\repo") } else { Path::new("/work/repo") };
        let inside = resolve_in(base, "src/../lib/a.rs");
        assert!(is_within(base, &inside));
        let outside = resolve_in(base, "../other/x");
        assert!(!is_within(base, &outside));
    }

    #[test]
    fn slugify_handles_accents_and_symbols() {
        assert_eq!(slugify("Revisão de Código!"), "revisao-de-codigo");
        assert_eq!(slugify("Opus 5.5"), "opus-5-5");
        assert_eq!(slugify("***"), "membro");
    }
}
