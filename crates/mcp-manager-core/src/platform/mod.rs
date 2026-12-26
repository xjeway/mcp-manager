use crate::core::SupportedApp;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformOs {
    MacOS,
    Linux,
    Windows,
    Unknown,
}

pub const ANTIGRAVITY_SHARED_CONFIG: &str = ".gemini/config/mcp_config.json";
pub const ANTIGRAVITY_LEGACY_CONFIG: &str = ".gemini/antigravity/mcp_config.json";
pub const WINDSURF_LEGACY_CONFIG: &str = ".codeium/windsurf/mcp_config.json";

/// Data folder Windows creates for the MSIX build of Claude Desktop.
const CLAUDE_MSIX_DATA: &str = "AppData/Local/Packages/Claude_pzs8sxrjxfjjc";

/// Grok Build's config directory: `$GROK_HOME` when it is set, else `~/.grok`.
fn grok_home(home_dir: &Path) -> PathBuf {
    std::env::var_os("GROK_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home_dir.join(".grok"))
}

/// MiMo's profile root is independent of platform-specific application-data folders.
pub(crate) fn resolve_mimo_config_dir(
    home: &Path,
    profile: Option<&Path>,
    xdg: Option<&Path>,
) -> Result<PathBuf, String> {
    if let Some(profile) = profile.filter(|p| !p.as_os_str().is_empty()) {
        if !profile.is_absolute() {
            return Err("MIMOCODE_HOME must be an absolute path".into());
        }
        return Ok(profile.join("config"));
    }
    Ok(xdg
        .filter(|p| p.is_absolute())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| home.join(".config"))
        .join("mimocode"))
}

#[derive(Debug, Clone)]
pub struct PlatformContext {
    pub os: PlatformOs,
    pub home_dir: PathBuf,
    pub workspace_root: PathBuf,
}

impl PlatformContext {
    pub(crate) fn claude_msix_config(&self) -> PathBuf {
        self.home_dir
            .join(CLAUDE_MSIX_DATA)
            .join("LocalCache/Roaming/Claude/claude_desktop_config.json")
    }

    pub fn current() -> Self {
        let os = if cfg!(target_os = "macos") {
            PlatformOs::MacOS
        } else if cfg!(target_os = "linux") {
            PlatformOs::Linux
        } else if cfg!(target_os = "windows") {
            PlatformOs::Windows
        } else {
            PlatformOs::Unknown
        };

        let workspace_root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        // Unlike `dirs`, std honors USERPROFILE on Windows, as it does HOME elsewhere.
        let home_dir = std::env::home_dir().unwrap_or_else(|| workspace_root.clone());

        Self {
            os,
            home_dir,
            workspace_root,
        }
    }

    pub fn resolve_path(&self, path: &str) -> PathBuf {
        if let Some(stripped) = path.strip_prefix("~/") {
            return self.home_dir.join(stripped);
        }

        let candidate = PathBuf::from(path);
        if candidate.is_absolute() {
            return candidate;
        }

        self.workspace_root.join(candidate)
    }

    /// The process cwd only identifies a project when the app is started from a
    /// project directory. GUI launches (Finder, Dock, Start menu) start in the
    /// filesystem root or the home directory; neither they nor any other ancestor
    /// of the home directory may be treated as a project, or every user-level
    /// config file would be classified as project-level.
    pub fn has_workspace(&self) -> bool {
        self.workspace_root.is_absolute() && !self.home_dir.starts_with(&self.workspace_root)
    }

    pub fn workspace_file(&self, relative: &str) -> PathBuf {
        self.workspace_root.join(relative)
    }

    pub fn app_data_dir(&self) -> PathBuf {
        match self.os {
            PlatformOs::MacOS => self
                .home_dir
                .join("Library/Application Support/mcp-manager"),
            PlatformOs::Windows => self.home_dir.join("AppData/Roaming/mcp-manager"),
            PlatformOs::Linux | PlatformOs::Unknown => self.home_dir.join(".config/mcp-manager"),
        }
    }

    /// Devin Desktop (formerly Windsurf) keeps its MCP servers in its own file
    /// and offers once to copy the Windsurf-era file there; after that it no
    /// longer reads the old one. Returns the new file once it exists.
    pub fn devin_config_path(&self) -> Option<PathBuf> {
        let mut candidates = vec![self.home_dir.join(".config/devin/mcp_config.json")];
        if self.os == PlatformOs::Windows {
            candidates.insert(
                0,
                self.home_dir.join("AppData/Roaming/devin/mcp_config.json"),
            );
        }
        candidates.into_iter().find(|path| path.exists())
    }

    /// CodeBuddy reads and writes only its first existing user file. In
    /// particular, an empty or malformed preferred file must not revive a
    /// deprecated one. Never create a higher-priority file over an active legacy file.
    pub fn codebuddy_config_path(&self) -> PathBuf {
        let paths = [
            self.home_dir.join(".codebuddy/.mcp.json"),
            self.home_dir.join(".codebuddy/mcp.json"),
            self.home_dir.join(".codebuddy.json"),
        ];
        paths
            .iter()
            .find(|path| path.exists())
            .unwrap_or(&paths[0])
            .clone()
    }

    /// Resolves the documented MIMOCODE_HOME/XDG profile without executing the client.
    pub fn mimo_config_dir(&self) -> Result<PathBuf, String> {
        let profile = std::env::var_os("MIMOCODE_HOME").map(PathBuf::from);
        let xdg = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
        resolve_mimo_config_dir(&self.home_dir, profile.as_deref(), xdg.as_deref())
    }

    /// Highest loaded user file; never create a lower-precedence sibling over it.
    pub fn mimo_user_path(&self) -> PathBuf {
        let base = self
            .mimo_config_dir()
            .unwrap_or_else(|_| self.home_dir.join(".config/mimocode"));
        let paths = [
            self.home_dir.join(".mimocode/mimocode.jsonc"),
            self.home_dir.join(".mimocode/mimocode.json"),
            base.join("mimocode.jsonc"),
            base.join("mimocode.json"),
            base.join("config.json"),
        ];
        paths
            .iter()
            .find(|p| p.exists())
            .cloned()
            .unwrap_or_else(|| base.join("mimocode.jsonc"))
    }

    /// Current-project aliases, with the hidden-directory JSONC file loaded last.
    pub fn mimo_project_path(&self) -> PathBuf {
        let paths = [
            ".mimocode/mimocode.jsonc",
            ".mimocode/mimocode.json",
            "mimocode.jsonc",
            "mimocode.json",
        ];
        paths
            .iter()
            .map(|path| self.workspace_file(path))
            .find(|path| path.exists())
            .unwrap_or_else(|| self.workspace_file("mimocode.jsonc"))
    }

    /// Reads the documented MCP override without executing YAML or changing disable lists.
    pub fn rovo_mcp_path(&self) -> Result<PathBuf, String> {
        let yaml_path = self.home_dir.join(".rovodev/config.yml");
        let text = match std::fs::read_to_string(&yaml_path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(self.home_dir.join(".rovodev/mcp.json"))
            }
            Err(error) => return Err(format!("{}: {error}", yaml_path.display())),
        };
        let value: serde_yaml::Value = serde_yaml::from_str(&text)
            .map_err(|error| format!("{}: {error}", yaml_path.display()))?;
        if value.is_null() {
            return Ok(self.home_dir.join(".rovodev/mcp.json"));
        }
        if !value.is_mapping() {
            return Err("Rovo config.yml must be a mapping".into());
        }
        let mcp = &value["mcp"];
        if !mcp.is_null() && !mcp.is_mapping() {
            return Err("Rovo config.yml mcp must be a mapping".into());
        }
        let path = &mcp["mcpConfigPath"];
        if path.is_null() {
            return Ok(self.home_dir.join(".rovodev/mcp.json"));
        }
        let path = path
            .as_str()
            .filter(|path| !path.trim().is_empty())
            .ok_or("Rovo mcpConfigPath must be a nonempty string")?;
        if let Some(relative) = path.strip_prefix("~/") {
            return Ok(self.home_dir.join(relative));
        }
        let path = PathBuf::from(path);
        if path.is_absolute() {
            return Ok(path);
        }
        Err("Relative Rovo mcpConfigPath is not managed; use an absolute path or ~/".into())
    }

    /// Resolve the active user configuration path according to client precedence.
    pub fn user_app_config_path(&self, app: SupportedApp) -> PathBuf {
        match app {
            SupportedApp::Vscode => match self.os {
                PlatformOs::MacOS => self
                    .home_dir
                    .join("Library/Application Support/Code/User/mcp.json"),
                PlatformOs::Windows => self.home_dir.join("AppData/Roaming/Code/User/mcp.json"),
                _ => self.home_dir.join(".config/Code/User/mcp.json"),
            },
            // Cursor keeps its global MCP config under the home directory on every OS.
            SupportedApp::Cursor => self.home_dir.join(".cursor/mcp.json"),
            SupportedApp::ClaudeCode => self.home_dir.join(".claude.json"),
            SupportedApp::ClaudeDesktop => match self.os {
                PlatformOs::MacOS => self
                    .home_dir
                    .join("Library/Application Support/Claude/claude_desktop_config.json"),
                PlatformOs::Windows => {
                    // MSIX installs may redirect AppData/Roaming into the package; that copy wins.
                    let redirected = self.claude_msix_config();
                    if redirected.exists() {
                        redirected
                    } else {
                        self.home_dir
                            .join("AppData/Roaming/Claude/claude_desktop_config.json")
                    }
                }
                _ => self
                    .home_dir
                    .join(".config/Claude/claude_desktop_config.json"),
            },
            SupportedApp::Codex => self.home_dir.join(".codex/config.toml"),
            SupportedApp::OpenCode => self.home_dir.join(".config/opencode/opencode.json"),
            SupportedApp::GithubCopilot => self.home_dir.join(".copilot/mcp-config.json"),
            SupportedApp::GeminiCli => self.home_dir.join(".gemini/settings.json"),
            SupportedApp::Antigravity => {
                // Antigravity 2.0 moved the IDE and CLI to one shared file. Keep
                // using the 1.x location until the new one exists.
                let shared = self.home_dir.join(ANTIGRAVITY_SHARED_CONFIG);
                if shared.exists() {
                    shared
                } else {
                    self.home_dir.join(ANTIGRAVITY_LEGACY_CONFIG)
                }
            }
            SupportedApp::IFlow => self.home_dir.join(".iflow/settings.json"),
            SupportedApp::QwenCode => self.home_dir.join(".qwen/settings.json"),
            SupportedApp::Cline => self
                .home_dir
                .join(".cline/data/settings/cline_mcp_settings.json"),
            SupportedApp::Windsurf => self
                .devin_config_path()
                .unwrap_or_else(|| self.home_dir.join(WINDSURF_LEGACY_CONFIG)),
            SupportedApp::Kiro => self.home_dir.join(".kiro/settings/mcp.json"),
            SupportedApp::Qoder => self.home_dir.join(".qoder/settings.json"),
            SupportedApp::KiloCode => {
                // `kilo.json` is the recommended name; use `kilo.jsonc` when that is what exists.
                let jsonc = self.home_dir.join(".config/kilo/kilo.jsonc");
                if jsonc.exists() && !self.home_dir.join(".config/kilo/kilo.json").exists() {
                    jsonc
                } else {
                    self.home_dir.join(".config/kilo/kilo.json")
                }
            }
            SupportedApp::FactoryDroid => self.home_dir.join(".factory/mcp.json"),
            SupportedApp::KimiCli => self.home_dir.join(".kimi/mcp.json"),
            SupportedApp::ZCode => self.home_dir.join(".zcode/cli/config.json"),
            SupportedApp::Agents => self.home_dir.join(".agents/mcp.json"),
            SupportedApp::MiMoCode => self.mimo_user_path(),
            SupportedApp::CommandCode => self.home_dir.join(".commandcode/mcp.json"),
            SupportedApp::MuseCode => self.home_dir.join(".config/muse/settings.json"),
            SupportedApp::RovoDev => self
                .rovo_mcp_path()
                .unwrap_or_else(|_| self.home_dir.join(".rovodev/mcp.json")),
            SupportedApp::CodeBuddy => self.codebuddy_config_path(),
            SupportedApp::Auggie => self.home_dir.join(".augment/settings.json"),
            SupportedApp::Zed => match self.os {
                PlatformOs::Windows => self.home_dir.join("AppData/Roaming/Zed/settings.json"),
                _ => self.home_dir.join(".config/zed/settings.json"),
            },
            SupportedApp::MistralVibe => self.home_dir.join(".vibe/config.toml"),
            SupportedApp::Hermes => self.home_dir.join(".hermes/config.yaml"),
            SupportedApp::Goose => match self.os {
                PlatformOs::Windows => self
                    .home_dir
                    .join("AppData/Roaming/Block/goose/config/config.yaml"),
                _ => self.home_dir.join(".config/goose/config.yaml"),
            },
            SupportedApp::Amp => match self.os {
                PlatformOs::Windows => self.home_dir.join("AppData/Roaming/amp/settings.json"),
                _ => self.home_dir.join(".config/amp/settings.json"),
            },
            SupportedApp::Grok => grok_home(&self.home_dir).join("config.toml"),
        }
    }

    pub fn can_write(&self, path: &Path) -> bool {
        if path.exists() {
            std::fs::OpenOptions::new().write(true).open(path).is_ok()
        } else {
            path.parent()
                .map(|parent| std::fs::create_dir_all(parent).is_ok())
                .unwrap_or(false)
        }
    }

    pub fn detect_installed_apps(&self) -> Vec<SupportedApp> {
        SupportedApp::ALL
            .into_iter()
            .filter(|app| self.is_app_installed(*app))
            .collect()
    }

    /// Use client-specific binaries, bundles and configuration markers to detect an installation.
    fn is_app_installed(&self, app: SupportedApp) -> bool {
        let (commands, macos_bundles, windows_paths) = match app {
            SupportedApp::Vscode => (
                &["code"][..],
                &["Visual Studio Code.app"][..],
                &[
                    "AppData/Local/Programs/Microsoft VS Code/Code.exe",
                    "AppData/Local/Programs/Code/Code.exe",
                ][..],
            ),
            SupportedApp::Cursor => (
                &["cursor"][..],
                &["Cursor.app"][..],
                &[
                    "AppData/Local/Programs/Cursor/Cursor.exe",
                    "AppData/Local/Programs/cursor/Cursor.exe",
                ][..],
            ),
            SupportedApp::ClaudeCode => (&["claude", "claude-code"][..], &[][..], &[][..]),
            SupportedApp::ClaudeDesktop => (
                &[][..],
                &["Claude.app"][..],
                &[
                    "AppData/Local/AnthropicClaude/Claude.exe",
                    "AppData/Local/Programs/Claude/Claude.exe",
                ][..],
            ),
            SupportedApp::Codex => (&["codex"][..], &[][..], &[][..]),
            SupportedApp::OpenCode => (&["opencode"][..], &[][..], &[][..]),
            SupportedApp::GithubCopilot => (
                &["github-copilot", "copilot", "gh-copilot"][..],
                &[][..],
                &[][..],
            ),
            SupportedApp::GeminiCli => (&["gemini"][..], &[][..], &[][..]),
            SupportedApp::Antigravity => (&["antigravity"][..], &[][..], &[][..]),
            SupportedApp::IFlow => (&["iflow"][..], &["iFlow.app"][..], &[][..]),
            SupportedApp::QwenCode => (&["qwen", "qwen-code"][..], &[][..], &[][..]),
            SupportedApp::Cline => (&["cline"][..], &[][..], &[][..]),
            SupportedApp::Windsurf => (
                // `devin` is the Devin CLI, which shares Devin Desktop's files.
                &["windsurf", "devin"][..],
                // Renamed Devin Desktop in 2026. An in-place update keeps the old
                // install; a fresh one may use the new name.
                &["Windsurf.app", "Devin Desktop.app", "Devin.app"][..],
                &[
                    "AppData/Local/Programs/Windsurf/Windsurf.exe",
                    "AppData/Local/Programs/Devin Desktop/Devin Desktop.exe",
                    "AppData/Local/Programs/Devin/Devin.exe",
                ][..],
            ),
            SupportedApp::Kiro => (
                &["kiro"][..],
                &["Kiro.app"][..],
                &["AppData/Local/Programs/Kiro/Kiro.exe"][..],
            ),
            SupportedApp::Qoder => (
                &["qoder", "qodercli"][..],
                &["Qoder.app"][..],
                &["AppData/Local/Programs/Qoder/Qoder.exe"][..],
            ),
            SupportedApp::KiloCode => (&["kilo", "kilocode"][..], &[][..], &[][..]),
            SupportedApp::FactoryDroid => (&["droid"][..], &[][..], &[][..]),
            SupportedApp::KimiCli => (&["kimi"][..], &[][..], &[][..]),
            SupportedApp::ZCode => (&["zcode"][..], &["ZCode.app"][..], &[][..]),
            SupportedApp::Agents => (&["codebuff", "freebuff"][..], &[][..], &[][..]),
            SupportedApp::MiMoCode => (&["mimo"][..], &[][..], &[][..]),
            // Windows cmd.exe is the operating-system shell, not Command Code.
            SupportedApp::CommandCode if self.os == PlatformOs::Windows => {
                (&[][..], &[][..], &[][..])
            }
            SupportedApp::CommandCode => (&["cmd"][..], &[][..], &[][..]),
            SupportedApp::MuseCode => (&["muse"][..], &[][..], &[][..]),
            // The shared acli executable alone does not establish a Rovo installation.
            SupportedApp::RovoDev => (&[][..], &[][..], &[][..]),
            SupportedApp::CodeBuddy => (&["codebuddy"][..], &[][..], &[][..]),
            SupportedApp::Auggie => (&["auggie"][..], &[][..], &[][..]),
            SupportedApp::Zed => (
                // Some Linux packages install the CLI as `zeditor`.
                &["zed", "zeditor"][..],
                &["Zed.app"][..],
                &["AppData/Local/Programs/Zed/Zed.exe"][..],
            ),
            SupportedApp::MistralVibe => (&["vibe"][..], &[][..], &[][..]),
            SupportedApp::Hermes => (&["hermes"][..], &[][..], &[][..]),
            SupportedApp::Goose => (
                &["goose"][..],
                &["Goose.app"][..],
                &["AppData/Local/Programs/Goose/Goose.exe"][..],
            ),
            SupportedApp::Amp => (&["amp"][..], &[][..], &[][..]),
            SupportedApp::Grok => (&["grok"][..], &[][..], &[][..]),
        };

        self.command_exists(commands)
            || self.macos_app_bundle_exists(macos_bundles)
            || self.windows_install_exists(windows_paths)
            || (app == SupportedApp::ClaudeDesktop
                && self.os == PlatformOs::Windows
                && self.home_dir.join(CLAUDE_MSIX_DATA).is_dir())
            || self.config_marker_exists(app)
    }

    fn command_exists(&self, commands: &[&str]) -> bool {
        self.command_search_dirs().iter().any(|dir| {
            commands.iter().any(|command| {
                let candidate = dir.join(command);
                if candidate.is_file() {
                    return true;
                }

                if self.os == PlatformOs::Windows {
                    return [".exe", ".cmd", ".bat"]
                        .iter()
                        .any(|extension| dir.join(format!("{command}{extension}")).is_file());
                }

                false
            })
        })
    }

    fn command_search_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = Vec::new();

        let mut push_unique = |path: PathBuf| {
            if !dirs.contains(&path) {
                dirs.push(path);
            }
        };

        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                push_unique(dir);
            }
        }

        for relative in [
            "bin",
            ".local/bin",
            ".cargo/bin",
            ".npm-global/bin",
            ".bun/bin",
            ".yarn/bin",
            ".local/share/pnpm",
            "Library/pnpm",
        ] {
            push_unique(self.home_dir.join(relative));
        }

        if std::env::var_os("MCP_MANAGER_SKIP_GLOBAL_COMMAND_DIRS").is_none() {
            match self.os {
                PlatformOs::MacOS => {
                    push_unique(PathBuf::from("/opt/homebrew/bin"));
                    push_unique(PathBuf::from("/usr/local/bin"));
                    push_unique(PathBuf::from("/opt/local/bin"));
                    push_unique(PathBuf::from("/usr/bin"));
                    push_unique(PathBuf::from("/bin"));
                }
                PlatformOs::Linux => {
                    push_unique(PathBuf::from("/usr/local/bin"));
                    push_unique(PathBuf::from("/usr/bin"));
                    push_unique(PathBuf::from("/bin"));
                    push_unique(PathBuf::from("/snap/bin"));
                }
                PlatformOs::Windows | PlatformOs::Unknown => {}
            }
        }

        dirs
    }

    pub(crate) fn config_marker_exists(&self, app: SupportedApp) -> bool {
        self.config_markers(app)
            .into_iter()
            .any(|path| self.resolve_path(&path).exists())
    }

    /// List supported configuration locations without treating unrelated shared binaries as installed clients.
    fn config_markers(&self, app: SupportedApp) -> Vec<String> {
        match app {
            SupportedApp::Vscode => vec![
                self.workspace_file(".vscode/mcp.json")
                    .to_string_lossy()
                    .to_string(),
                self.user_app_config_path(SupportedApp::Vscode)
                    .to_string_lossy()
                    .to_string(),
            ],
            SupportedApp::ClaudeCode
            | SupportedApp::Codex
            | SupportedApp::OpenCode
            | SupportedApp::GeminiCli
            | SupportedApp::Antigravity
            | SupportedApp::QwenCode
            | SupportedApp::Cline
            | SupportedApp::Qoder
            | SupportedApp::KiloCode
            | SupportedApp::FactoryDroid
            | SupportedApp::MuseCode
            | SupportedApp::KimiCli
            | SupportedApp::CommandCode
            | SupportedApp::CodeBuddy
            | SupportedApp::Auggie
            | SupportedApp::Zed
            | SupportedApp::MistralVibe
            | SupportedApp::Hermes
            | SupportedApp::Goose
            | SupportedApp::Amp
            | SupportedApp::Grok => {
                vec![self.user_app_config_path(app).to_string_lossy().to_string()]
            }
            SupportedApp::ZCode | SupportedApp::MiMoCode => {
                let mut paths = vec![self.user_app_config_path(app).to_string_lossy().to_string()];
                if let Some(project) = crate::adapters::workspace_scope_path(self, app) {
                    paths.push(project);
                }
                paths
            }
            SupportedApp::Agents => {
                let mut paths = vec![self.user_app_config_path(app)];
                if self.has_workspace() {
                    paths.push(self.workspace_file(".agents/mcp.json"));
                    if let Some(parent) = self.workspace_root.parent() {
                        paths.push(parent.join(".agents/mcp.json"));
                    }
                }
                paths
                    .into_iter()
                    .map(|path| path.to_string_lossy().to_string())
                    .collect()
            }
            SupportedApp::RovoDev => vec![
                self.user_app_config_path(app).to_string_lossy().to_string(),
                self.home_dir
                    .join(".rovodev/config.yml")
                    .to_string_lossy()
                    .to_string(),
            ],
            SupportedApp::GithubCopilot => vec![
                self.workspace_file(".vscode/mcp.json")
                    .to_string_lossy()
                    .to_string(),
                self.user_app_config_path(SupportedApp::Vscode)
                    .to_string_lossy()
                    .to_string(),
                self.user_app_config_path(SupportedApp::GithubCopilot)
                    .to_string_lossy()
                    .to_string(),
            ],
            SupportedApp::Cursor
            | SupportedApp::ClaudeDesktop
            | SupportedApp::IFlow
            | SupportedApp::Windsurf
            | SupportedApp::Kiro => Vec::new(),
        }
    }

    fn macos_app_bundle_exists(&self, bundles: &[&str]) -> bool {
        if self.os != PlatformOs::MacOS {
            return false;
        }

        // Tests set this to keep what the machine has installed out of detection.
        let include_global = std::env::var_os("MCP_MANAGER_SKIP_GLOBAL_COMMAND_DIRS").is_none();
        bundles.iter().any(|bundle| {
            self.home_dir.join("Applications").join(bundle).exists()
                || (include_global && PathBuf::from("/Applications").join(bundle).exists())
        })
    }

    fn windows_install_exists(&self, candidates: &[&str]) -> bool {
        if self.os != PlatformOs::Windows {
            return false;
        }

        candidates
            .iter()
            .any(|relative| self.home_dir.join(relative).is_file())
    }
}

/// Fixture helpers so tests written with Unix paths also run on Windows.
#[cfg(test)]
pub(crate) mod test_paths {
    use std::path::{Path, PathBuf};

    /// A Unix-style absolute path, given a drive on Windows so it stays absolute.
    pub fn abs(unix: &str) -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(format!("C:{unix}"))
        } else {
            PathBuf::from(unix)
        }
    }

    pub trait UnixPath {
        /// The path with `/` separators and no drive, to compare with fixtures.
        fn unix(&self) -> String;
    }

    impl<T: AsRef<Path> + ?Sized> UnixPath for T {
        fn unix(&self) -> String {
            let path = self.as_ref().to_string_lossy().replace('\\', "/");
            path.strip_prefix("C:").map(str::to_string).unwrap_or(path)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_paths::{abs, UnixPath};
    use super::{PlatformContext, PlatformOs};
    use crate::core::SupportedApp;
    use std::sync::{Mutex, OnceLock};
    use tempfile::tempdir;

    fn ctx(os: PlatformOs) -> PlatformContext {
        PlatformContext {
            os,
            home_dir: abs("/Users/test"),
            workspace_root: abs("/workspace/project"),
        }
    }

    fn env_lock() -> &'static Mutex<()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
    }

    #[test]
    fn resolves_home_and_workspace_paths() {
        let ctx = ctx(PlatformOs::MacOS);
        assert_eq!(ctx.resolve_path("~/foo").unix(), "/Users/test/foo");
        assert_eq!(
            ctx.resolve_path(".vscode/mcp.json").unix(),
            "/workspace/project/.vscode/mcp.json"
        );
    }

    #[test]
    fn treats_only_real_project_directories_as_workspaces() {
        assert!(ctx(PlatformOs::MacOS).has_workspace());

        let mut launched_from_finder = ctx(PlatformOs::MacOS);
        launched_from_finder.workspace_root = abs("/");
        assert!(!launched_from_finder.has_workspace());

        let mut launched_from_home = ctx(PlatformOs::MacOS);
        launched_from_home.workspace_root = abs("/Users/test");
        assert!(!launched_from_home.has_workspace());

        let mut launched_from_users = ctx(PlatformOs::MacOS);
        launched_from_users.workspace_root = abs("/Users");
        assert!(!launched_from_users.has_workspace());
    }

    #[test]
    fn resolves_macos_and_linux_vscode_paths() {
        assert_eq!(
            ctx(PlatformOs::MacOS)
                .user_app_config_path(SupportedApp::Vscode)
                .unix(),
            "/Users/test/Library/Application Support/Code/User/mcp.json"
        );
        assert_eq!(
            ctx(PlatformOs::Linux)
                .user_app_config_path(SupportedApp::Vscode)
                .unix(),
            "/Users/test/.config/Code/User/mcp.json"
        );
    }

    #[test]
    fn defines_windows_path_placeholders() {
        assert_eq!(
            ctx(PlatformOs::Windows)
                .user_app_config_path(SupportedApp::Vscode)
                .unix(),
            "/Users/test/AppData/Roaming/Code/User/mcp.json"
        );
        assert_eq!(
            ctx(PlatformOs::Windows)
                .user_app_config_path(SupportedApp::Cursor)
                .unix(),
            "/Users/test/.cursor/mcp.json"
        );
        assert_eq!(
            ctx(PlatformOs::MacOS)
                .user_app_config_path(SupportedApp::ClaudeDesktop)
                .unix(),
            "/Users/test/Library/Application Support/Claude/claude_desktop_config.json"
        );
        assert_eq!(
            ctx(PlatformOs::Windows)
                .user_app_config_path(SupportedApp::ClaudeDesktop)
                .unix(),
            "/Users/test/AppData/Roaming/Claude/claude_desktop_config.json"
        );
        assert_eq!(
            ctx(PlatformOs::Linux)
                .user_app_config_path(SupportedApp::GeminiCli)
                .unix(),
            "/Users/test/.gemini/settings.json"
        );
        assert_eq!(
            ctx(PlatformOs::Linux)
                .user_app_config_path(SupportedApp::Antigravity)
                .unix(),
            "/Users/test/.gemini/antigravity/mcp_config.json"
        );
        assert_eq!(
            ctx(PlatformOs::Linux)
                .user_app_config_path(SupportedApp::IFlow)
                .unix(),
            "/Users/test/.iflow/settings.json"
        );
        assert_eq!(
            ctx(PlatformOs::Linux)
                .user_app_config_path(SupportedApp::QwenCode)
                .unix(),
            "/Users/test/.qwen/settings.json"
        );
        assert_eq!(
            ctx(PlatformOs::Linux)
                .user_app_config_path(SupportedApp::Cline)
                .unix(),
            "/Users/test/.cline/data/settings/cline_mcp_settings.json"
        );
        assert_eq!(
            ctx(PlatformOs::Linux)
                .user_app_config_path(SupportedApp::Windsurf)
                .unix(),
            "/Users/test/.codeium/windsurf/mcp_config.json"
        );
        assert_eq!(
            ctx(PlatformOs::Linux)
                .user_app_config_path(SupportedApp::Kiro)
                .unix(),
            "/Users/test/.kiro/settings/mcp.json"
        );
        assert_eq!(
            ctx(PlatformOs::MacOS).app_data_dir().unix(),
            "/Users/test/Library/Application Support/mcp-manager"
        );
        assert_eq!(
            ctx(PlatformOs::Windows).app_data_dir().unix(),
            "/Users/test/AppData/Roaming/mcp-manager"
        );
        assert_eq!(
            ctx(PlatformOs::Linux).app_data_dir().unix(),
            "/Users/test/.config/mcp-manager"
        );
    }

    #[test]
    fn detect_installed_apps_ignores_leftover_config_files() {
        let _guard = env_lock().lock().expect("lock env");
        let temp = tempdir().expect("tempdir");
        let home = temp.path().join("home");
        let workspace = temp.path().join("workspace");
        std::fs::create_dir_all(home.join(".cursor")).expect("create cursor config dir");
        std::fs::create_dir_all(&workspace).expect("create workspace");
        std::fs::write(home.join(".cursor/mcp.json"), "{}").expect("write leftover config");
        std::env::set_var("PATH", "");
        std::env::set_var("MCP_MANAGER_SKIP_GLOBAL_COMMAND_DIRS", "1");

        let ctx = PlatformContext {
            os: PlatformOs::Linux,
            home_dir: home,
            workspace_root: workspace,
        };

        let installed = ctx.detect_installed_apps();

        assert!(!installed.contains(&SupportedApp::Cursor));
    }

    #[test]
    fn detect_installed_apps_finds_cli_tools_on_path() {
        let _guard = env_lock().lock().expect("lock env");
        let temp = tempdir().expect("tempdir");
        let home = temp.path().join("home");
        let workspace = temp.path().join("workspace");
        let bin = temp.path().join("bin");
        std::fs::create_dir_all(&home).expect("create home");
        std::fs::create_dir_all(&workspace).expect("create workspace");
        std::fs::create_dir_all(&bin).expect("create bin");
        std::fs::write(bin.join("codex"), "").expect("write codex stub");
        std::fs::write(bin.join("auggie"), "").expect("write auggie stub");
        std::fs::write(bin.join("codebuddy"), "").expect("write codebuddy stub");
        std::fs::write(bin.join("codebuff"), "").expect("write codebuff stub");
        std::env::set_var("PATH", &bin);
        std::env::set_var("MCP_MANAGER_SKIP_GLOBAL_COMMAND_DIRS", "1");

        let ctx = PlatformContext {
            os: PlatformOs::Linux,
            home_dir: home,
            workspace_root: workspace,
        };

        let installed = ctx.detect_installed_apps();

        assert!(installed.contains(&SupportedApp::Codex));
        assert!(installed.contains(&SupportedApp::Auggie));
        assert!(installed.contains(&SupportedApp::CodeBuddy));
        assert!(installed.contains(&SupportedApp::Agents));
        std::fs::remove_file(bin.join("codebuff")).unwrap();
        std::fs::write(bin.join("freebuff"), "").unwrap();
        assert!(ctx.detect_installed_apps().contains(&SupportedApp::Agents));
    }

    #[test]
    fn detect_installed_apps_finds_cli_tools_in_common_user_bin_without_path() {
        let _guard = env_lock().lock().expect("lock env");
        let temp = tempdir().expect("tempdir");
        let home = temp.path().join("home");
        let workspace = temp.path().join("workspace");
        let local_bin = home.join(".local/bin");
        std::fs::create_dir_all(&local_bin).expect("create local bin");
        std::fs::create_dir_all(&workspace).expect("create workspace");
        std::fs::write(local_bin.join("codex"), "").expect("write codex stub");
        std::env::set_var("PATH", "");
        std::env::set_var("MCP_MANAGER_SKIP_GLOBAL_COMMAND_DIRS", "1");

        let ctx = PlatformContext {
            os: PlatformOs::Linux,
            home_dir: home,
            workspace_root: workspace,
        };

        let installed = ctx.detect_installed_apps();

        assert!(installed.contains(&SupportedApp::Codex));
    }

    #[test]
    fn detect_installed_apps_finds_plugin_clients_from_existing_config_sources() {
        let _guard = env_lock().lock().expect("lock env");
        let temp = tempdir().expect("tempdir");
        let home = temp.path().join("home");
        let workspace = temp.path().join("workspace");
        std::fs::create_dir_all(home.join(".cline/data/settings"))
            .expect("create cline settings dir");
        std::fs::create_dir_all(home.join(".copilot")).expect("create copilot dir");
        std::fs::create_dir_all(&workspace).expect("create workspace");
        std::fs::write(
            home.join(".cline/data/settings/cline_mcp_settings.json"),
            r#"{"mcpServers":{}}"#,
        )
        .expect("write cline config");
        std::fs::write(
            home.join(".copilot/mcp-config.json"),
            r#"{"mcpServers":{}}"#,
        )
        .expect("write copilot config");
        std::env::set_var("PATH", "");
        std::env::set_var("MCP_MANAGER_SKIP_GLOBAL_COMMAND_DIRS", "1");

        let ctx = PlatformContext {
            os: PlatformOs::Linux,
            home_dir: home,
            workspace_root: workspace,
        };

        let installed = ctx.detect_installed_apps();

        assert!(installed.contains(&SupportedApp::Cline));
        assert!(installed.contains(&SupportedApp::GithubCopilot));
    }

    #[test]
    fn detect_installed_apps_finds_macos_app_bundles() {
        let _guard = env_lock().lock().expect("lock env");
        let temp = tempdir().expect("tempdir");
        let home = temp.path().join("home");
        let workspace = temp.path().join("workspace");
        std::fs::create_dir_all(home.join("Applications/Cursor.app"))
            .expect("create cursor bundle");
        std::fs::create_dir_all(&workspace).expect("create workspace");
        std::env::set_var("PATH", "");
        std::env::set_var("MCP_MANAGER_SKIP_GLOBAL_COMMAND_DIRS", "1");

        let ctx = PlatformContext {
            os: PlatformOs::MacOS,
            home_dir: home,
            workspace_root: workspace,
        };

        let installed = ctx.detect_installed_apps();

        assert!(installed.contains(&SupportedApp::Cursor));
    }

    #[test]
    fn detects_claude_desktop_msix_install() {
        let home = tempdir().expect("tempdir");
        let ctx = PlatformContext {
            os: PlatformOs::Windows,
            home_dir: home.path().to_path_buf(),
            workspace_root: home.path().join("workspace"),
        };
        let app = SupportedApp::ClaudeDesktop;
        assert!(!ctx.is_app_installed(app));

        let redirected = home
            .path()
            .join(super::CLAUDE_MSIX_DATA)
            .join("LocalCache/Roaming/Claude");
        std::fs::create_dir_all(&redirected).expect("create package data");
        assert!(ctx.is_app_installed(app));
        assert_eq!(
            ctx.user_app_config_path(app),
            home.path()
                .join("AppData/Roaming/Claude/claude_desktop_config.json")
        );

        let config = redirected.join("claude_desktop_config.json");
        std::fs::write(&config, "{}").expect("write config");
        assert_eq!(ctx.user_app_config_path(app), config);
    }
}
