# Design notes

Why `matomo-cli` looks the way it does. Source comments refer to the numbered
decisions here ("decision 5"), so keep the numbering stable.

[Matomo's Reporting API reference](https://developer.matomo.org/api-reference/reporting-api)
is the specification. Where this file and a live Matomo differ, the live
Matomo wins; the observations below come from Matomo 6.1.

---

## Decisions

### 1. Read-only by construction

Matomo has one endpoint, `index.php?module=API&method=Module.action`. The
HTTP method does not tell a read from a write (decision 6 sends every request
as a POST); the API method does. So the guarantee is on the method name, and
it is enforced in one place, `src/api.rs`:

- `ApiRequest` has no public constructor. The only way to get one is
  `Api::request`, which takes a `ReadMethod`.
- `ReadMethod::parse` accepts `Module.action` where the action starts with
  `get`, `is`, `has`, `can` or `does` at a camelCase boundary (`get`,
  `getVisits`, `isX`; not `getaway`). Matomo's own plugins name every write
  `add…`, `set…`, `update…`, `delete…`, `create…`, `invite…`, `run…`,
  `generate…` and so on. In Matomo's API listing, every name with a read
  prefix names a read. A few reads have
  other names (`userExists`, `testUrlMatchPages`,
  `searchCrashMessagesForMerge`); the rule refuses them, which costs little.
- Two read-named methods are refused anyway: `API.getBulkRequest` runs a list
  of other methods, writes included, and `UsersManager.getTokenAuth`
  returns a credential. The check ignores case, because PHP finds classes and
  methods whatever their case.
- Methods that call another method by name (`API.getProcessedReport`,
  `API.getRowEvolution`, `API.getMetadata`, `ImageGraph.get`) take it as
  `apiModule` and `apiAction`. `apiModule.apiAction` must pass the same
  rule, and one without the other is refused.
- Every parameter name must be plain: letters, digits and `_`, then any
  `[...]` keys. PHP rewrites other names: it drops leading spaces and turns
  `.`, ` ` and a stray `[` into `_`. Without this check, `--param " method=…"`
  would arrive as a second `method`, and PHP keeps the last one.
- `module`, `action`, `method`, `format`, `token_auth`, `force_api_session`,
  `callback` and `jsoncallback` are reserved: the CLI sets the routing and
  the format itself, and JSONP would break decision 3.
- A name may be given only once (PHP keeps the last); a name that ends in
  `[]` builds a list, so it may repeat (`compareDates[]`).
- Values are form-encoded into the query, so a value cannot add a parameter.

Two limits, said plainly: a third-party plugin could name a write `get…`,
and a report that Matomo has not archived yet is archived while you wait
(browser-triggered archiving writes Matomo's own archive tables). Neither
changes anything a person sees in Matomo.

### 2. A small hand-written client, no Matomo crate

There is no maintained Matomo client crate, and the API is one endpoint. We
send it with `ureq` (rustls, so musl builds stay static) and keep every answer
as `serde_json::Value`. Typed responses would drop the fields we did not
model, and Matomo's shapes depend on the method, the period, the date and
the plugins.

### 3. The output is Matomo's JSON, unchanged

On success, stdout is the response body. `serde_json`'s `preserve_order`
feature keeps Matomo's key order. There is no envelope, and no keys are
renamed or removed: agents know Matomo's shapes from its docs. That includes
the shapes that surprise people:

- several sites (`--id-site 2,4` or `all`): an object keyed by site ID;
- `--date lastN` or a range with `--period` other than `range`: an object
  keyed by date;
- a method that returns nothing: `{"result":"success","message":"ok"}`.

### 4. Two output formats, no TTY tricks

`--format json` (default) prints pretty JSON with a 2-space indent and a
trailing newline. `--format jsonl` prints one compact value per line: one per
item when the answer is a JSON array (the rows of a report, the sites, the
visits), else the whole answer on one line. `commands --format jsonl` prints
one command per line. There are no colors, no tables, no spinners and no
prompts.

### 5. Errors and exit codes

| Exit | Meaning | `error.kind` |
|---|---|---|
| 0 | Success. Also when stdout closed early (broken pipe). | — |
| 1 | Matomo answered with an error | `api` |
| 2 | Usage or configuration error: clap usage errors, no `--url`, a method that does not read, a bad parameter name. Nothing was sent. | `config` (clap usage errors keep clap's own text) |
| 3 | Transport failure: connect, TLS, timeout, or a 2xx body that is not JSON | `transport`, `timeout`, `decode` |
| 4 | No token, or Matomo refused it. A person must act. | `auth` |

An error prints exactly one JSON line on stderr and nothing on stdout:

```json
{"error":{"kind":"api","message":"Matomo error: Please specify a value for 'period'.","hint":"…","status":400,"body":{"result":"error","message":"…"},"request":{"method":"VisitsSummary.get","url":"https://example.matomo.cloud/index.php?module=API&method=VisitsSummary.get&format=JSON&idSite=1"}}}
```

- Matomo reports an error as `{"result":"error","message":"…"}`. Matomo 6
  sends most errors with a 4xx status, but a bad `period`, `date` or
  `segment` still comes back as 200, and so does every error of older
  versions. So a 2xx with that body is an error too.
- Matomo has no error codes. The kind and the `hint` come from the message:
  `Unable to authenticate…` is `auth`, and so is a 401 without Matomo's
  JSON (a proxy). `You can't access this resource…` is `api` (also a 401):
  the agent can pick another site. The hint table is in `src/error.rs`.
- `status` and `body` are present when Matomo answered. `body` is the parsed
  JSON, or the text cut to 4 KiB.
- `request` (`{"method","url"}`) is present whenever a request was built.
- Warnings that do not fail the run (a retry) are one JSON line on stderr:
  `{"warning":{"kind":"retry","message":"…"}}`.

### 6. The token

- `--token-auth <TOKEN>` / `MATOMO_TOKEN_AUTH`, with `hide_env_values`, so
  `--help` never prints it.
- It travels in the POST body only, and the body holds nothing else. Every
  other parameter is in the URL query, so `--dry-run`, `--verbose` and
  errors show the whole request without the token. Matomo accepts a token
  created with "Only allow secure requests" only in the POST body or an
  `Authorization` header, never in the URL; the POST body works on every
  Matomo version.
- `Token` has a `Debug` that hides it and no `Display`; `Cli` and `Global`
  derive no `Debug`.
- `--url` must not hold a user or a password (they would show in the
  output), and its error messages do not repeat the value.
- A missing or empty token is an `auth` error, raised only when a request is
  about to be sent: `--dry-run` and `commands` need none.
- A test runs every error path with a sentinel token and asserts that it is
  not in the output.

### 7. Global flags

All of these use `global = true`, so they work before or after the
subcommand.

| Flag | Env | Default | What |
|---|---|---|---|
| `--url` | `MATOMO_URL` | — | The Matomo root; `index.php` is added unless the path already ends in `.php`. http or https. |
| `--token-auth` | `MATOMO_TOKEN_AUTH` | — | decision 6 |
| `--timeout <SECONDS>` | — | `60` | Per request. Matomo can archive a report while you wait. |
| `--retries <N>` | — | `2` | decision 11 |
| `--format <json\|jsonl>` | — | `json` | decision 4 |
| `--dry-run` | — | off | Prints `{"method","url"}` on stdout and exits 0. No network, no token. |
| `-v`, `--verbose` | — | off | `{"request":{"method","url"}}` before and `{"response":{"status","ms"}}` after each attempt, on stderr. |

### 8. Command tree and naming

The shape is `matomo-cli <group> <verb> [ID] [--flags]`, plus three
top-level leaves: `report`, `call` and `matomo-version`. One leaf calls one
method.

- **Flag names follow a mechanical rule:** split the API parameter name into
  words, then join them with hyphens in lowercase: `filter_limit` →
  `--filter-limit`, `idSubtable` → `--id-subtable`, `showColumns` →
  `--show-columns`, `doNotFetchActions` → `--do-not-fetch-actions`. Each
  flag's help names the parameter it sends.
- **The one exception is the site:** always `--id-site`
  (`MATOMO_ID_SITE`), whether the method calls it `idSite` or `idSites`.
- **Enums** are clap `ValueEnum`s whose names are the exact API spelling
  (`day`, `range`, `desc`, `bc`).
- **Booleans** that Matomo takes as `1` (`flat`, `expanded`,
  `hideMetricsDoc`) are bare flags that send `1`.
- **Dates are not checked here.** Matomo accepts `YYYY-MM-DD`, `today`,
  `yesterday`, `lastN`, `previousN`, ranges, and any PHP `strtotime` keyword
  (`lastWeek`, `last-week`). A local check would refuse values Matomo
  accepts, and Matomo's own error is clear (with a hint, decision 5).
  `--date` takes values that start with `-` (`-1 day`).
- **Segments are not checked here** either. A Matomo with browser archiving
  of segments off (Matomo Cloud) reports only on stored segments, and says
  so in an error that gets a hint (decision 5); `Live` methods take any
  definition.
- **Parameter order** is the method's PHP signature, then the standard report
  filters, then `--param` in the order given. The API does not care, but the
  tests and `--dry-run` pin it.
- **`--param NAME=VALUE`** (`report` and `call`) covers every parameter no
  flag covers.

### 9. Commands

| Command | Method |
|---|---|
| `report <METHOD>` | any read method, with `idSite`, `period`, `date`, `segment` and the standard report filters |
| `reports list` | `API.getReportMetadata` |
| `sites list` / `get` / `urls` / `search` | `SitesManager.getSitesWithAtLeastViewAccess` / `getSiteFromId` / `getSiteUrlsFromId` / `getPatternMatchSites` |
| `live visits` / `counters` / `profile` | `Live.getLastVisitsDetails` / `getCounters` / `getVisitorProfile` |
| `goals list` / `get` | `Goals.getGoals` / `getGoal` |
| `segments list` / `metadata` / `values` | `SegmentEditor.getAll` / `API.getSegmentsMetadata` / `API.getSuggestedValuesForSegment` |
| `annotations list` | `Annotations.getAll` |
| `call <METHOD>` | any read method, `--param` only |
| `matomo-version` | `API.getMatomoVersion` |
| `commands` | — (no network; decision 10) |

The typed commands are the ones an agent needs to find its way (which sites,
which reports, which segments, which goals) and the ones whose parameters are
not the report parameters (`live`). Every report goes through `report`, and
everything else through `call`. Matomo has hundreds of methods, and the
plugins differ per instance, so one leaf per method would never be complete.

### 10. Agents can discover every command

`matomo-cli commands` prints the catalog as JSON, with no network and no
token: `version`, `read_only`, `read_methods` (the prefixes and the denied
methods), `global_args`, and per command `command`, `summary`, `method`
(`null` for `report` and `call`), `example` and `args`. `args` comes from
**clap's own `Command` introspection**, so it cannot drift from the parser.
Each leaf's `--help` ends with `Method:` and `Example:`, generated from the
same spec. `docs/commands.md` is generated from the catalog by a test.

Each group has one module, `src/cli/commands/<group>.rs`. Each leaf in it
has a clap `Args` struct, a `static` `CommandSpec`, and a `Leaf` impl with a
pure `request()`. The dispatcher in `src/cli/mod.rs` does the rest once:
`--dry-run`, the token, sending, printing.

### 11. Retries

429, 502, 503 and 504 are retried `--retries` times (default 2), after
`Retry-After` (at most 60 s) or a backoff that starts at 0.5 s and doubles.
Each retry prints a `retry` warning. A 500 is not retried: from Matomo it is
mostly a PHP error, and the same request fails the same way. Every request
reads (decision 1), so a retry is always safe.

### 12. Tests

- **Unit tests** go next to the code: the read rule, parameter checks, URL
  building, errors and hints.
- **Integration tests** go in `tests/`. They run the real binary
  (`env!("CARGO_BIN_EXE_matomo-cli")`) against an `httptest` mock through
  `--url`. Each command gets at least one test that asserts the POST to
  `/index.php`, the exact query, a body that is the sentinel token and
  nothing else, and that stdout equals the mock body (`assert_call`).
- **Environment:** remove every `MATOMO_*` and proxy variable from the child
  process (`env_remove`). **Never use `env_clear()`.** It removes
  `LLVM_PROFILE_FILE`, and then cargo-llvm-cov loses the coverage of the
  spawned binary.
- **`--dry-run`** is the cheap way to test URL building through clap.
- **`tests/call.rs`** tries every known way around the read rule and asserts
  that nothing is sent.
- **Live tests** (`tests/live.rs`): every test is `#[ignore]`. They read
  `MATOMO_URL`, `MATOMO_TOKEN_AUTH` and `MATOMO_LIVE_ID_SITE` and never run
  in CI. They are safe because of decision 1.

### 13. Tooling parity with the sibling CLIs

`postmark-rs-cli` and `search-console-rs-cli` set the pattern, and this crate
copies it: the `rust-toolchain.toml` pin and `rust-version`, the lint tables,
the panic-family lints in `lib.rs`/`main.rs` with the `clippy.toml` test
exemptions, the CI jobs (fmt, clippy `-D warnings`, doc `-D warnings`,
machete, audit, actionlint, a Linux + macOS test matrix, coverage to
Codecov), Renovate with digest pinning and automerge, and the tag-triggered
release workflow for four targets.

### 14. No paging loop

Matomo returns 100 rows by default; `--filter-limit -1` returns them all in
one answer, and `--filter-limit`/`--filter-offset` page by hand. So there is
no `--all` loop: it would only split one answer into many requests.

### 15. mise manages the toolchain and every dev tool

One pin per tool, read the same way locally and in CI. Rust is pinned in
`rust-toolchain.toml` only (mise reads it through
`idiomatic_version_file_enable_tools`); the dev tools are pinned in
`mise.toml` `[tools]` with backends that download prebuilt binaries. The mise
tasks are the single list of check commands; `AGENTS.md` and CI call them.
