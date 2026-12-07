//! `--generate-skeleton` prints a template without talking to the API, so it
//! must work with no API URL, token or stored profile -- and every other
//! command must still refuse to run without an API URL.
//!
//! Runs the built binary with a fresh, empty HOME/XDG_CONFIG_HOME (where the
//! credentials file lives, see tests/config.rs) and none of the WALDUR_* env
//! vars, so a developer's saved login can't make these pass by accident.

use std::process::{Command, Output};

fn run_unconfigured(args: &[&str]) -> Output {
    let dir = tempfile::tempdir().unwrap();
    Command::new(env!("CARGO_BIN_EXE_waldur-cli"))
        .args(args)
        .env("HOME", dir.path())
        .env("XDG_CONFIG_HOME", dir.path())
        .env_remove("WALDUR_API_URL")
        .env_remove("WALDUR_ACCESS_TOKEN")
        .env_remove("WALDUR_PROJECT")
        .env_remove("WALDUR_PROFILE")
        .output()
        .unwrap()
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn skeleton_needs_no_api_url_for_every_kind_of_body_verb() {
    for (args, expected) in [
        // an action that takes a body
        (
            &[
                "openstack",
                "floating-ip",
                "attach-to-port",
                "--generate-skeleton",
            ][..],
            "\"port\"",
        ),
        // create
        (
            &["team", "customer", "create", "--generate-skeleton"][..],
            "\"name\"",
        ),
        // a marketplace order
        (
            &["openstack", "instance", "provision", "--generate-skeleton"][..],
            "\"offering\"",
        ),
        // yaml as well as json
        (
            &["team", "customer", "create", "--generate-skeleton", "yaml"][..],
            "name:",
        ),
    ] {
        let output = run_unconfigured(args);
        assert!(
            output.status.success(),
            "{args:?} failed: {}",
            stderr(&output)
        );
        assert!(
            stdout(&output).contains(expected),
            "{args:?} printed: {}",
            stdout(&output)
        );
    }
}

#[test]
fn commands_that_call_the_api_still_require_an_api_url() {
    for args in [
        &["openstack", "floating-ip", "list"][..],
        // the same verb as above, without --generate-skeleton
        &[
            "openstack",
            "floating-ip",
            "attach-to-port",
            "some-uuid",
            "--request",
            "{\"port\": \"x\"}",
        ][..],
    ] {
        let output = run_unconfigured(args);
        assert!(!output.status.success(), "{args:?} unexpectedly succeeded");
        assert!(
            stderr(&output).contains("No API URL given"),
            "{args:?} said: {}",
            stderr(&output)
        );
    }
}
