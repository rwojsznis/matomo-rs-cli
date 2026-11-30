//! The one list of leaf commands, and everything generated from it: each
//! leaf's `--help` footer and the `commands` catalog (decision 10). `args` in
//! the catalog come from clap's own `Command`, so they cannot drift from the
//! parser.

use crate::api::{DENIED, READ_PREFIXES};
use crate::cli::commands::{
    annotations, call, goals, live, report, reports, segments, sites, version,
};
use crate::cli::spec::CommandSpec;
use clap::Arg;
use serde_json::{Value, json};

type Entry = (&'static [&'static str], &'static CommandSpec);

static REGISTRY: &[Entry] = &[
    (&["report"], &report::SPEC),
    (&["reports", "list"], &reports::LIST),
    (&["sites", "list"], &sites::LIST),
    (&["sites", "get"], &sites::GET),
    (&["sites", "urls"], &sites::URLS),
    (&["sites", "search"], &sites::SEARCH),
    (&["live", "visits"], &live::VISITS),
    (&["live", "counters"], &live::COUNTERS),
    (&["live", "profile"], &live::PROFILE),
    (&["goals", "list"], &goals::LIST),
    (&["goals", "get"], &goals::GET),
    (&["segments", "list"], &segments::LIST),
    (&["segments", "metadata"], &segments::METADATA),
    (&["segments", "values"], &segments::VALUES),
    (&["annotations", "list"], &annotations::LIST),
    (&["call"], &call::SPEC),
    (&["matomo-version"], &version::SPEC),
];

/// What `report` and `call` accept as their METHOD.
const ANY_READ_METHOD: &str = "METHOD: any read method (get*, is*, has*, can*, does*)";

/// Every leaf command: its path in the command tree, and its spec.
#[must_use]
pub fn registry() -> &'static [Entry] {
    REGISTRY
}

/// The footer of a leaf's `--help`, from its spec.
pub(crate) fn leaf_help(spec: &CommandSpec) -> String {
    format!(
        "{:<10}{}\n{:<10}{}",
        "Method:",
        spec.method.unwrap_or(ANY_READ_METHOD),
        "Example:",
        spec.example
    )
}

/// The `commands` output: `{"version", "read_only", "read_methods",
/// "global_args", "commands"}`.
pub(crate) fn catalog(version: &str) -> Value {
    let mut cmd = crate::cli::command();
    // Building propagates the global flags and settles each arg's value
    // parser, which `possible_values` reads.
    cmd.build();
    let global: Vec<Value> = cmd
        .get_arguments()
        .filter(|arg| arg.is_global_set())
        .map(arg_json)
        .collect();
    let commands: Vec<Value> = REGISTRY
        .iter()
        .map(|(path, spec)| {
            let leaf = path
                .iter()
                .try_fold(&cmd, |cmd, name| cmd.find_subcommand(name));
            let args: Vec<Value> = leaf
                .into_iter()
                .flat_map(clap::Command::get_arguments)
                .filter(|arg| !arg.is_global_set() && !is_builtin(arg))
                .map(arg_json)
                .collect();
            json!({
                "command": path.join(" "),
                "summary": spec.summary,
                "method": spec.method,
                "example": spec.example,
                "args": args,
            })
        })
        .collect();
    let denied: Vec<&str> = DENIED.iter().map(|(name, _)| *name).collect();
    json!({
        "version": version,
        "read_only": true,
        "read_methods": {
            "action_prefixes": READ_PREFIXES,
            "denied": denied,
        },
        "global_args": global,
        "commands": commands,
    })
}

/// `--help` and `--version`: clap adds them to every command.
fn is_builtin(arg: &Arg) -> bool {
    matches!(arg.get_id().as_str(), "help" | "version")
}

fn arg_json(arg: &Arg) -> Value {
    let help = arg.get_long_help().or_else(|| arg.get_help());
    let possible: Vec<String> = arg
        .get_possible_values()
        .iter()
        .filter(|value| !value.is_hide_set())
        .map(|value| value.get_name().to_owned())
        .collect();
    json!({
        "id": arg.get_id().as_str(),
        "long": arg.get_long().map(|long| format!("--{long}")),
        "positional": arg.is_positional(),
        "required": arg.is_required_set(),
        "takes_value": arg.get_action().takes_values(),
        "multiple": matches!(arg.get_action(), clap::ArgAction::Append),
        "help": help.map(ToString::to_string),
        "possible_values": possible,
        "default": arg.get_default_values().first().map(|v| v.to_string_lossy()),
        "env": arg.get_env().map(|env| env.to_string_lossy()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_help_footer_names_the_method_and_the_example() {
        assert_eq!(
            leaf_help(&sites::GET),
            "Method:   SitesManager.getSiteFromId\nExample:  matomo-cli sites get 1"
        );
        assert_eq!(
            leaf_help(&call::SPEC),
            format!(
                "Method:   METHOD: any read method (get*, is*, has*, can*, does*)\n\
                 Example:  {}",
                call::SPEC.example
            )
        );
    }
}
