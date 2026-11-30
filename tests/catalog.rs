//! The registry, the clap tree, the read rule, the help footers and
//! `docs/commands.md` must agree (decisions 1 and 10).

mod common;

use common::{dry_run, run};
use matomo_cli::api::ReadMethod;
use matomo_cli::cli::catalog::registry;
use matomo_cli::cli::command;
use serde_json::Value;
use std::collections::BTreeSet;
use std::fmt::Write;

/// Every leaf of the clap tree, as its command path.
fn leaves(cmd: &clap::Command, prefix: &[String], out: &mut Vec<Vec<String>>) {
    for sub in cmd.get_subcommands() {
        let mut path = prefix.to_vec();
        path.push(sub.get_name().to_owned());
        if sub.has_subcommands() {
            leaves(sub, &path, out);
        } else {
            out.push(path);
        }
    }
}

#[test]
fn every_leaf_is_in_the_registry_and_every_entry_is_a_leaf() {
    let mut tree = Vec::new();
    leaves(&command(), &[], &mut tree);
    let tree: BTreeSet<Vec<String>> = tree.into_iter().filter(|p| p != &["commands"]).collect();
    let registered: BTreeSet<Vec<String>> = registry()
        .iter()
        .map(|(path, _)| path.iter().map(|s| (*s).to_owned()).collect())
        .collect();
    assert_eq!(tree, registered);
}

#[test]
fn every_fixed_method_reads() {
    for (path, spec) in registry() {
        if let Some(method) = spec.method {
            assert!(ReadMethod::parse(method).is_ok(), "{path:?}: {method}");
        }
    }
}

#[test]
fn every_example_dry_runs_to_its_own_method() {
    for (path, spec) in registry() {
        let args: Vec<&str> = spec.example.split_whitespace().skip(1).collect();
        let request = dry_run(&args);
        // `report` and `call` take the method as the first word after the
        // command.
        let want = spec.method.unwrap_or_else(|| args[path.len()]);
        assert_eq!(request["method"], want, "{path:?}");
        let url = url::Url::parse(request["url"].as_str().unwrap()).unwrap();
        let sent: Vec<(String, String)> = url.query_pairs().into_owned().take(3).collect();
        assert_eq!(
            sent,
            [
                ("module".to_owned(), "API".to_owned()),
                ("method".to_owned(), want.to_owned()),
                ("format".to_owned(), "JSON".to_owned()),
            ],
            "{path:?}"
        );
    }
}

#[test]
fn every_leaf_help_ends_with_its_method_and_example() {
    for (path, spec) in registry() {
        let mut args = path.to_vec();
        args.push("--help");
        let out = run(&args, &[]);
        assert_eq!(out.code, 0, "{path:?}");
        assert!(
            out.stdout
                .ends_with(&format!("Example:  {}\n", spec.example)),
            "{path:?}: {}",
            out.stdout
        );
        assert!(
            out.stdout
                .contains(spec.method.unwrap_or("any read method")),
            "{path:?}"
        );
    }
}

#[test]
fn the_catalog_describes_every_command_from_the_parser() {
    let out = run(&["commands"], &[]);
    assert_eq!(out.code, 0, "{out:?}");
    let catalog = out.json();
    assert_eq!(catalog["read_only"], true);
    assert_eq!(catalog["version"], "0.0.0");
    assert_eq!(
        catalog["read_methods"]["action_prefixes"],
        serde_json::json!(["get", "is", "has", "can", "does"])
    );
    assert!(
        catalog["read_methods"]["denied"]
            .as_array()
            .unwrap()
            .contains(&Value::from("API.getBulkRequest"))
    );
    let commands = catalog["commands"].as_array().unwrap();
    assert_eq!(commands.len(), registry().len());
    let report = &commands[0];
    assert_eq!(report["command"], "report");
    assert_eq!(report["method"], Value::Null);
    let args = report["args"].as_array().unwrap();
    let arg = |long: &str| {
        args.iter()
            .find(|arg| arg["long"] == long)
            .unwrap_or_else(|| panic!("{long}"))
    };
    assert_eq!(arg("--id-site")["env"], "MATOMO_ID_SITE");
    assert_eq!(arg("--id-site")["required"], true);
    assert_eq!(arg("--param")["multiple"], true);
    assert_eq!(
        arg("--period")["possible_values"],
        serde_json::json!(["day", "week", "month", "year", "range"])
    );
    assert_eq!(
        arg("--format-metrics")["possible_values"],
        serde_json::json!(["0", "1", "bc"])
    );
    let method = args.iter().find(|arg| arg["id"] == "method").unwrap();
    assert_eq!(method["positional"], true);
    let global = |long: &str| {
        catalog["global_args"]
            .as_array()
            .unwrap()
            .iter()
            .find(|arg| arg["long"] == long)
            .unwrap_or_else(|| panic!("{long}"))
            .clone()
    };
    assert_eq!(global("--token-auth")["env"], "MATOMO_TOKEN_AUTH");
    assert_eq!(global("--url")["env"], "MATOMO_URL");
    assert_eq!(global("--timeout")["default"], "60");

    let lines = run(&["commands", "--format", "jsonl"], &[]);
    assert_eq!(lines.json_lines().len(), registry().len());
    assert_eq!(lines.json_lines()[2]["command"], "sites list");
}

/// `docs/commands.md`, from the catalog.
fn commands_md() -> String {
    let catalog = run(&["commands"], &[]).json();
    let mut md = String::from(
        "# Commands\n\n\
         Generated by `tests/catalog.rs` from the command registry. After changing a\n\
         command, run `UPDATE_DOCS=1 cargo test --test catalog docs_commands` and\n\
         review the diff. `matomo-cli commands` prints the same as JSON, with every\n\
         flag.\n\n\
         Every command reads: `report` and `call` take any method whose action\n\
         starts with `get`, `is`, `has`, `can` or `does`, except\n\
         `API.getBulkRequest` and `UsersManager.getTokenAuth` (decision 1).\n\n\
         | Command | Method | Summary |\n\
         |---|---|---|\n",
    );
    for command in catalog["commands"].as_array().unwrap() {
        let method = command["method"]
            .as_str()
            .map_or_else(|| "any read method".to_owned(), |m| format!("`{m}`"));
        writeln!(
            md,
            "| `{}` | {} | {} |",
            command["command"].as_str().unwrap(),
            method,
            command["summary"].as_str().unwrap()
        )
        .unwrap();
    }
    md.push_str("\n## Examples\n\n```bash\n");
    for command in catalog["commands"].as_array().unwrap() {
        writeln!(md, "{}", command["example"].as_str().unwrap()).unwrap();
    }
    md.push_str("```\n");
    md
}

#[test]
fn docs_commands_md_is_generated_from_the_catalog() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/docs/commands.md");
    let want = commands_md();
    if std::env::var_os("UPDATE_DOCS").is_some() {
        std::fs::write(path, &want).unwrap();
    }
    let have = std::fs::read_to_string(path).unwrap_or_default();
    assert!(
        have == want,
        "docs/commands.md is out of date: run `UPDATE_DOCS=1 cargo test --test catalog \
         docs_commands` and review the diff"
    );
}
