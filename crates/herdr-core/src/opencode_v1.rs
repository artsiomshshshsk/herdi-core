//! Status synthesis for OpenCode v1 (`1.0`–`1.19.x`), which predates native
//! OSC 7501 support (`packages/tui/src/context/program-status.ts` landed in v2).
//!
//! Whenever a live terminal runs OpenCode in the alternate screen buffer and
//! has not emitted native OSC 7501 reports (`!t.native_7501`), Herdi Core
//! synthesizes `app = "opencode"` status transitions (`idle`, `working`,
//! `blocked` for permission/question prompts, and reset on exit) directly from
//! the parsed `ghostty_vt::Terminal` viewport. OpenCode v2 emits native OSC 7501,
//! which immediately sets `t.native_7501 = true` and takes full precedence.

use crate::foreground::Foreground;
use crate::runtime::{Core, State};
use crate::terminals::Terminal;

const THROTTLE_MS: u64 = 120;

fn base_stem(raw: &str) -> String {
    let name = raw.rsplit(['/', '\\']).next().unwrap_or(raw).trim_start_matches('-');
    let lower = name.to_ascii_lowercase();
    for ext in [".exe", ".cmd", ".bat", ".js", ".mjs", ".cjs", ".ts"] {
        if let Some(stem) = lower.strip_suffix(ext) {
            return stem.to_owned();
        }
    }
    lower
}

pub(crate) fn is_opencode_token(token: &str) -> bool {
    let stem = base_stem(token);
    if matches!(
        stem.as_str(),
        "opencode" | ".opencode" | "opencode-ai" | "opencode-v1" | "opencode1" | "opencode-cli"
    ) {
        return true;
    }
    // Platform binaries from npm/bun/tarball distributions; note Linux /proc/<pid>/comm
    // truncates process names to 15 bytes (e.g. "opencode-linux-").
    if stem.starts_with("opencode-darwin")
        || stem.starts_with("opencode-linux")
        || stem.starts_with("opencode-win")
        || stem.starts_with("opencode-musl")
    {
        return true;
    }
    let norm = token.replace('\\', "/").to_ascii_lowercase();
    norm.contains("/.opencode/bin/")
        || norm.contains("/opencode-ai/")
        || norm.contains("/@opencode-ai/")
        || (norm.contains("/opencode/") && norm.ends_with("/bin/opencode"))
}

fn matches_foreground(fg: &Foreground) -> bool {
    is_opencode_token(&fg.name) || fg.argv.iter().any(|arg| is_opencode_token(arg))
}

fn matches_title(title: &str) -> bool {
    let trimmed = title.trim();
    trimmed == "OpenCode" || trimmed.starts_with("OC | ")
}

pub(crate) fn is_opencode_candidate(t: &Terminal) -> bool {
    if !t.is_live() || t.native_7501 {
        return false;
    }
    if crate::platform::foreground_tracks_jobs()
        && t.foreground
            .as_ref()
            .is_some_and(|fg| Some(fg.pid as u32) == t.pid && crate::foreground::shell_root(fg))
    {
        return false;
    }
    if let Some(fg) = &t.foreground {
        if matches_foreground(fg) {
            return true;
        }
        return matches_title(&t.title);
    }
    t.argv.iter().any(|arg| is_opencode_token(arg)) || matches_title(&t.title)
}

fn collapse_ws(lines: &[&str]) -> String {
    let mut out = String::new();
    for line in lines {
        for word in line.split_whitespace() {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(word);
        }
    }
    out
}

/// Infers OpenCode v1's state `(state, kind)` from its active alt-screen buffer.
/// Returns `None` when not in the alternate screen or before the TUI renders.
pub(crate) fn infer_screen_state(
    screen: &ghostty_vt::Terminal,
) -> Option<(&'static str, Option<&'static str>)> {
    if !screen.alt_screen() {
        return None;
    }
    let rows = screen.screen_rows();
    let non_empty: Vec<&str> = rows
        .iter()
        .map(|r| r.trim())
        .filter(|r| !r.is_empty())
        .collect();
    if non_empty.is_empty() {
        return None;
    }

    let tail_18 = collapse_ws(&non_empty[non_empty.len().saturating_sub(18)..]);
    let tail_8 = collapse_ws(&non_empty[non_empty.len().saturating_sub(8)..]);

    // 1. Permission prompts (OpenCode v1.0 through v1.19.x).
    let permission = (tail_18.contains("Permission required")
        && (tail_18.contains("Allow once")
            || tail_18.contains("Allow always")
            || tail_18.contains("Always allow")
            || tail_18.contains("Reject")
            || tail_18.contains("accept")))
        || (tail_18.contains("Always allow") && tail_18.contains("until OpenCode is restarted"))
        || (tail_18.contains("Reject permission")
            && (tail_18.contains("Confirm")
                || tail_18.contains("Cancel")
                || tail_18.contains("Tell OpenCode")));
    if permission {
        return Some(("blocked", Some("permission")));
    }

    // 2. Interactive question prompts (`question.tsx`).
    let question = tail_18.contains("esc dismiss")
        && (tail_18.contains("Type your own answer")
            || tail_18.contains("↑↓ select")
            || tail_18.contains("enter submit")
            || tail_18.contains("enter toggle")
            || tail_18.contains("enter confirm"));
    if question {
        return Some(("blocked", Some("question")));
    }

    // 3. Active generation / tool execution (`prompt/index.tsx` footer).
    // Ignore shell-mode hint `esc exit shell mode`.
    if tail_8.contains("esc interrupt") || tail_8.contains("esc again to interrupt") {
        return Some(("working", None));
    }

    Some(("idle", None))
}

impl Core {
    /// Updates synthesized OpenCode v1 status when native OSC 7501 is absent.
    pub(crate) fn sync_opencode_v1(&self, st: &mut State, id: u32, force: bool) {
        let now = crate::runtime::now_ms();
        let (candidate, was_synthesized) = {
            let Some(t) = st.reg.terminals.get(&id) else { return };
            if !t.is_live() || t.native_7501 {
                return;
            }
            if !force && now.saturating_sub(t.opencode_checked_ms) < THROTTLE_MS {
                return;
            }
            (is_opencode_candidate(t), t.synthesized_opencode)
        };

        let inferred = if candidate {
            st.screens.get(&id).and_then(infer_screen_state)
        } else {
            None
        };

        if let Some(t) = st.reg.terminals.get_mut(&id) {
            t.opencode_checked_ms = now;
        }

        match inferred {
            Some((state, kind)) => {
                let unchanged = st.reg.terminals.get(&id).and_then(|t| t.status.as_ref()).is_some_and(|s| {
                    s.app == "opencode" && s.state == state && s.kind.as_deref() == kind
                });
                if let Some(t) = st.reg.terminals.get_mut(&id) {
                    t.synthesized_opencode = true;
                }
                if unchanged {
                    return;
                }
                let report = ghostty_vt::StatusReport {
                    state,
                    kind,
                    progress: None,
                    id: String::new(),
                    app: "opencode".into(),
                    title: String::new(),
                    message: String::new(),
                };
                self.report_status(st, id, &[report]);
            }
            None if was_synthesized => {
                let change = {
                    let Some(t) = st.reg.terminals.get_mut(&id) else { return };
                    t.synthesized_opencode = false;
                    t.first_task_turn = None;
                    crate::status::reset(t)
                };
                self.save_soon();
                self.status_changed(st, id, change);
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminals::{NewTerminal, Registry};

    fn term(argv: &[&str]) -> Terminal {
        let mut reg = Registry::default();
        let id = reg
            .create(
                NewTerminal {
                    argv: argv.iter().map(|s| (*s).to_owned()).collect(),
                    cwd: "/tmp".into(),
                    ..Default::default()
                },
                0,
            )
            .unwrap();
        reg.terminals.remove(&id).unwrap()
    }

    #[test]
    fn recognizes_opencode_v1_process_names_wrappers_and_titles() {
        for bin in [
            "opencode",
            "/Users/me/.opencode/bin/opencode",
            "opencode-v1",
            "opencode1",
            "opencode-ai",
            "opencode-darwin-arm64",
            "opencode-linux-",
            "opencode-windows-x64.exe",
        ] {
            assert!(is_opencode_token(bin), "{bin}");
        }
        assert!(!is_opencode_token("zsh"));
        assert!(!is_opencode_token("vim"));
        assert!(!is_opencode_token("claude"));

        let mut t = term(&["/bin/zsh", "-l"]);
        t.pid = Some(100);
        t.foreground = Some(Foreground {
            pid: 100,
            name: "zsh".into(),
            argv: vec!["/bin/zsh".into(), "-l".into()],
            cwd: "/tmp".into(),
        });
        t.title = "OC | stale title after exit".into();
        if crate::platform::foreground_tracks_jobs() {
            assert!(!is_opencode_candidate(&t), "root shell must not match stale title");
        }

        t.foreground = Some(Foreground {
            pid: 205,
            name: "bun".into(),
            argv: vec!["bun".into(), "/Users/me/.opencode/bin/opencode".into()],
            cwd: "/tmp".into(),
        });
        assert!(is_opencode_candidate(&t));

        t.native_7501 = true;
        assert!(!is_opencode_candidate(&t), "native OSC 7501 v2 disables v1 synthesis");
    }

    #[test]
    fn infers_idle_working_permission_question_and_exit_from_alt_screen() {
        let mut screen = ghostty_vt::Terminal::new(100, 30, 64 * 1024);
        screen.write(b"normal shell prompt $ ");
        assert_eq!(infer_screen_state(&screen), None, "normal screen is ignored");

        // Enter alt-screen, still blank: not ready yet.
        screen.write(b"\x1b[?1049h\x1b[2J");
        assert_eq!(infer_screen_state(&screen), None, "blank alt-screen waits for first TUI frame");

        // Initial idle OpenCode v1 TUI prompt.
        screen.write(b"\x1b[HOpenCode v1.19.6\r\n\x1b[28;1H> Ask anything...\r\n\x1b[29;1Htab switch agent  ctrl+p commands");
        assert_eq!(infer_screen_state(&screen), Some(("idle", None)));

        // Working state shows `esc interrupt` (or `esc again to interrupt`) in footer.
        screen.write(b"\x1b[29;1H\x1b[2KThinking...  esc interrupt");
        assert_eq!(infer_screen_state(&screen), Some(("working", None)));

        screen.write(b"\x1b[29;1H\x1b[2KThinking...  esc again to interrupt");
        assert_eq!(infer_screen_state(&screen), Some(("working", None)));

        // Scrolled-up chat history mentioning `esc interrupt` while footer is idle stays idle!
        screen.write(b"\x1b[2J\x1b[1;1HUser asked about esc interrupt earlier\r\n");
        for row in 3..=20 {
            screen.write(format!("\x1b[{row};1Hassistant line {row}").as_bytes());
        }
        screen.write(b"\x1b[28;1H> Next question\x1b[29;1Htab switch agent  ctrl+p commands");
        assert_eq!(infer_screen_state(&screen), Some(("idle", None)));

        // Permission required prompt -> blocked (permission).
        screen.write(b"\x1b[24;1HPermission required\x1b[25;1Hbash: rm -rf dist\x1b[27;1HAllow once  Allow always  Reject  enter confirm");
        assert_eq!(infer_screen_state(&screen), Some(("blocked", Some("permission"))));

        // OpenCode v1.0 legacy permission prompt -> blocked (permission).
        screen.write(b"\x1b[2J\x1b[24;1HPermission required to run this tool:\x1b[26;1Henter accept   a accept always");
        assert_eq!(infer_screen_state(&screen), Some(("blocked", Some("permission"))));

        // Question prompt -> blocked (question).
        screen.write(b"\x1b[2J\x1b[20;1HWhich target?\x1b[24;1HType your own answer\x1b[28;1H\xe2\x86\x91\xe2\x86\x93 select  enter submit  esc dismiss");
        assert_eq!(infer_screen_state(&screen), Some(("blocked", Some("question"))));

        // Leaving alt-screen on exit clears synthesized state.
        screen.write(b"\x1b[?1049l");
        assert_eq!(infer_screen_state(&screen), None);
    }
}
