//! The command line: the global flags, the command tree, and the one
//! dispatcher every leaf goes through (decision 10).

pub(crate) mod args;
pub mod catalog;
pub(crate) mod commands;
pub mod exit;
pub mod out;
pub mod spec;

use crate::api::{Api, parse_url};
use crate::cli::commands::Leaf;
use crate::cli::commands::annotations::AnnotationsCommand;
use crate::cli::commands::call::Call;
use crate::cli::commands::goals::GoalsCommand;
use crate::cli::commands::live::LiveCommand;
use crate::cli::commands::report::Report;
use crate::cli::commands::reports::ReportsCommand;
use crate::cli::commands::segments::SegmentsCommand;
use crate::cli::commands::sites::SitesCommand;
use crate::cli::commands::version::MatomoVersion;
use crate::cli::exit::ExitStatus;
use crate::error::Error;
use crate::http::{Http, Token};
use crate::output::{self, Format};
use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand};
use std::time::Duration;

const VERSION: &str = match option_env!("MATOMO_CLI_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

const AFTER_HELP: &str = "\
Read-only: matomo-cli calls only the Matomo API methods that read, the ones
whose action starts with get, is, has, can or does (API.getBulkRequest is
refused). No command changes anything in Matomo, so an agent can run any of
them without asking first.

Environment:
  MATOMO_URL         the Matomo root, like https://example.matomo.cloud/ (--url)
  MATOMO_TOKEN_AUTH  an auth token (--token-auth); sent in the POST body only
  MATOMO_ID_SITE     the site for --id-site

Exit codes:
  0  success, also when stdout closes early
  1  Matomo answered with an error (error kind \"api\")
  2  usage or configuration error; nothing was sent (\"config\")
  3  no usable answer: connection, TLS, timeout, or a body that is not JSON
     (\"transport\", \"timeout\", \"decode\")
  4  no token, or Matomo refused it (\"auth\"): a person must act

Errors and warnings are one JSON line each on stderr. Dates are in each
site's time zone.

Run `matomo-cli commands` for a JSON catalog of every command.";

// No `Debug`: `Global` holds the token, and a derived `Debug` would print it
// (decision 6).
#[derive(Parser)]
#[command(
    name = "matomo-cli",
    about = "Unofficial, read-only Matomo Reporting API client for LLM agents.",
    after_help = AFTER_HELP,
    version = VERSION
)]
struct Cli {
    #[command(flatten)]
    global: Global,
    #[command(subcommand)]
    command: Command,
}

/// The flags of decision 7. `global = true`, so they work before or after
/// the subcommand.
#[derive(Args)]
#[command(next_help_heading = "Global options")]
struct Global {
    /// The Matomo root: `https://example.matomo.cloud/`, or
    /// `https://example.com/matomo/` for an install in a folder. Must be http
    /// or https.
    // `hide_env_values` keeps the help the same on every machine.
    #[arg(
        long,
        env = "MATOMO_URL",
        hide_env_values = true,
        global = true,
        value_name = "URL"
    )]
    url: Option<String>,

    /// An auth token (Administration > Personal > Security > Auth tokens).
    /// View access to the sites is enough.
    #[arg(
        long,
        env = "MATOMO_TOKEN_AUTH",
        hide_env_values = true,
        global = true,
        value_name = "TOKEN"
    )]
    token_auth: Option<String>,

    /// Seconds to wait for each response. Matomo can build a report it has
    /// not archived yet while you wait.
    #[arg(
        long,
        default_value_t = 60,
        value_parser = clap::value_parser!(u64).range(1..=3600),
        global = true,
        value_name = "SECONDS"
    )]
    timeout: u64,

    /// Retries of a request that got 429, 502, 503 or 504, with backoff.
    #[arg(
        long,
        default_value_t = 2,
        value_parser = clap::value_parser!(u32).range(0..=10),
        global = true,
        value_name = "N"
    )]
    retries: u32,

    /// The stdout layout.
    #[arg(long, value_enum, default_value_t = Format::Json, global = true)]
    format: Format,

    /// Print the request instead of sending it. Needs no token.
    #[arg(long, global = true)]
    dry_run: bool,

    /// Log each request and its outcome on stderr, as JSON lines.
    #[arg(short, long, global = true)]
    verbose: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Fetch one report: any read method, with idSite, period, date and the
    /// report filters (limit, sort, flat, columns...).
    Report(Box<Report>),
    /// The catalog of reports: their methods, dimensions and metrics.
    #[command(subcommand)]
    Reports(ReportsCommand),
    /// The sites the token can view.
    #[command(subcommand)]
    Sites(SitesCommand),
    /// Single visits, real-time counters, visitor profiles.
    #[command(subcommand)]
    Live(LiveCommand),
    /// The goals of a site.
    #[command(subcommand)]
    Goals(GoalsCommand),
    /// Stored segments, and what a segment can filter on.
    #[command(subcommand)]
    Segments(SegmentsCommand),
    /// Notes on the evolution graph: launches, outages, campaigns.
    #[command(subcommand)]
    Annotations(AnnotationsCommand),
    /// Call any read method with your own parameters.
    Call(Call),
    /// The Matomo version; a cheap check of the URL and the token.
    MatomoVersion(MatomoVersion),
    /// Describe every command as JSON: methods and flags. Needs no network
    /// and no token.
    Commands,
}

impl Command {
    /// The leaf, or `None` for `commands`.
    fn leaf(&self) -> Option<&dyn Leaf> {
        match self {
            Command::Report(leaf) => Some(leaf.as_ref()),
            Command::Reports(command) => Some(command.leaf()),
            Command::Sites(command) => Some(command.leaf()),
            Command::Live(command) => Some(command.leaf()),
            Command::Goals(command) => Some(command.leaf()),
            Command::Segments(command) => Some(command.leaf()),
            Command::Annotations(command) => Some(command.leaf()),
            Command::Call(leaf) => Some(leaf),
            Command::MatomoVersion(leaf) => Some(leaf),
            Command::Commands => None,
        }
    }
}

/// The clap command, with each leaf's `--help` footer generated from its spec
/// (decision 10), so the help cannot drift from the code.
#[must_use]
pub fn command() -> clap::Command {
    let mut cmd = Cli::command();
    for (path, spec) in catalog::registry() {
        with_leaf_help(&mut cmd, path, catalog::leaf_help(spec));
    }
    cmd
}

fn with_leaf_help(cmd: &mut clap::Command, path: &[&str], help: String) {
    match path.split_first() {
        None => *cmd = std::mem::take(cmd).after_help(help),
        Some((name, rest)) => {
            if let Some(sub) = cmd.find_subcommand_mut(name) {
                with_leaf_help(sub, rest, help);
            }
        }
    }
}

/// Parses the command line and runs the one command it names.
///
/// clap exits by itself on `--help`, `--version` and a usage error.
///
/// # Errors
///
/// Any error of decision 5. `main` prints it and exits with its code.
pub fn run() -> Result<ExitStatus, Error> {
    let matches = command().get_matches();
    let cli = Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
    let global = cli.global;
    let Some(leaf) = cli.command.leaf() else {
        let catalog = catalog::catalog(VERSION);
        match global.format {
            Format::Json => output::print_response(&catalog, Format::Json),
            Format::Jsonl => output::print_response(&catalog["commands"], Format::Jsonl),
        }
        return Ok(ExitStatus::Success);
    };
    let request = leaf.request(&global.api()?)?;
    if global.dry_run {
        output::print_response(&request.to_json(), global.format);
        return Ok(ExitStatus::Success);
    }
    let token = global.token().map_err(|e| e.at(&request))?;
    let http = Http::new(
        Duration::from_secs(global.timeout),
        global.retries,
        global.verbose,
        &format!("matomo-cli/{VERSION}"),
    );
    let value = http.send(&request, &token)?;
    output::print_response(&value, global.format);
    Ok(ExitStatus::Success)
}

impl Global {
    fn api(&self) -> Result<Api, Error> {
        let url = self.url.as_deref().ok_or_else(|| {
            Error::config(
                "no Matomo URL: set MATOMO_URL, or pass --url (the Matomo root, like \
                 https://example.matomo.cloud/)",
            )
        })?;
        Ok(Api::new(parse_url(url)?))
    }

    fn token(&self) -> Result<Token, Error> {
        match &self.token_auth {
            Some(token) if !token.is_empty() => Ok(Token::new(token.clone())),
            _ => Err(Error::auth(
                "no token: set MATOMO_TOKEN_AUTH, or pass --token-auth",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_help_footer_for_an_unknown_path_changes_nothing() {
        let mut cmd = Cli::command();
        with_leaf_help(&mut cmd, &["sites", "nope"], "footer".into());
        let sites = cmd.find_subcommand("sites").unwrap();
        assert!(sites.get_after_help().is_none());
        assert!(
            sites
                .get_subcommands()
                .all(|sub| sub.get_after_help().is_none())
        );
    }
}
