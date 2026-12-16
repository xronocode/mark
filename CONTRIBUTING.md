# Contributing to Mark

Thanks for helping. Bug reports, ideas and pull requests are all welcome. For anything larger than a small fix, open an issue first so we can agree on the approach before you write the code.

## Language and public artifacts

English is the working language; the [engineering protocol](docs/engineering-protocol.md#language-policy) lists the deliberate localization and provenance exceptions. Never commit credentials, personal absolute paths, captured profiles, private infrastructure details or workstation/session output.

Pull-request descriptions, release notes and README "What's new" sections
follow the [public artifact format](docs/public-artifacts-format.md): user-facing
changes first, verification stated as numbered facts, explicit release status,
and text a newcomer can read without the backstory.

## GRACE CLI setup

Governed changes require the [GRACE CLI](https://www.npmjs.com/package/@osovv/grace-cli). The supported version for this repository is **4.2.1**, distributed from [osovv/grace-marketplace](https://github.com/osovv/grace-marketplace). Install [Bun 1.3.14 or newer](https://bun.sh/docs/installation) and have Python 3 on `PATH` for the repository's Python analysis, then install the pinned CLI:

```sh
bun add -g @osovv/grace-cli@4.2.1
grace --version                            # expected: 4.2.1
```

Keep Bun's global binary directory on `PATH`. From the repository root, verify setup before editing:

```sh
grace lint --path . --assertions current
grace status --path . --with modules --json
```

The [engineering protocol](docs/engineering-protocol.md#modification-checklist) defines the checks required during implementation and before handoff.

## Build

Requirements: Node.js 22.22.2 or newer (exact minimum pinned in `.nvmrc`; CI runs the rolling latest 22.x), Rust 1.99.0 (selected by the checked-in `rust-toolchain.toml` via [rustup](https://rustup.rs)), and on macOS the Xcode command line tools. On Linux, the Tauri system packages listed in [`.github/workflows/test.yml`](.github/workflows/test.yml) (WebKitGTK 4.1 and friends).

```sh
git clone https://github.com/xronocode/mark.git && cd mark
npm ci
npm run tauri dev       # run the app with hot reload
npm run tauri build     # build a release bundle
```

The commands below cover the desktop app and renderer. Edit this repository's documentation under `docs/`; the documentation website uses a separate project.

### Dev profile namespace

Debug builds (`npm run tauri dev` and the dev-smoke cycle) bind the dev
profile namespace `com.xronocode.mark.dev` by default, so ordinary dev runs
resolve preferences, the persisted session profile, crash logs, security
bookmarks, extension state and credentials, rollback staging and
default-handler targeting under the dev roots — never the production
profile. Release builds keep the configured identifier byte-identically. To
deliberately bind the production namespace from a debug build (migration
testing only), set `MARK_PROFILE_IDENTIFIER=com.xronocode.mark` before
launch. The escape hatch is debug-only and non-default: a dev build using it
can write the real user profile, and an invalid value fails closed at boot.

Other useful scripts from `package.json`:

| Script | What it does |
|:---|:---|
| `npm run dev` | Vite dev server for the renderer, without the Rust backend |
| `npm run build` | Build the renderer |
| `npm run bench:launch` | Measure launch time |

## Tests

```sh
npm test                                   # renderer unit tests (Vitest)
npm run test:coverage                      # the same, with the coverage gate CI uses
cd src-tauri && cargo test --bin mark      # Rust backend tests
npm run build && npm run test:e2e          # end-to-end tests (Playwright, Chromium)
```

Renderer tests live in `tests/renderer/`, end-to-end tests in `tests/e2e/`, Rust tests next to the code in `src-tauri/src/`. CI runs the unit suites on macOS, Windows and Linux. Coverage thresholds only go up: if a change drops coverage, add tests rather than lowering the threshold.

## How the code is organised (GRACE)

Mark is developed with GRACE, a set of conventions that keeps a large codebase navigable. Every module has a contract at the top of the file (`START_MODULE_CONTRACT` with its purpose, scope and dependencies) and a `MODULE_MAP` of what it exports. Longer functions are split into named `START_BLOCK_…` / `END_BLOCK_…` sections, and important log lines carry the block name, so a log message leads straight to the code that wrote it.

The project's current state is described in `.grace/`: `context/` holds requirements and technology choices, `graph/` the module graph, `verification/` which tests cover which module, and `changes/` the approved change specs and plans. When you change what a module does, update its contract and the matching graph and verification entries. Check `current` before editing, run the active change's `target` assertions during implementation, then run `final --run-commands` before archiving and rerun `current` afterwards. The [Engineering protocol](docs/engineering-protocol.md) contains the complete commands, contract, markup and verification rules. For a small bug fix you rarely need more than to keep the existing markers intact and add a line to the file's `CHANGE_SUMMARY`.

Before committing or pushing, follow the [deterministic safety protocol](docs/commit-push-safety.md). The mandatory pre-commit/pre-push review runs on POSIX flock lanes, so the supported review hosts are macOS and Linux; stock Windows Python cannot take the lane lock. A candidate authored on Windows is carried to a supported POSIX review host as described in the [safety protocol](docs/commit-push-safety.md). Acceptance and release are separate states; the [release-train protocol](docs/release-trains/README.md) is authoritative for both.

## Pull requests

- macOS jobs cancelled before a runner was assigned are rerun automatically at most twice; for the manual procedure see [CI and runner shortage](docs/ci-runner-resilience.md).
- Keep them small and focused: one fix or one feature per pull request.
- Add or update tests for the behaviour you change, and run the test suites above before you push.
- Explain what changed, why, and how you tested it. Add screenshots for anything visible.
- Do not bump the version or edit release files; releases are cut by the maintainer.
- Features that only work outside the App Store sandbox (running other programs, opening a local server) must stay hidden in the App Store build. See `src-tauri/src/m048_build_mode.rs`.

By contributing you agree that your work is released under the [MIT License](LICENSE).
