# matomo-cli
[![Release](https://img.shields.io/github/v/release/rwojsznis/matomo-rs-cli)](https://github.com/rwojsznis/matomo-rs-cli/releases/latest)
[![codecov](https://codecov.io/gh/rwojsznis/matomo-rs-cli/graph/badge.svg)](https://codecov.io/gh/rwojsznis/matomo-rs-cli)
[![CI](https://github.com/rwojsznis/matomo-rs-cli/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/rwojsznis/matomo-rs-cli/actions/workflows/ci.yml?query=branch%3Amain)

A command-line client for the [Matomo Reporting API](https://developer.matomo.org/api-reference/reporting-api),
built for LLM agents and for people who look into web analytics: visits,
pages, referrers, campaigns, goals, segments, single visits. It prints
Matomo's JSON unchanged.

> [!NOTE]
> **Unofficial.** This project is not affiliated with Matomo or InnoCraft.

**Read-only.** `matomo-cli` calls only the API methods that read: those
whose action starts with `get`, `is`, `has`, `can` or `does`.
`API.getBulkRequest`, which runs other methods, is refused. No command
changes anything in Matomo, so an agent can run any command without asking
first.

## Install

Each [release](https://github.com/rwojsznis/matomo-rs-cli/releases/latest)
has one archive per platform, and a `SHA256SUMS` file:

| Platform | Archive |
|---|---|
| macOS, Apple silicon | `matomo-cli-aarch64-apple-darwin.tar.gz` |
| macOS, Intel | `matomo-cli-x86_64-apple-darwin.tar.gz` |
| Linux x86_64, static (any distribution) | `matomo-cli-x86_64-unknown-linux-musl.tar.gz` |
| Linux x86_64, glibc | `matomo-cli-x86_64-unknown-linux-gnu.tar.gz` |

Download the archive for your platform, verify it, and put `matomo-cli` on
your `PATH`:

```bash
TARGET=aarch64-apple-darwin   # one of the targets in the table above
BASE=https://github.com/rwojsznis/matomo-rs-cli/releases/latest/download
curl -fLO "$BASE/matomo-cli-$TARGET.tar.gz"
curl -fLO "$BASE/SHA256SUMS"

# Linux: sha256sum --check --ignore-missing SHA256SUMS
shasum -a 256 --check --ignore-missing SHA256SUMS

tar -xzf "matomo-cli-$TARGET.tar.gz"
mkdir -p ~/.local/bin && mv matomo-cli ~/.local/bin/
matomo-cli --version
```

The macOS binaries are not signed. `curl` does not mark the download, so
macOS runs the binary. If you download it with a browser instead, remove the
quarantine flag first: `xattr -d com.apple.quarantine matomo-cli`.

Or build it from source (`matomo-cli --version` then shows `0.0.0`, because
release builds get their version from the Git tag):

```bash
cargo install --git https://github.com/rwojsznis/matomo-rs-cli --locked
```

## Setup

| Env var | Flag | What |
|---|---|---|
| `MATOMO_URL` | `--url` | The Matomo root: `https://example.matomo.cloud/`, or `https://example.com/matomo/` |
| `MATOMO_TOKEN_AUTH` | `--token-auth` | An auth token: Administration > Personal > Security > Auth tokens. View access to the sites is enough. |
| `MATOMO_ID_SITE` | `--id-site` | Optional: the default site |

The token goes in the POST body of each request, never in the URL, so tokens
created with "Only allow secure requests" work. It never appears in any
output: not in results, errors, `--verbose` or `--dry-run`, and `--help`
shows the variable names, not their values.

## Quick start

```bash
export MATOMO_URL=https://example.matomo.cloud/
export MATOMO_TOKEN_AUTH=...

matomo-cli matomo-version                 # checks the URL and the token
matomo-cli sites list                     # the IDs for --id-site
export MATOMO_ID_SITE=1

# Which reports exist? module.action is the METHOD for `report`.
matomo-cli reports list --hide-metrics-doc --format jsonl | jq -c '{module, action, name}'

# Visits, last 7 days, one entry per day.
matomo-cli report VisitsSummary.get --period day --date last7

# Top 10 pages this month, as one flat list.
matomo-cli report Actions.getPageUrls --period month --date today --flat --filter-limit 10

# Where did the visitors come from? Then drill into one channel.
matomo-cli report Referrers.getReferrerType --period month --date today
matomo-cli report Referrers.getReferrerType --period month --date today --id-subtable 2

# Segments. A report takes the definition of a stored segment (Matomo Cloud
# archives only those); `live visits` takes any definition.
matomo-cli segments list --format jsonl | jq -c '{name, definition}'
matomo-cli report VisitsSummary.get --period month --date yesterday --segment '<definition>'
matomo-cli segments metadata --format jsonl | jq -r .segment      # the names
matomo-cli live visits --segment 'browserCode==FF;countryCode==de' --filter-limit 5

# A goal's conversions.
matomo-cli goals list
matomo-cli report Goals.get --period month --date today --param idGoal=2

# Right now.
matomo-cli live counters --last-minutes 30
matomo-cli live visits --filter-limit 5 --do-not-fetch-actions

# Anything else that reads.
matomo-cli call API.getProcessedReport -p idSite=1 -p period=day -p date=yesterday \
  -p apiModule=UserCountry -p apiAction=getCountry
```

Every command has `--help`, which ends with the method it calls and an
example. [`docs/commands.md`](docs/commands.md) lists all commands.

## Output and exit codes

- **stdout** is Matomo's JSON, unchanged: the same keys in the same order.
  `--format json` (the default) prints it pretty; `--format jsonl` prints one
  compact value per line, and for a list, one line per item. Several sites or
  several periods give an object keyed by site ID or by date, as Matomo sends
  it.
- **stderr** gets one JSON line per error or warning:

  ```json
  {"error":{"kind":"api","message":"Matomo error: You can't access this resource ...","hint":"The token's user lacks this access. ...","status":401,"body":{...},"request":{"method":"SitesManager.getSiteFromId","url":"https://example.matomo.cloud/index.php?module=API&method=SitesManager.getSiteFromId&format=JSON&idSite=1"}}}
  ```

| Exit | Meaning | `error.kind` |
|---|---|---|
| 0 | Success, also when stdout closes early (`\| head`) | — |
| 1 | Matomo answered with an error | `api` |
| 2 | Usage or configuration error, or a method that does not read; nothing was sent | `config` (clap's own text for bad flags) |
| 3 | No usable answer: connection, TLS, timeout, or a body that is not JSON | `transport`, `timeout`, `decode` |
| 4 | No token, or Matomo refused it: a person must act | `auth` |

## For AI agents

- **Discover the commands:** `matomo-cli commands` prints a JSON catalog of
  every command: its method, example and flags (read from the parser itself,
  so it is always current). It needs no token and no network.
- **Discover the data:** `sites list` gives the site IDs, `reports list` the
  report methods and their metrics, `segments metadata` the segment names,
  `goals list` the goal IDs.
- **Read-only by construction:** running any command is safe. A method that
  does not read is refused before anything is sent (exit 2).
- **Check before you send:** `--dry-run` prints the exact request URL,
  without a token and without the network.
- **Segments:** many Matomos (Matomo Cloud included) report only on stored
  segments, so take the `definition` from `segments list`; the error hint
  says so when it matters. `live visits --segment` takes any definition.
- **Rows:** Matomo returns 100 rows by default; `--filter-limit -1` returns
  all of them, and `--flat` turns a tree (pages in folders) into one list.
- **Errors are JSON** on stderr, with a `hint` for the errors an agent can act
  on: a refused token, no access to a site, an unknown method, a missing
  parameter, a bad date or segment.
- **`--verbose`** logs each request, its status and its time on stderr, as
  JSON lines.

## License

MIT. See [LICENSE.txt](LICENSE.txt).
