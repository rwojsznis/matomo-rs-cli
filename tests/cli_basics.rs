//! The flags clap answers before any command runs.

mod common;

use common::run;

#[test]
fn version_prints_the_binary_name_and_the_cargo_version() {
    let out = run(&["--version"], &[]);
    assert_eq!(out.code, 0);
    assert_eq!(out.stdout, "matomo-cli 0.0.0\n");
}

#[test]
fn help_states_the_read_only_guarantee_and_the_exit_codes() {
    let out = run(&["--help"], &[]);
    assert_eq!(out.code, 0);
    assert!(out.stdout.contains("Read-only"), "{}", out.stdout);
    assert!(out.stdout.contains("API.getBulkRequest"), "{}", out.stdout);
    assert!(out.stdout.contains("4  no token"), "{}", out.stdout);
    assert!(out.stdout.contains("MATOMO_TOKEN_AUTH"), "{}", out.stdout);
}

#[test]
fn help_never_shows_the_values_of_the_variables() {
    let out = run(
        &["report", "--help"],
        &[
            ("MATOMO_TOKEN_AUTH", "secret-in-env"),
            ("MATOMO_URL", "https://private.example.com/"),
        ],
    );
    assert_eq!(out.code, 0);
    assert!(!out.stdout.contains("secret-in-env"), "{}", out.stdout);
    assert!(
        !out.stdout.contains("private.example.com"),
        "{}",
        out.stdout
    );
}

#[test]
fn no_arguments_is_a_usage_error() {
    assert_eq!(run(&[], &[]).code, 2);
}

#[test]
fn global_numbers_outside_their_range_are_usage_errors() {
    for (flag, value) in [
        ("--timeout", "0"),
        ("--timeout", "3601"),
        ("--retries", "11"),
        ("--timeout", "x"),
        ("--format", "csv"),
    ] {
        let out = run(&["matomo-version", "--dry-run", flag, value], &[]);
        assert_eq!(out.code, 2, "{flag} {value}");
    }
}
