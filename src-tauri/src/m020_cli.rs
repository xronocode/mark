// FILE: src-tauri/src/m020_cli.rs
// VERSION: 2.0.0
// START_MODULE_CONTRACT
//   PURPOSE: M-020 mt-cli-flags. Parse argv via clap: the legacy launch flags as a
//            CliBoot-style CliArgs struct that main.rs reads before tauri::Builder, and the
//            reserved `mark cli` subcommand family (hello, status, workspaces, docs, active,
//            open, goto) with its own parser.
//   SCOPE:   Parsing only. Does NOT call any Tauri or fs API; the caller decides what to do
//            with the parsed intent. Designed so tests can construct synthetic argv.
//   DEPENDS: clap = "4" with derive.
//   LINKS:   .grace/graph/runtime.xml M-020; .grace/verification/runtime.xml V-M-020;
//            .grace/changes/archive/C-AGENT-CLI/spec.xml R-1.
//   ROLE:    RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   CliArgs - legacy launch flags and positional files (unchanged meaning)
//   parse - parse process argv for the legacy flags
//   parse_from - parse a forwarded argv without exiting
//   CLI_WORD - the reserved word that selects the cli family
//   is_cli_invocation - true when argv[1] is the reserved word
//   CliInvocation - parsed `mark cli` command line with its global options
//   CliVerb - the stage 1-2 verbs
//   parse_cli - parse a `mark cli` argv without exiting
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - 2026-12-16 C-AGENT-CLI T-010: the reserved `mark cli` subcommand family with its own
//     parser. The legacy flag parser is not touched; a cli invocation is detected from argv[1]
//     before it runs.
//   - 2026-10-28 C-UPDATER-ROLLBACK T-002: add --rollback and --yes flags (headless
//     crash-recovery path; parsed before UI).
//   - 2026-05-20 B7-M-033: add --preview flag for read-only tab opens.
//   - 2026-04-29 B3-step-3: initial clap parser + CliBoot facade.
// END_CHANGE_SUMMARY

use clap::{Parser, Subcommand};
use std::ffi::OsString;
use std::path::PathBuf;

// START_BLOCK_CLI_FAMILY
/// The reserved word that selects the agent command family. A file literally
/// named `cli` is addressed as `./cli`.
pub const CLI_WORD: &str = "cli";

/// True when argv (program name first) selects `mark cli ...`.
pub fn is_cli_invocation<S: AsRef<std::ffi::OsStr>>(argv: &[S]) -> bool {
    argv.get(1).is_some_and(|word| word.as_ref() == std::ffi::OsStr::new(CLI_WORD))
}

/// `mark cli`: ask the running Mark instance what is open and move it.
#[derive(Parser, Debug, Clone, PartialEq, Eq)]
#[command(name = "mark cli", about = "Ask a running Mark what is open and navigate it", version, disable_help_subcommand = true)]
pub struct CliInvocation {
    /// Print exactly one JSON object on stdout (machine mode).
    #[arg(long, global = true)]
    pub json: bool,

    /// Target window: a label reported by `docs`/`status`, or `active`.
    #[arg(long, global = true, value_name = "ID|active")]
    pub window: Option<String>,

    /// Overall deadline in milliseconds (launch, connect, hello and request).
    #[arg(long, global = true, value_name = "MS", value_parser = clap::value_parser!(u64).range(1..))]
    pub timeout: Option<u64>,

    /// Do not launch Mark when it is not running (exit 3 instead).
    #[arg(long = "no-launch", global = true)]
    pub no_launch: bool,

    /// Require this protocol version.
    #[arg(long, global = true, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
    pub protocol: Option<u32>,

    /// Include buffer text (`active`), capped, with a truncated flag.
    #[arg(long, global = true)]
    pub text: bool,

    /// Print stderr diagnostics for every step.
    #[arg(short = 'v', long = "verbose", global = true)]
    pub verbose: bool,

    #[command(subcommand)]
    pub verb: CliVerb,
}

#[derive(Subcommand, Debug, Clone, PartialEq, Eq)]
pub enum CliVerb {
    /// Negotiate the protocol and report the app version, edition and capabilities.
    Hello,
    /// Report running state and the editor windows.
    Status,
    /// List the workspace roots of the addressed window.
    Workspaces,
    /// List the open documents of every window (or of --window).
    Docs,
    /// Report the active document, its cursor and selection.
    Active,
    /// Open or focus a file, optionally at a line or heading.
    Open {
        #[arg(value_name = "PATH")]
        path: PathBuf,
        #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..), conflicts_with = "heading")]
        line: Option<u32>,
        #[arg(long, value_name = "TEXT|SLUG")]
        heading: Option<String>,
        /// Open read-only (preview).
        #[arg(long)]
        preview: bool,
        /// Bring the window to the front.
        #[arg(long)]
        focus: bool,
    },
    /// Move the cursor in an open document to a line or heading.
    Goto {
        #[arg(long, value_name = "ID|active", default_value = "active")]
        document: String,
        #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..), conflicts_with = "heading")]
        line: Option<u32>,
        #[arg(long, value_name = "TEXT|SLUG")]
        heading: Option<String>,
        /// Bring the window to the front.
        #[arg(long)]
        focus: bool,
    },
}

impl CliVerb {
    /// Wire name of the command.
    pub fn name(&self) -> &'static str {
        match self {
            CliVerb::Hello => "hello",
            CliVerb::Status => "status",
            CliVerb::Workspaces => "workspaces",
            CliVerb::Docs => "docs",
            CliVerb::Active => "active",
            CliVerb::Open { .. } => "open",
            CliVerb::Goto { .. } => "goto",
        }
    }
}

/// Parse a complete argv (program name first, `cli` second) without exiting.
/// Parsing is pure: no filesystem, no Tauri, no environment.
pub fn parse_cli<I, T>(argv: I) -> Result<CliInvocation, clap::Error>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString>,
{
    let mut args: Vec<OsString> = argv.into_iter().map(Into::into).collect();
    if args.len() >= 2 {
        args.remove(1);
    }
    if let Some(first) = args.first_mut() {
        *first = OsString::from("mark cli");
    }
    CliInvocation::try_parse_from(args)
}
// END_BLOCK_CLI_FAMILY

/// Mark v2 command-line interface. Mirrors v1.2.3's flag set where
/// applicable; v1-only flags that no longer make sense in Tauri (e.g.
/// `--no-sandbox` electron flag) are omitted.
#[derive(Parser, Debug, Clone, Default, PartialEq, Eq)]
#[command(
    name = "mark",
    about = "Mark — Tauri-based Markdown editor",
    version
)]
pub struct CliArgs {
    /// Files to open. Multiple paths allowed; each opens in a new tab.
    #[arg(value_name = "FILE")]
    pub files: Vec<PathBuf>,

    /// Open this folder as the workspace (sidebar root). Equivalent to
    /// File → Open Folder. Mutually exclusive with --new-window.
    #[arg(short = 'd', long = "dir", value_name = "DIR")]
    pub directory: Option<PathBuf>,

    /// Open in a new window even if Mark is already running.
    /// Files with existing owners stay in their current windows.
    #[arg(long = "new-window", conflicts_with = "directory")]
    pub new_window: bool,

    /// Verbose stderr trace — emits BLOCK_* markers from M-001 boot
    /// guards even in release builds.
    #[arg(short = 'v', long = "verbose")]
    pub verbose: bool,

    /// Open files in preview (read-only) mode. Preview tabs have
    /// contenteditable=false; clicking the editor body exits preview.
    /// Used by `mark --preview notes.md` for quick reading and by
    /// live-reload watchers that want read-only by default.
    #[arg(long = "preview")]
    pub preview: bool,

    /// Watch opened files for external changes and auto-reload.
    /// Enables live-reload for these tabs regardless of the user's
    /// liveReload preference. Useful for AI agent workflows:
    /// `mark --watch notes.md` reloads when an agent edits the file.
    #[arg(short = 'w', long = "watch")]
    pub watch: bool,

    /// Open files in diff view, showing changes against git HEAD or a
    /// .before sidecar file. Useful for reviewing agent-generated edits:
    /// `mark --diff modified.md`.
    #[arg(long = "diff")]
    pub diff: bool,

    /// Print version and exit.
    #[arg(long = "print-version")]
    pub print_version: bool,

    /// Roll the app back to the previously snapshotted version before
    /// the UI boots — the crash-recovery path when a bad update breaks
    /// startup. Headless: asks y/N on a TTY, needs --yes when not.
    /// Desktop builds only (store builds print a store-managed note).
    #[arg(long = "rollback")]
    pub rollback: bool,

    /// Non-interactive confirmation for --rollback (scripts). Without a
    /// TTY, --rollback declines with exit 5 unless --yes is passed.
    #[arg(long = "yes")]
    pub yes: bool,
}

/// Parse process::args() and return the result.
/// Calls clap::Parser::parse(), which auto-handles --help / --version
/// by printing + exiting; for tests use parse_from(...) directly.
pub fn parse() -> CliArgs {
    CliArgs::parse()
}

/// Parse the complete argv forwarded by the single-instance plugin without exiting.
/// App Store builds receive paths through Apple Events instead.
#[allow(dead_code)]
pub fn parse_from<I, T>(argv: I) -> Result<CliArgs, clap::Error>
where
    I: IntoIterator<Item = T>,
    T: Into<std::ffi::OsString> + Clone,
{
    CliArgs::try_parse_from(argv)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_args_returns_default() {
        let args = parse_from(&["mark"]).unwrap();
        assert_eq!(args, CliArgs::default());
        assert!(args.files.is_empty());
        assert!(args.directory.is_none());
        assert!(!args.verbose);
    }

    #[test]
    fn single_file() {
        let args = parse_from(&["mark", "/tmp/note.md"]).unwrap();
        assert_eq!(args.files, vec![PathBuf::from("/tmp/note.md")]);
        assert!(args.directory.is_none());
    }

    #[test]
    fn multiple_files() {
        let args = parse_from(&["mark", "a.md", "b.md", "c.md"]).unwrap();
        assert_eq!(
            args.files,
            vec![
                PathBuf::from("a.md"),
                PathBuf::from("b.md"),
                PathBuf::from("c.md")
            ]
        );
    }

    #[test]
    fn directory_long_form() {
        let args = parse_from(&["mark", "--dir", "/work"]).unwrap();
        assert_eq!(args.directory, Some(PathBuf::from("/work")));
    }

    #[test]
    fn directory_short_form() {
        let args = parse_from(&["mark", "-d", "/work"]).unwrap();
        assert_eq!(args.directory, Some(PathBuf::from("/work")));
    }

    #[test]
    fn directory_plus_files() {
        let args = parse_from(&["mark", "-d", "/work", "/work/a.md"]).unwrap();
        assert_eq!(args.directory, Some(PathBuf::from("/work")));
        assert_eq!(args.files, vec![PathBuf::from("/work/a.md")]);
    }

    #[test]
    fn verbose_flag() {
        let args = parse_from(&["mark", "-v"]).unwrap();
        assert!(args.verbose);
    }

    #[test]
    fn forwarded_new_window_treats_the_executable_as_argv_zero() {
        let executable = "/Applications/Mark.app/Contents/MacOS/Mark";
        let bare = parse_from([executable, "--new-window"]).unwrap();
        assert!(bare.new_window);
        assert!(bare.files.is_empty());
        let mixed = parse_from([executable, "--new-window", "first.md", "second.md"]).unwrap();
        assert_eq!(mixed.files, [PathBuf::from("first.md"), PathBuf::from("second.md")]);
        assert!(parse_from([executable, "--new-window", "--dir", "/work"]).is_err());
    }

    #[test]
    fn print_version_flag() {
        let args = parse_from(&["mark", "--print-version"]).unwrap();
        assert!(args.print_version);
    }

    #[test]
    fn unknown_flag_returns_error_not_exit() {
        let result = parse_from(&["mark", "--what-is-this"]);
        assert!(result.is_err(), "unknown flag should error, not panic");
    }

    #[test]
    fn help_flag_returns_help_error_kind() {
        let err = parse_from(&["mark", "--help"]).unwrap_err();
        // clap categorizes --help as DisplayHelp (not a real error);
        // the caller decides whether to print + exit.
        assert!(matches!(
            err.kind(),
            clap::error::ErrorKind::DisplayHelp
                | clap::error::ErrorKind::DisplayVersion
        ));
    }

    #[test]
    fn preview_flag() {
        let args = parse_from(&["mark", "--preview"]).unwrap();
        assert!(args.preview);
    }

    #[test]
    fn preview_flag_default_false() {
        let args = parse_from(&["mark"]).unwrap();
        assert!(!args.preview);
    }

    #[test]
    fn preview_with_files() {
        let args = parse_from(&["mark", "--preview", "notes.md", "todo.md"]).unwrap();
        assert!(args.preview);
        assert_eq!(args.files, vec![PathBuf::from("notes.md"), PathBuf::from("todo.md")]);
    }

    #[test]
    fn preview_combined_with_verbose() {
        let args = parse_from(&["mark", "--preview", "-v", "a.md"]).unwrap();
        assert!(args.preview);
        assert!(args.verbose);
        assert_eq!(args.files, vec![PathBuf::from("a.md")]);
    }

    #[test]
    fn watch_flag() {
        let args = parse_from(&["mark", "--watch", "notes.md"]).unwrap();
        assert!(args.watch);
        assert_eq!(args.files, vec![PathBuf::from("notes.md")]);
    }

    #[test]
    fn watch_short_form() {
        let args = parse_from(&["mark", "-w", "notes.md"]).unwrap();
        assert!(args.watch);
    }

    #[test]
    fn watch_default_false() {
        let args = parse_from(&["mark"]).unwrap();
        assert!(!args.watch);
    }

    #[test]
    fn diff_flag() {
        let args = parse_from(&["mark", "--diff", "modified.md"]).unwrap();
        assert!(args.diff);
        assert_eq!(args.files, vec![PathBuf::from("modified.md")]);
    }

    #[test]
    fn diff_default_false() {
        let args = parse_from(&["mark"]).unwrap();
        assert!(!args.diff);
    }

    #[test]
    fn watch_and_diff_combined() {
        let args = parse_from(&["mark", "--watch", "--diff", "a.md"]).unwrap();
        assert!(args.watch);
        assert!(args.diff);
    }

    #[test]
    fn rollback_flag_parses() {
        let args = parse_from(&["mark", "--rollback"]).unwrap();
        assert!(args.rollback);
        assert!(!args.yes);
        assert!(args.files.is_empty());
    }

    #[test]
    fn yes_flag_parses() {
        let args = parse_from(&["mark", "--rollback", "--yes"]).unwrap();
        assert!(args.rollback);
        assert!(args.yes);
    }

    #[test]
    fn yes_without_rollback_parses_but_is_inert() {
        let args = parse_from(&["mark", "--yes", "note.md"]).unwrap();
        assert!(args.yes);
        assert!(!args.rollback);
        assert_eq!(args.files, vec![PathBuf::from("note.md")]);
    }

    #[test]
    fn rollback_defaults_false() {
        let args = parse_from(&["mark"]).unwrap();
        assert!(!args.rollback);
        assert!(!args.yes);
    }

    // START_BLOCK_CLI_FAMILY_TESTS
    fn cli(args: &[&str]) -> Result<CliInvocation, clap::Error> {
        let mut argv = vec!["mark", "cli"];
        argv.extend_from_slice(args);
        parse_cli(argv)
    }

    #[test]
    fn cli_word_selects_the_family_only_as_the_first_argument() {
        assert!(is_cli_invocation(&["mark", "cli", "hello"]));
        assert!(!is_cli_invocation(&["mark", "./cli"]));
        assert!(!is_cli_invocation(&["mark", "--preview", "cli"]));
        assert!(!is_cli_invocation(&["mark"]));
        // The legacy parser still treats a bare `cli` as a file name, so the
        // documented way to open a file named cli is ./cli.
        assert_eq!(parse_from(&["mark", "./cli"]).unwrap().files, vec![PathBuf::from("./cli")]);
    }

    #[test]
    fn every_verb_parses_with_its_options() {
        assert_eq!(cli(&["hello"]).unwrap().verb, CliVerb::Hello);
        assert_eq!(cli(&["status"]).unwrap().verb, CliVerb::Status);
        assert_eq!(cli(&["workspaces"]).unwrap().verb, CliVerb::Workspaces);
        assert_eq!(cli(&["docs"]).unwrap().verb, CliVerb::Docs);
        assert_eq!(cli(&["active"]).unwrap().verb, CliVerb::Active);
        match cli(&["open", "a.md", "--line", "12", "--preview", "--focus"]).unwrap().verb {
            CliVerb::Open { path, line, heading, preview, focus } => {
                assert_eq!(path, PathBuf::from("a.md"));
                assert_eq!((line, heading, preview, focus), (Some(12), None, true, true));
            }
            other => panic!("{other:?}"),
        }
        match cli(&["open", "a.md", "--heading", "Intro"]).unwrap().verb {
            CliVerb::Open { heading, line, .. } => assert_eq!((heading.as_deref(), line), (Some("Intro"), None)),
            other => panic!("{other:?}"),
        }
        match cli(&["goto", "--document", "d1", "--heading", "intro"]).unwrap().verb {
            CliVerb::Goto { document, heading, .. } => assert_eq!((document.as_str(), heading.as_deref()), ("d1", Some("intro"))),
            other => panic!("{other:?}"),
        }
        match cli(&["goto", "--line", "3"]).unwrap().verb {
            CliVerb::Goto { document, line, .. } => assert_eq!((document.as_str(), line), ("active", Some(3))),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn global_options_work_before_and_after_the_verb() {
        let before = cli(&["--json", "--window", "editor-1", "--timeout", "500", "--no-launch", "--protocol", "1", "docs"]).unwrap();
        let after = cli(&["docs", "--json", "--window", "editor-1", "--timeout", "500", "--no-launch", "--protocol", "1"]).unwrap();
        assert_eq!(before, after);
        assert!(before.json && before.no_launch);
        assert_eq!((before.window.as_deref(), before.timeout, before.protocol), (Some("editor-1"), Some(500), Some(1)));
        assert!(cli(&["active", "--text"]).unwrap().text);
        assert!(!cli(&["active"]).unwrap().text);
    }

    #[test]
    fn usage_errors_exit_with_clap_code_2() {
        for bad in [
            vec![],
            vec!["frobnicate"],
            vec!["open"],
            vec!["open", "a.md", "--line", "0"],
            vec!["open", "a.md", "--line", "x"],
            vec!["open", "a.md", "--line", "1", "--heading", "x"],
            vec!["docs", "--timeout", "0"],
            vec!["docs", "--protocol", "0"],
            vec!["docs", "--no-such-flag"],
        ] {
            let error = cli(&bad).expect_err(&format!("{bad:?} must be rejected"));
            assert_eq!(error.exit_code(), 2, "{bad:?}");
        }
    }

    #[test]
    fn cli_help_and_version_are_not_errors() {
        assert_eq!(cli(&["--help"]).unwrap_err().exit_code(), 0);
        assert_eq!(cli(&["docs", "--help"]).unwrap_err().exit_code(), 0);
    }

    #[test]
    fn verb_names_are_the_wire_commands() {
        let names: Vec<&str> = ["hello", "status", "workspaces", "docs", "active"].iter().map(|verb| cli(&[verb]).unwrap().verb.name()).collect();
        assert_eq!(names, ["hello", "status", "workspaces", "docs", "active"]);
        assert_eq!(cli(&["open", "x"]).unwrap().verb.name(), "open");
        assert_eq!(cli(&["goto", "--line", "1"]).unwrap().verb.name(), "goto");
    }
    // END_BLOCK_CLI_FAMILY_TESTS
}
