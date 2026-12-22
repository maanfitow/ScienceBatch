use serde::{Deserialize, Serialize};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::collections::HashSet;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::fs::File;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::io::Write;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::path::{Path, PathBuf};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::process::Stdio;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::time::Duration;
use tauri::command;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
const SKILL_MANIFEST_FILENAME: &str = "sciencebatch-skills.manifest.json";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const SKILL_MANIFEST_JSON: &str = include_str!("../../../skills/manifest.json");
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const VERSION_PROBE_TIMEOUT: Duration = Duration::from_secs(2);
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const MAX_VERSION_LINE_CHARS: usize = 80;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

#[cfg(not(any(target_os = "android", target_os = "ios")))]
struct BundledSkill {
    name: &'static str,
    skill_md: &'static str,
    openai_yaml: &'static str,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
const BUNDLED_SKILLS: &[BundledSkill] = &[
    BundledSkill {
        name: "sciencebatch-project",
        skill_md: include_str!("../../../skills/sciencebatch-project/SKILL.md"),
        openai_yaml: include_str!("../../../skills/sciencebatch-project/agents/openai.yaml"),
    },
    BundledSkill {
        name: "sciencebatch-write",
        skill_md: include_str!("../../../skills/sciencebatch-write/SKILL.md"),
        openai_yaml: include_str!("../../../skills/sciencebatch-write/agents/openai.yaml"),
    },
    BundledSkill {
        name: "sciencebatch-format",
        skill_md: include_str!("../../../skills/sciencebatch-format/SKILL.md"),
        openai_yaml: include_str!("../../../skills/sciencebatch-format/agents/openai.yaml"),
    },
    BundledSkill {
        name: "sciencebatch-bibliography",
        skill_md: include_str!("../../../skills/sciencebatch-bibliography/SKILL.md"),
        openai_yaml: include_str!("../../../skills/sciencebatch-bibliography/agents/openai.yaml"),
    },
    BundledSkill {
        name: "sciencebatch-diagnose",
        skill_md: include_str!("../../../skills/sciencebatch-diagnose/SKILL.md"),
        openai_yaml: include_str!("../../../skills/sciencebatch-diagnose/agents/openai.yaml"),
    },
    BundledSkill {
        name: "sciencebatch-export-pdf",
        skill_md: include_str!("../../../skills/sciencebatch-export-pdf/SKILL.md"),
        openai_yaml: include_str!("../../../skills/sciencebatch-export-pdf/agents/openai.yaml"),
    },
    BundledSkill {
        name: "sciencebatch-review",
        skill_md: include_str!("../../../skills/sciencebatch-review/SKILL.md"),
        openai_yaml: include_str!("../../../skills/sciencebatch-review/agents/openai.yaml"),
    },
    BundledSkill {
        name: "sciencebatch-workspace",
        skill_md: include_str!("../../../skills/sciencebatch-workspace/SKILL.md"),
        openai_yaml: include_str!("../../../skills/sciencebatch-workspace/agents/openai.yaml"),
    },
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedCliBinary {
    pub found: bool,
    pub is_fallback: bool,
    pub command: String,
    pub path: Option<String>,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssistantStatus {
    pub id: String,
    pub name: String,
    pub command: String,
    pub installed: bool,
    pub binary_path: Option<String>,
    pub version: Option<String>,
    pub supports_mcp: bool,
    pub mcp_project_configured: bool,
    pub mcp_global_configured: bool,
    pub skills_installed_count: usize,
    pub skills_total_count: usize,
    pub install_command: String,
    pub docs_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssistantEnvironmentStatus {
    pub cli: ResolvedCliBinary,
    pub project_root: Option<String>,
    pub assistants: Vec<AssistantStatus>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssistantSetupRequest {
    pub assistant: String,
    pub scope: String,
    pub project_root: Option<String>,
    #[serde(default = "default_true")]
    pub register_mcp: bool,
    #[serde(default = "default_true")]
    pub install_skills: bool,
    #[serde(default)]
    pub allow_write: bool,
    #[serde(default)]
    pub allow_resource_download: bool,
    #[serde(default = "default_true")]
    pub overwrite_skills: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupFilePreview {
    pub path: String,
    pub format: String,
    pub action: String,
    pub content: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssistantSetupPreview {
    pub assistant: String,
    pub scope: String,
    pub files: Vec<SetupFilePreview>,
    pub skills_target_dir: Option<String>,
    pub skills_count: usize,
    pub skill_names: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssistantSetupResult {
    pub assistant: String,
    pub scope: String,
    pub written_files: Vec<String>,
    pub installed_skills_dir: Option<String>,
    pub installed_skills_count: usize,
    pub warnings: Vec<String>,
    pub environment: AssistantEnvironmentStatus,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AssistantKind {
    Agy,
    Claude,
    Codex,
    OpenCode,
    Pi,
    Grok,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl AssistantKind {
    fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim() {
            "agy" => Ok(Self::Agy),
            "claude" => Ok(Self::Claude),
            "codex" => Ok(Self::Codex),
            "opencode" => Ok(Self::OpenCode),
            "pi" => Ok(Self::Pi),
            "grok" => Ok(Self::Grok),
            other => Err(format!(
                "assistant.invalid_assistant: Unsupported CLI assistant '{other}'."
            )),
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Agy => "agy",
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::OpenCode => "opencode",
            Self::Pi => "pi",
            Self::Grok => "grok",
        }
    }

    fn display_name(self) -> &'static str {
        match self {
            Self::Agy => "Antigravity (agy)",
            Self::Claude => "Claude Code",
            Self::Codex => "Codex CLI",
            Self::OpenCode => "OpenCode",
            Self::Pi => "Pi",
            Self::Grok => "Grok CLI",
        }
    }

    fn install_command(self) -> &'static str {
        match self {
            Self::Agy => "Install Antigravity CLI and ensure 'agy' is on PATH",
            Self::Claude => "npm install -g @anthropic-ai/claude-code",
            Self::Codex => "npm install -g @openai/codex",
            Self::OpenCode => "npm install -g opencode-ai",
            Self::Pi => "npm install -g @mariozechner/pi-coding-agent",
            Self::Grok => "npm install -g @vibe-kit/grok-cli",
        }
    }

    fn docs_url(self) -> &'static str {
        match self {
            Self::Agy => "https://antigravity.google/",
            Self::Claude => "https://docs.anthropic.com/en/docs/claude-code/overview",
            Self::Codex => "https://github.com/openai/codex",
            Self::OpenCode => "https://opencode.ai/docs",
            Self::Pi => "https://pi.dev",
            Self::Grok => "https://github.com/superagent-ai/grok-cli",
        }
    }

    fn supports_mcp(self) -> bool {
        !matches!(self, Self::Pi)
    }

    const fn all() -> [Self; 6] {
        [
            Self::Agy,
            Self::Claude,
            Self::Codex,
            Self::OpenCode,
            Self::Pi,
            Self::Grok,
        ]
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SetupScope {
    Project,
    Global,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl SetupScope {
    fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim() {
            "project" => Ok(Self::Project),
            "global" => Ok(Self::Global),
            other => Err(format!(
                "assistant.invalid_scope: Unsupported setup scope '{other}'."
            )),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Global => "global",
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Debug, Clone)]
enum PlannedFileFormat {
    PluginJson,
    McpJson,
    OpenCodeJson,
    TomlMcp,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl PlannedFileFormat {
    fn wire_format(&self) -> &'static str {
        match self {
            Self::PluginJson | Self::McpJson | Self::OpenCodeJson => "json",
            Self::TomlMcp => "toml",
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Debug, Clone)]
struct TargetPaths {
    primary_config: Option<PathBuf>,
    extra_plugin_json: Option<PathBuf>,
    skills_dir: PathBuf,
    format: Option<PlannedFileFormat>,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn resolve_home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(profile));
        }
        if let (Some(drive), Some(path)) = (
            std::env::var_os("HOMEDRIVE").filter(|v| !v.is_empty()),
            std::env::var_os("HOMEPATH").filter(|v| !v.is_empty()),
        ) {
            let mut combined = PathBuf::from(drive);
            combined.push(path);
            return Some(combined);
        }
        std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn find_binary_in_dir(dir: &Path, name: &str) -> Option<PathBuf> {
    if !dir.is_dir() {
        return None;
    }

    #[cfg(windows)]
    {
        let pathext_raw = std::env::var("PATHEXT")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| ".COM;.EXE;.BAT;.CMD".to_string());
        let exts: Vec<String> = pathext_raw
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| {
                if s.starts_with('.') {
                    s.to_string()
                } else {
                    format!(".{s}")
                }
            })
            .collect();

        let direct = dir.join(name);
        if is_executable_file(&direct) {
            return Some(direct);
        }

        let name_lower = name.to_ascii_lowercase();
        let has_known_ext = exts
            .iter()
            .any(|ext| name_lower.ends_with(&ext.to_ascii_lowercase()));
        if !has_known_ext {
            for ext in &exts {
                let candidate = dir.join(format!("{name}{ext}"));
                if is_executable_file(&candidate) {
                    return Some(candidate);
                }
            }
        }
        None
    }

    #[cfg(not(windows))]
    {
        let candidate = dir.join(name);
        is_executable_file(&candidate).then_some(candidate)
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn find_binary_on_path(name: &str) -> Option<PathBuf> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.contains('\0')
        || trimmed.contains('/')
        || trimmed.contains('\\')
    {
        return None;
    }

    let mut search_dirs: Vec<PathBuf> = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();

    if let Some(path_env) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_env) {
            if !dir.as_os_str().is_empty() && seen.insert(dir.clone()) {
                search_dirs.push(dir);
            }
        }
    }

    if let Some(home) = resolve_home_dir() {
        for rel in [".local/bin", ".npm-global/bin", ".cargo/bin"] {
            let dir = home.join(rel);
            if seen.insert(dir.clone()) {
                search_dirs.push(dir);
            }
        }
    }

    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()) {
            let dir = PathBuf::from(appdata).join("npm");
            if seen.insert(dir.clone()) {
                search_dirs.push(dir);
            }
        }
        if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
            let dir = PathBuf::from(local_appdata).join("Programs");
            if seen.insert(dir.clone()) {
                search_dirs.push(dir);
            }
        }
    }

    for dir in search_dirs {
        if let Some(found) = find_binary_in_dir(&dir, trimmed) {
            return Some(found);
        }
    }

    None
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn resolve_sciencebatch_cli_binary() -> ResolvedCliBinary {
    if let Ok(current_exe) = std::env::current_exe() {
        if let Some(parent) = current_exe.parent() {
            let mut candidates: Vec<PathBuf> = Vec::new();
            #[cfg(windows)]
            candidates.push(parent.join("sciencebatch-cli.exe"));
            #[cfg(not(windows))]
            candidates.push(parent.join("sciencebatch-cli"));

            if let Some(name) = current_exe.file_name().and_then(|s| s.to_str()) {
                if let Some((_, triple)) = name.rsplit_once('-') {
                    #[cfg(windows)]
                    candidates.push(parent.join(format!("sciencebatch-cli-{triple}.exe")));
                    #[cfg(not(windows))]
                    candidates.push(parent.join(format!("sciencebatch-cli-{triple}")));
                }
            }

            for candidate in candidates {
                if is_executable_file(&candidate) {
                    let path_str = candidate.to_string_lossy().into_owned();
                    return ResolvedCliBinary {
                        found: true,
                        is_fallback: false,
                        command: path_str.clone(),
                        path: Some(path_str),
                        source: Some("bundled".to_string()),
                    };
                }
            }

            if let Ok(entries) = std::fs::read_dir(parent) {
                let mut sidecars: Vec<PathBuf> = entries
                    .flatten()
                    .map(|entry| entry.path())
                    .filter(|path| {
                        path.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.starts_with("sciencebatch-cli-"))
                            && is_executable_file(path)
                    })
                    .collect();
                sidecars.sort();
                if let Some(sidecar) = sidecars.into_iter().next() {
                    let path_str = sidecar.to_string_lossy().into_owned();
                    return ResolvedCliBinary {
                        found: true,
                        is_fallback: false,
                        command: path_str.clone(),
                        path: Some(path_str),
                        source: Some("bundled".to_string()),
                    };
                }
            }
        }
    }

    if let Some(path_bin) = find_binary_on_path("sciencebatch-cli") {
        let path_str = path_bin.to_string_lossy().into_owned();
        return ResolvedCliBinary {
            found: true,
            is_fallback: false,
            command: path_str.clone(),
            path: Some(path_str),
            source: Some("path".to_string()),
        };
    }

    ResolvedCliBinary {
        found: false,
        is_fallback: true,
        command: "sciencebatch-cli".to_string(),
        path: None,
        source: Some("fallback".to_string()),
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn normalize_cli_version(raw: &str) -> String {
    static SEMVER_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = SEMVER_RE.get_or_init(|| {
        regex::Regex::new(r"\b[vV]?(\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?)\b")
            .expect("valid semver regex")
    });
    if let Some(caps) = re.captures(raw) {
        if let Some(matched) = caps.get(1) {
            return matched.as_str().to_string();
        }
    }
    let fallback = raw
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
        .trim_start_matches(['v', 'V'])
        .trim();
    fallback.chars().take(MAX_VERSION_LINE_CHARS).collect()
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn probe_cli_version(binary_path: &Path) -> Option<String> {
    let mut command = {
        #[cfg(windows)]
        {
            let lower = binary_path.to_string_lossy().to_ascii_lowercase();
            if lower.ends_with(".cmd") || lower.ends_with(".bat") {
                let mut cmd = tokio::process::Command::new("cmd.exe");
                cmd.arg("/C").arg(binary_path);
                cmd
            } else {
                tokio::process::Command::new(binary_path)
            }
        }
        #[cfg(not(windows))]
        {
            tokio::process::Command::new(binary_path)
        }
    };

    command
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    crate::automation::configure_background_command(&mut command);

    let output = tokio::time::timeout(VERSION_PROBE_TIMEOUT, command.output())
        .await
        .ok()?
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let first_line = stdout
        .lines()
        .chain(stderr.lines())
        .map(str::trim)
        .find(|line| !line.is_empty())?;

    let normalized = normalize_cli_version(first_line);
    (!normalized.is_empty()).then_some(normalized)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn reject_symlink_path(path: &Path) -> Result<(), String> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(format!(
            "assistant.symlink_rejected: Refusing to operate on symbolic link '{}'.",
            path.display()
        )),
        Ok(_) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!(
            "assistant.io_failed: Failed to inspect path '{}': {err}",
            path.display()
        )),
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn is_macos_system_symlink(path: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        path == Path::new("/var") || path == Path::new("/tmp") || path == Path::new("/etc")
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        false
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn reject_symlinks_in_existing_ancestors(path: &Path) -> Result<(), String> {
    for ancestor in path.ancestors() {
        if ancestor.as_os_str().is_empty() || is_macos_system_symlink(ancestor) {
            continue;
        }
        reject_symlink_path(ancestor)?;
    }
    Ok(())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn has_symlink_in_path_or_ancestors(path: &Path) -> bool {
    reject_symlinks_in_existing_ancestors(path).is_err()
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn is_valid_sciencebatch_skill_md(content: &str, skill_name: &str) -> bool {
    let normalized = content.replace("\r\n", "\n");
    if !normalized.starts_with("---\n") {
        return false;
    }
    let after_open = &normalized[4..];
    let frontmatter = match after_open.find("\n---") {
        Some(end) => &after_open[..end],
        None => return false,
    };
    let expected = format!("name: {skill_name}");
    frontmatter.lines().any(|line| line.trim() == expected)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn is_valid_sciencebatch_manifest(content: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(content)
        .ok()
        .and_then(|value| {
            value
                .get("package")
                .and_then(|pkg| pkg.as_str())
                .map(|pkg| pkg == "sciencebatch-skills")
        })
        .unwrap_or(false)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn validate_existing_skills_target(dest_dir: &Path) -> Result<(), String> {
    reject_symlinks_in_existing_ancestors(dest_dir)?;
    if let Ok(meta) = std::fs::symlink_metadata(dest_dir) {
        if !meta.is_dir() {
            return Err(format!(
                "assistant.invalid_skills_dir: Skills destination '{}' is not a directory.",
                dest_dir.display()
            ));
        }
    }

    let manifest_path = dest_dir.join(SKILL_MANIFEST_FILENAME);
    reject_symlink_path(&manifest_path)?;
    if let Ok(meta) = std::fs::symlink_metadata(&manifest_path) {
        if !meta.is_file() {
            return Err(format!(
                "assistant.foreign_manifest_conflict: Existing '{}' is not a regular file.",
                manifest_path.display()
            ));
        }
        let existing_manifest = std::fs::read_to_string(&manifest_path).map_err(|err| {
            format!(
                "assistant.io_failed: Failed to read '{}': {err}",
                manifest_path.display()
            )
        })?;
        if !is_valid_sciencebatch_manifest(&existing_manifest) {
            return Err(format!(
                "assistant.foreign_manifest_conflict: Existing '{}' does not belong to ScienceBatch.",
                manifest_path.display()
            ));
        }
    }

    for skill in BUNDLED_SKILLS {
        let skill_dir = dest_dir.join(skill.name);
        reject_symlink_path(&skill_dir)?;
        let skill_md_path = skill_dir.join("SKILL.md");
        reject_symlink_path(&skill_md_path)?;
        let agents_dir = skill_dir.join("agents");
        reject_symlink_path(&agents_dir)?;
        let openai_yaml_path = agents_dir.join("openai.yaml");
        reject_symlink_path(&openai_yaml_path)?;

        if let Ok(meta) = std::fs::symlink_metadata(&skill_dir) {
            if !meta.is_dir() {
                return Err(format!(
                    "assistant.foreign_skill_conflict: Existing path '{}' is not a directory.",
                    skill_dir.display()
                ));
            }
            let md_meta = std::fs::symlink_metadata(&skill_md_path).map_err(|_| {
                format!(
                    "assistant.foreign_skill_conflict: Existing skill directory '{}' is missing SKILL.md and will not be overwritten.",
                    skill_dir.display()
                )
            })?;
            if !md_meta.is_file() {
                return Err(format!(
                    "assistant.foreign_skill_conflict: Existing '{}' is not a regular file.",
                    skill_md_path.display()
                ));
            }
            let content = std::fs::read_to_string(&skill_md_path).map_err(|err| {
                format!(
                    "assistant.io_failed: Failed to read '{}': {err}",
                    skill_md_path.display()
                )
            })?;
            if !is_valid_sciencebatch_skill_md(&content, skill.name) {
                return Err(format!(
                    "assistant.foreign_skill_conflict: Existing skill '{}' does not belong to ScienceBatch and will not be overwritten.",
                    skill_dir.display()
                ));
            }
        }
    }

    Ok(())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
struct StageDirGuard {
    path: PathBuf,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl Drop for StageDirGuard {
    fn drop(&mut self) {
        if self.path.exists() {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn install_bundled_skills(dest_dir: &Path, overwrite: bool) -> Result<usize, String> {
    validate_existing_skills_target(dest_dir)?;

    let mut skills_to_install: Vec<&BundledSkill> = Vec::new();
    for skill in BUNDLED_SKILLS {
        let skill_dir = dest_dir.join(skill.name);
        if overwrite || !skill_dir.exists() {
            skills_to_install.push(skill);
        }
    }

    let manifest_dest = dest_dir.join(SKILL_MANIFEST_FILENAME);
    let write_manifest = overwrite || !manifest_dest.exists() || !skills_to_install.is_empty();

    if skills_to_install.is_empty() && !write_manifest {
        return Ok(0);
    }

    std::fs::create_dir_all(dest_dir).map_err(|err| {
        format!(
            "assistant.io_failed: Failed to create skills directory '{}': {err}",
            dest_dir.display()
        )
    })?;

    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let stage_dir = dest_dir.join(format!(
        ".sciencebatch-skills-stage-{}-{seq}",
        std::process::id()
    ));
    let backup_dir = stage_dir.join("backup");
    std::fs::create_dir_all(&backup_dir).map_err(|err| {
        format!(
            "assistant.io_failed: Failed to create skills staging directory '{}': {err}",
            stage_dir.display()
        )
    })?;
    let _stage_guard = StageDirGuard {
        path: stage_dir.clone(),
    };

    for skill in &skills_to_install {
        let staged_skill_dir = stage_dir.join(skill.name);
        let staged_agents_dir = staged_skill_dir.join("agents");
        std::fs::create_dir_all(&staged_agents_dir).map_err(|err| {
            format!(
                "assistant.io_failed: Failed to stage skill '{}': {err}",
                skill.name
            )
        })?;
        std::fs::write(staged_skill_dir.join("SKILL.md"), skill.skill_md).map_err(|err| {
            format!(
                "assistant.io_failed: Failed to write staged SKILL.md for '{}': {err}",
                skill.name
            )
        })?;
        std::fs::write(staged_agents_dir.join("openai.yaml"), skill.openai_yaml).map_err(|err| {
            format!(
                "assistant.io_failed: Failed to write staged openai.yaml for '{}': {err}",
                skill.name
            )
        })?;
    }

    let staged_manifest = stage_dir.join(SKILL_MANIFEST_FILENAME);
    if write_manifest {
        std::fs::write(&staged_manifest, SKILL_MANIFEST_JSON).map_err(|err| {
            format!("assistant.io_failed: Failed to write staged skills manifest: {err}")
        })?;
    }

    struct SwappedEntry {
        dest: PathBuf,
        backup: Option<PathBuf>,
        is_dir: bool,
    }

    let mut swapped: Vec<SwappedEntry> = Vec::new();
    let rollback = |entries: Vec<SwappedEntry>| {
        for entry in entries.into_iter().rev() {
            if entry.dest.exists() {
                if entry.is_dir {
                    let _ = std::fs::remove_dir_all(&entry.dest);
                } else {
                    let _ = std::fs::remove_file(&entry.dest);
                }
            }
            if let Some(backup) = entry.backup {
                if backup.exists() {
                    let _ = std::fs::rename(&backup, &entry.dest);
                }
            }
        }
    };

    for skill in &skills_to_install {
        let dest_skill = dest_dir.join(skill.name);
        let staged_skill = stage_dir.join(skill.name);
        let backup_skill = backup_dir.join(skill.name);
        let had_existing = dest_skill.exists();

        if had_existing {
            if let Err(err) = std::fs::rename(&dest_skill, &backup_skill) {
                rollback(swapped);
                return Err(format!(
                    "assistant.io_failed: Failed to back up existing skill '{}': {err}",
                    dest_skill.display()
                ));
            }
        }

        if let Err(err) = std::fs::rename(&staged_skill, &dest_skill) {
            if had_existing && backup_skill.exists() {
                let _ = std::fs::rename(&backup_skill, &dest_skill);
            }
            rollback(swapped);
            return Err(format!(
                "assistant.io_failed: Failed to install skill '{}': {err}",
                dest_skill.display()
            ));
        }

        swapped.push(SwappedEntry {
            dest: dest_skill,
            backup: had_existing.then_some(backup_skill),
            is_dir: true,
        });
    }

    if write_manifest {
        let backup_manifest = backup_dir.join(SKILL_MANIFEST_FILENAME);
        let had_existing = manifest_dest.exists();

        if had_existing {
            if let Err(err) = std::fs::rename(&manifest_dest, &backup_manifest) {
                rollback(swapped);
                return Err(format!(
                    "assistant.io_failed: Failed to back up existing manifest '{}': {err}",
                    manifest_dest.display()
                ));
            }
        }

        if let Err(err) = std::fs::rename(&staged_manifest, &manifest_dest) {
            if had_existing && backup_manifest.exists() {
                let _ = std::fs::rename(&backup_manifest, &manifest_dest);
            }
            rollback(swapped);
            return Err(format!(
                "assistant.io_failed: Failed to install skills manifest '{}': {err}",
                manifest_dest.display()
            ));
        }
    }

    Ok(skills_to_install.len())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn check_skills_installed(dest_dir: &Path) -> bool {
    count_installed_bundled_skills(dest_dir) == BUNDLED_SKILLS.len()
        && is_manifest_present_and_valid(dest_dir)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn is_manifest_present_and_valid(dest_dir: &Path) -> bool {
    if has_symlink_in_path_or_ancestors(dest_dir) || !dest_dir.is_dir() {
        return false;
    }
    let manifest_path = dest_dir.join(SKILL_MANIFEST_FILENAME);
    if reject_symlink_path(&manifest_path).is_err() {
        return false;
    }
    let Ok(manifest_content) = std::fs::read_to_string(&manifest_path) else {
        return false;
    };
    is_valid_sciencebatch_manifest(&manifest_content)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn count_installed_bundled_skills(dest_dir: &Path) -> usize {
    if has_symlink_in_path_or_ancestors(dest_dir) || !dest_dir.is_dir() {
        return 0;
    }
    let mut count = 0;
    for skill in BUNDLED_SKILLS {
        let skill_dir = dest_dir.join(skill.name);
        let skill_md_path = skill_dir.join("SKILL.md");
        if reject_symlink_path(&skill_dir).is_err() || reject_symlink_path(&skill_md_path).is_err() {
            continue;
        }
        if let Ok(meta) = std::fs::symlink_metadata(&skill_md_path) {
            if meta.is_file() {
                count += 1;
            }
        }
    }
    count
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn bundled_skills_match_disk(dest_dir: &Path) -> bool {
    if !check_skills_installed(dest_dir) {
        return false;
    }
    let Ok(manifest) = std::fs::read_to_string(dest_dir.join(SKILL_MANIFEST_FILENAME)) else {
        return false;
    };
    if manifest != SKILL_MANIFEST_JSON {
        return false;
    }
    for skill in BUNDLED_SKILLS {
        let skill_dir = dest_dir.join(skill.name);
        let Ok(md) = std::fs::read_to_string(skill_dir.join("SKILL.md")) else {
            return false;
        };
        if md != skill.skill_md {
            return false;
        }
        let yaml_path = skill_dir.join("agents").join("openai.yaml");
        if reject_symlink_path(&skill_dir.join("agents")).is_err()
            || reject_symlink_path(&yaml_path).is_err()
        {
            return false;
        }
        let Ok(yaml) = std::fs::read_to_string(yaml_path) else {
            return false;
        };
        if yaml != skill.openai_yaml {
            return false;
        }
    }
    true
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn merge_json_mcp_config(
    existing: Option<&str>,
    command: &str,
    args: &[String],
) -> Result<String, String> {
    let mut root = match existing {
        Some(raw) if !raw.trim().is_empty() => serde_json::from_str::<serde_json::Value>(raw)
            .map_err(|err| {
                format!("assistant.invalid_existing_config: Existing JSON config is invalid: {err}")
            })?,
        _ => serde_json::json!({}),
    };

    let root_obj = root.as_object_mut().ok_or_else(|| {
        "assistant.invalid_existing_config: Existing JSON config root must be a JSON object."
            .to_string()
    })?;

    if !root_obj.contains_key("mcpServers") {
        root_obj.insert("mcpServers".to_string(), serde_json::json!({}));
    }

    let servers_obj = root_obj
        .get_mut("mcpServers")
        .and_then(|value| value.as_object_mut())
        .ok_or_else(|| {
            "assistant.invalid_existing_config: Existing 'mcpServers' field must be a JSON object."
                .to_string()
        })?;

    servers_obj.insert(
        "sciencebatch".to_string(),
        serde_json::json!({
            "command": command,
            "args": args,
        }),
    );

    let mut formatted = serde_json::to_string_pretty(&root).map_err(|err| {
        format!("assistant.io_failed: Failed to serialize JSON config: {err}")
    })?;
    formatted.push('\n');
    Ok(formatted)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn merge_opencode_mcp_config(
    existing: Option<&str>,
    command: &str,
    args: &[String],
) -> Result<String, String> {
    let mut root = match existing {
        Some(raw) if !raw.trim().is_empty() => serde_json::from_str::<serde_json::Value>(raw)
            .map_err(|err| {
                format!("assistant.invalid_existing_config: Existing JSON config is invalid: {err}")
            })?,
        _ => serde_json::json!({}),
    };

    let root_obj = root.as_object_mut().ok_or_else(|| {
        "assistant.invalid_existing_config: Existing JSON config root must be a JSON object."
            .to_string()
    })?;

    if !root_obj.contains_key("mcp") {
        root_obj.insert("mcp".to_string(), serde_json::json!({}));
    }

    let mcp_obj = root_obj
        .get_mut("mcp")
        .and_then(|value| value.as_object_mut())
        .ok_or_else(|| {
            "assistant.invalid_existing_config: Existing 'mcp' field must be a JSON object."
                .to_string()
        })?;

    let mut command_array = Vec::with_capacity(1 + args.len());
    command_array.push(command.to_string());
    command_array.extend(args.iter().cloned());

    mcp_obj.insert(
        "sciencebatch".to_string(),
        serde_json::json!({
            "type": "local",
            "command": command_array,
            "enabled": true,
        }),
    );

    let mut formatted = serde_json::to_string_pretty(&root).map_err(|err| {
        format!("assistant.io_failed: Failed to serialize JSON config: {err}")
    })?;
    formatted.push('\n');
    Ok(formatted)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn merge_toml_mcp_config(
    existing: Option<&str>,
    command: &str,
    args: &[String],
) -> Result<String, String> {
    let mut doc = match existing {
        Some(raw) if !raw.trim().is_empty() => {
            raw.parse::<toml_edit::DocumentMut>().map_err(|err| {
                format!("assistant.invalid_existing_config: Existing TOML config is invalid: {err}")
            })?
        }
        _ => toml_edit::DocumentMut::new(),
    };

    if let Some(existing_mcp) = doc.get("mcp_servers") {
        if !existing_mcp.is_table_like() {
            return Err(
                "assistant.invalid_existing_config: Existing 'mcp_servers' entry must be a TOML table."
                    .to_string(),
            );
        }
    } else {
        let mut table = toml_edit::Table::new();
        table.set_implicit(true);
        doc.insert("mcp_servers", toml_edit::Item::Table(table));
    }

    let mcp_servers = doc
        .get_mut("mcp_servers")
        .and_then(|item| item.as_table_like_mut())
        .ok_or_else(|| {
            "assistant.invalid_existing_config: Existing 'mcp_servers' entry must be a TOML table."
                .to_string()
        })?;

    if let Some(existing_sb) = mcp_servers.get("sciencebatch") {
        if !existing_sb.is_table_like() {
            return Err(
                "assistant.invalid_existing_config: Existing 'mcp_servers.sciencebatch' entry must be a TOML table."
                    .to_string(),
            );
        }
    } else {
        mcp_servers.insert(
            "sciencebatch",
            toml_edit::Item::Table(toml_edit::Table::new()),
        );
    }

    let sb_table = mcp_servers
        .get_mut("sciencebatch")
        .and_then(|item| item.as_table_like_mut())
        .ok_or_else(|| {
            "assistant.invalid_existing_config: Existing 'mcp_servers.sciencebatch' entry must be a TOML table."
                .to_string()
        })?;

    sb_table.insert("command", toml_edit::value(command));
    let mut arr = toml_edit::Array::new();
    for arg in args {
        arr.push(arg.as_str());
    }
    sb_table.insert("args", toml_edit::value(arr));

    Ok(doc.to_string())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn read_existing_non_symlink_text(path: &Path) -> Result<Option<String>, String> {
    reject_symlinks_in_existing_ancestors(path)?;
    match std::fs::symlink_metadata(path) {
        Ok(meta) => {
            if !meta.is_file() {
                return Err(format!(
                    "assistant.invalid_existing_config: Config path '{}' exists and is not a regular file.",
                    path.display()
                ));
            }
            let content = std::fs::read_to_string(path).map_err(|err| {
                format!(
                    "assistant.io_failed: Failed to read existing config '{}': {err}",
                    path.display()
                )
            })?;
            Ok(Some(content))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(format!(
            "assistant.io_failed: Failed to inspect config '{}': {err}",
            path.display()
        )),
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn write_file_atomic_no_symlink(path: &Path, content: &str) -> Result<(), String> {
    reject_symlinks_in_existing_ancestors(path)?;
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => {
            std::fs::create_dir_all(parent).map_err(|err| {
                format!(
                    "assistant.io_failed: Failed to create directory '{}': {err}",
                    parent.display()
                )
            })?;
            parent
        }
        _ => Path::new("."),
    };
    reject_symlinks_in_existing_ancestors(path)?;

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("config");
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!("{file_name}.tmp.{}.{seq}", std::process::id()));

    let write_res = (|| -> std::io::Result<()> {
        let mut file = File::create(&tmp_path)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!(
            "assistant.io_failed: Failed to write temporary file '{}': {err}",
            tmp_path.display()
        ));
    }

    if let Err(err) = std::fs::rename(&tmp_path, path) {
        if err.kind() == std::io::ErrorKind::AlreadyExists {
            if let Err(rm_err) = std::fs::remove_file(path) {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(format!(
                    "assistant.io_failed: Failed to replace '{}': {rm_err}",
                    path.display()
                ));
            }
            if let Err(retry_err) = std::fs::rename(&tmp_path, path) {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(format!(
                    "assistant.io_failed: Failed to rename temporary file to '{}': {retry_err}",
                    path.display()
                ));
            }
        } else {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(format!(
                "assistant.io_failed: Failed to write '{}': {err}",
                path.display()
            ));
        }
    }

    Ok(())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn resolve_targets(
    assistant: AssistantKind,
    scope: SetupScope,
    canonical_project_root: Option<&Path>,
    home_dir: Option<&Path>,
) -> Result<TargetPaths, String> {
    match (assistant, scope) {
        (AssistantKind::Agy, SetupScope::Project) => {
            let root = canonical_project_root.ok_or_else(|| {
                "assistant.invalid_project_root: Project root is required for project scope."
                    .to_string()
            })?;
            let plugin_dir = root.join(".agents").join("plugins").join("sciencebatch");
            Ok(TargetPaths {
                primary_config: Some(plugin_dir.join("mcp_config.json")),
                extra_plugin_json: Some(plugin_dir.join("plugin.json")),
                skills_dir: root.join(".agents").join("skills"),
                format: Some(PlannedFileFormat::McpJson),
            })
        }
        (AssistantKind::Agy, SetupScope::Global) => {
            let home = home_dir.ok_or_else(|| {
                "assistant.home_dir_unavailable: Could not resolve user home directory."
                    .to_string()
            })?;
            let config_dir = home.join(".gemini").join("config");
            Ok(TargetPaths {
                primary_config: Some(config_dir.join("mcp_config.json")),
                extra_plugin_json: None,
                skills_dir: config_dir.join("skills"),
                format: Some(PlannedFileFormat::McpJson),
            })
        }
        (AssistantKind::Claude, SetupScope::Project) => {
            let root = canonical_project_root.ok_or_else(|| {
                "assistant.invalid_project_root: Project root is required for project scope."
                    .to_string()
            })?;
            Ok(TargetPaths {
                primary_config: Some(root.join(".mcp.json")),
                extra_plugin_json: None,
                skills_dir: root.join(".claude").join("skills"),
                format: Some(PlannedFileFormat::McpJson),
            })
        }
        (AssistantKind::Claude, SetupScope::Global) => {
            let home = home_dir.ok_or_else(|| {
                "assistant.home_dir_unavailable: Could not resolve user home directory."
                    .to_string()
            })?;
            Ok(TargetPaths {
                primary_config: Some(home.join(".claude.json")),
                extra_plugin_json: None,
                skills_dir: home.join(".claude").join("skills"),
                format: Some(PlannedFileFormat::McpJson),
            })
        }
        (AssistantKind::Codex, SetupScope::Project) => {
            let root = canonical_project_root.ok_or_else(|| {
                "assistant.invalid_project_root: Project root is required for project scope."
                    .to_string()
            })?;
            Ok(TargetPaths {
                primary_config: Some(root.join(".codex").join("config.toml")),
                extra_plugin_json: None,
                skills_dir: root.join(".agents").join("skills"),
                format: Some(PlannedFileFormat::TomlMcp),
            })
        }
        (AssistantKind::Codex, SetupScope::Global) => {
            let home = home_dir.ok_or_else(|| {
                "assistant.home_dir_unavailable: Could not resolve user home directory."
                    .to_string()
            })?;
            Ok(TargetPaths {
                primary_config: Some(home.join(".codex").join("config.toml")),
                extra_plugin_json: None,
                skills_dir: home.join(".agents").join("skills"),
                format: Some(PlannedFileFormat::TomlMcp),
            })
        }
        (AssistantKind::OpenCode, SetupScope::Project) => {
            let root = canonical_project_root.ok_or_else(|| {
                "assistant.invalid_project_root: Project root is required for project scope."
                    .to_string()
            })?;
            Ok(TargetPaths {
                primary_config: Some(root.join("opencode.json")),
                extra_plugin_json: None,
                skills_dir: root.join(".opencode").join("skills"),
                format: Some(PlannedFileFormat::OpenCodeJson),
            })
        }
        (AssistantKind::OpenCode, SetupScope::Global) => {
            let home = home_dir.ok_or_else(|| {
                "assistant.home_dir_unavailable: Could not resolve user home directory."
                    .to_string()
            })?;
            let config_dir = home.join(".config").join("opencode");
            Ok(TargetPaths {
                primary_config: Some(config_dir.join("opencode.json")),
                extra_plugin_json: None,
                skills_dir: config_dir.join("skills"),
                format: Some(PlannedFileFormat::OpenCodeJson),
            })
        }
        (AssistantKind::Pi, SetupScope::Project) => {
            let root = canonical_project_root.ok_or_else(|| {
                "assistant.invalid_project_root: Project root is required for project scope."
                    .to_string()
            })?;
            Ok(TargetPaths {
                primary_config: None,
                extra_plugin_json: None,
                skills_dir: root.join(".agents").join("skills"),
                format: None,
            })
        }
        (AssistantKind::Pi, SetupScope::Global) => {
            let home = home_dir.ok_or_else(|| {
                "assistant.home_dir_unavailable: Could not resolve user home directory."
                    .to_string()
            })?;
            Ok(TargetPaths {
                primary_config: None,
                extra_plugin_json: None,
                skills_dir: home.join(".agents").join("skills"),
                format: None,
            })
        }
        (AssistantKind::Grok, SetupScope::Project) => {
            let root = canonical_project_root.ok_or_else(|| {
                "assistant.invalid_project_root: Project root is required for project scope."
                    .to_string()
            })?;
            Ok(TargetPaths {
                primary_config: Some(root.join(".grok").join("config.toml")),
                extra_plugin_json: None,
                skills_dir: root.join(".agents").join("skills"),
                format: Some(PlannedFileFormat::TomlMcp),
            })
        }
        (AssistantKind::Grok, SetupScope::Global) => {
            let home = home_dir.ok_or_else(|| {
                "assistant.home_dir_unavailable: Could not resolve user home directory."
                    .to_string()
            })?;
            Ok(TargetPaths {
                primary_config: Some(home.join(".grok").join("config.toml")),
                extra_plugin_json: None,
                skills_dir: home.join(".agents").join("skills"),
                format: Some(PlannedFileFormat::TomlMcp),
            })
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn build_mcp_args(
    scope: SetupScope,
    canonical_project_root: Option<&Path>,
    allow_write: bool,
    allow_resource_download: bool,
) -> Result<Vec<String>, String> {
    let mut args = vec!["mcp".to_string(), "serve".to_string()];
    if scope == SetupScope::Project {
        let root = canonical_project_root.ok_or_else(|| {
            "assistant.invalid_project_root: Project root is required for project scope."
                .to_string()
        })?;
        args.push("--root".to_string());
        args.push(root.to_string_lossy().into_owned());
    }
    if allow_write {
        args.push("--allow-write".to_string());
    }
    if allow_resource_download {
        args.push("--allow-resource-download".to_string());
    }
    Ok(args)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn strip_windows_verbatim_prefix(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let raw = path.to_string_lossy();
        if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{unc}"));
        }
        if let Some(stripped) = raw.strip_prefix(r"\\?\") {
            return PathBuf::from(stripped);
        }
    }
    path
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn canonicalize_required_project_root(project_root: Option<&str>) -> Result<PathBuf, String> {
    let raw = project_root
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            "assistant.invalid_project_root: Project root is required for project scope."
                .to_string()
        })?;
    let canonical = strip_windows_verbatim_prefix(std::fs::canonicalize(raw).map_err(|err| {
        format!("assistant.invalid_project_root: Invalid project root '{raw}': {err}")
    })?);
    if !canonical.is_dir() {
        return Err(format!(
            "assistant.invalid_project_root: Project root '{raw}' is not a directory."
        ));
    }
    Ok(canonical)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn canonicalize_optional_project_root(project_root: Option<&str>) -> Option<PathBuf> {
    let raw = project_root.map(str::trim).filter(|s| !s.is_empty())?;
    let canonical = strip_windows_verbatim_prefix(std::fs::canonicalize(raw).ok()?);
    canonical.is_dir().then_some(canonical)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn is_json_mcp_configured(path: &Path) -> bool {
    let Ok(Some(raw)) = read_existing_non_symlink_text(path) else {
        return false;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return false;
    };
    value
        .get("mcpServers")
        .and_then(|servers| servers.get("sciencebatch"))
        .and_then(|entry| entry.get("command"))
        .and_then(|cmd| cmd.as_str())
        .is_some_and(|cmd| !cmd.trim().is_empty())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn is_opencode_mcp_configured(path: &Path) -> bool {
    let Ok(Some(raw)) = read_existing_non_symlink_text(path) else {
        return false;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return false;
    };
    let Some(entry) = value.get("mcp").and_then(|mcp| mcp.get("sciencebatch")) else {
        return false;
    };
    let is_enabled = entry
        .get("enabled")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let has_command = entry
        .get("command")
        .and_then(|cmd| cmd.as_array())
        .is_some_and(|arr| {
            arr.first()
                .and_then(|v| v.as_str())
                .is_some_and(|s| !s.trim().is_empty())
        });
    is_enabled && has_command
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn is_toml_mcp_configured(path: &Path) -> bool {
    let Ok(Some(raw)) = read_existing_non_symlink_text(path) else {
        return false;
    };
    let Ok(doc) = raw.parse::<toml_edit::DocumentMut>() else {
        return false;
    };
    doc.get("mcp_servers")
        .and_then(|servers| servers.get("sciencebatch"))
        .and_then(|entry| entry.get("command"))
        .and_then(|cmd| cmd.as_str())
        .is_some_and(|cmd| !cmd.trim().is_empty())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn check_mcp_registered(kind: AssistantKind, targets: &TargetPaths) -> bool {
    if !kind.supports_mcp() {
        return false;
    }
    if let Some(plugin_json) = &targets.extra_plugin_json {
        if read_existing_non_symlink_text(plugin_json)
            .ok()
            .flatten()
            .is_none()
        {
            return false;
        }
    }
    let Some(primary_config) = &targets.primary_config else {
        return false;
    };
    match kind {
        AssistantKind::Agy | AssistantKind::Claude => is_json_mcp_configured(primary_config),
        AssistantKind::OpenCode => is_opencode_mcp_configured(primary_config),
        AssistantKind::Codex | AssistantKind::Grok => is_toml_mcp_configured(primary_config),
        AssistantKind::Pi => false,
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn detect_environment_with_home(
    project_root: Option<&str>,
    home_dir: Option<&Path>,
    probe_versions: bool,
) -> Result<AssistantEnvironmentStatus, String> {
    let canonical_root = canonicalize_optional_project_root(project_root);
    let cli = resolve_sciencebatch_cli_binary();

    let mut assistants = Vec::with_capacity(AssistantKind::all().len());
    for kind in AssistantKind::all() {
        let bin_path = find_binary_on_path(kind.id());
        let version = match (probe_versions, bin_path.as_deref()) {
            (true, Some(path)) => probe_cli_version(path).await,
            _ => None,
        };

        let project_targets = canonical_root.as_deref().and_then(|root| {
            resolve_targets(kind, SetupScope::Project, Some(root), home_dir).ok()
        });
        let global_targets = home_dir.and_then(|home| {
            resolve_targets(kind, SetupScope::Global, None, Some(home)).ok()
        });

        let mcp_project_configured = project_targets
            .as_ref()
            .is_some_and(|targets| check_mcp_registered(kind, targets));
        let mcp_global_configured = global_targets
            .as_ref()
            .is_some_and(|targets| check_mcp_registered(kind, targets));

        let project_skills_count = project_targets
            .as_ref()
            .map_or(0, |targets| count_installed_bundled_skills(&targets.skills_dir));
        let global_skills_count = global_targets
            .as_ref()
            .map_or(0, |targets| count_installed_bundled_skills(&targets.skills_dir));

        assistants.push(AssistantStatus {
            id: kind.id().to_string(),
            name: kind.display_name().to_string(),
            command: kind.id().to_string(),
            installed: bin_path.is_some(),
            binary_path: bin_path.map(|p| p.to_string_lossy().into_owned()),
            version,
            supports_mcp: kind.supports_mcp(),
            mcp_project_configured,
            mcp_global_configured,
            skills_installed_count: project_skills_count.max(global_skills_count),
            skills_total_count: BUNDLED_SKILLS.len(),
            install_command: kind.install_command().to_string(),
            docs_url: kind.docs_url().to_string(),
        });
    }

    Ok(AssistantEnvironmentStatus {
        cli,
        project_root: canonical_root.map(|p| p.to_string_lossy().into_owned()),
        assistants,
    })
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn plan_file_change(
    path: &Path,
    format: PlannedFileFormat,
    command: &str,
    args: &[String],
    description: Option<&str>,
) -> Result<SetupFilePreview, String> {
    let existing = read_existing_non_symlink_text(path)?;
    let planned_content = match &format {
        PlannedFileFormat::PluginJson => "{ \"name\": \"sciencebatch\" }\n".to_string(),
        PlannedFileFormat::McpJson => merge_json_mcp_config(existing.as_deref(), command, args)?,
        PlannedFileFormat::OpenCodeJson => {
            merge_opencode_mcp_config(existing.as_deref(), command, args)?
        }
        PlannedFileFormat::TomlMcp => merge_toml_mcp_config(existing.as_deref(), command, args)?,
    };

    let action = match existing {
        None => "create",
        Some(ref current) if current == &planned_content => "unchanged",
        Some(_) => "update",
    };

    Ok(SetupFilePreview {
        path: path.to_string_lossy().into_owned(),
        format: format.wire_format().to_string(),
        action: action.to_string(),
        content: planned_content,
        description: description.map(str::to_string),
    })
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn preview_setup_with_home(
    request: &AssistantSetupRequest,
    home_dir: Option<&Path>,
) -> Result<AssistantSetupPreview, String> {
    let kind = AssistantKind::parse(&request.assistant)?;
    let scope = SetupScope::parse(&request.scope)?;
    let canonical_root = match scope {
        SetupScope::Project => Some(canonicalize_required_project_root(
            request.project_root.as_deref(),
        )?),
        SetupScope::Global => None,
    };

    let targets = resolve_targets(kind, scope, canonical_root.as_deref(), home_dir)?;
    let cli_bin = resolve_sciencebatch_cli_binary();
    let cli_args = build_mcp_args(
        scope,
        canonical_root.as_deref(),
        request.allow_write,
        request.allow_resource_download,
    )?;

    let mut warnings = Vec::new();
    if request.register_mcp && kind.supports_mcp() && cli_bin.is_fallback {
        warnings.push(
            "sciencebatch-cli was not found next to the application or on PATH; using fallback command 'sciencebatch-cli'."
                .to_string(),
        );
    }

    let mut files = Vec::new();
    if request.register_mcp && kind.supports_mcp() {
        if let Some(plugin_json_path) = &targets.extra_plugin_json {
            files.push(plan_file_change(
                plugin_json_path,
                PlannedFileFormat::PluginJson,
                &cli_bin.command,
                &cli_args,
                Some("Antigravity plugin manifest"),
            )?);
        }
        if let (Some(primary_config), Some(format)) = (&targets.primary_config, &targets.format) {
            files.push(plan_file_change(
                primary_config,
                format.clone(),
                &cli_bin.command,
                &cli_args,
                Some("MCP server configuration"),
            )?);
        }
    }

    let (skills_target_dir, skills_count, skill_names) = if !request.install_skills {
        (None, 0, Vec::new())
    } else {
        validate_existing_skills_target(&targets.skills_dir)?;
        let names = BUNDLED_SKILLS
            .iter()
            .map(|skill| skill.name.to_string())
            .collect();
        (
            Some(targets.skills_dir.to_string_lossy().into_owned()),
            BUNDLED_SKILLS.len(),
            names,
        )
    };

    Ok(AssistantSetupPreview {
        assistant: kind.id().to_string(),
        scope: scope.as_str().to_string(),
        files,
        skills_target_dir,
        skills_count,
        skill_names,
        warnings,
    })
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn apply_setup_with_home(
    request: &AssistantSetupRequest,
    home_dir: Option<&Path>,
    probe_versions: bool,
) -> Result<AssistantSetupResult, String> {
    let preview = preview_setup_with_home(request, home_dir)?;
    let canonical_root = match SetupScope::parse(&request.scope)? {
        SetupScope::Project => Some(canonicalize_required_project_root(
            request.project_root.as_deref(),
        )?),
        SetupScope::Global => None,
    };

    let mut written_files = Vec::new();
    for file in &preview.files {
        if file.action != "unchanged" {
            write_file_atomic_no_symlink(Path::new(&file.path), &file.content)?;
            written_files.push(file.path.clone());
        }
    }

    let installed_skills_count = if request.install_skills {
        let skills_dir = preview
            .skills_target_dir
            .as_deref()
            .ok_or_else(|| "assistant.io_failed: Missing skills target directory.".to_string())?;
        let skills_path = Path::new(skills_dir);
        if bundled_skills_match_disk(skills_path) {
            0
        } else {
            install_bundled_skills(skills_path, request.overwrite_skills)?
        }
    } else {
        0
    };

    let environment = detect_environment_with_home(
        canonical_root
            .as_ref()
            .map(|p| p.to_string_lossy())
            .as_deref(),
        home_dir,
        probe_versions,
    )
    .await?;

    Ok(AssistantSetupResult {
        assistant: preview.assistant,
        scope: preview.scope,
        written_files,
        installed_skills_dir: preview.skills_target_dir,
        installed_skills_count,
        warnings: preview.warnings,
        environment,
    })
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[command]
pub async fn assistant_detect_environment(
    project_root: Option<String>,
) -> Result<AssistantEnvironmentStatus, String> {
    let home = resolve_home_dir();
    detect_environment_with_home(project_root.as_deref(), home.as_deref(), true).await
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[command]
pub async fn assistant_preview_setup(
    request: AssistantSetupRequest,
) -> Result<AssistantSetupPreview, String> {
    let home = resolve_home_dir();
    tokio::task::spawn_blocking(move || preview_setup_with_home(&request, home.as_deref()))
        .await
        .map_err(|err| format!("assistant.io_failed: Setup preview task failed: {err}"))?
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[command]
pub async fn assistant_apply_setup(
    request: AssistantSetupRequest,
) -> Result<AssistantSetupResult, String> {
    let home = resolve_home_dir();
    apply_setup_with_home(&request, home.as_deref(), true).await
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[command]
pub async fn assistant_detect_environment(
    _project_root: Option<String>,
) -> Result<AssistantEnvironmentStatus, String> {
    Err("assistant.unsupported_platform: CLI assistant setup is only supported on desktop.".into())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[command]
pub async fn assistant_preview_setup(
    _request: AssistantSetupRequest,
) -> Result<AssistantSetupPreview, String> {
    Err("assistant.unsupported_platform: CLI assistant setup is only supported on desktop.".into())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
#[command]
pub async fn assistant_apply_setup(
    _request: AssistantSetupRequest,
) -> Result<AssistantSetupResult, String> {
    Err("assistant.unsupported_platform: CLI assistant setup is only supported on desktop.".into())
}

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod tests {
    use super::*;

    fn create_temp_dir() -> tempfile::TempDir {
        tempfile::tempdir().expect("create temp dir")
    }

    #[test]
    fn merge_json_mcp_config_preserves_existing_keys_and_siblings() {
        let existing = r#"{
  "numStartups": 42,
  "mcpServers": {
    "other-server": {
      "command": "node",
      "args": ["server.js"]
    },
    "sciencebatch": {
      "command": "old-cli",
      "args": ["old"]
    }
  }
}"#;
        let merged = merge_json_mcp_config(
            Some(existing),
            "/usr/local/bin/sciencebatch-cli",
            &[
                "mcp".to_string(),
                "serve".to_string(),
                "--allow-write".to_string(),
            ],
        )
        .expect("merge json");

        let parsed: serde_json::Value = serde_json::from_str(&merged).expect("parse merged json");
        assert_eq!(parsed["numStartups"], 42);
        assert_eq!(parsed["mcpServers"]["other-server"]["command"], "node");
        assert_eq!(
            parsed["mcpServers"]["sciencebatch"]["command"],
            "/usr/local/bin/sciencebatch-cli"
        );
        assert_eq!(
            parsed["mcpServers"]["sciencebatch"]["args"],
            serde_json::json!(["mcp", "serve", "--allow-write"])
        );
    }

    #[test]
    fn merge_json_mcp_config_rejects_invalid_or_non_object() {
        let invalid = merge_json_mcp_config(Some("{not valid json"), "cli", &[]);
        assert!(invalid
            .expect_err("invalid json should fail")
            .starts_with("assistant.invalid_existing_config:"));

        let non_object = merge_json_mcp_config(Some("[1, 2, 3]"), "cli", &[]);
        assert!(non_object
            .expect_err("array root should fail")
            .starts_with("assistant.invalid_existing_config:"));

        let bad_servers =
            merge_json_mcp_config(Some(r#"{"mcpServers": "not-an-object"}"#), "cli", &[]);
        assert!(bad_servers
            .expect_err("non-object mcpServers should fail")
            .starts_with("assistant.invalid_existing_config:"));
    }

    #[test]
    fn merge_toml_mcp_config_preserves_comments_and_existing_tables() {
        let existing = r#"# User Codex config
model = "gpt-5"

# Keep existing server comment
[mcp_servers.other]
command = "npx"
args = ["-y", "other-mcp"]
"#;
        let merged = merge_toml_mcp_config(
            Some(existing),
            "/opt/sciencebatch/sciencebatch-cli",
            &[
                "mcp".to_string(),
                "serve".to_string(),
                "--root".to_string(),
                "/paper".to_string(),
            ],
        )
        .expect("merge toml");

        assert!(merged.contains("# User Codex config"));
        assert!(merged.contains("# Keep existing server comment"));
        assert!(merged.contains("model = \"gpt-5\""));
        assert!(merged.contains("[mcp_servers.other]"));
        assert!(merged.contains("[mcp_servers.sciencebatch]"));
        assert!(merged.contains("command = \"/opt/sciencebatch/sciencebatch-cli\""));

        let parsed = merged
            .parse::<toml_edit::DocumentMut>()
            .expect("re-parse merged toml");
        assert_eq!(
            parsed["mcp_servers"]["other"]["command"].as_str(),
            Some("npx")
        );
        assert_eq!(
            parsed["mcp_servers"]["sciencebatch"]["command"].as_str(),
            Some("/opt/sciencebatch/sciencebatch-cli")
        );
    }

    #[test]
    fn merge_toml_mcp_config_rejects_invalid_toml() {
        let err = merge_toml_mcp_config(Some("[mcp_servers\nbroken = "), "cli", &[])
            .expect_err("invalid toml should fail");
        assert!(err.starts_with("assistant.invalid_existing_config:"));
    }

    #[test]
    fn preview_setup_is_strictly_read_only() {
        let project = create_temp_dir();
        let home = create_temp_dir();

        for assistant in ["agy", "claude", "codex"] {
            for scope in ["project", "global"] {
                let req = AssistantSetupRequest {
                    assistant: assistant.to_string(),
                    scope: scope.to_string(),
                    project_root: (scope == "project")
                        .then(|| project.path().to_string_lossy().into_owned()),
                    register_mcp: true,
                    install_skills: true,
                    allow_write: true,
                    allow_resource_download: false,
                    overwrite_skills: true,
                };
                let preview =
                    preview_setup_with_home(&req, Some(home.path())).expect("preview succeeds");
                assert!(!preview.files.is_empty());
                for file in &preview.files {
                    assert_eq!(file.action, "create");
                    assert!(!Path::new(&file.path).exists());
                }
                assert!(preview.skills_target_dir.is_some());
                assert_eq!(preview.skills_count, 8);
                assert_eq!(preview.skill_names.len(), 8);
            }
        }

        assert_eq!(
            std::fs::read_dir(project.path()).expect("read project").count(),
            0
        );
        assert_eq!(
            std::fs::read_dir(home.path()).expect("read home").count(),
            0
        );
    }

    #[tokio::test]
    async fn apply_redetect_and_unchanged_preview_for_all_assistants_and_scopes() {
        for assistant in ["agy", "claude", "codex"] {
            for scope in ["project", "global"] {
                let project = create_temp_dir();
                let home = create_temp_dir();
                let canonical_project = strip_windows_verbatim_prefix(
                    std::fs::canonicalize(project.path()).expect("canonical project"),
                );
                assert!(
                    !canonical_project.to_string_lossy().starts_with(r"\\?\"),
                    "canonical project root must not contain Windows verbatim prefix"
                );

                let req = AssistantSetupRequest {
                    assistant: assistant.to_string(),
                    scope: scope.to_string(),
                    project_root: (scope == "project")
                        .then(|| project.path().to_string_lossy().into_owned()),
                    register_mcp: true,
                    install_skills: true,
                    allow_write: true,
                    allow_resource_download: true,
                    overwrite_skills: true,
                };

                let result = apply_setup_with_home(&req, Some(home.path()), false)
                    .await
                    .expect("apply succeeds");
                assert!(!result.written_files.is_empty());
                assert_eq!(result.installed_skills_count, 8);

                let status_entry = result
                    .environment
                    .assistants
                    .iter()
                    .find(|item| item.id == assistant)
                    .expect("assistant entry present");

                assert_eq!(status_entry.skills_installed_count, 8);
                assert_eq!(status_entry.skills_total_count, 8);
                if scope == "project" {
                    assert!(status_entry.mcp_project_configured);
                    assert_eq!(
                        result.environment.project_root.as_deref(),
                        Some(canonical_project.to_string_lossy().as_ref())
                    );
                } else {
                    assert!(status_entry.mcp_global_configured);
                }

                let second_preview =
                    preview_setup_with_home(&req, Some(home.path())).expect("second preview");
                assert!(second_preview
                    .files
                    .iter()
                    .all(|file| file.action == "unchanged"));

                let second_apply = apply_setup_with_home(&req, Some(home.path()), false)
                    .await
                    .expect("idempotent re-apply succeeds");
                assert!(second_apply.written_files.is_empty());
                assert_eq!(second_apply.installed_skills_count, 0);
            }
        }
    }

    #[test]
    fn install_bundled_skills_refuses_foreign_skill_clobbering() {
        let dir = create_temp_dir();
        let skills_dir = dir.path().join("skills");
        let foreign_skill = skills_dir.join("sciencebatch-project");
        std::fs::create_dir_all(&foreign_skill).expect("create foreign dir");
        std::fs::write(
            foreign_skill.join("SKILL.md"),
            "---\nname: custom-user-skill\n---\n# Custom\n",
        )
        .expect("write foreign skill");

        let err = install_bundled_skills(&skills_dir, true)
            .expect_err("foreign skill must not be clobbered");
        assert!(err.starts_with("assistant.foreign_skill_conflict:"));

        let content =
            std::fs::read_to_string(foreign_skill.join("SKILL.md")).expect("read preserved skill");
        assert!(content.contains("custom-user-skill"));
    }

    #[test]
    fn install_bundled_skills_rejects_foreign_manifest() {
        let dir = create_temp_dir();
        let skills_dir = dir.path().join("skills");
        std::fs::create_dir_all(&skills_dir).expect("create dir");
        std::fs::write(
            skills_dir.join(SKILL_MANIFEST_FILENAME),
            r#"{"package":"other-package"}"#,
        )
        .expect("write foreign manifest");

        let err = install_bundled_skills(&skills_dir, true)
            .expect_err("foreign manifest must be rejected");
        assert!(err.starts_with("assistant.foreign_manifest_conflict:"));
    }

    #[test]
    fn install_bundled_skills_overwrite_flag_and_cli_resolution() {
        let dir = create_temp_dir();
        let skills_dir = dir.path().join("skills");

        let first = install_bundled_skills(&skills_dir, false).expect("initial install");
        assert_eq!(first, 8);
        assert!(check_skills_installed(&skills_dir));

        let second = install_bundled_skills(&skills_dir, false).expect("no-overwrite skip");
        assert_eq!(second, 0);

        let third = install_bundled_skills(&skills_dir, true).expect("overwrite reinstall");
        assert_eq!(third, 8);
        assert!(check_skills_installed(&skills_dir));

        let cli = resolve_sciencebatch_cli_binary();
        assert!(!cli.command.trim().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn symlink_protections_reject_skill_and_config_symlinks() {
        use std::os::unix::fs::symlink;

        let dir = create_temp_dir();
        let outside = dir.path().join("outside");
        std::fs::create_dir_all(&outside).expect("create outside");

        let linked_skills = dir.path().join("linked-skills");
        symlink(&outside, &linked_skills).expect("create symlink");
        let err = install_bundled_skills(&linked_skills, true)
            .expect_err("symlinked skills dest must fail");
        assert!(err.starts_with("assistant.symlink_rejected:"));

        let project = create_temp_dir();
        let config_link = project.path().join(".mcp.json");
        let outside_file = outside.join("secret.json");
        std::fs::write(&outside_file, "{}").expect("write outside file");
        symlink(&outside_file, &config_link).expect("symlink config");

        let req = AssistantSetupRequest {
            assistant: "claude".to_string(),
            scope: "project".to_string(),
            project_root: Some(project.path().to_string_lossy().into_owned()),
            register_mcp: true,
            install_skills: false,
            allow_write: false,
            allow_resource_download: false,
            overwrite_skills: false,
        };
        let err = preview_setup_with_home(&req, None).expect_err("symlinked config must fail");
        assert!(err.starts_with("assistant.symlink_rejected:"));
    }

    #[test]
    fn normalize_cli_version_extracts_clean_semver() {
        assert_eq!(normalize_cli_version("codex-cli 0.164.0"), "0.164.0");
        assert_eq!(normalize_cli_version("2.1.207 (Claude Code)"), "2.1.207");
        assert_eq!(normalize_cli_version("v1.5.31"), "1.5.31");
        assert_eq!(normalize_cli_version("opencode v0.2.15\n"), "0.2.15");
        assert_eq!(
            normalize_cli_version("1.2.3-beta.1+build.42"),
            "1.2.3-beta.1+build.42"
        );
        assert_eq!(
            normalize_cli_version("   Vcustom-dev-build  \nextra"),
            "custom-dev-build"
        );
        let long_fallback = format!("v{}", "x".repeat(MAX_VERSION_LINE_CHARS + 20));
        assert_eq!(
            normalize_cli_version(&long_fallback).chars().count(),
            MAX_VERSION_LINE_CHARS
        );
    }

    #[test]
    fn opencode_json_merge_preserves_siblings_and_schema() {
        let existing = r#"{
  "$schema": "https://opencode.ai/config.json",
  "theme": "opencode",
  "mcp": {
    "other-mcp": {
      "type": "local",
      "command": ["npx", "-y", "other-server"],
      "enabled": true
    },
    "sciencebatch": {
      "type": "local",
      "command": ["old-cli"],
      "enabled": false
    }
  }
}"#;
        let merged = merge_opencode_mcp_config(
            Some(existing),
            "/usr/local/bin/sciencebatch-cli",
            &[
                "mcp".to_string(),
                "serve".to_string(),
                "--root".to_string(),
                "/paper".to_string(),
            ],
        )
        .expect("merge opencode json");

        let parsed: serde_json::Value = serde_json::from_str(&merged).expect("parse merged json");
        assert_eq!(parsed["$schema"], "https://opencode.ai/config.json");
        assert_eq!(parsed["theme"], "opencode");
        assert_eq!(
            parsed["mcp"]["other-mcp"]["command"],
            serde_json::json!(["npx", "-y", "other-server"])
        );
        assert_eq!(
            parsed["mcp"]["sciencebatch"],
            serde_json::json!({
                "type": "local",
                "command": [
                    "/usr/local/bin/sciencebatch-cli",
                    "mcp",
                    "serve",
                    "--root",
                    "/paper"
                ],
                "enabled": true
            })
        );

        let invalid_json = merge_opencode_mcp_config(Some("{broken"), "cli", &[]);
        assert!(invalid_json
            .expect_err("invalid json should fail")
            .starts_with("assistant.invalid_existing_config:"));

        let non_object = merge_opencode_mcp_config(Some("[]"), "cli", &[]);
        assert!(non_object
            .expect_err("non-object root should fail")
            .starts_with("assistant.invalid_existing_config:"));

        let bad_mcp =
            merge_opencode_mcp_config(Some(r#"{"mcp": "not-an-object"}"#), "cli", &[]);
        assert!(bad_mcp
            .expect_err("non-object mcp should fail")
            .starts_with("assistant.invalid_existing_config:"));
    }

    #[tokio::test]
    async fn opencode_pi_and_grok_preview_apply_and_redetect() {
        for scope in ["project", "global"] {
            // OpenCode: opencode.json + .opencode/skills
            {
                let project = create_temp_dir();
                let home = create_temp_dir();
                let expected_project = strip_windows_verbatim_prefix(
                    std::fs::canonicalize(project.path()).expect("canonical project"),
                );
                let req = AssistantSetupRequest {
                    assistant: "opencode".to_string(),
                    scope: scope.to_string(),
                    project_root: (scope == "project")
                        .then(|| project.path().to_string_lossy().into_owned()),
                    register_mcp: true,
                    install_skills: true,
                    allow_write: true,
                    allow_resource_download: false,
                    overwrite_skills: true,
                };
                let preview =
                    preview_setup_with_home(&req, Some(home.path())).expect("opencode preview");
                assert_eq!(preview.files.len(), 1);
                let expected_config = if scope == "project" {
                    expected_project.join("opencode.json")
                } else {
                    home.path()
                        .join(".config")
                        .join("opencode")
                        .join("opencode.json")
                };
                let expected_skills = if scope == "project" {
                    expected_project.join(".opencode").join("skills")
                } else {
                    home.path()
                        .join(".config")
                        .join("opencode")
                        .join("skills")
                };
                assert_eq!(
                    preview.files[0].path,
                    expected_config.to_string_lossy().as_ref()
                );
                assert_eq!(
                    preview.skills_target_dir.as_deref(),
                    Some(expected_skills.to_string_lossy().as_ref())
                );

                let result = apply_setup_with_home(&req, Some(home.path()), false)
                    .await
                    .expect("opencode apply");
                assert_eq!(result.written_files.len(), 1);
                assert_eq!(result.installed_skills_count, 8);
                let status = result
                    .environment
                    .assistants
                    .iter()
                    .find(|a| a.id == "opencode")
                    .expect("opencode status");
                assert!(status.supports_mcp);
                assert_eq!(status.skills_installed_count, 8);
                if scope == "project" {
                    assert!(status.mcp_project_configured);
                    assert!(!status.mcp_global_configured);
                } else {
                    assert!(status.mcp_global_configured);
                    assert!(!status.mcp_project_configured);
                }
            }

            // Pi: skills-only, no MCP preview or writes even when register_mcp = true
            {
                let project = create_temp_dir();
                let home = create_temp_dir();
                let expected_project = strip_windows_verbatim_prefix(
                    std::fs::canonicalize(project.path()).expect("canonical project"),
                );
                let req = AssistantSetupRequest {
                    assistant: "pi".to_string(),
                    scope: scope.to_string(),
                    project_root: (scope == "project")
                        .then(|| project.path().to_string_lossy().into_owned()),
                    register_mcp: true,
                    install_skills: true,
                    allow_write: true,
                    allow_resource_download: false,
                    overwrite_skills: true,
                };
                let preview = preview_setup_with_home(&req, Some(home.path())).expect("pi preview");
                assert!(
                    preview.files.is_empty(),
                    "pi must not emit MCP config previews"
                );
                let expected_skills = if scope == "project" {
                    expected_project.join(".agents").join("skills")
                } else {
                    home.path().join(".agents").join("skills")
                };
                assert_eq!(
                    preview.skills_target_dir.as_deref(),
                    Some(expected_skills.to_string_lossy().as_ref())
                );

                let result = apply_setup_with_home(&req, Some(home.path()), false)
                    .await
                    .expect("pi apply");
                assert!(
                    result.written_files.is_empty(),
                    "pi must not write MCP config files"
                );
                assert_eq!(result.installed_skills_count, 8);
                let status = result
                    .environment
                    .assistants
                    .iter()
                    .find(|a| a.id == "pi")
                    .expect("pi status");
                assert!(!status.supports_mcp);
                assert!(!status.mcp_project_configured);
                assert!(!status.mcp_global_configured);
                assert_eq!(status.skills_installed_count, 8);
            }

            // Grok: .grok/config.toml + .agents/skills
            {
                let project = create_temp_dir();
                let home = create_temp_dir();
                let expected_project = strip_windows_verbatim_prefix(
                    std::fs::canonicalize(project.path()).expect("canonical project"),
                );
                let req = AssistantSetupRequest {
                    assistant: "grok".to_string(),
                    scope: scope.to_string(),
                    project_root: (scope == "project")
                        .then(|| project.path().to_string_lossy().into_owned()),
                    register_mcp: true,
                    install_skills: true,
                    allow_write: true,
                    allow_resource_download: false,
                    overwrite_skills: true,
                };
                let preview =
                    preview_setup_with_home(&req, Some(home.path())).expect("grok preview");
                assert_eq!(preview.files.len(), 1);
                let expected_config = if scope == "project" {
                    expected_project.join(".grok").join("config.toml")
                } else {
                    home.path().join(".grok").join("config.toml")
                };
                let expected_skills = if scope == "project" {
                    expected_project.join(".agents").join("skills")
                } else {
                    home.path().join(".agents").join("skills")
                };
                assert_eq!(
                    preview.files[0].path,
                    expected_config.to_string_lossy().as_ref()
                );
                assert_eq!(preview.files[0].format, "toml");
                assert_eq!(
                    preview.skills_target_dir.as_deref(),
                    Some(expected_skills.to_string_lossy().as_ref())
                );

                let result = apply_setup_with_home(&req, Some(home.path()), false)
                    .await
                    .expect("grok apply");
                assert_eq!(result.written_files.len(), 1);
                assert_eq!(result.installed_skills_count, 8);
                let status = result
                    .environment
                    .assistants
                    .iter()
                    .find(|a| a.id == "grok")
                    .expect("grok status");
                assert!(status.supports_mcp);
                assert_eq!(status.skills_installed_count, 8);
                if scope == "project" {
                    assert!(status.mcp_project_configured);
                    assert!(!status.mcp_global_configured);
                } else {
                    assert!(status.mcp_global_configured);
                    assert!(!status.mcp_project_configured);
                }
            }
        }
    }
}
