<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/cover-dark.png">
  <img src="docs/assets/readme/cover.png" alt="Mark: Watch your agent write. A native Markdown editor for macOS and Windows." width="800">
</picture>

<br><br>

**Mark is a WYSIWYG Markdown editor for reading and editing the files your AI agents write, while they write them.**

<br>

[![Latest release](https://img.shields.io/github/v/release/xronocode/mark?style=flat-square)](https://github.com/xronocode/mark/releases/latest)
&ensp;[![Tests](https://github.com/xronocode/mark/actions/workflows/test.yml/badge.svg)](https://github.com/xronocode/mark/actions/workflows/test.yml)
&ensp;[![License: MIT](https://img.shields.io/badge/license-MIT-blue?style=flat-square)](LICENSE)
&ensp;![Platform: macOS · Windows](https://img.shields.io/badge/platform-macOS%20%C2%B7%20Windows-lightgrey?style=flat-square)

</div>

## Install

**Mac App Store**

[Get Mark on the Mac App Store](https://apps.apple.com/app/id6814590464). Installs and updates through the App Store.

**Homebrew (macOS, Apple silicon)**

```sh
brew install --cask xronocode/mark/mark
```

Developer ID signed and notarized by Apple. Updates through the in-app updater or `brew upgrade --cask mark`.

**Windows (x64)**

Download `Mark_<version>_x64-setup.exe` from [the latest release](https://github.com/xronocode/mark/releases/latest). The installer is not code-signed yet, so SmartScreen shows "Windows protected your PC": choose *More info*, then *Run anyway*.

The App Store build and the Homebrew/download build are the same editor with a few differences. See [Two editions, same editor](#two-editions-same-editor).

## What's new in 2.9.2

- **Two editor windows.** File › New Window opens a second editor in the same
  app. Each window keeps its own tabs, and unsaved drafts survive closing a
  window and quitting.
- **Safer saves.** Saving replaces the whole file in one step, and a failed
  save leaves the previous file intact. Finder tags and extended attributes
  are kept, new files work on exFAT and FAT32, and a destination that cannot
  keep a file's owner is refused with a clear message.
- **Files, Recent and Pinned.** The sidebar has three views. The file tree
  stays in place while documents open and close, and open documents stay
  reachable when the tab bar is hidden.
- **Restart waits for your drafts.** On macOS, Restart, Log Out and Shut Down
  wait for your answer about unsaved documents.

Also in 2.9.2: Windows paths without the `\\?\` prefix, complete German and
Russian translations, local PNG images that are still being written load once
they are complete, and a tab closed while it is still opening stays in
Recently Closed.

Known issue: on macOS, closing a saved window while a second window is open
can rarely crash Mark. The document is saved before the crash.

## What's new in 2.9.1

- What's New titles align with their icons, and item descriptions use less vertical space.
- Backspace, Delete and Cut keep the caret in place when a selection spans several blocks.
- Mark does less rendering work when you switch to a long document, including one with callouts.
- The outline highlights the heading you selected after scrolling to it.

## What's new in 2.9.0

- **Export to Word.** File › Export to Word writes real `.docx` files — Word
  heading styles, tables, hyperlinks, footnotes and native equations —
  generated entirely inside the app.
- **Page width, per document.** A quick-settings button in the title bar sets
  page width, view and table modes; the writing column is an honest 768 px of
  text, and table modes do what they say.
- **Modes in the title bar.** Diff, Split and Source are one click away as
  title-bar chips, and View › Standard View is the one-click reset.
- **Updates can be undone.** Every update installed through Mark's built-in
  updater keeps a snapshot of the previous version and your settings; Help › Roll Back to Mark… returns to it in one
  step, and a broken update still restores from the terminal before the app
  boots.
- **Pick up where you left off.** Every file remembers its scroll position and
  caret across tab closes, restarts and renames.
- **GitHub themes, one notice center.** GitHub and GitHub Dark join the
  built-in themes; every notice is a severity-styled card in a single stack,
  with the session's history in the command palette.
- **Windows repaired.** All menu shortcuts (Ctrl+S, Ctrl+N…) respond again,
  and saving writes the file — both were silently broken.

Also in 2.9.0: CommonMark-exact emphasis, a lighter diagram engine, smart
paste of plain-text tables, autosave on by default, and a one-page Export
settings window — see [CHANGELOG.md](CHANGELOG.md).

Earlier releases are in [CHANGELOG.md](CHANGELOG.md).

## Why Mark

Agents write plans, specs and reports as Markdown. In a terminal the tables collapse and the diagrams are code. Mark shows the finished page and lets you edit it in place.

**Watch your agent write.** Keep the file open while an agent works on it. Every save on disk reloads the tab in place and keeps your scroll position, so you can follow a long pass and step in when it finishes. A clean tab reloads silently; Mark asks before replacing unsaved edits. ⌘D shows exactly what the agent changed, against a snapshot Mark takes before every reload.

<img src="docs/assets/readme/01-agents.png" alt="A plan document beside the folder tree, with Recent, Pinned and the page outline" width="800">

**Start on your notes.** The home screen lists recent files and folders, keeps the Guide at hand, and connects your agent with one click.

<img src="docs/assets/readme/07-home.png" alt="The home screen with recent files, recent folders and Connect your agent" width="800">

**Write in the finished page.** Headings, tables, task lists, footnotes, callouts and front matter look done while you type. When you need the raw Markdown, Split View puts it beside the page.

<img src="docs/assets/readme/06-split.png" alt="Split View with Markdown source on the left and the rendered page on the right" width="800">

**Diagrams and math inline.** Mermaid diagrams, charts, KaTeX formulas and highlighted code render in the document — not in a preview pane — in the colours of the theme. Every diagram type is in the [gallery](https://mark.xronocode.com/diagrams/).

<img src="docs/assets/readme/03-diagrams.png" alt="A Mermaid flowchart, a pie chart and a bar chart in the theme's colours" width="800">

**Open anything full screen.** Any diagram or wide table opens in a clean viewer with zoom, pan and a sticky header for tables.

<img src="docs/assets/readme/05-viewer.png" alt="A large release-pipeline diagram open in the fullscreen viewer, zoomed in" width="800">

**Copy it clean.** Copy as Markdown, as HTML for email, as plain text, or as structured text that keeps paragraphs, bullets, links and tables readable wherever you paste.

<img src="docs/assets/readme/04-copy.png" alt="Copy as Structured Text pasted into a chat" width="800">

**Light and dark, one app.** Themes come in families — Paper, Ink, Docs, macOS and more — each with a light and a dark member, one title-bar button apart.

<img src="docs/assets/readme/08-dark.png" alt="The same plan document in the macOS dark theme" width="800">

Also: a folder sidebar that shows Markdown files only, find in file and in folder, print and PDF export, and no account, analytics or telemetry.

## Numbers

Measured on 2026-10-15 on one Apple silicon Mac, Mark 2.3.0. Your numbers will differ.

| | Mark |
|:---|:---|
| First window | ≈ 0.4 s |
| On disk | ≈ 30 MB |
| Memory, plain document | ≈ 150 MB (Mark process 33 MB plus its WebKit page renderer) |
| Memory, rich document (Mermaid, KaTeX, a table) | ≈ 310 MB |
| Same rich document in an Electron notes app | ≈ 400 MB |
| Same rich document in an Electron code editor | ≈ 1 GB |
| Opening a 4,100-line file | ≈ 3 s |

Mark uses the system WebView (WebKit on macOS, WebView2 on Windows) instead of shipping its own browser engine.

## Two editions, same editor

Mark ships in two editions built from the same code. The editor, rendering, theme families, live reload, Split View, copy formats, print and PDF export, Share, and the ⌘D diff against Mark's own snapshots are the same in both.

| | Homebrew / direct download | Mac App Store |
|:---|:---:|:---:|
| The editor and everything not listed below | Yes | Yes |
| Share button (macOS share sheet) | Yes | Yes |
| Diff view (⌘D) against Mark's snapshots or a `.before` file | Yes | Yes |
| Pandoc export (DOCX, ODT, EPUB… when pandoc is installed) | Yes | No |
| Insert screenshot | Yes (macOS) | No |
| Set Mark as the default Markdown app | Yes (macOS) | No |
| Diff against the last git commit | Yes | No |
| Local live server for agents (localhost HTTP endpoint) | Yes | No |
| In-app updater | Yes | No, updates come from the App Store |
| Help › Support Mark… (Ko-fi) | Yes | No |
| Command line control (`mark cli`) | Yes | No |
| Reviewed by Apple and sandboxed | No (notarized on macOS) | Yes |
| Windows builds | Yes | No |

**Why the difference?** The App Store sandbox does not let an app run other programs (git, pandoc, screencapture) or open a local server, so those features are left out of the App Store build.

## Set up your agent

Add this to your agent's instructions (`CLAUDE.md`, `AGENTS.md`, a system prompt, or whatever your agent reads):

```markdown
When you produce a plan, spec, report, or any document longer than ~50 lines,
write it to a .md file and open it for the user:

    open -a Mark <file>.md        # macOS

The user reads and edits it in Mark, which reloads the file whenever it changes
on disk. When the file changes after you wrote it, read it again: the user left
corrections or comments inline. Treat those edits as your next instruction.
```

Your agent writes, Mark renders, you edit, the agent reads your changes.

<details>
<summary><b>Example: review a plan before the agent runs it</b></summary>

```
You: "Write an implementation plan for the new auth module."

The agent writes plan.md and runs `open -a Mark plan.md`.

You read it with the tables and Mermaid diagrams rendered.
You delete step 3, rewrite step 5 and add a note: "use JWT, not sessions".
Save.

The agent reads the file again:
"Step 3 removed, step 5 now uses JWT. Proceeding with the revised plan."
```

</details>

<details>
<summary><b>Example: a knowledge base two authors keep</b></summary>

```
Add to your agent's instructions:

    Maintain a knowledge base in docs/kb.md.
    After each significant decision, append a dated entry.
    The user may reorganise or annotate entries in Mark;
    treat their edits as authoritative.

Open docs/kb.md in Mark once and leave it open.
Every time the agent appends, the tab reloads.
```

</details>

<details>
<summary><b>Command-line flags</b></summary>

The Mark binary accepts these flags. On macOS, `open -a Mark --args --watch notes.md` passes them when Mark starts.

| Flag | Effect |
|:---|:---|
| `--preview` | Open the file read-only; click to start editing |
| `--watch` | Reload the file whenever it changes on disk, even if live reload is off in Settings; a clean tab reloads silently, and Mark asks before replacing unsaved edits |
| `--diff` | Open the file in diff view |
| `-d`, `--dir <DIR>` | Open a folder as the sidebar root |

Diff view (⌘D) compares the file with Mark's own snapshot from the last reload — no set-up needed. Without a snapshot it falls back to a `notes.md.before` file next to the document, or to the last git commit in the Homebrew build. Want an explicit baseline? Have your agent copy the file to `.before` before it edits, and you see exactly what changed.

</details>

## Build from source

Requirements: Node.js 22.22.2 or newer, stable Rust, and on macOS the Xcode command line tools.

```sh
git clone https://github.com/xronocode/mark.git && cd mark
npm ci
npm run tauri dev       # development build with hot reload
npm run tauri build     # release bundle in target/release/bundle
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for tests and pull requests.

## Acknowledgements

Mark began as a port of [MarkText](https://github.com/marktext/marktext) and would not exist without it:

- **[@Jocs](https://github.com/Jocs)** created MarkText: the muya WYSIWYG engine, the theme system, and the inline editing model Mark still builds on.
- **[@Tkaixiang](https://github.com/Tkaixiang)** maintained the [community fork](https://github.com/Tkaixiang/marktext) that kept MarkText alive with security fixes (CVE-2023-2318), crash fixes and the Mermaid v11 upgrade. Mark's early Electron phase was based on that fork.
- **The MarkText community**: years of issues and pull requests about what a good Markdown editor should do.
- **The Tauri team**, for a framework that runs on the system WebView.
- **[docx](https://github.com/dolanmiu/docx)** by **@dolanmiu**, the DOCX writer behind Export to Word — it turns the editor's HTML into real Word documents with native equations and footnotes.

## Contributing

Bug reports, ideas and pull requests are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md). For a question about using Mark, ask in the [Q&A discussions](https://github.com/xronocode/mark/discussions/categories/q-a). To report a security problem, see [SECURITY.md](SECURITY.md).

Documentation: [mark.xronocode.com](https://mark.xronocode.com). If Mark is useful to you, you can [support it on Ko-fi](https://ko-fi.com/xronocode).

## License

[MIT](LICENSE). Maintained by [@xronocode](https://github.com/xronocode).
