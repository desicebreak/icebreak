# Contributing

Bug fixes and features are both welcome. Before a large change, say what you're
building in an issue or on the
[Icebreak Discord server](https://yapfast.com/discord-invite). A small fix can go
straight to a pull request.

Follow the [Code of Conduct](CODE_OF_CONDUCT.md) when taking part in the
project. Use the [Security Policy](SECURITY.md) to report a vulnerability
privately.

## Before you start

- Search [open and draft PRs](https://github.com/desicebreak/icebreak/pulls) by issue,
  feature, or symptom. Coordinate with the author if an existing PR overlaps.
- Run `git fetch` and branch from `origin/main`. Use a descriptive name such
  as `fix/cpu-emoji-rendering`.

## Scope and review

- One feature or fix per PR. Remove unrelated formatting, renames, and refactors.
- For large features, split out preparation, then ship independently testable
  vertical slices. Target `main` and link prerequisite PRs in merge order.
- Put necessary mechanical changes in separate commits. Tell reviewers which
  commits or files they can skim.
- Change `Cargo.lock` or CI only when required. Explain why in the PR.
- Use [Conventional Commits](https://www.conventionalcommits.org/) for commit
  subjects and PR titles, in the present tense, saying what changes for the
  user: `feat(discord): join and leave threads from their menu`. The body says
  what it does and why.

## Build and test

### Lint and formatting

Install [prek](https://prek.j178.dev/installation/) 0.5.11 or newer,
then run the hooks from the repository root:

```sh
prek run --all-files
```

Formatters apply changes; inspect them and rerun until all hooks pass.
Repository-wide formatting is being introduced separately, so this command may
report existing violations and modify files outside your change. For focused
checks, use `prek run --files path/to/file.py`. The CI formatting job is temporarily
disabled until the dependency-update and formatting-baseline PRs are merged.

For automatic checks of staged files, run
`prek install`. If you previously installed hooks with pre-commit, replace them
with `prek install -f`. The hook in `.githooks`, enabled with
`git config core.hooksPath .githooks`, does not need prek: it only checks Rust
formatting, inside the Nix shell.

Tools are pinned in `prek.toml`; prek installs their isolated environments on
the first run for Ruff and clang-format. Other text and syntax checks are built
into prek. No project Python environment or Node.js installation is needed.

See [Code style](docs/code-style.md) for formatting rules, exclusions and commands.
The configuration files linked there define the rules.

### Build checks

[Development](docs/development.md) covers running the app, and
[Architecture](docs/architecture.md) lists the workspace's crates by layer,
says [where new code goes](docs/architecture.md#where-new-code-goes) and shows
how a UI change flows from the window to the application.

On Linux, `nix develop path:./nix` gives you the pinned toolchain and
libraries; run the Cargo commands below inside that shell. Nix is optional:
without it, [Without Nix](README.md#without-nix) lists what Linux needs. On
Windows, use Cargo directly in PowerShell with the native prerequisites in
[Building](docs/building.md#windows); Nix is not required.
Build with the `fast` profile, and format before you check:

```sh
cargo build --locked --profile fast
cargo fmt --all
```

On Linux, run this once before you ask for a review:

```sh
scripts/check --fast
```

`scripts/check` runs formatting, doc links, the crate graph, Clippy, the tests
and a smoke run of the default build. It enters the dev shell when Nix is installed, and uses your
own tools otherwise. Its steps run one after another, as two compiles at once
can run a machine out of memory. Add `--matrix` when you change code that
Matrix shares.

While you work, build and test the crate you changed, not the workspace:
`cargo test --locked --profile fast -p icebreak-app-admin`, or with a name
filter, `-p icebreak-core history`. A crate that doesn't default to the
`discord` or `plugins` feature needs it named, as `--features discord`; see
[Building and testing one crate](docs/building.md#building-and-testing-one-crate)
for the features.

`scripts/crate-graph` prints the workspace's crates by depth, and
`scripts/crate-graph --check`, which `scripts/check` runs, fails when a
dependency edge breaks the layers: a data crate depending on an app, core or
window crate, a service depending on an app, core or window crate, an
`icebreak-app-*` crate depending on core or the window, a window crate
depending on `icebreak-core` where [the window's edges](docs/client/structure.md#what-the-window-takes-from-core)
don't allow it, or anything but the root and `icebreak-mobile` depending on
`icebreak-rune`. It reads `cargo metadata --no-deps --offline`, so it needs no
build. Fix a failure by moving the type below the crate that needs it; a new
crate under `crates/` is given its kind in the script, and an edge the layers
should allow changes the script's allowlists and
[the architecture doc](docs/architecture.md#the-crates) together.

`scripts/test-fake-discord` runs the Discord service tests against
`testing/fake_discord.ts`, and needs Bun, Python and curl. Run it when you change
`crates/icebreak-discord*` or the fake; while you work, name the
area you changed, as `scripts/test-fake-discord forum`.

On Windows, run the checks directly through Cargo. Say which additional
checks you skipped in the pull request, so someone else can run them:

```sh
cargo fmt --all -- --check
cargo clippy --locked --profile fast --all-targets --workspace -- -D warnings
cargo test --locked --profile fast --workspace
cargo build --locked --profile fast --workspace
cargo run --locked --profile fast -- --smoke-test
```

Run the packaging font notices test with `python -B testing/test_font_notices.py`.

For a Discord feature, follow
[Adding a Discord feature](docs/discord/adding-a-feature.md), which goes through
it layer by layer. Look up the endpoint, payload or gateway event on
https://docs.discord.food, and give the fake the same shape.

The window (`crates/icebreak-rune`, over `crates/icebreak-rune-kit` and a
`crates/icebreak-rune-<group>` crate for each group of areas) is laid out in
[How the client is built](docs/client/structure.md): a state, a view that
only reads it, and a module per area with its own state and events. A
new screen or dialog follows
[Adding a screen](docs/client/structure.md#adding-a-screen), and each area's
behaviour is written down in its doc under [docs/client](docs/client/README.md).

To see a Discord change, run your build against the fake, with the fake in one
terminal and Icebreak in another:

```sh
bun testing/fake_discord.ts --port 18400
ICEBREAK_DISCORD_TEST_SERVER=http://127.0.0.1:18400 cargo run --locked --profile fast -- --data-dir .local/fake-discord
```

`ICEBREAK_DISCORD_TEST_SERVER` makes Icebreak use a test token kept in memory and
leave the system's credential store alone. Keep it on every run: without it,
Icebreak signs in to any Discord account linked on your machine. `--data-dir`
keeps the run's settings and cache apart from your own, and lets it run beside a
Icebreak you already have open. Add `ICEBREAK_DISCORD_TEST_UNLINKED=1` to go through
linking an account against the fake. The comment at the top of
`testing/fake_discord.ts` lists its options, such as `--servers 3` and `--dms 50`.

In PowerShell, set the fake server before the Cargo command:

```powershell
$env:ICEBREAK_DISCORD_TEST_SERVER = 'http://127.0.0.1:18400'
cargo run --locked --profile fast -- --data-dir .local/fake-discord
```

On Linux, `scripts/ui-session` does the same on a private display, and adds
screenshots and scripted input; run it with `--help`.

A coding agent is fine. `AGENTS.md` gives it these commands and rules for
native Cargo on Windows and Nix on Linux. Read what it wrote and run the result
before you open the pull request.

## Dependency changes

Before adding a dependency, check whether a crate already used in the workspace
can do the job. Choose the latest version compatible with the pinned Rust
toolchain, supported platforms, and related dependencies. In the PR, name the
new crate and version, explain why it is needed, and say why the existing
workspace dependencies do not suffice.

Whenever you add, remove, or update a dependency, run both checks from the
repository root and report their results, including any findings and how you
addressed them:

```sh
cargo audit --deny warnings
cargo machete
```

Neither tool comes with the Nix dev shell; install both with
`cargo install --locked cargo-audit cargo-machete`. `cargo audit` skips the
advisories listed in `.cargo/audit.toml`, as CI's does; an advisory that stays
needs an entry there with the reason. Run Cargo commands inside the Nix dev
shell on Linux and natively on Windows.

### Moving Rune

Every Rune crate comes from one commit, the `rev` in the manifests. Three of
them are copies in `vendor/` with Icebreak's changes on top, each described in
its `README.icebreak.md`. To move to another commit:

1. Clone Rune at that commit and run `scripts/vendor-rune CHECKOUT`. It copies
   the three crates, applies their patches and writes the commit everywhere the
   old one is named.
2. If a patch no longer applies, or Rune's `video.wgsl` changed, make a second
   checkout: apply the patches there with `git apply --3way`, drop what Rune now
   does itself, run Rune's tests of the crate, rebuild the shader archive as
   `vendor/rune-media-surface/README.icebreak.md` says, commit, and run
   `scripts/vendor-rune CHECKOUT --patches BASE`. Then do step 1.
3. Put the new commit's hash for `rune-core` in `nix/package.nix`:
   `nix flake prefetch github:anomalyco/rune/COMMIT` prints it.
4. Run `cargo update`, and the checks above.

## Memory and CPU

Responsiveness is the product goal, and it comes before memory. Where the two
conflict, choose what makes a person wait less; a saving that adds waiting isn't
an improvement. Where it costs no responsiveness, keep memory low too. Share data
held in two places (`Arc`, a borrow), make work that runs on every event or frame
touch only what changed, and stream data to a file or socket as it's made.

A change that adds a cache, keeps more data in memory or bundles files gives its
cost in the pull request: the heap measured as
[Measurements](docs/measurements/README.md) describes, and the size of the files
it adds. A commit that saves memory gives the numbers it measured.

Every optimization PR must include before and after measurements. Name the
baseline and changed revisions, the tests or workloads and their inputs, and
the commands or steps to reproduce them. Report the metric, units, and results
under the same conditions, including the relevant hardware, OS, build profile,
and number of runs. Use the `measure` profile for profiling and benchmarks.

A cosmetic that downloads or animates pictures needs a switch in settings. With
the switch off, it downloads and decodes nothing. Where a feature trades CPU for
quality, default to the cheaper setting and put the heavier one behind a switch.

## Pull requests

[CI](.github/workflows/ci.yml) checks documentation links and plugin fixture
hashes on every pull request and push to `main`. Changes confined to docs,
Markdown or the listed media types skip the build when the base commit is
available. Starting CI manually runs all jobs.

Every job runs on the project's self-hosted Linux runners, in the Nix dev shell
and with the toolchain in `rust-toolchain.toml`, and none uses an action: the
repository's Actions policy allows only its own. A pull request from a fork
waits for a maintainer's approval before it runs. Each job is a fresh VM with
4 vCPUs, 10 GiB and no cache, and two run at once, so a cold build is slow and
the small checks share one job. See
[Nightly releases](docs/packaging.md#nightly-releases) for the pools.

- The Clippy job checks the workspace, then lints and links the tests for
  `icebreak-core` with only the `plugins` feature and its dependencies.
- The tests job checks packaging font notices, runs the workspace with
  `cargo nextest` and runs `scripts/test-fake-discord`. It then builds the
  default workspace binaries and runs `icebreak --smoke-test`.

The lint job runs the documentation, translation and fixture checks, then prek
(including rustfmt), `cargo audit --deny warnings` with the exceptions in
`.cargo/audit.toml`, and `cargo machete`; the Clippy and tests jobs wait for
its first three checks. Use
**Actions → Matrix and plugin DNS → Run workflow** for the extended checks.
That workflow needs network access for the live DNS test.

- Describe the problem and the resulting behavior. Link each GitHub issue the
  PR addresses. Use `Fixes #123` when merging completes the issue, or
  `Refs #123` when the PR covers part of it. For work tracked on the Icebreak
  Discord server, link the issue thread or message and summarize the relevant
  context for reviewers who cannot open it.
- A change in behavior updates its doc in the same commit. Docs describe how
  things work now; history and measurements go in the commit message.
- In the description, give steps to verify the change and say what you ran,
  what passed, what you skipped, and which systems you tried it on.
- For every UI change, attach before and after screenshots or a recording
  showing both states. Use the same scenario and comparable settings. For a new
  screen or control, show the previous flow or the place where it was missing.
- The maintainer has no Mac, so a macOS change needs a run on a real Mac by you
  or another contributor.

Your contribution is licensed under the [GPL, version 3 or later](LICENSE), as
the rest of Icebreak is.

## Reporting a bug

Give the Icebreak version, your system and the steps that show the bug, and add a
screenshot or video if it's visual. For voice and streaming problems, include
your graphics card and the settings you used.
