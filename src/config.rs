//! Auth/connection config, resolved in priority order:
//! 1. `--api-url`/`--token` flags
//! 2. `WALDUR_API_URL`/`WALDUR_ACCESS_TOKEN` env vars
//! 3. the selected profile in the config file written by `waldur-cli login`
//!    (see [`save_stored`]) -- `--profile`/`WALDUR_PROFILE` picks which one,
//!    defaulting to [`DEFAULT_PROFILE`] if neither is given.
//!
//! No interactive login flow beyond `login` itself -- this tool is primarily
//! for scripted/agent use, but a persisted config file avoids having to
//! pass `--token`/set an env var on every single invocation for
//! interactive/local use.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The profile name used when `--profile`/`WALDUR_PROFILE` isn't given.
pub const DEFAULT_PROFILE: &str = "default";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredCredentials {
    pub api_url: String,
    pub token: String,
    /// Default project (UUID) this profile is scoped to, set via
    /// `set-project`. Optional and omitted from the file when unset, so
    /// existing credential files (written before this field) still parse.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct CredentialsFile {
    #[serde(default)]
    profiles: BTreeMap<String, StoredCredentials>,
}

/// `~/.config/waldur-cli/credentials.toml` on Linux (respects
/// `XDG_CONFIG_HOME`), the platform equivalent elsewhere (`~/Library/
/// Application Support/...` on macOS, `%APPDATA%` on Windows) -- see the
/// `directories` crate.
///
/// Filename is deliberately NOT `config.toml`: other local tools sharing the
/// "waldur-cli" application name resolve to this same directory
/// (`directories::ProjectDirs` on Linux keys off the application name only,
/// ignoring qualifier/organization) and use `config.toml` for their own,
/// differently-shaped config. A shared filename there means a `logout` in
/// one tool can silently delete the other's saved credentials.
pub fn config_path() -> Result<PathBuf> {
    let dirs = directories::ProjectDirs::from("", "", "waldur-cli")
        .context("could not determine a config directory for this platform")?;
    Ok(dirs.config_dir().join("credentials.toml"))
}

fn load_file() -> Result<CredentialsFile> {
    let path = config_path()?;
    if !path.exists() {
        return Ok(CredentialsFile::default());
    }
    let contents =
        std::fs::read_to_string(&path).with_context(|| format!("failed to read {}", path.display()))?;
    toml::from_str(&contents).with_context(|| {
        format!(
            "failed to parse {} -- run `waldur-cli login` again",
            path.display()
        )
    })
}

fn write_file(file: &CredentialsFile) -> Result<()> {
    let path = config_path()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let contents = toml::to_string_pretty(file)?;
    std::fs::write(&path, contents).with_context(|| format!("failed to write {}", path.display()))?;

    // The file holds plaintext API tokens -- restrict it to the owner, same
    // as ~/.netrc or ~/.aws/credentials. No equivalent lockdown attempted on
    // Windows; NTFS already defaults new files under the user's profile to
    // that user.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
            .with_context(|| format!("failed to set permissions on {}", path.display()))?;
    }
    Ok(())
}

pub fn load_stored(profile: &str) -> Result<Option<StoredCredentials>> {
    Ok(load_file()?.profiles.get(profile).cloned())
}

pub fn save_stored(profile: &str, creds: &StoredCredentials) -> Result<()> {
    let mut file = load_file()?;
    file.profiles.insert(profile.to_string(), creds.clone());
    write_file(&file)
}

/// Saves a default project (UUID) onto an existing, logged-in profile.
/// Requires credentials to already exist for the profile -- the project
/// default lives alongside them, so there's nowhere to store it otherwise.
pub fn set_project(profile: &str, project: &str) -> Result<()> {
    let mut creds = load_stored(profile)?.with_context(|| {
        format!("profile '{profile}' has no saved credentials -- run `waldur-cli login` first")
    })?;
    creds.project = Some(project.to_string());
    save_stored(profile, &creds)
}

/// Clears a profile's default project. Returns whether one was set.
pub fn unset_project(profile: &str) -> Result<bool> {
    let Some(mut creds) = load_stored(profile)? else {
        return Ok(false);
    };
    let had = creds.project.take().is_some();
    if had {
        save_stored(profile, &creds)?;
    }
    Ok(had)
}

/// Returns whether the profile existed (and was removed). Deletes the whole
/// file once the last profile is gone, rather than leaving an empty stub.
pub fn delete_stored(profile: &str) -> Result<bool> {
    let mut file = load_file()?;
    let existed = file.profiles.remove(profile).is_some();
    if existed {
        if file.profiles.is_empty() {
            let path = config_path()?;
            std::fs::remove_file(&path)
                .with_context(|| format!("failed to remove {}", path.display()))?;
        } else {
            write_file(&file)?;
        }
    }
    Ok(existed)
}

/// Where a resolved connection setting (API URL, token, project) came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingSource {
    /// A command-line flag (`--api-url`, `--token`, `--project`).
    Flag,
    /// An environment variable (`WALDUR_API_URL`, `WALDUR_ACCESS_TOKEN`,
    /// `WALDUR_PROJECT`).
    Env,
    /// The selected profile in the credentials file.
    Profile,
}

/// How the profile name was chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileSource {
    /// `--profile`.
    Flag,
    /// `WALDUR_PROFILE`.
    Env,
    /// Nothing given; the built-in default ([`DEFAULT_PROFILE`]).
    Default,
}

/// The profile to use: `--profile` > `WALDUR_PROFILE` > [`DEFAULT_PROFILE`].
pub fn resolve_profile(profile_flag: Option<String>) -> (String, ProfileSource) {
    if let Some(profile) = profile_flag {
        return (profile, ProfileSource::Flag);
    }
    match std::env::var("WALDUR_PROFILE") {
        Ok(profile) => (profile, ProfileSource::Env),
        Err(_) => (DEFAULT_PROFILE.to_string(), ProfileSource::Default),
    }
}

/// `url` with any `user:password@` credentials, query string and fragment
/// removed, for printing. A URL that doesn't parse to one with a host (no
/// scheme, a bad port, ...) gets the same treatment by plain string surgery,
/// so a malformed value never leaks a secret either.
pub fn redact_url(url: &str) -> String {
    if let Some(mut parsed) = reqwest::Url::parse(url).ok().filter(|u| u.has_host()) {
        // Both only fail for URLs without a host, ruled out above.
        let _ = parsed.set_username("");
        let _ = parsed.set_password(None);
        parsed.set_query(None);
        parsed.set_fragment(None);
        // `Url` always adds a `/` path to a bare host; the resolved API URL
        // never ends in one, so drop it again to print the value as given.
        return parsed.as_str().trim_end_matches('/').to_string();
    }
    let without_query = url.split(['?', '#']).next().unwrap_or_default();
    let (scheme, rest) = match without_query.find("://") {
        Some(i) => without_query.split_at(i + 3),
        None => ("", without_query),
    };
    let authority_end = rest.find('/').unwrap_or(rest.len());
    let rest = match rest[..authority_end].rfind('@') {
        Some(at) => &rest[at + 1..],
        None => rest,
    };
    format!("{scheme}{rest}")
}

#[derive(Debug)]
pub struct Config {
    pub api_url: String,
    /// Which of flag, env var or stored profile supplied `api_url`.
    pub api_url_source: SettingSource,
    pub token: Option<String>,
    /// Where `token` came from; `None` when there is no token.
    pub token_source: Option<SettingSource>,
    /// The project (UUID) commands should scope to, if any --
    /// `--project` > `WALDUR_PROJECT` > the profile's saved default.
    pub project: Option<String>,
    /// Where `project` came from; `None` when there is no project.
    pub project_source: Option<SettingSource>,
}

impl Config {
    pub fn resolve(
        api_url_flag: Option<String>,
        token_flag: Option<String>,
        project_flag: Option<String>,
        profile: &str,
    ) -> Result<Self> {
        let api_url_env = std::env::var("WALDUR_API_URL").ok();
        let token_env = std::env::var("WALDUR_ACCESS_TOKEN").ok();
        let project_env = std::env::var("WALDUR_PROJECT").ok();

        // Only touch the config file if flags/env vars didn't already give
        // us everything -- keeps a corrupt/unreadable file from breaking
        // fully-explicit invocations, while still surfacing a clear parse
        // error (rather than silently ignoring it) when it's actually needed.
        let need_stored =
            (api_url_flag.is_none() && api_url_env.is_none()) || (token_flag.is_none() && token_env.is_none());
        let stored = if need_stored { load_stored(profile)? } else { None };

        let api_url = api_url_flag
            .map(|url| (url, SettingSource::Flag))
            .or(api_url_env.map(|url| (url, SettingSource::Env)))
            .or_else(|| {
                stored
                    .as_ref()
                    .map(|c| (c.api_url.clone(), SettingSource::Profile))
            });
        let Some((api_url, api_url_source)) = api_url else {
            let hint = if profile == DEFAULT_PROFILE {
                "run `waldur-cli login`".to_string()
            } else {
                format!("run `waldur-cli login --profile {profile}`")
            };
            bail!(
                "No API URL given for profile '{profile}'. Pass --api-url, set WALDUR_API_URL, or {hint}, \
                 e.g. https://waldur.example.com"
            );
        };
        let api_url = api_url.trim_end_matches('/').to_string();

        // The saved default project is best-effort: if we didn't already load
        // the profile (fully-explicit api_url+token) and no --project/env was
        // given, a missing or unreadable file just means "no default", never
        // a hard failure of an otherwise-explicit command.
        let project = project_flag
            .map(|p| (p, SettingSource::Flag))
            .or(project_env.map(|p| (p, SettingSource::Env)))
            .or_else(|| {
                match &stored {
                    Some(creds) => creds.project.clone(),
                    None => load_stored(profile).ok().flatten().and_then(|c| c.project),
                }
                .map(|p| (p, SettingSource::Profile))
            });
        let (project, project_source) = project.unzip();

        let token = token_flag
            .map(|t| (t, SettingSource::Flag))
            .or(token_env.map(|t| (t, SettingSource::Env)))
            .or_else(|| stored.map(|c| (c.token, SettingSource::Profile)));
        let (token, token_source) = token.unzip();
        Ok(Self {
            api_url,
            api_url_source,
            token,
            token_source,
            project,
            project_source,
        })
    }

    /// Whether anything (API URL, token or project) was read from the
    /// selected profile's saved config.
    pub fn uses_profile(&self) -> bool {
        self.api_url_source == SettingSource::Profile
            || self.token_source == Some(SettingSource::Profile)
            || self.project_source == Some(SettingSource::Profile)
    }

    /// Whether the token comes from a different source than the API URL --
    /// e.g. a URL from `WALDUR_API_URL` paired with a token saved for
    /// another deployment -- so it may be sent somewhere it wasn't meant for.
    pub fn token_source_differs(&self) -> bool {
        self.token_source
            .is_some_and(|source| source != self.api_url_source)
    }

    /// The `whoami` stderr header: where the API URL, token, profile and
    /// project came from, plus a warning when the token and URL come from
    /// different sources. Never prints the token, nor credentials or a
    /// query string embedded in the URL.
    pub fn describe(&self, profile: &str, profile_source: ProfileSource) -> Vec<String> {
        let from = |source: SettingSource, flag: &str, env: &str| match source {
            SettingSource::Flag => format!("from {flag} flag"),
            SettingSource::Env => format!("from {env} environment variable"),
            SettingSource::Profile => format!("from profile '{profile}' config"),
        };
        let url = redact_url(&self.api_url);
        let mut lines = vec![format!(
            "API URL: {url} ({})",
            from(self.api_url_source, "--api-url", "WALDUR_API_URL")
        )];
        let token_from = self
            .token_source
            .map(|s| from(s, "--token", "WALDUR_ACCESS_TOKEN"));
        lines.push(format!(
            "Token: {}",
            token_from.as_deref().unwrap_or("none")
        ));
        let selected = match profile_source {
            ProfileSource::Flag => "from --profile flag",
            ProfileSource::Env => "from WALDUR_PROFILE environment variable",
            ProfileSource::Default => "built-in default",
        };
        let used = if self.uses_profile() {
            ""
        } else {
            ", not used"
        };
        lines.push(format!("Profile: {profile} ({selected}{used})"));
        if let Some(project) = &self.project {
            lines.push(format!("Active project scope: {project}"));
        }
        if let (true, Some(token_from)) = (self.token_source_differs(), token_from) {
            lines.push(format!(
                "Warning: the token {token_from} will be sent to {url}"
            ));
        }
        lines
    }
}
