// MODULE_CONTRACT
//   PURPOSE: M-020 mt-cli-flags. Parse argv via clap; expose the parsed
//            opening intent (file paths to open, optional workspace
//            root, debug flag) as a CliBoot struct that main.rs reads
//            after legacy-detect / before tauri::Builder.
//   SCOPE:   parsing only. Does NOT call any Tauri or fs API — caller
//            decides what to do with the parsed intent. Designed so
//            tests can construct synthetic argv.
//   DEPENDS: clap = "4" with derive.
//   LINKS:   .grace/graph/runtime.xml M-020 (PhaseRef Phase-B3) step-3;
//            v1.2.3 src/main/cli/index.js for the legacy flag set.
//   STATUS:  Phase-B3 step-3 shipped.
//
// CHANGE_SUMMARY:
//   - 2026-04-29 B3-step-3: initial clap parser + CliBoot facade.
//   - 2026-05-20 B7-M-033: add --preview flag for read-only tab opens.
//   - 2026-10-28 C-UPDATER-ROLLBACK T-002: add --rollback and --yes
//                flags (headless crash-recovery path; parsed before UI).

use clap::Parser;
use std::path::PathBuf;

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
}
