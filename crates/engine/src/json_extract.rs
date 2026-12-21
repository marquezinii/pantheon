//! Pull a JSON object out of free-form model output.
//!
//! The lead answers in prose and ends with a JSON block. Models wrap it in
//! ```json fences, plain fences, or nothing at all, so we try each in turn,
//! preferring the last candidate (the conclusion comes at the end).

use serde::de::DeserializeOwned;

pub fn extract_json<T: DeserializeOwned>(text: &str) -> Option<T> {
    for candidate in fenced_blocks(text).iter().rev() {
        if let Ok(value) = serde_json::from_str::<T>(candidate.trim()) {
            return Some(value);
        }
    }
    for candidate in balanced_objects(text).iter().rev() {
        if let Ok(value) = serde_json::from_str::<T>(candidate) {
            return Some(value);
        }
    }
    None
}

/// The text with every fenced block that parses as a JSON object removed,
/// so the human-readable part can be shown on its own.
pub fn strip_json_blocks(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("```") {
        let after = &rest[start + 3..];
        let Some(end) = after.find("```") else { break };
        let block = &after[..end];
        let body = block.strip_prefix("json").or_else(|| block.strip_prefix("JSON")).unwrap_or(block);
        out.push_str(&rest[..start]);
        if serde_json::from_str::<serde_json::Value>(body.trim()).map(|v| v.is_object()).unwrap_or(false) {
            // dropped
        } else {
            out.push_str(&rest[start..start + 3 + end + 3]);
        }
        rest = &after[end + 3..];
    }
    out.push_str(rest);
    out.trim().to_string()
}

fn fenced_blocks(text: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("```") {
        let after = &rest[start + 3..];
        let Some(end) = after.find("```") else { break };
        let block = &after[..end];
        // Drop an info string such as `json` on the opening line.
        let body = match block.find('\n') {
            Some(newline) if !block[..newline].trim_start().starts_with('{') => &block[newline + 1..],
            _ => block,
        };
        blocks.push(body.to_string());
        rest = &after[end + 3..];
    }
    blocks
}

/// Every top-level `{ ... }` span with balanced braces, ignoring braces in strings.
fn balanced_objects(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut spans = Vec::new();
    let mut depth = 0usize;
    let mut start = None;
    let mut in_string = false;
    let mut escaped = false;
    for (index, &byte) in bytes.iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            continue;
        }
        match byte {
            b'"' if depth > 0 => in_string = true,
            b'{' => {
                if depth == 0 {
                    start = Some(index);
                }
                depth += 1;
            }
            b'}' if depth > 0 => {
                depth -= 1;
                if depth == 0
                    && let Some(begin) = start.take()
                {
                    spans.push(&text[begin..=index]);
                }
            }
            _ => {}
        }
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize, Debug, PartialEq)]
    struct Plan {
        reply: String,
    }

    #[test]
    fn reads_fenced_json() {
        let text = "Vamos lá.\n```json\n{\"reply\": \"ok\"}\n```\n";
        assert_eq!(extract_json::<Plan>(text), Some(Plan { reply: "ok".into() }));
    }

    #[test]
    fn reads_bare_json_and_prefers_last() {
        let text = "primeiro {\"reply\": \"a\"} depois {\"reply\": \"b {com chaves}\"}";
        assert_eq!(extract_json::<Plan>(text), Some(Plan { reply: "b {com chaves}".into() }));
    }

    #[test]
    fn skips_non_matching_blocks() {
        let text = "```rust\nfn main() {}\n```\n```\n{\"reply\": \"x\"}\n```";
        assert_eq!(extract_json::<Plan>(text), Some(Plan { reply: "x".into() }));
    }

    #[test]
    fn returns_none_without_json() {
        assert_eq!(extract_json::<Plan>("nada aqui"), None);
    }

    #[test]
    fn strips_json_blocks_only() {
        let text = "Resumo\n```json\n{\"reply\": \"x\"}\n```\n```rust\nlet a = 1;\n```";
        let stripped = strip_json_blocks(text);
        assert!(stripped.contains("Resumo"));
        assert!(stripped.contains("let a = 1;"));
        assert!(!stripped.contains("reply"));
    }
}
