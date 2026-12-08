//! Tests for src/config.rs: credential/project resolution precedence and the
//! on-disk credentials file.
//!
//! Every test here touches process-global state (env vars, and indirectly
//! the credentials file) via `directories::ProjectDirs`, which resolves the
//! config dir from `XDG_CONFIG_HOME` on Linux but from `HOME` on macOS
//! (`~/Library/Application Support`) -- so every test is `#[serial]` and
//! points both at its own tempdir, otherwise tests running in parallel
//! (Rust's default) would race on the same env vars/file, and on macOS they
//! would overwrite and delete the developer's real saved credentials.

use serial_test::serial;
use waldur_cli::config::{self, Config, ProfileSource, SettingSource, StoredCredentials};

/// Points XDG_CONFIG_HOME and HOME at a fresh tempdir and clears the env vars
/// Config::resolve reads, so each test starts from a clean, isolated slate
/// regardless of what's actually set in the process running the suite.
struct Isolated {
    _dir: tempfile::TempDir,
}

impl Isolated {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("XDG_CONFIG_HOME", dir.path());
        std::env::set_var("HOME", dir.path());
        std::env::remove_var("WALDUR_API_URL");
        std::env::remove_var("WALDUR_ACCESS_TOKEN");
        std::env::remove_var("WALDUR_PROJECT");
        std::env::remove_var("WALDUR_PROFILE");
        Self { _dir: dir }
    }
}

#[test]
#[serial]
fn flag_wins_over_env_and_stored() {
    let _iso = Isolated::new();
    std::env::set_var("WALDUR_API_URL", "https://env.example.com");
    config::save_stored(
        "default",
        &StoredCredentials {
            api_url: "https://stored.example.com".to_string(),
            token: "stored-token".to_string(),
            project: None,
        },
    )
    .unwrap();

    let cfg = Config::resolve(
        Some("https://flag.example.com".to_string()),
        Some("flag-token".to_string()),
        None,
        "default",
    )
    .unwrap();

    assert_eq!(cfg.api_url, "https://flag.example.com");
    assert_eq!(cfg.api_url_source, SettingSource::Flag);
    assert_eq!(cfg.token.as_deref(), Some("flag-token"));
    assert_eq!(cfg.token_source, Some(SettingSource::Flag));
    assert!(!cfg.token_from_other_deployment());
}

#[test]
#[serial]
fn env_wins_over_stored_when_no_flag() {
    let _iso = Isolated::new();
    std::env::set_var("WALDUR_API_URL", "https://env.example.com");
    std::env::set_var("WALDUR_ACCESS_TOKEN", "env-token");
    config::save_stored(
        "default",
        &StoredCredentials {
            api_url: "https://stored.example.com".to_string(),
            token: "stored-token".to_string(),
            project: None,
        },
    )
    .unwrap();

    let cfg = Config::resolve(None, None, None, "default").unwrap();

    assert_eq!(cfg.api_url, "https://env.example.com");
    assert_eq!(cfg.api_url_source, SettingSource::Env);
    assert_eq!(cfg.token.as_deref(), Some("env-token"));
    assert_eq!(cfg.token_source, Some(SettingSource::Env));
    assert!(!cfg.token_from_other_deployment());
}

#[test]
#[serial]
fn falls_back_to_stored_profile_when_nothing_else_given() {
    let _iso = Isolated::new();
    config::save_stored(
        "default",
        &StoredCredentials {
            api_url: "https://stored.example.com".to_string(),
            token: "stored-token".to_string(),
            project: None,
        },
    )
    .unwrap();

    let cfg = Config::resolve(None, None, None, "default").unwrap();

    assert_eq!(cfg.api_url, "https://stored.example.com");
    assert_eq!(cfg.api_url_source, SettingSource::Profile);
    assert_eq!(cfg.token.as_deref(), Some("stored-token"));
    assert_eq!(cfg.token_source, Some(SettingSource::Profile));
    assert!(cfg.uses_profile());
    assert!(!cfg.token_from_other_deployment());
}

#[test]
#[serial]
fn env_api_url_with_a_profile_token_is_a_detectable_mismatch() {
    let _iso = Isolated::new();
    std::env::set_var("WALDUR_API_URL", "https://env.example.com");
    config::save_stored(
        "default",
        &StoredCredentials {
            api_url: "https://stored.example.com".to_string(),
            token: "stored-token".to_string(),
            project: None,
        },
    )
    .unwrap();

    let cfg = Config::resolve(None, None, None, "default").unwrap();

    assert_eq!(cfg.api_url, "https://env.example.com");
    assert_eq!(cfg.api_url_source, SettingSource::Env);
    assert_eq!(cfg.token.as_deref(), Some("stored-token"));
    assert_eq!(cfg.token_source, Some(SettingSource::Profile));
    assert!(cfg.token_from_other_deployment());

    let lines = cfg.describe("default", ProfileSource::Default);
    assert_eq!(
        lines,
        [
            "API URL: https://env.example.com (from WALDUR_API_URL environment variable)",
            "Token: from profile 'default' config",
            "Profile: default (built-in default)",
            "Warning: the token from profile 'default' config, saved for \
             https://stored.example.com, will be sent to https://env.example.com",
        ]
    );
    assert!(lines.iter().all(|l| !l.contains("stored-token")));
}

#[test]
#[serial]
fn describe_without_a_token_or_profile_use() {
    let _iso = Isolated::new();
    let cfg = Config::resolve(
        Some("https://flag.example.com".to_string()),
        None,
        None,
        "staging",
    )
    .unwrap();

    assert_eq!(cfg.token_source, None);
    assert!(!cfg.uses_profile());
    assert!(!cfg.token_from_other_deployment());
    assert_eq!(
        cfg.describe("staging", ProfileSource::Flag),
        [
            "API URL: https://flag.example.com (from --api-url flag)",
            "Token: none",
            "Profile: staging (from --profile flag, not used)",
        ]
    );
}

#[test]
#[serial]
fn profile_counts_as_used_when_only_the_project_comes_from_it() {
    let _iso = Isolated::new();
    config::save_stored(
        "default",
        &StoredCredentials {
            api_url: "https://stored.example.com".to_string(),
            token: "stored-token".to_string(),
            project: Some("stored-project".to_string()),
        },
    )
    .unwrap();

    let cfg = Config::resolve(
        Some("https://flag.example.com".to_string()),
        Some("flag-token".to_string()),
        None,
        "default",
    )
    .unwrap();

    assert_eq!(cfg.project_source, Some(SettingSource::Profile));
    assert!(cfg.uses_profile());
    assert!(!cfg.token_from_other_deployment());
    assert_eq!(
        cfg.describe("default", ProfileSource::Default),
        [
            "API URL: https://flag.example.com (from --api-url flag)",
            "Token: from --token flag",
            "Profile: default (built-in default)",
            "Active project scope: stored-project",
            "Warning: the project scope from profile 'default' config was saved for \
             https://stored.example.com, not https://flag.example.com",
        ]
    );
    assert!(cfg.project_from_other_deployment());
}

#[test]
#[serial]
fn describe_redacts_credentials_and_query_from_the_url() {
    let _iso = Isolated::new();
    std::env::set_var("WALDUR_ACCESS_TOKEN", "env-token");
    let cfg = Config::resolve(
        Some("https://user:secret@waldur.example.com/api?token=abc#frag".to_string()),
        None,
        None,
        "default",
    )
    .unwrap();

    let lines = cfg.describe("default", ProfileSource::Default);
    assert_eq!(
        lines[0],
        "API URL: https://waldur.example.com/api (from --api-url flag)"
    );
    assert_eq!(
        lines[1],
        "Token: from WALDUR_ACCESS_TOKEN environment variable"
    );
    // A flag URL with an env token (the CI pattern) is not a mismatch.
    assert_eq!(lines.len(), 3, "{lines:?}");
    for line in &lines {
        assert!(!line.contains("secret") && !line.contains("abc") && !line.contains("env-token"));
    }
}

#[test]
fn redact_url_strips_userinfo_query_and_fragment() {
    assert_eq!(
        config::redact_url("https://waldur.example.com"),
        "https://waldur.example.com"
    );
    assert_eq!(
        config::redact_url("https://alice@waldur.example.com:8443/api/"),
        "https://waldur.example.com:8443/api"
    );
    assert_eq!(
        config::redact_url("https://alice:pw@waldur.example.com/?token=abc"),
        "https://waldur.example.com"
    );
    assert_eq!(
        config::redact_url("http://192.0.2.10:8000/api#x"),
        "http://192.0.2.10:8000/api"
    );
}

#[test]
fn redact_url_falls_back_to_string_surgery_when_unparseable() {
    // No scheme -> not a parseable absolute URL.
    assert_eq!(
        config::redact_url("alice:pw@waldur.example.com/api?token=abc"),
        "waldur.example.com/api"
    );
    // A password holding `/`, `?` or `#` must not end the userinfo early.
    assert_eq!(
        config::redact_url("https://alice:pa/ss@waldur.example.com/api"),
        "https://waldur.example.com/api"
    );
    assert_eq!(
        config::redact_url("https://alice:p?x@waldur.example.com/api"),
        "https://waldur.example.com/api"
    );
    assert_eq!(
        config::redact_url("https://alice:p#x@waldur.example.com/api?t=1"),
        "https://waldur.example.com/api"
    );
    // Invalid port -> parse error, credentials still dropped.
    assert_eq!(
        config::redact_url("https://alice:pw@waldur.example.com:99999/x?t=1"),
        "https://waldur.example.com:99999/x"
    );
}

#[test]
fn redact_urls_in_scrubs_every_url_in_a_message() {
    assert_eq!(
        config::redact_urls_in(
            "error sending request for url (https://alice:pa/ss@waldur.example.com/api/x/?page=1): \
             refused; see http://bob:pw@192.0.2.1/ too"
        ),
        "error sending request for url (https://waldur.example.com/api/x): refused; \
         see http://192.0.2.1 too"
    );
    assert_eq!(config::redact_urls_in("no url here"), "no url here");
}

fn stored(api_url: &str, project: Option<&str>) -> StoredCredentials {
    StoredCredentials {
        api_url: api_url.to_string(),
        token: "stored-token".to_string(),
        project: project.map(str::to_string),
    }
}

#[test]
#[serial]
fn flag_url_with_env_token_does_not_warn() {
    let _iso = Isolated::new();
    config::save_stored("default", &stored("https://stored.example.com", None)).unwrap();
    std::env::set_var("WALDUR_ACCESS_TOKEN", "env-token");
    let cfg = Config::resolve(
        Some("https://flag.example.com".to_string()),
        None,
        None,
        "default",
    )
    .unwrap();
    assert!(!cfg.token_from_other_deployment());
    let lines = cfg.describe("default", ProfileSource::Default);
    assert!(lines.iter().all(|l| !l.starts_with("Warning")), "{lines:?}");
}

#[test]
#[serial]
fn env_url_equal_to_the_profiles_url_does_not_warn() {
    let _iso = Isolated::new();
    config::save_stored(
        "default",
        &stored("https://stored.example.com/", Some("stored-project")),
    )
    .unwrap();
    std::env::set_var("WALDUR_API_URL", "https://stored.example.com");
    let cfg = Config::resolve(None, None, None, "default").unwrap();
    assert_eq!(cfg.token_source, Some(SettingSource::Profile));
    assert!(!cfg.token_from_other_deployment());
    assert!(!cfg.project_from_other_deployment());
    let lines = cfg.describe("default", ProfileSource::Default);
    assert!(lines.iter().all(|l| !l.starts_with("Warning")), "{lines:?}");
}

#[test]
#[serial]
fn debug_output_never_shows_the_token() {
    let _iso = Isolated::new();
    let cfg = Config::resolve(
        Some("https://alice:pw@waldur.example.com".to_string()),
        Some("very-secret-token".to_string()),
        None,
        "default",
    )
    .unwrap();
    let debug = format!("{cfg:?}");
    assert!(debug.contains("Some(\"<redacted>\")"), "{debug}");
    assert!(
        !debug.contains("very-secret-token") && !debug.contains("pw"),
        "{debug}"
    );
}

#[test]
#[serial]
fn profile_precedence_flag_then_env_then_default() {
    let _iso = Isolated::new();
    assert_eq!(
        config::resolve_profile(None),
        (config::DEFAULT_PROFILE.to_string(), ProfileSource::Default)
    );

    std::env::set_var("WALDUR_PROFILE", "staging");
    assert_eq!(
        config::resolve_profile(None),
        ("staging".to_string(), ProfileSource::Env)
    );

    assert_eq!(
        config::resolve_profile(Some("prod".to_string())),
        ("prod".to_string(), ProfileSource::Flag)
    );
}

#[test]
#[serial]
fn missing_api_url_everywhere_is_a_clear_error() {
    let _iso = Isolated::new();
    let err = Config::resolve(None, None, None, "default").unwrap_err();
    assert!(err.to_string().contains("No API URL"));
    assert!(err.to_string().contains("waldur-cli login"));
}

#[test]
#[serial]
fn non_default_profile_error_hint_mentions_the_profile() {
    let _iso = Isolated::new();
    let err = Config::resolve(None, None, None, "staging").unwrap_err();
    assert!(err.to_string().contains("--profile staging"));
}

#[test]
#[serial]
fn api_url_has_trailing_slash_stripped() {
    let _iso = Isolated::new();
    let cfg = Config::resolve(
        Some("https://waldur.example.com/".to_string()),
        Some("t".to_string()),
        None,
        "default",
    )
    .unwrap();
    assert_eq!(cfg.api_url, "https://waldur.example.com");
}

#[test]
#[serial]
fn project_precedence_flag_then_env_then_stored_default() {
    let _iso = Isolated::new();
    config::save_stored(
        "default",
        &StoredCredentials {
            api_url: "https://x.example.com".to_string(),
            token: "t".to_string(),
            project: Some("stored-project".to_string()),
        },
    )
    .unwrap();

    // Stored default alone.
    let cfg = Config::resolve(None, None, None, "default").unwrap();
    assert_eq!(cfg.project.as_deref(), Some("stored-project"));

    // Env overrides stored.
    std::env::set_var("WALDUR_PROJECT", "env-project");
    let cfg = Config::resolve(None, None, None, "default").unwrap();
    assert_eq!(cfg.project.as_deref(), Some("env-project"));

    // Flag overrides both.
    let cfg = Config::resolve(None, None, Some("flag-project".to_string()), "default").unwrap();
    assert_eq!(cfg.project.as_deref(), Some("flag-project"));

    std::env::remove_var("WALDUR_PROJECT");
}

#[test]
#[serial]
fn fully_explicit_call_never_touches_a_corrupt_stored_file() {
    let iso = Isolated::new();
    let path = config::config_path().unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "this is not valid toml {{{").unwrap();

    // api_url + token both given explicitly -- Config::resolve must not even
    // attempt to read the (corrupt) stored file for those two fields.
    let cfg = Config::resolve(
        Some("https://flag.example.com".to_string()),
        Some("flag-token".to_string()),
        None,
        "default",
    )
    .unwrap();
    assert_eq!(cfg.api_url, "https://flag.example.com");
    drop(iso);
}

#[test]
#[serial]
fn set_and_unset_project_round_trip() {
    let _iso = Isolated::new();
    config::save_stored(
        "default",
        &StoredCredentials {
            api_url: "https://x.example.com".to_string(),
            token: "t".to_string(),
            project: None,
        },
    )
    .unwrap();

    config::set_project("default", "proj-1").unwrap();
    assert_eq!(
        config::load_stored("default").unwrap().unwrap().project.as_deref(),
        Some("proj-1")
    );

    let had = config::unset_project("default").unwrap();
    assert!(had);
    assert_eq!(config::load_stored("default").unwrap().unwrap().project, None);

    // Unsetting again reports nothing was set, rather than erroring.
    let had_again = config::unset_project("default").unwrap();
    assert!(!had_again);
}

#[test]
#[serial]
fn set_project_without_prior_login_fails_clearly() {
    let _iso = Isolated::new();
    let err = config::set_project("default", "proj-1").unwrap_err();
    assert!(err.to_string().contains("no saved credentials"));
}

#[test]
#[serial]
fn delete_stored_removes_file_when_last_profile_gone() {
    let _iso = Isolated::new();
    config::save_stored(
        "default",
        &StoredCredentials {
            api_url: "https://x.example.com".to_string(),
            token: "t".to_string(),
            project: None,
        },
    )
    .unwrap();

    let existed = config::delete_stored("default").unwrap();
    assert!(existed);
    assert!(config::load_stored("default").unwrap().is_none());
    assert!(!config::config_path().unwrap().exists());

    // Deleting a profile that was never there just reports false.
    let existed_again = config::delete_stored("default").unwrap();
    assert!(!existed_again);
}

#[test]
#[serial]
fn multiple_profiles_are_independent() {
    let _iso = Isolated::new();
    config::save_stored(
        "prod",
        &StoredCredentials {
            api_url: "https://prod.example.com".to_string(),
            token: "prod-token".to_string(),
            project: None,
        },
    )
    .unwrap();
    config::save_stored(
        "staging",
        &StoredCredentials {
            api_url: "https://staging.example.com".to_string(),
            token: "staging-token".to_string(),
            project: None,
        },
    )
    .unwrap();

    let prod = Config::resolve(None, None, None, "prod").unwrap();
    let staging = Config::resolve(None, None, None, "staging").unwrap();
    assert_eq!(prod.api_url, "https://prod.example.com");
    assert_eq!(staging.api_url, "https://staging.example.com");

    // Deleting one profile leaves the other intact.
    config::delete_stored("prod").unwrap();
    assert!(config::load_stored("prod").unwrap().is_none());
    assert!(config::load_stored("staging").unwrap().is_some());
}

#[cfg(unix)]
#[test]
#[serial]
fn credentials_file_is_owner_only_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let _iso = Isolated::new();
    config::save_stored(
        "default",
        &StoredCredentials {
            api_url: "https://x.example.com".to_string(),
            token: "secret-token".to_string(),
            project: None,
        },
    )
    .unwrap();

    let path = config::config_path().unwrap();
    let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}
