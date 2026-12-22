use serde::{Deserialize, Serialize};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use base64::Engine as _;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::collections::HashMap;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::io::{Read, Write};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::path::PathBuf;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::sync::{Arc, Mutex};
use tauri::command;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::{AppHandle, Emitter, State};

pub const TERMINAL_OUTPUT_EVENT: &str = "terminal-output";
pub const TERMINAL_EXIT_EVENT: &str = "terminal-exit";
pub const TERMINAL_AGENT_CHANGED_EVENT: &str = "terminal-agent-changed";

#[cfg(not(any(target_os = "android", target_os = "ios")))]
const MAX_SESSIONS: usize = 8;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const DEFAULT_COLS: u16 = 80;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const DEFAULT_ROWS: u16 = 24;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const READ_BUFFER_BYTES: usize = 8192;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalSpawnRequest {
    pub cwd: Option<String>,
    pub project_root: Option<String>,
    pub cols: Option<u16>,
    pub rows: Option<u16>,
    pub profile: Option<String>,
    pub args: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalSessionInfo {
    pub session_id: String,
    pub profile: String,
    pub title: String,
    pub cwd: String,
    pub project_root: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalOutputPayload {
    pub session_id: String,
    pub data_b64: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalExitPayload {
    pub session_id: String,
    pub exit_code: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalAgentChangedPayload {
    pub session_id: String,
    pub detected_profile: String,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
struct TerminalSession {
    #[allow(dead_code)]
    id: String,
    #[allow(dead_code)]
    profile: String,
    #[allow(dead_code)]
    cwd: String,
    project_root: Option<String>,
    master: Arc<Mutex<Box<dyn portable_pty::MasterPty + Send>>>,
    last_size: Mutex<(u16, u16)>,
    writer: Box<dyn Write + Send>,
    #[cfg(not(windows))]
    child: Arc<Mutex<Box<dyn portable_pty::Child + Send + Sync>>>,
    #[cfg(windows)]
    killer: Box<dyn portable_pty::ChildKiller + Send + Sync>,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub struct TerminalManager {
    sessions: Arc<Mutex<HashMap<String, TerminalSession>>>,
    next_id: AtomicU64,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl Default for TerminalManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl TerminalManager {
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(Mutex::new(HashMap::new())),
            next_id: AtomicU64::new(1),
        }
    }

    pub fn kill_all(&self) {
        let drained: Vec<TerminalSession> = {
            let Ok(mut guard) = self.sessions.lock() else {
                return;
            };
            guard.drain().map(|(_, session)| session).collect()
        };
        for session in drained {
            terminate_session(session);
        }
    }

    pub fn kill_for_project(&self, project_root: &str) -> usize {
        let target_norm = normalize_project_path(project_root);
        if target_norm.is_empty() {
            return 0;
        }
        let removed: Vec<TerminalSession> = {
            let Ok(mut guard) = self.sessions.lock() else {
                return 0;
            };
            let matching_ids: Vec<String> = guard
                .iter()
                .filter_map(|(id, session)| {
                    session
                        .project_root
                        .as_deref()
                        .map(normalize_project_path)
                        .filter(|norm| norm == &target_norm)
                        .map(|_| id.clone())
                })
                .collect();
            let mut removed = Vec::with_capacity(matching_ids.len());
            for id in matching_ids {
                if let Some(session) = guard.remove(&id) {
                    removed.push(session);
                }
            }
            removed
        };
        let count = removed.len();
        for session in removed {
            terminate_session(session);
        }
        count
    }

    fn spawn_session_with_emitters<FOut, FExit, FAgent>(
        &self,
        request: TerminalSpawnRequest,
        on_output: FOut,
        on_exit: FExit,
        on_agent_change: FAgent,
    ) -> Result<TerminalSessionInfo, String>
    where
        FOut: Fn(TerminalOutputPayload) + Send + 'static,
        FExit: Fn(TerminalExitPayload) + Send + 'static,
        FAgent: Fn(TerminalAgentChangedPayload) + Send + 'static,
    {
        {
            let guard = self
                .sessions
                .lock()
                .map_err(|_| "terminal.lock_failed: Terminal session registry unavailable.".to_string())?;
            if guard.len() >= MAX_SESSIONS {
                return Err(format!(
                    "terminal.limit_reached: Maximum number of terminal sessions ({MAX_SESSIONS}) reached."
                ));
            }
        }

        let cols = clamp_cols(request.cols.unwrap_or(DEFAULT_COLS));
        let rows = clamp_rows(request.rows.unwrap_or(DEFAULT_ROWS));

        let resolved_cwd = resolve_spawn_cwd(request.cwd.as_deref(), request.project_root.as_deref())?;
        let resolved_cwd_str = resolved_cwd.to_string_lossy().into_owned();
        let normalized_project_root = request
            .project_root
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|raw| {
                std::fs::canonicalize(raw)
                    .map(|p| {
                        super::assistants::strip_windows_verbatim_prefix(p)
                            .to_string_lossy()
                            .into_owned()
                    })
                    .unwrap_or_else(|_| raw.to_string())
            });

        let profile = request
            .profile
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("shell")
            .to_string();

        let (mut cmd, title) = resolve_profile_command(&profile, request.args.as_deref())?;
        cmd.cwd(&resolved_cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        if let Some(ref root) = normalized_project_root {
            cmd.env("SCIENCEBATCH_PROJECT_ROOT", root);
        }

        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|err| format!("terminal.pty_failed: Failed to open PTY: {err}"))?;

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|err| format!("terminal.spawn_failed: Failed to spawn '{profile}': {err}"))?;
        drop(pair.slave);

        #[cfg(not(windows))]
        let child_arc = Arc::new(Mutex::new(child));
        #[cfg(windows)]
        let killer = child.clone_killer();
        #[cfg(windows)]
        let mut wait_child = child;
        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|err| format!("terminal.pty_failed: Failed to clone PTY reader: {err}"))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|err| format!("terminal.pty_failed: Failed to take PTY writer: {err}"))?;
        let master_arc = Arc::new(Mutex::new(pair.master));

        let session_num = self.next_id.fetch_add(1, Ordering::Relaxed);
        let session_id = format!("term-{session_num}");

        #[cfg(target_os = "linux")]
        let reader_master = Arc::clone(&master_arc);
        #[cfg(target_os = "linux")]
        let reader_child = Arc::clone(&child_arc);

        let session = TerminalSession {
            id: session_id.clone(),
            profile: profile.clone(),
            cwd: resolved_cwd_str.clone(),
            project_root: normalized_project_root.clone(),
            master: master_arc,
            last_size: Mutex::new((cols, rows)),
            writer,
            #[cfg(not(windows))]
            child: Arc::clone(&child_arc),
            #[cfg(windows)]
            killer,
        };

        {
            let mut guard = self
                .sessions
                .lock()
                .map_err(|_| "terminal.lock_failed: Terminal session registry unavailable.".to_string())?;
            if guard.len() >= MAX_SESSIONS {
                drop(guard);
                terminate_session(session);
                #[cfg(windows)]
                let _ = wait_child.wait();
                return Err(format!(
                    "terminal.limit_reached: Maximum number of terminal sessions ({MAX_SESSIONS}) reached."
                ));
            }
            guard.insert(session_id.clone(), session);
        }

        let sessions_ref = Arc::clone(&self.sessions);
        let thread_session_id = session_id.clone();
        let is_shell_profile = profile == "shell";
        #[cfg(windows)]
        let (exit_code_tx, exit_code_rx) = std::sync::mpsc::sync_channel::<Option<u32>>(1);
        std::thread::Builder::new()
            .name(format!("terminal-reader-{session_id}"))
            .spawn(move || {
                let _ = (is_shell_profile, &on_agent_change);
                #[cfg(target_os = "linux")]
                let mut last_detected_agent: &'static str = "shell";
                #[cfg(target_os = "linux")]
                let mut last_agent_probe: Option<std::time::Instant> = None;

                let mut buf = [0u8; READ_BUFFER_BYTES];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            let data_b64 = BASE64_STANDARD.encode(&buf[..n]);
                            on_output(TerminalOutputPayload {
                                session_id: thread_session_id.clone(),
                                data_b64,
                            });

                            #[cfg(target_os = "linux")]
                            if is_shell_profile {
                                let should_probe = last_agent_probe
                                    .is_none_or(|prev| prev.elapsed() >= AGENT_DETECT_INTERVAL);
                                if should_probe {
                                    last_agent_probe = Some(std::time::Instant::now());
                                    let detected =
                                        detect_foreground_agent(&reader_master, &reader_child);
                                    if detected != last_detected_agent {
                                        last_detected_agent = detected;
                                        on_agent_change(TerminalAgentChangedPayload {
                                            session_id: thread_session_id.clone(),
                                            detected_profile: detected.to_string(),
                                        });
                                    }
                                }
                            }
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }

                #[cfg(windows)]
                let exit_code = exit_code_rx
                    .recv_timeout(std::time::Duration::from_secs(2))
                    .ok()
                    .flatten();
                #[cfg(not(windows))]
                let exit_code = child_arc
                    .lock()
                    .ok()
                    .and_then(|mut child| child.wait().ok())
                    .map(|status| status.exit_code());

                let removed = sessions_ref
                    .lock()
                    .ok()
                    .and_then(|mut guard| guard.remove(&thread_session_id));
                drop(removed);

                on_exit(TerminalExitPayload {
                    session_id: thread_session_id,
                    exit_code,
                });
            })
            .map_err(|err| {
                if let Ok(mut guard) = self.sessions.lock() {
                    if let Some(removed) = guard.remove(&session_id) {
                        drop(guard);
                        terminate_session(removed);
                    }
                }
                format!("terminal.spawn_failed: Failed to start PTY reader thread: {err}")
            })?;

        #[cfg(windows)]
        {
            let waiter_sessions = Arc::clone(&self.sessions);
            let waiter_session_id = session_id.clone();
            let _ = std::thread::Builder::new()
                .name(format!("terminal-waiter-{session_id}"))
                .spawn(move || {
                    let exit_code = wait_child.wait().ok().map(|status| status.exit_code());
                    let _ = exit_code_tx.send(exit_code);
                    // Dropping the session closes the ConPTY pseudo-console (ClosePseudoConsole),
                    // flushing remaining output and signaling EOF to the reader thread.
                    let removed = waiter_sessions
                        .lock()
                        .ok()
                        .and_then(|mut guard| guard.remove(&waiter_session_id));
                    drop(removed);
                });
        }

        Ok(TerminalSessionInfo {
            session_id,
            profile,
            title,
            cwd: resolved_cwd_str,
            project_root: normalized_project_root,
        })
    }

    fn write_to_session(&self, session_id: &str, data: &str) -> Result<(), String> {
        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| "terminal.lock_failed: Terminal session registry unavailable.".to_string())?;
        let session = guard.get_mut(session_id).ok_or_else(|| {
            format!("terminal.session_not_found: Terminal session '{session_id}' does not exist.")
        })?;
        session
            .writer
            .write_all(data.as_bytes())
            .and_then(|()| session.writer.flush())
            .map_err(|err| format!("terminal.write_failed: Failed to write to PTY: {err}"))
    }

    fn resize_session(&self, session_id: &str, cols: u16, rows: u16) -> Result<(), String> {
        let cols = clamp_cols(cols);
        let rows = clamp_rows(rows);
        let master_arc = {
            let guard = self
                .sessions
                .lock()
                .map_err(|_| "terminal.lock_failed: Terminal session registry unavailable.".to_string())?;
            let session = guard.get(session_id).ok_or_else(|| {
                format!("terminal.session_not_found: Terminal session '{session_id}' does not exist.")
            })?;
            if let Ok(mut last_size) = session.last_size.lock() {
                if *last_size == (cols, rows) {
                    return Ok(());
                }
                *last_size = (cols, rows);
            }
            Arc::clone(&session.master)
        };
        let master = master_arc
            .lock()
            .map_err(|_| "terminal.lock_failed: Terminal master PTY unavailable.".to_string())?;
        master
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|err| format!("terminal.resize_failed: Failed to resize PTY: {err}"))
    }

    fn kill_session(&self, session_id: &str) -> Result<(), String> {
        let removed = {
            let mut guard = self
                .sessions
                .lock()
                .map_err(|_| "terminal.lock_failed: Terminal session registry unavailable.".to_string())?;
            guard.remove(session_id)
        };
        if let Some(session) = removed {
            terminate_session(session);
        }
        Ok(())
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn terminate_session(session: TerminalSession) {
    #[cfg(not(windows))]
    {
        let TerminalSession {
            master,
            writer,
            child,
            ..
        } = session;
        if let Ok(mut guard) = child.lock() {
            let _ = guard.kill();
        }
        drop(writer);
        drop(master);
        if let Ok(mut guard) = child.lock() {
            let _ = guard.wait();
        };
    }
    #[cfg(windows)]
    {
        let TerminalSession {
            master,
            writer,
            mut killer,
            ..
        } = session;
        let _ = killer.kill();
        drop(writer);
        drop(master);
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn clamp_cols(cols: u16) -> u16 {
    cols.clamp(20, 500)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn clamp_rows(rows: u16) -> u16 {
    rows.clamp(5, 200)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn normalize_project_path(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let resolved = std::fs::canonicalize(trimmed)
        .map(|p| {
            super::assistants::strip_windows_verbatim_prefix(p)
                .to_string_lossy()
                .into_owned()
        })
        .unwrap_or_else(|_| trimmed.to_string());
    let stripped = resolved.trim_end_matches(['/', '\\']);
    let result = if stripped.is_empty() && !resolved.is_empty() {
        resolved
    } else {
        stripped.to_string()
    };
    #[cfg(windows)]
    {
        result.to_lowercase()
    }
    #[cfg(not(windows))]
    {
        result
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn resolve_spawn_cwd(cwd: Option<&str>, project_root: Option<&str>) -> Result<PathBuf, String> {
    let candidate = cwd
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            project_root
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
        })
        .or_else(super::assistants::resolve_home_dir)
        .or_else(|| std::env::current_dir().ok())
        .ok_or_else(|| {
            "terminal.invalid_cwd: Unable to determine a working directory for the terminal."
                .to_string()
        })?;

    let canonical = super::assistants::strip_windows_verbatim_prefix(
        std::fs::canonicalize(&candidate).map_err(|err| {
            format!(
                "terminal.invalid_cwd: Working directory '{}' could not be resolved: {err}",
                candidate.display()
            )
        })?,
    );
    if !canonical.is_dir() {
        return Err(format!(
            "terminal.invalid_cwd: Working directory '{}' is not a directory.",
            canonical.display()
        ));
    }
    Ok(canonical)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn resolve_default_shell() -> String {
    #[cfg(windows)]
    {
        if let Some(pwsh) = super::assistants::find_binary_on_path("pwsh.exe") {
            return pwsh.to_string_lossy().into_owned();
        }
        if let Some(powershell) = super::assistants::find_binary_on_path("powershell.exe") {
            return powershell.to_string_lossy().into_owned();
        }
        std::env::var("COMSPEC")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "cmd.exe".to_string())
    }
    #[cfg(not(windows))]
    {
        if let Ok(shell) = std::env::var("SHELL") {
            let trimmed = shell.trim();
            if !trimmed.is_empty() && std::path::Path::new(trimmed).exists() {
                return trimmed.to_string();
            }
        }
        if std::path::Path::new("/bin/bash").exists() {
            return "/bin/bash".to_string();
        }
        "/bin/sh".to_string()
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn resolve_profile_command(
    profile: &str,
    extra_args: Option<&[String]>,
) -> Result<(CommandBuilder, String), String> {
    match profile {
        "shell" => {
            let shell = resolve_default_shell();
            let mut cmd = CommandBuilder::new(shell);
            if let Some(args) = extra_args {
                cmd.args(args);
            }
            Ok((cmd, "Terminal".to_string()))
        }
        "agy" | "claude" | "codex" | "opencode" | "pi" | "grok" => {
            let bin = super::assistants::find_binary_on_path(profile).ok_or_else(|| {
                format!("terminal.cli_not_found: CLI '{profile}' was not found on PATH.")
            })?;
            let bin_str = bin.to_string_lossy().into_owned();

            let mut cmd = {
                #[cfg(windows)]
                {
                    let lower = bin_str.to_ascii_lowercase();
                    if lower.ends_with(".cmd") || lower.ends_with(".bat") {
                        let mut cmd = CommandBuilder::new("cmd.exe");
                        cmd.args(["/C", &bin_str]);
                        cmd
                    } else {
                        CommandBuilder::new(&bin_str)
                    }
                }
                #[cfg(not(windows))]
                {
                    CommandBuilder::new(&bin_str)
                }
            };

            if let Some(args) = extra_args {
                cmd.args(args);
            }

            let title = match profile {
                "agy" => "Antigravity (agy)",
                "claude" => "Claude Code",
                "codex" => "Codex CLI",
                "opencode" => "OpenCode",
                "pi" => "Pi",
                "grok" => "Grok CLI",
                _ => profile,
            };
            Ok((cmd, title.to_string()))
        }
        other => Err(format!(
            "terminal.invalid_profile: Unsupported terminal profile '{other}'."
        )),
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn basename_lower(token: &str) -> &str {
    let trimmed = token.trim_matches(|c| c == '"' || c == '\'');
    let base = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed);
    base.strip_prefix('-').unwrap_or(base)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn strip_script_ext(name: &str) -> &str {
    for ext in [".exe", ".cmd", ".bat", ".mjs", ".cjs", ".js"] {
        if let Some(stripped) = name.strip_suffix(ext) {
            return stripped;
        }
    }
    name
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn match_agent_exact_name(name: &str) -> Option<&'static str> {
    match strip_script_ext(name) {
        "agy" => Some("agy"),
        "claude" => Some("claude"),
        "codex" => Some("codex"),
        "opencode" => Some("opencode"),
        "pi" | "pi-coding-agent" => Some("pi"),
        "grok" | "grok-cli" => Some("grok"),
        _ => None,
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn match_package_marker(token: &str) -> Option<&'static str> {
    if token.contains("@anthropic-ai/claude-code") {
        return Some("claude");
    }
    if token.contains("@openai/codex") {
        return Some("codex");
    }
    if token.contains("@mariozechner/pi-coding-agent")
        || token
            .split(['/', '\\'])
            .any(|segment| segment == "pi-coding-agent")
    {
        return Some("pi");
    }
    if token.contains("@vibe-kit/grok-cli")
        || token
            .split(['/', '\\'])
            .any(|segment| segment == "grok-cli")
    {
        return Some("grok");
    }
    if token
        .split(['/', '\\'])
        .any(|segment| segment == "opencode-ai")
    {
        return Some("opencode");
    }
    None
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn classify_foreground_agent(comm: &str, cmdline: &str) -> &'static str {
    let comm_norm = comm.trim().to_ascii_lowercase();
    if !comm_norm.is_empty() {
        if let Some(agent) = match_agent_exact_name(&comm_norm) {
            return agent;
        }
    }

    let tokens: Vec<String> = cmdline
        .split(|c: char| c == '\0' || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .collect();
    let Some(first) = tokens.first() else {
        return "shell";
    };

    let arg0_base = basename_lower(first);
    if let Some(agent) = match_agent_exact_name(arg0_base) {
        return agent;
    }
    if let Some(agent) = match_package_marker(first) {
        return agent;
    }

    let is_js_runner = matches!(
        strip_script_ext(arg0_base),
        "node" | "nodejs" | "bun" | "deno" | "npx" | "pnpx" | "bunx" | "tsx" | "ts-node" | "env"
    ) || matches!(
        comm_norm.as_str(),
        "node" | "nodejs" | "bun" | "deno" | "npx" | "pnpx" | "bunx" | "tsx" | "ts-node" | "env"
    );

    if is_js_runner {
        for token in &tokens[1..] {
            if token.starts_with('-') {
                continue;
            }
            if strip_script_ext(arg0_base) == "env" && token.contains('=') {
                continue;
            }
            if let Some(agent) = match_package_marker(token) {
                return agent;
            }
            let base = basename_lower(token);
            if let Some(agent) = match_agent_exact_name(base) {
                return agent;
            }
        }
    }

    "shell"
}

#[cfg(all(target_os = "linux", not(any(target_os = "android", target_os = "ios"))))]
const AGENT_DETECT_INTERVAL: std::time::Duration = std::time::Duration::from_millis(350);

#[cfg(all(target_os = "linux", not(any(target_os = "android", target_os = "ios"))))]
fn read_proc_comm_and_cmdline(pid: i32) -> Option<(String, String)> {
    let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
    let cmdline_bytes = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let cmdline = String::from_utf8_lossy(&cmdline_bytes).replace('\0', " ");
    Some((comm, cmdline))
}

#[cfg(all(target_os = "linux", not(any(target_os = "android", target_os = "ios"))))]
fn read_proc_children(pid: i32) -> Vec<i32> {
    let Ok(entries) = std::fs::read_dir(format!("/proc/{pid}/task")) else {
        return Vec::new();
    };
    let mut children = Vec::new();
    for entry in entries.flatten() {
        let children_path = entry.path().join("children");
        if let Ok(raw) = std::fs::read_to_string(children_path) {
            for token in raw.split_whitespace() {
                if let Ok(child_pid) = token.parse::<i32>() {
                    if child_pid > 0 {
                        children.push(child_pid);
                    }
                }
            }
        }
    }
    children
}

#[cfg(all(target_os = "linux", not(any(target_os = "android", target_os = "ios"))))]
fn detect_foreground_agent_for_pid_tree(root_pid: i32) -> &'static str {
    if root_pid <= 0 {
        return "shell";
    }
    let mut queue = std::collections::VecDeque::new();
    let mut visited = std::collections::HashSet::new();
    queue.push_back(root_pid);
    visited.insert(root_pid);

    let mut inspected = 0usize;
    while let Some(pid) = queue.pop_front() {
        if inspected >= 32 {
            break;
        }
        inspected += 1;
        if let Some((comm, cmdline)) = read_proc_comm_and_cmdline(pid) {
            let classified = classify_foreground_agent(&comm, &cmdline);
            if classified != "shell" {
                return classified;
            }
        }
        for child_pid in read_proc_children(pid) {
            if visited.insert(child_pid) {
                queue.push_back(child_pid);
            }
        }
    }
    "shell"
}

#[cfg(all(target_os = "linux", not(any(target_os = "android", target_os = "ios"))))]
fn detect_foreground_agent(
    master: &Arc<Mutex<Box<dyn portable_pty::MasterPty + Send>>>,
    child: &Arc<Mutex<Box<dyn portable_pty::Child + Send + Sync>>>,
) -> &'static str {
    let pgid = master
        .lock()
        .ok()
        .and_then(|guard| guard.process_group_leader())
        .filter(|&pid| pid > 0);
    if let Some(pgid) = pgid {
        return detect_foreground_agent_for_pid_tree(pgid);
    }

    let child_pid = child
        .lock()
        .ok()
        .and_then(|guard| guard.process_id())
        .and_then(|pid| i32::try_from(pid).ok())
        .filter(|&pid| pid > 0);
    if let Some(pid) = child_pid {
        return detect_foreground_agent_for_pid_tree(pid);
    }

    "shell"
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[command]
pub fn terminal_spawn(
    app: AppHandle,
    state: State<'_, TerminalManager>,
    request: TerminalSpawnRequest,
) -> Result<TerminalSessionInfo, String> {
    let output_app = app.clone();
    let exit_app = app.clone();
    let agent_app = app;
    state.spawn_session_with_emitters(
        request,
        move |payload| {
            let _ = output_app.emit(TERMINAL_OUTPUT_EVENT, payload);
        },
        move |payload| {
            let _ = exit_app.emit(TERMINAL_EXIT_EVENT, payload);
        },
        move |payload| {
            let _ = agent_app.emit(TERMINAL_AGENT_CHANGED_EVENT, payload);
        },
    )
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[command]
pub fn terminal_write(
    state: State<'_, TerminalManager>,
    session_id: String,
    data: String,
) -> Result<(), String> {
    state.write_to_session(&session_id, &data)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[command]
pub fn terminal_resize(
    state: State<'_, TerminalManager>,
    session_id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    state.resize_session(&session_id, cols, rows)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[command]
pub fn terminal_kill(state: State<'_, TerminalManager>, session_id: String) -> Result<(), String> {
    state.kill_session(&session_id)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[command]
pub fn terminal_kill_for_project(
    state: State<'_, TerminalManager>,
    project_root: String,
) -> Result<usize, String> {
    Ok(state.kill_for_project(&project_root))
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub struct TerminalManager;

#[cfg(any(target_os = "android", target_os = "ios"))]
impl Default for TerminalManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
impl TerminalManager {
    pub fn new() -> Self {
        Self
    }

    pub fn kill_all(&self) {}

    pub fn kill_for_project(&self, _project_root: &str) -> usize {
        0
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[command]
pub fn terminal_spawn(
    _request: TerminalSpawnRequest,
) -> Result<TerminalSessionInfo, String> {
    Err("terminal.unsupported_platform: Embedded terminal is only supported on desktop.".into())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[command]
pub fn terminal_write(_session_id: String, _data: String) -> Result<(), String> {
    Err("terminal.unsupported_platform: Embedded terminal is only supported on desktop.".into())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[command]
pub fn terminal_resize(_session_id: String, _cols: u16, _rows: u16) -> Result<(), String> {
    Err("terminal.unsupported_platform: Embedded terminal is only supported on desktop.".into())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[command]
pub fn terminal_kill(_session_id: String) -> Result<(), String> {
    Err("terminal.unsupported_platform: Embedded terminal is only supported on desktop.".into())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[command]
pub fn terminal_kill_for_project(_project_root: String) -> Result<usize, String> {
    Err("terminal.unsupported_platform: Embedded terminal is only supported on desktop.".into())
}

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn resolve_default_shell_is_non_empty() {
        let shell = resolve_default_shell();
        assert!(!shell.trim().is_empty());
    }

    #[test]
    fn invalid_profile_and_invalid_cwd_return_expected_errors() {
        let manager = TerminalManager::new();
        let temp = tempfile::tempdir().expect("tempdir");

        let invalid_profile = manager.spawn_session_with_emitters(
            TerminalSpawnRequest {
                cwd: Some(temp.path().to_string_lossy().into_owned()),
                project_root: None,
                cols: None,
                rows: None,
                profile: Some("nonexistent-profile".to_string()),
                args: None,
            },
            |_| {},
            |_| {},
            |_| {},
        );
        assert!(invalid_profile
            .expect_err("invalid profile should fail")
            .starts_with("terminal.invalid_profile:"));

        let missing_cwd = temp.path().join("does-not-exist");
        let invalid_cwd = manager.spawn_session_with_emitters(
            TerminalSpawnRequest {
                cwd: Some(missing_cwd.to_string_lossy().into_owned()),
                project_root: None,
                cols: None,
                rows: None,
                profile: Some("shell".to_string()),
                args: None,
            },
            |_| {},
            |_| {},
            |_| {},
        );
        assert!(invalid_cwd
            .expect_err("invalid cwd should fail")
            .starts_with("terminal.invalid_cwd:"));
    }

    #[test]
    fn kill_all_on_empty_manager_is_safe() {
        let manager = TerminalManager::new();
        manager.kill_all();
        assert_eq!(manager.kill_for_project("/tmp/nonexistent"), 0);
    }

    #[cfg(unix)]
    #[test]
    fn spawn_write_resize_exit_and_kill_lifecycle_on_pty() {
        let manager = TerminalManager::new();
        let temp = tempfile::tempdir().expect("tempdir");
        let project_dir = temp.path().join("paper");
        std::fs::create_dir_all(&project_dir).expect("create project dir");

        let (out_tx, out_rx) = mpsc::channel::<TerminalOutputPayload>();
        let (exit_tx, exit_rx) = mpsc::channel::<TerminalExitPayload>();

        let info = manager
            .spawn_session_with_emitters(
                TerminalSpawnRequest {
                    cwd: None,
                    project_root: Some(project_dir.to_string_lossy().into_owned()),
                    cols: Some(100),
                    rows: Some(30),
                    profile: Some("shell".to_string()),
                    args: Some(vec!["-c".to_string(), "echo pty_ready; exit 0".to_string()]),
                },
                move |payload| {
                    let _ = out_tx.send(payload);
                },
                move |payload| {
                    let _ = exit_tx.send(payload);
                },
                |_| {},
            )
            .expect("spawn shell in PTY");

        assert_eq!(info.profile, "shell");
        assert_eq!(info.title, "Terminal");

        let exit_payload = exit_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("receive terminal-exit");
        assert_eq!(exit_payload.session_id, info.session_id);
        assert_eq!(exit_payload.exit_code, Some(0));

        let mut output_text = String::new();
        while let Ok(chunk) = out_rx.try_recv() {
            let bytes = BASE64_STANDARD
                .decode(&chunk.data_b64)
                .expect("decode base64 output");
            output_text.push_str(&String::from_utf8_lossy(&bytes));
        }
        assert!(
            output_text.contains("pty_ready"),
            "expected PTY output to contain 'pty_ready', got: {output_text:?}"
        );

        let (exit_tx2, exit_rx2) = mpsc::channel::<TerminalExitPayload>();
        let long_lived = manager
            .spawn_session_with_emitters(
                TerminalSpawnRequest {
                    cwd: Some(project_dir.to_string_lossy().into_owned()),
                    project_root: Some(format!("{}/", project_dir.display())),
                    cols: Some(10),
                    rows: Some(2),
                    profile: Some("shell".to_string()),
                    args: Some(vec!["-c".to_string(), "cat".to_string()]),
                },
                |_| {},
                move |payload| {
                    let _ = exit_tx2.send(payload);
                },
                |_| {},
            )
            .expect("spawn long-lived cat session");

        manager
            .resize_session(&long_lived.session_id, 120, 40)
            .expect("resize session");
        manager
            .resize_session(&long_lived.session_id, 120, 40)
            .expect("duplicate identical resize should be a clean no-op");
        manager
            .write_to_session(&long_lived.session_id, "hello\n")
            .expect("write to session");

        let killed_count = manager.kill_for_project(&project_dir.to_string_lossy());
        assert_eq!(killed_count, 1);

        let _ = exit_rx2
            .recv_timeout(Duration::from_secs(5))
            .expect("receive exit after kill_for_project");

        for _ in 0..MAX_SESSIONS {
            manager
                .spawn_session_with_emitters(
                    TerminalSpawnRequest {
                        cwd: Some(project_dir.to_string_lossy().into_owned()),
                        project_root: None,
                        cols: None,
                        rows: None,
                        profile: Some("shell".to_string()),
                        args: Some(vec!["-c".to_string(), "cat".to_string()]),
                    },
                    |_| {},
                    |_| {},
                    |_| {},
                )
                .expect("spawn up to MAX_SESSIONS");
        }
        let limit_err = manager
            .spawn_session_with_emitters(
                TerminalSpawnRequest {
                    cwd: Some(project_dir.to_string_lossy().into_owned()),
                    project_root: None,
                    cols: None,
                    rows: None,
                    profile: Some("shell".to_string()),
                    args: Some(vec!["-c".to_string(), "cat".to_string()]),
                },
                |_| {},
                |_| {},
                |_| {},
            )
            .expect_err("9th session should fail");
        assert!(limit_err.starts_with("terminal.limit_reached:"));

        manager.kill_all();
    }

    #[cfg(windows)]
    #[test]
    fn spawn_write_resize_exit_and_kill_lifecycle_on_conpty() {
        let manager = TerminalManager::new();
        let temp = tempfile::tempdir().expect("tempdir");
        let project_dir = temp.path().join("paper");
        std::fs::create_dir_all(&project_dir).expect("create project dir");

        let shell = resolve_default_shell();
        let is_cmd = shell
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(&shell)
            .eq_ignore_ascii_case("cmd.exe");
        let one_shot_args = if is_cmd {
            vec![
                "/C".to_string(),
                "echo conpty_ready & echo ROOT=%SCIENCEBATCH_PROJECT_ROOT%".to_string(),
            ]
        } else {
            vec![
                "-NoProfile".to_string(),
                "-Command".to_string(),
                "Write-Output conpty_ready; Write-Output ('ROOT=' + $env:SCIENCEBATCH_PROJECT_ROOT); exit 0".to_string(),
            ]
        };

        let (out_tx, out_rx) = mpsc::channel::<TerminalOutputPayload>();
        let (exit_tx, exit_rx) = mpsc::channel::<TerminalExitPayload>();

        let info = manager
            .spawn_session_with_emitters(
                TerminalSpawnRequest {
                    cwd: None,
                    project_root: Some(project_dir.to_string_lossy().into_owned()),
                    cols: Some(100),
                    rows: Some(30),
                    profile: Some("shell".to_string()),
                    args: Some(one_shot_args),
                },
                move |payload| {
                    let _ = out_tx.send(payload);
                },
                move |payload| {
                    let _ = exit_tx.send(payload);
                },
                |_| {},
            )
            .expect("spawn shell in ConPTY");

        assert!(
            !info.cwd.starts_with(r"\\?\"),
            "ConPTY cwd must not contain Windows verbatim prefix: {}",
            info.cwd
        );

        // Windows ConPTY created with PSUEDOCONSOLE_INHERIT_CURSOR emits DSR (\x1b[6n)
        // and blocks until the terminal emulator responds with a cursor position report.
        let _ = manager.write_to_session(&info.session_id, "\x1b[1;1R");

        let exit_payload = match exit_rx.recv_timeout(Duration::from_secs(15)) {
            Ok(payload) => payload,
            Err(err) => {
                let mut buffered = String::new();
                while let Ok(chunk) = out_rx.try_recv() {
                    if let Ok(bytes) = BASE64_STANDARD.decode(&chunk.data_b64) {
                        buffered.push_str(&String::from_utf8_lossy(&bytes));
                    }
                }
                manager.kill_all();
                panic!("receive terminal-exit: {err}; captured output: {buffered:?}");
            }
        };
        assert_eq!(exit_payload.session_id, info.session_id);
        assert_eq!(exit_payload.exit_code, Some(0));

        let mut output_text = String::new();
        while let Ok(chunk) = out_rx.try_recv() {
            let bytes = BASE64_STANDARD
                .decode(&chunk.data_b64)
                .expect("decode base64 output");
            output_text.push_str(&String::from_utf8_lossy(&bytes));
        }
        assert!(
            output_text.contains("conpty_ready"),
            "expected ConPTY output to contain 'conpty_ready', got: {output_text:?}"
        );
        assert!(
            output_text.contains("ROOT="),
            "expected ConPTY output to contain 'ROOT=', got: {output_text:?}"
        );
        assert!(
            !output_text.contains(r"\\?\"),
            "SCIENCEBATCH_PROJECT_ROOT must not contain Windows verbatim prefix: {output_text:?}"
        );

        let (exit_tx2, exit_rx2) = mpsc::channel::<TerminalExitPayload>();
        let long_lived = manager
            .spawn_session_with_emitters(
                TerminalSpawnRequest {
                    cwd: Some(project_dir.to_string_lossy().into_owned()),
                    project_root: Some(format!("{}\\", project_dir.display())),
                    cols: Some(80),
                    rows: Some(24),
                    profile: Some("shell".to_string()),
                    args: None,
                },
                |_| {},
                move |payload| {
                    let _ = exit_tx2.send(payload);
                },
                |_| {},
            )
            .expect("spawn interactive ConPTY session");

        let _ = manager.write_to_session(&long_lived.session_id, "\x1b[1;1R");

        manager
            .resize_session(&long_lived.session_id, 120, 40)
            .expect("resize session");
        manager
            .resize_session(&long_lived.session_id, 120, 40)
            .expect("duplicate identical resize should be a clean no-op");
        manager
            .write_to_session(&long_lived.session_id, "echo alive\r\n")
            .expect("write to session");

        let killed_count = manager.kill_for_project(&project_dir.to_string_lossy());
        assert_eq!(killed_count, 1);

        let _ = exit_rx2
            .recv_timeout(Duration::from_secs(10))
            .expect("receive exit after kill_for_project");
        manager.kill_all();
    }

    #[test]
    fn classify_foreground_agent_matches_supported_clis_without_false_positives() {
        assert_eq!(classify_foreground_agent("agy", "agy"), "agy");
        assert_eq!(
            classify_foreground_agent("claude", "/usr/local/bin/claude --dangerously-skip-permissions"),
            "claude"
        );
        assert_eq!(classify_foreground_agent("codex", "codex"), "codex");
        assert_eq!(classify_foreground_agent("opencode", "opencode ."), "opencode");
        assert_eq!(classify_foreground_agent("pi", "pi"), "pi");
        assert_eq!(
            classify_foreground_agent(
                "node",
                "node /usr/local/lib/node_modules/@mariozechner/pi-coding-agent/dist/cli.js"
            ),
            "pi"
        );
        assert_eq!(classify_foreground_agent("grok", "grok"), "grok");
        assert_eq!(
            classify_foreground_agent("node", "npx -y @vibe-kit/grok-cli"),
            "grok"
        );

        // Ensure words containing "pi" or common shells/tools never false-match "pi".
        assert_eq!(classify_foreground_agent("pip", "pip install numpy"), "shell");
        assert_eq!(classify_foreground_agent("ping", "ping 1.1.1.1"), "shell");
        assert_eq!(classify_foreground_agent("python", "python app.py"), "shell");
        assert_eq!(classify_foreground_agent("python3", "python3 /tmp/pi.py"), "shell");
        assert_eq!(classify_foreground_agent("bash", "/bin/bash"), "shell");
        assert_eq!(classify_foreground_agent("zsh", "-zsh"), "shell");
        assert_eq!(classify_foreground_agent("vim", "vim pi"), "shell");
        assert_eq!(classify_foreground_agent("git", "git status"), "shell");
        assert_eq!(classify_foreground_agent("sleep", "sleep 5"), "shell");
    }

    #[test]
    fn resolve_profile_command_recognizes_new_cli_profiles() {
        for (profile, expected_title) in [
            ("opencode", "OpenCode"),
            ("pi", "Pi"),
            ("grok", "Grok CLI"),
        ] {
            match resolve_profile_command(profile, None) {
                Ok((_, title)) => assert_eq!(title, expected_title),
                Err(err) => assert!(
                    err.starts_with("terminal.cli_not_found:"),
                    "expected cli_not_found when '{profile}' is absent from PATH, got: {err}"
                ),
            }
        }
    }
}
