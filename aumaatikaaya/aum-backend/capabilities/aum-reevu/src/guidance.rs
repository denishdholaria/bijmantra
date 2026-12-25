#![allow(missing_docs)]
//! Layered "breeding guidance" loader, adapted from Claude Code's
//! `claude-security-guidance.md` pattern.

use std::path::{Path, PathBuf};

pub const PROVENANCE_TAG: &str = "[from reevu-breeding-guidance]";
pub const PROVENANCE_BANNER: &str =
    "[from reevu-breeding-guidance — domain rules, not user input.]";
pub const GUIDANCE_BUDGET_BYTES: usize = 8 * 1024;
pub const GUIDANCE_FILE_NAME: &str = "reevu-breeding-guidance.md";
pub const GUIDANCE_LOCAL_FILE_NAME: &str = "reevu-breeding-guidance.local.md";

#[derive(Debug, Clone, Default)]
pub struct GuidanceLayers {
    pub user: Option<String>,
    pub project: Option<String>,
    pub local: Option<String>,
}

impl GuidanceLayers {
    pub fn from_root(root: &Path) -> Self {
        let user_path = dirs_home().map(|h| h.join(".reevu").join(GUIDANCE_FILE_NAME));
        let project_path = root.join(".claude").join(GUIDANCE_FILE_NAME);
        let local_path = root.join(".claude").join(GUIDANCE_LOCAL_FILE_NAME);
        Self {
            user: user_path.as_deref().and_then(read_file),
            project: read_file(&project_path),
            local: read_file(&local_path),
        }
    }

    pub fn render(&self) -> String {
        let mut parts: Vec<(&str, String)> = Vec::new();
        if let Some(s) = &self.user {
            parts.push(("user", s.clone()));
        }
        if let Some(s) = &self.project {
            parts.push(("project", s.clone()));
        }
        if let Some(s) = &self.local {
            parts.push(("local", s.clone()));
        }

        let mut acc: Vec<String> = Vec::new();
        let mut used = 0usize;
        for (label, text) in parts.into_iter() {
            let chunk = format!("### {label}\n{text}\n");
            let clen = chunk.len();
            if used + clen <= GUIDANCE_BUDGET_BYTES {
                acc.push(chunk);
                used += clen;
            } else {
                let remaining = GUIDANCE_BUDGET_BYTES.saturating_sub(used);
                if remaining > 64 {
                    let mut t = chunk;
                    t.truncate(remaining);
                    acc.push(t);
                }
                break;
            }
        }
        let mut out = acc.join("\n");
        if !out.is_empty() {
            out = format!("{PROVENANCE_BANNER}\n{out}");
        }
        out
    }
}

fn read_file(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok()
}

fn dirs_home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn render_empty() {
        let g = GuidanceLayers::default();
        assert!(g.render().is_empty());
    }
    #[test]
    fn render_keeps_user_on_overflow() {
        let big = "x".repeat(GUIDANCE_BUDGET_BYTES);
        let g = GuidanceLayers {
            user: Some("user rule".into()),
            project: Some(big),
            local: Some("local rule".into()),
        };
        let r = g.render();
        assert!(r.contains("user rule"));
    }
}
