//! Automatic post-reboot session resume fallback for coding agents that do not
//! yet emit OSC 7577 (`claude`, `agy` / `antigravity`, and `opencode` v1).
//!
//! Whenever native OSC 7577 records exist on a terminal (`Resume::words`), they
//! always take precedence. Otherwise, `Resume::choice` falls back to the
//! command synthesized here from the live foreground agent before shutdown:
//!
//! - **Claude Code (`claude`):** reads `~/.claude/sessions/<pid>.json` (or a
//!   descendant Claude PID in this terminal's process tree) for the exact
//!   `sessionId` -> `claude [...flags] --resume <sessionId>`, falling back to
//!   `claude [...flags] --continue`.
//! - **Antigravity CLI (`agy` / `antigravity`):** reads `--conversation` from
//!   `argv` or inspects open file descriptors of the live process for
//!   `antigravity-cli/presence/<uuid>.lock` or `antigravity-cli/brain/<uuid>`
//!   -> `agy [...flags] --conversation <uuid>`, falling back to `agy [...flags] --continue`.
//! - **OpenCode (`opencode` v1 / v2 fallback):** preserves `--session <id>` if
//!   present, otherwise `opencode [...flags] --continue`.

use crate::foreground::Foreground;
use crate::opencode_v1::is_opencode_token;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub pid: u32,
    pub argv: Vec<String>,
    pub cwd: String,
}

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

fn is_interpreter(token: &str) -> bool {
    matches!(base_stem(token).as_str(), "node" | "bun" | "deno" | "env")
}

fn is_claude_token(token: &str) -> bool {
    let stem = base_stem(token);
    if matches!(stem.as_str(), "claude" | "claude-code") {
        return true;
    }
    let norm = token.replace('\\', "/").to_ascii_lowercase();
    norm.contains("/@anthropic-ai/claude-code/") || norm.ends_with("/claude.app/contents/macos/claude")
}

fn is_agy_token(token: &str) -> bool {
    let stem = base_stem(token);
    if matches!(stem.as_str(), "agy" | "antigravity" | "antigravity-cli") {
        return true;
    }
    let norm = token.replace('\\', "/").to_ascii_lowercase();
    norm.contains("/antigravity-cli/") && (norm.ends_with("/antigravity") || norm.ends_with("/agy"))
}

fn program_args<'a>(argv: &'a [String], matcher: fn(&str) -> bool) -> &'a [String] {
    for (i, token) in argv.iter().enumerate() {
        if matcher(token) {
            return &argv[i + 1..];
        }
        if i == 0 && is_interpreter(token) {
            continue;
        }
    }
    if argv.is_empty() { &[] } else { &argv[1..] }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && !id.starts_with('-')
        && !id.chars().any(|c| c.is_control() || c.is_whitespace() || c == '/' || c == '\\')
}

fn extract_flag_value(args: &[String], names: &[&str]) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if arg == "--" {
            break;
        }
        for name in names {
            if arg == name {
                if let Some(val) = args.get(i + 1).filter(|v| valid_id(v)) {
                    return Some(val.clone());
                }
            } else if let Some(rest) = arg.strip_prefix(name).and_then(|r| r.strip_prefix('='))
                && valid_id(rest)
            {
                return Some(rest.to_owned());
            }
        }
        i += 1;
    }
    None
}

fn has_any_flag(args: &[String], names: &[&str]) -> bool {
    for arg in args {
        if arg == "--" {
            break;
        }
        if names.iter().any(|n| arg == n || arg.starts_with(&format!("{n}="))) {
            return true;
        }
    }
    false
}

fn collect_preserved_flags(
    args: &[String],
    bool_flags: &[&str],
    value_flags: &[&str],
    skip_value_flags: &[&str],
) -> (Vec<String>, Option<String>) {
    let mut kept = Vec::new();
    let mut first_positional = None;
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if arg == "--" {
            break;
        }
        if bool_flags.contains(&arg.as_str()) {
            kept.push(arg.clone());
            i += 1;
            continue;
        }
        if value_flags.contains(&arg.as_str()) {
            if let Some(val) = args.get(i + 1) {
                kept.push(arg.clone());
                kept.push(val.clone());
                i += 2;
                continue;
            }
        }
        if value_flags.iter().any(|f| arg.starts_with(&format!("{f}="))) {
            kept.push(arg.clone());
            i += 1;
            continue;
        }
        if skip_value_flags.contains(&arg.as_str()) {
            // Note: `-r` / `--resume` in Claude can optionally take a value (`-r <id>`).
            if args.get(i + 1).is_some_and(|v| !v.starts_with('-')) {
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if skip_value_flags.iter().any(|f| arg.starts_with(&format!("{f}="))) {
            i += 1;
            continue;
        }
        if !arg.starts_with('-') && first_positional.is_none() {
            first_positional = Some(arg.clone());
        }
        i += 1;
    }
    (kept, first_positional)
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn claude_sessions_dir() -> Option<PathBuf> {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| home_dir().map(|h| h.join(".claude")))
        .map(|d| d.join("sessions"))
}

fn read_claude_session_file(path: &Path) -> Option<(u32, String)> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() > 64 * 1024 {
        return None;
    }
    let val: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let pid = val.get("pid").and_then(serde_json::Value::as_u64).and_then(|p| u32::try_from(p).ok())?;
    let session_id = val.get("sessionId").and_then(serde_json::Value::as_str)?;
    valid_id(session_id).then(|| (pid, session_id.to_owned()))
}

fn find_claude_session(
    fg_pid: u32,
    sessions_dir: Option<&Path>,
    mut owns_pid: impl FnMut(u32) -> bool,
) -> Option<(u32, String)> {
    let dir = sessions_dir?;
    let direct = dir.join(format!("{fg_pid}.json"));
    if let Some((pid, sid)) = read_claude_session_file(&direct)
        && pid == fg_pid
    {
        return Some((fg_pid, sid));
    }
    // Wrapper process (e.g. node / shell launcher): check live session files owned by this pane.
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Some((pid, sid)) = read_claude_session_file(&path)
            && owns_pid(pid)
        {
            return Some((pid, sid));
        }
    }
    None
}

fn parse_agy_id_from_path(path: &str) -> Option<String> {
    let norm = path.replace('\\', "/");
    if let Some((_, rest)) = norm.split_once("/antigravity-cli/presence/")
        && let Some(id) = rest.strip_suffix(".lock")
        && valid_id(id)
    {
        return Some(id.to_owned());
    }
    if let Some((_, rest)) = norm.split_once("/antigravity-cli/brain/") {
        let id = rest.split('/').next().unwrap_or_default();
        if !id.starts_with('.') && valid_id(id) {
            return Some(id.to_owned());
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn process_open_paths(pid: i32) -> Vec<String> {
    #[repr(C)]
    struct ProcFileInfo {
        fi_openflags: u32,
        fi_status: u32,
        fi_offset: libc::off_t,
        fi_type: i32,
        fi_guardflags: u32,
    }
    #[repr(C)]
    struct VnodeFdInfoWithPath {
        pfi: ProcFileInfo,
        pvip: libc::vnode_info_path,
    }
    const PROC_PIDFDVNODEPATHINFO: libc::c_int = 2;

    if pid <= 0 {
        return Vec::new();
    }
    let bytes = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDLISTFDS, 0, std::ptr::null_mut(), 0) };
    if bytes <= 0 {
        return Vec::new();
    }
    let cap = (bytes as usize / std::mem::size_of::<libc::proc_fdinfo>()) + 16;
    let mut fds = vec![libc::proc_fdinfo { proc_fd: 0, proc_fdtype: 0 }; cap];
    let filled = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDLISTFDS,
            0,
            fds.as_mut_ptr().cast(),
            (fds.len() * std::mem::size_of::<libc::proc_fdinfo>()) as libc::c_int,
        )
    };
    if filled <= 0 {
        return Vec::new();
    }
    let count = filled as usize / std::mem::size_of::<libc::proc_fdinfo>();
    let mut paths = Vec::new();
    let info_size = std::mem::size_of::<VnodeFdInfoWithPath>() as libc::c_int;
    for fd in &fds[..count] {
        if fd.proc_fdtype != libc::PROX_FDTYPE_VNODE as u32 {
            continue;
        }
        let mut info: VnodeFdInfoWithPath = unsafe { std::mem::zeroed() };
        let rc = unsafe {
            libc::proc_pidfdinfo(
                pid,
                fd.proc_fd,
                PROC_PIDFDVNODEPATHINFO,
                (&raw mut info).cast(),
                info_size,
            )
        };
        if rc == info_size {
            let cstr = unsafe { std::ffi::CStr::from_ptr(info.pvip.vip_path.as_ptr().cast()) };
            if let Ok(s) = cstr.to_str()
                && !s.is_empty()
            {
                paths.push(s.to_owned());
            }
        }
    }
    paths
}

#[cfg(target_os = "linux")]
fn process_open_paths(pid: i32) -> Vec<String> {
    if pid <= 0 {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| std::fs::read_link(e.path()).ok())
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn process_open_paths(_pid: i32) -> Vec<String> {
    Vec::new()
}

pub(crate) fn agy_conversation_from_fds(pid: i32) -> Option<String> {
    let mut brain_fallback = None;
    for path in process_open_paths(pid) {
        if path.contains("/antigravity-cli/presence/")
            && let Some(id) = parse_agy_id_from_path(&path)
        {
            return Some(id);
        }
        if brain_fallback.is_none() && path.contains("/antigravity-cli/brain/") {
            brain_fallback = parse_agy_id_from_path(&path);
        }
    }
    brain_fallback
}

/// Builds a fallback resume command for `claude`, `agy` (`antigravity`), or `opencode`
/// running in `fg`, using `owns_pid` to confirm any child session file belongs to this terminal.
pub(crate) fn infer(
    fg: &Foreground,
    owns_pid: impl FnMut(u32) -> bool,
) -> Option<Candidate> {
    infer_with_claude_dir(fg, claude_sessions_dir().as_deref(), owns_pid)
}

fn infer_with_claude_dir(
    fg: &Foreground,
    claude_dir: Option<&Path>,
    mut owns_pid: impl FnMut(u32) -> bool,
) -> Option<Candidate> {
    let fg_pid = u32::try_from(fg.pid).ok().filter(|&p| p > 0)?;

    // 1. Claude Code (`claude`)
    if is_claude_token(&fg.name) || fg.argv.iter().any(|a| is_claude_token(a)) {
        let args = program_args(&fg.argv, is_claude_token);
        if has_any_flag(args, &["-p", "--print", "-v", "--version", "-h", "--help", "--bg", "--background"]) {
            return None;
        }
        let (mut argv, first_pos) = collect_preserved_flags(
            args,
            &[
                "--dangerously-skip-permissions",
                "--allow-dangerously-skip-permissions",
                "--chrome",
                "--no-chrome",
                "--ide",
                "--verbose",
                "--bare",
                "--restricted",
                "--strict-mcp-config",
                "--disable-slash-commands",
            ],
            &[
                "--model",
                "--effort",
                "--permission-mode",
                "--agent",
                "--add-dir",
                "--mcp-config",
                "--allowedTools",
                "--allowed-tools",
                "--disallowedTools",
                "--disallowed-tools",
                "--append-system-prompt",
                "--system-prompt",
                "--settings",
                "--setting-sources",
                "--autocompact",
            ],
            &["-r", "--resume", "-c", "--continue"],
        );
        if let Some(sub) = &first_pos
            && matches!(
                sub.as_str(),
                "mcp"
                    | "auth"
                    | "login"
                    | "logout"
                    | "config"
                    | "doctor"
                    | "update"
                    | "install"
                    | "plugin"
                    | "plugins"
                    | "agents"
                    | "attach"
                    | "logs"
                    | "stop"
                    | "rm"
            )
        {
            return None;
        }
        let explicit_id = extract_flag_value(args, &["--resume", "-r"]);
        let (owner_pid, session_id) = match explicit_id {
            Some(id) if owns_pid(fg_pid) => (fg_pid, Some(id)),
            _ => match find_claude_session(fg_pid, claude_dir, &mut owns_pid) {
                Some((pid, id)) if owns_pid(pid) => (pid, Some(id)),
                _ if owns_pid(fg_pid) => (fg_pid, None),
                _ => return None,
            },
        };
        let mut full = vec!["claude".to_owned()];
        full.append(&mut argv);
        match session_id {
            Some(id) => {
                full.push("--resume".into());
                full.push(id);
            }
            None => full.push("--continue".into()),
        }
        return Some(Candidate { pid: owner_pid, argv: full, cwd: fg.cwd.clone() });
    }

    // 2. Antigravity CLI (`agy` / `antigravity`)
    if is_agy_token(&fg.name) || fg.argv.iter().any(|a| is_agy_token(a)) {
        if !owns_pid(fg_pid) {
            return None;
        }
        let args = program_args(&fg.argv, is_agy_token);
        if has_any_flag(args, &["-p", "--print", "-v", "--version", "-h", "--help"]) {
            return None;
        }
        let (mut argv, first_pos) = collect_preserved_flags(
            args,
            &["--dangerously-skip-permissions"],
            &["--model", "--mode", "--effort", "--agent", "--add-dir", "--log-file"],
            &["--conversation", "-c", "--continue", "-i", "--prompt-interactive", "--new-project"],
        );
        if let Some(sub) = &first_pos
            && matches!(
                sub.as_str(),
                "auth" | "login" | "logout" | "mcp" | "update" | "version" | "help" | "doctor" | "config"
            )
        {
            return None;
        }
        let conv_id = extract_flag_value(args, &["--conversation"])
            .or_else(|| agy_conversation_from_fds(fg.pid));
        let mut full = vec!["agy".to_owned()];
        full.append(&mut argv);
        match conv_id {
            Some(id) => {
                full.push("--conversation".into());
                full.push(id);
            }
            None => full.push("--continue".into()),
        }
        return Some(Candidate { pid: fg_pid, argv: full, cwd: fg.cwd.clone() });
    }

    // 3. OpenCode (`opencode` v1 & v2 fallback when native OSC 7577 was not sent)
    if is_opencode_token(&fg.name) || fg.argv.iter().any(|a| is_opencode_token(a)) {
        if !owns_pid(fg_pid) {
            return None;
        }
        let matched_exe = fg
            .argv
            .iter()
            .find(|a| is_opencode_token(a))
            .map(String::as_str)
            .unwrap_or(&fg.name);
        let stem = base_stem(matched_exe);
        let exe = if matches!(stem.as_str(), "opencode-v1" | "opencode1" | "opencode-ai") {
            stem
        } else {
            "opencode".into()
        };
        let args = program_args(&fg.argv, is_opencode_token);
        if has_any_flag(args, &["-v", "--version", "-h", "--help", "--completions"]) {
            return None;
        }
        let (mut argv, first_pos) = collect_preserved_flags(
            args,
            &["--auto", "--yolo", "--dangerously-skip-permissions", "--standalone", "--print-logs"],
            &["-m", "--model", "--agent", "--port", "--hostname", "--server"],
            &["-s", "--session", "-c", "--continue", "--fork", "-p", "--prompt"],
        );
        if let Some(sub) = &first_pos
            && matches!(
                sub.as_str(),
                "run"
                    | "serve"
                    | "web"
                    | "acp"
                    | "auth"
                    | "mcp"
                    | "models"
                    | "stats"
                    | "export"
                    | "import"
                    | "github"
                    | "pr"
                    | "session"
                    | "upgrade"
                    | "uninstall"
                    | "agent"
                    | "debug"
                    | "completion"
            )
        {
            return None;
        }
        let session_id = extract_flag_value(args, &["--session", "-s"]);
        let mut full = vec![exe];
        full.append(&mut argv);
        match session_id {
            Some(id) => {
                full.push("--session".into());
                full.push(id);
            }
            None => full.push("--continue".into()),
        }
        if let Some(dir_arg) = first_pos.filter(|p| p.starts_with('/') || p.starts_with('.') || p.starts_with('~')) {
            full.push(dir_arg);
        }
        return Some(Candidate { pid: fg_pid, argv: full, cwd: fg.cwd.clone() });
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_resume_reads_pid_session_file_and_preserves_flags() {
        let dir = crate::test_tmp().join(format!("herdi-claude-sessions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("4242.json"),
            r#"{"pid":4242,"sessionId":"5c95fcf9-8e46-42d9-b33f-116c57fc3f34","cwd":"/tmp/proj"}"#,
        )
        .unwrap();

        let fg = Foreground {
            pid: 4242,
            name: "claude".into(),
            argv: vec![
                "/Users/me/.local/share/claude/versions/bundles/2.1.353/claude.app/Contents/MacOS/claude".into(),
                "--dangerously-skip-permissions".into(),
                "--model".into(),
                "opus".into(),
                "initial prompt that must not repeat".into(),
            ],
            cwd: "/tmp/proj".into(),
        };
        let c = infer_with_claude_dir(&fg, Some(&dir), |pid| pid == 4242).unwrap();
        assert_eq!(
            c.argv,
            vec![
                "claude",
                "--dangerously-skip-permissions",
                "--model",
                "opus",
                "--resume",
                "5c95fcf9-8e46-42d9-b33f-116c57fc3f34"
            ]
        );

        // Non-interactive `claude -p` must never auto-resume.
        let one_shot = Foreground {
            pid: 4242,
            name: "claude".into(),
            argv: vec!["claude".into(), "-p".into(), "hello".into()],
            cwd: "/tmp/proj".into(),
        };
        assert!(infer_with_claude_dir(&one_shot, Some(&dir), |_| true).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn agy_resume_discovers_live_presence_lock_fd_and_preserves_flags() {
        let base = crate::test_tmp().join(format!(
            "herdi-agy-{}/antigravity-cli/presence",
            std::process::id()
        ));
        std::fs::create_dir_all(&base).unwrap();
        let lock_path = base.join("1b0e87f5-6a38-4260-bc76-3e8b26654fe9.lock");
        let _held_fd = std::fs::File::create(&lock_path).unwrap();

        let pid = std::process::id() as i32;
        assert_eq!(
            agy_conversation_from_fds(pid).as_deref(),
            Some("1b0e87f5-6a38-4260-bc76-3e8b26654fe9")
        );

        let fg = Foreground {
            pid,
            name: "antigravity".into(),
            argv: vec![
                "/opt/homebrew/Caskroom/antigravity-cli/1.5.24/antigravity".into(),
                "--dangerously-skip-permissions".into(),
            ],
            cwd: "/tmp/work".into(),
        };
        let c = infer_with_claude_dir(&fg, None, |_| true).unwrap();
        assert_eq!(
            c.argv,
            vec![
                "agy",
                "--dangerously-skip-permissions",
                "--conversation",
                "1b0e87f5-6a38-4260-bc76-3e8b26654fe9"
            ]
        );
        drop(_held_fd);
        let _ = std::fs::remove_dir_all(base.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn opencode_v1_resume_uses_continue_or_explicit_session_and_skips_subcommands() {
        let fg = Foreground {
            pid: 777,
            name: "opencode-darwin-arm64".into(),
            argv: vec!["opencode".into(), "--auto".into(), "-m".into(), "anthropic/sonnet".into()],
            cwd: "/tmp/app".into(),
        };
        let c = infer_with_claude_dir(&fg, None, |_| true).unwrap();
        assert_eq!(c.argv, vec!["opencode", "--auto", "-m", "anthropic/sonnet", "--continue"]);

        let sub = Foreground {
            pid: 777,
            name: "opencode".into(),
            argv: vec!["opencode".into(), "run".into(), "hello".into()],
            cwd: "/tmp/app".into(),
        };
        assert!(infer_with_claude_dir(&sub, None, |_| true).is_none());
    }
}
