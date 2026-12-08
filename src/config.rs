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
/// removed, for printing.
///
/// Credentials are cut by plain string handling before anything else -- up
/// to the last `@` after the scheme -- because a password may hold a `/`,
/// `?` or `#`, which would otherwise end the authority early and leave part
/// of it in the output. Only then is the rest parsed to drop the query and
/// fragment; if it doesn't parse, they're cut off at the first `?` or `#`.
pub fn redact_url(url: &str) -> String {
    let (scheme, rest) = match url.find("://") {
        Some(i) => url.split_at(i + 3),
        None => ("", url),
    };
    let rest = match rest.rfind('@') {
        Some(at) => &rest[at + 1..],
        None => rest,
    };
    let url = format!("{scheme}{rest}");
    if let Some(mut parsed) = reqwest::Url::parse(&url).ok().filter(|u| u.has_host()) {
        parsed.set_query(None);
        parsed.set_fragment(None);
        // `Url` always adds a `/` path to a bare host; the resolved API URL
        // never ends in one, so drop it again to print the value as given.
        return parsed.as_str().trim_end_matches('/').to_string();
    }
    url.split(['?', '#']).next().unwrap_or_default().to_string()
}

/// `text` with every URL in it passed through [`redact_url`] -- for error
/// messages from the HTTP stack, which quote the full request URL,
/// credentials included.
pub fn redact_urls_in(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("://") {
        // The URL starts at its scheme, the run of letters before `://`.
        let start = rest[..i]
            .rfind(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')))
            .map_or(0, |j| j + 1);
        // ... and ends at whitespace or a closing quote/bracket around it.
        let end = rest[i..]
            .find(|c: char| c.is_whitespace() || matches!(c, ')' | '"' | '\'' | '>' | ']'))
            .map_or(rest.len(), |j| i + j);
        out += &rest[..start];
        out += &redact_url(&rest[start..end]);
        rest = &rest[end..];
    }
    out += rest;
    out
}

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
    /// The API URL saved in the selected profile, when the profile was read;
    /// tells whether a token or project from it belongs to `api_url`.
    pub profile_api_url: Option<String>,
}

/// Never prints the token, so a `{:?}` in a log or a panic can't leak it.
impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("api_url", &redact_url(&self.api_url))
            .field("api_url_source", &self.api_url_source)
            .field("token", &self.token.as_ref().map(|_| "<redacted>"))
            .field("token_source", &self.token_source)
            .field("project", &self.project)
            .field("project_source", &self.project_source)
            .field(
                "profile_api_url",
                &self.profile_api_url.as_deref().map(redact_url),
            )
            .finish()
    }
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
        let fallback = if stored.is_none() && project_flag.is_none() && project_env.is_none() {
            load_stored(profile).ok().flatten()
        } else {
            None
        };
        let saved = stored.as_ref().or(fallback.as_ref());
        let profile_api_url = saved.map(|c| c.api_url.trim_end_matches('/').to_string());
        let project = project_flag
            .map(|p| (p, SettingSource::Flag))
            .or(project_env.map(|p| (p, SettingSource::Env)))
            .or_else(|| {
                saved
                    .and_then(|c| c.project.clone())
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
            profile_api_url,
        })
    }

    /// Whether anything (API URL, token or project) was read from the
    /// selected profile's saved config.
    pub fn uses_profile(&self) -> bool {
        self.api_url_source == SettingSource::Profile
            || self.token_source == Some(SettingSource::Profile)
            || self.project_source == Some(SettingSource::Profile)
    }

    /// Whether a setting from `source` was saved in the profile for another
    /// deployment than the one `api_url` points at: it came from the
    /// profile while the URL didn't, and the profile's own URL differs.
    fn saved_for_other_deployment(&self, source: Option<SettingSource>) -> bool {
        source == Some(SettingSource::Profile)
            && self.api_url_source != SettingSource::Profile
            && self.profile_api_url.as_deref() != Some(self.api_url.as_str())
    }

    /// Whether the token was saved in the profile for another deployment
    /// than `api_url` -- e.g. a stray `WALDUR_API_URL` pointing elsewhere --
    /// so it is about to be sent somewhere it wasn't meant for.
    pub fn token_from_other_deployment(&self) -> bool {
        self.saved_for_other_deployment(self.token_source)
    }

    /// Whether the project scope was saved in the profile for another
    /// deployment than `api_url`, so its UUID likely means nothing there.
    pub fn project_from_other_deployment(&self) -> bool {
        self.saved_for_other_deployment(self.project_source)
    }

    /// The `whoami` stderr header: where the API URL, token, profile and
    /// project came from, plus a warning when the token or the project was
    /// saved in the profile for another deployment than the URL. Never
    /// prints the token, nor credentials or a query string in a URL.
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
        let saved_for = self.profile_api_url.as_deref().map(redact_url);
        let saved_for = saved_for.as_deref().unwrap_or("another deployment");
        if self.token_from_other_deployment() {
            lines.push(format!(
                "Warning: the token from profile '{profile}' config, saved for {saved_for}, \
                 will be sent to {url}"
            ));
        }
        if self.project_from_other_deployment() {
            lines.push(format!(
                "Warning: the project scope from profile '{profile}' config was saved for \
                 {saved_for}, not {url}"
            ));
        }
        lines
    }
}
