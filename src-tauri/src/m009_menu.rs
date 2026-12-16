// FILE: src-tauri/src/m009_menu.rs
// VERSION: 2.4.0
// START_MODULE_CONTRACT
//   PURPOSE: M-009 mt-menu. Native macOS application menu + command-id
//            taxonomy for the renderer's command palette / sidebar /
//            breadcrumb. Native menu wires accelerators (Cmd+S etc) +
//            emits MenuInvoked → renderer dispatch via `mt::menu-invoked`.
//   SCOPE:   (a) MenuItem taxonomy data (legacy mt_menu_taxonomy IPC
//            for future renderer consumers), (b) build_native_menu —
//            constructs the Tauri Menu<R> using tauri::menu::* and
//            returns it for main.rs to wire into Builder.setup +
//            on_menu_event. Undo/redo use explicit renderer command IDs
//            because Muya owns history; cut/copy/paste remain Tauri
//            predefined responder-chain items; Copy as HTML (Cmd+Shift+C,
//            C-3) dispatches edit.copy-as-html for a rich text/html
//            clipboard write; Find / Replace /
//            Find-in-Folder are custom dispatched; (c) dynamic
//            renderer-requested native context menus return the selected
//            renderer item id without leaking their events onto the global
//            application-menu bus; (d) C-40 T-005 checkmark re-sync —
//            mt_menu_set_checked flips one of the four allow-listed
//            View CheckMenuItems through a RECURSIVE submenu walk
//            (tauri 2's Menu::get only matches top-level items, so the
//            old mt_update_sidebar_menu lookup never found
//            view.toggle-sidebar inside the View submenu); the walker
//            is shared with the v1-compat mt_update_sidebar_menu shim;
//            (e) Windows and Linux File > Quit Mark uses the same
//            app-wide transaction as the macOS Mark menu.
//   DEPENDS: serde, tauri (Runtime, AppHandle, menu::* in target build).
//   LINKS:   docs/development-plan.xml M-009; docs/knowledge-graph.xml
//            M-009; docs/verification-plan.xml V-M-009. Renderer command
//            registry: src/renderer/src/commands/index.js (id contract).
//   STATUS:  shipped — native app and dynamic context menus wired.
//   LOG MARKERS: [Menu][build][BLOCK_BUILD_NATIVE_MENU] count=N (in main.rs);
//                [Menu][on_event][BLOCK_DISPATCH] menu_id=… (in main.rs);
//                [Menu][context][BLOCK_CONTEXT_MENU_RESULT] selected=… ;
//                [menu][check][BLOCK_MENU_CHECK_SYNCED id=… checked=…] /
//                [menu][check][BLOCK_MENU_CHECK_NOT_FOUND id=…] (C-40 T-005).
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   MenuItem - Declarative application-menu taxonomy entry.
//   ContextMenuItemSpec - Validated renderer payload for a native context-menu row.
//   standard_menu - Returns the renderer-facing application-menu taxonomy.
//   mt_menu_taxonomy - Exposes the application-menu taxonomy through Tauri IPC.
//   build_native_menu - Builds the native application menu with the committed startup tab-bar check.
//   dispatch_application_menu - Route application actions and addressed editor menu commands.
//   dispatch_focused_editor_command - Emit a menu command only to the captured or last-focused editor.
//   mt_menu_set_open_documents_label - Updates the native Open documents label to match the renderer locale.
//   mt_window_popup_app_menu - Opens the application menu at renderer coordinates and binds targeted View actions to that window.
//   mt_window_popup_context_menu - Opens a dynamic native context menu and returns the selected public id.
//   capture_context_menu_selection - Diverts dynamic context-menu events from the global app-menu bus.
//   mt_update_line_ending_menu - Synchronizes native LF/CRLF checked state for the active document.
//   set_app_menu_check - Testable core of mt_menu_set_checked: recursive allow-listed checkmark sync.
//   mt_menu_set_checked - Renderer-facing command re-syncing one View CheckMenuItem's checked state.
//   mt_menu_set_new_window_label - Update the native New Window item after locale changes.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - C-EDITOR-TAB-STRIP-DEFAULT: seed Toggle Tab Bar from the committed choice before the first native View menu opens.
//   - C-EDITOR-TAB-STRIP-DEFAULT T-020: bind popup View actions to the invoking window across native menu focus changes.
//   - 2026-12-03 C-SIDEBAR-FILES-RECENTS T-040: route View › Open documents
//     once to the originating editor and synchronize its localized label.
//   - 2026-11-17 FIX-SIDEBAR-BOLD-CONFLICT: View › Toggle Sidebar moves from
//     CmdOrCtrl+B to CmdOrCtrl+Shift+B — the native menu was intercepting the
//     plain chord before the webview could apply strong emphasis, so the
//     Bold shortcut the format picker advertises never reached the editor.
//     Command ids, labels, check syncing and every other accelerator are
//     unchanged.
//   - 2026-11-02 C-PAGE-WIDTH-TABLES T-010: View › Page Width submenu
//     (spec R-13) — Compact 60 ch / Standard 80 ch / Wide 110 ch /
//     Full window / Custom… between the zoom trio and Theme. The four
//     presets are CheckMenuItems whose checkmarks follow the EFFECTIVE
//     width (document entry > global setting) through the
//     mt_menu_set_checked allow-list (now eight ids) + util/menuChecks.js;
//     Custom… dispatches view.page-width.custom, which opens the
//     quick-settings panel. All five rows id-dispatched, no accelerator;
//     English labels per the m009 convention (localized copy ships as the
//     commands.view.pageWidth* palette descriptions).
//   - 2026-10-30 FIX-021: View › Standard View — the one-click full reset
//                mirroring the titlebar chip menu's Standard row (owner
//                amendment of 2026-10-27), now reachable from the native
//                menu. Plain id-dispatched item at the head of the mode
//                group; the renderer view.standard-mode command reuses the
//                five shipped view.* toggles — no new end states.
//   - 2026-10-28 C-UPDATER-ROLLBACK T-006: desktop-only Help item
//     "Roll Back to Mark {version}…" — present only when a valid
//     rollback manifest exists at menu build (cfg_helper_rollback
//     mirrors the update-hidden pattern); id-dispatched to the renderer
//     help.rollback command; English label per the m009 convention.
//   - 2026-10-20 FIX-010: add the macOS-only View › Command Palette…
//                row (view.command-palette, Cmd+Shift+P). The cfg guard
//                keeps Windows/Linux behavior unchanged until separately
//                authorized; renderer and native paths share the same id.
//   - 2026-10-16 C-52 T-001: add File › "Open from Clipboard"
//                (file.open-from-clipboard, Alt+CmdOrCtrl+V) to the
//                taxonomy and the native menu — dispatched by id to the
//                renderer command that resolves the clipboard through
//                m059_clipboard::mt_read_clipboard_paths.
//   - 2026-04-29 B3-step-12: initial skeleton.
//   - 2026-05-08 B4-pre-alpha-step-1: build_native_menu + Tauri menu.
//                Renamed ids to dashed convention to match renderer
//                command registry (file.new → file.new-tab etc) so
//                the menu-bridge in renderer can dispatch by id
//                without translation. Predefined edit basics use
//                Tauri SubmenuBuilder helpers.
//   - 2026-08-07 v2.1.1-beta: implement renderer-requested native
//                context menus and return the selected item id.
//   - 2026-08-07 v2.1.3-beta: route native Cmd+Z/Cmd+Shift+Z through
//                edit.undo/edit.redo so Muya history receives them.
//   - 2026-09-16 v2.1.10-beta: add Edit-menu "Copy as HTML"
//                (edit.copy-as-html, Cmd+Shift+C) for rich text/html
//                clipboard writes (C-3).
//   - 2026-09-16 v2.1.10-beta: add Window-menu "Select Next/Previous
//                Tab" (tabs.cycleForward/Backward, Ctrl+Tab /
//                Ctrl+Shift+Tab) — first keyboard binding for tab
//                cycling (C-8).
//   - 2026-09-17 C-11: context-menu roles (cut/copy/paste/select_all)
//                → PredefinedMenuItem rows with OS-localized labels and
//                responder-chain actions; role clicks are not reported
//                to JS (no pending public id).
//   - 2026-09-17 C-12: add Edit-menu "Copy as Plain Text"
//                (edit.copy-as-plain-text, CmdOrCtrl+Alt+Shift+C) for
//                markup-free plain-text clipboard writes.
//   - 2026-09-22 C-17: add Edit-menu "Format Document"
//                (edit.format-document, Shift+Alt+F) — canonicalize the
//                active markdown document (one undo step).
//   - 2026-09-23 C-19: add Edit-menu "Go to Heading…"
//                (edit.go-to-heading, CmdOrCtrl+T) — heading symbol search
//                palette over the active document.
//   - 2026-10-13 fix: dynamic context-menu clicks were sometimes lost.
//                popup_at returns when the menu closes, but the item's
//                MenuEvent reaches capture_context_menu_selection through
//                the event loop afterwards; the pending entry was already
//                taken, so the click fell through as an unknown
//                `__mt_context__:*` command (sidebar Rename/Copy did
//                nothing). The command now waits up to
//                CONTEXT_MENU_SELECTION_GRACE for the late event.
//   - 2026-10-14 C-32: add Edit-menu "Copy as Structured Text"
//                (edit.copy-as-structured-text, no accelerator).
//   - 2026-10-15 C-38 N1: rename the macOS app-menu item "Preferences…"
//                → "Settings…" (id file.preferences, Cmd+, accelerator and
//                the openPreferences command unchanged — current HIG
//                naming). The macOS titlebar gear is hidden renderer-side,
//                so Mark › Settings… ⌘, is the sole macOS Settings entry.
//   - 2026-10-15 C-41 T-001: add View-menu Theme entries "Paper" and
//                "Ink" (window.change-theme-paper/-ink) — the brand
//                defaults; ids mirror the renderer command registry.
//   - 2026-10-15 C-41 T-002: drop the 13 retired theme entries from the
//                View-menu Theme submenu (kept family members only; the
//                six C-41 T-003 members join with that task) — the
//                renderer palette drops the same ids, so menu-consistency
//                stays green; stored preferences migrate renderer-side.
//   - 2026-10-16 C-51 T-007: add the View-menu Theme entries "Docs",
//                "Docs Dark", "macOS" and "macOS Dark"
//                (window.change-theme-{docs,docs-dark,macos,macos-dark};
//                docs/macos in the light group, the -dark members in the
//                dark group) — the renderer palette gains the same four
//                subcommands, so menu-consistency stays green.
//   - 2026-10-15 C-49 T-001: add View-menu "Zoom In" / "Zoom Out" /
//                "Actual Size" (view.zoom-in/-out/actual-size,
//                CmdOrCtrl+= / - / 0) — id-dispatched to the renderer
//                commands, which run the same preferences-store zoom
//                actions as the ⌘+/⌘−/⌘0 keys (unified fontSize zoom;
//                the palette percentage zoom file.zoom-* is retired).
//   - 2026-10-15 C-40 G-3: add Help-menu "Mark Guide" (help.guide, no
//                accelerator) — opens the localized guide document as a
//                temporary untitled tab via the renderer command registry
//                (id-dispatched, like tabs.cycleForward/Backward).
//   - 2026-10-15 C-48 T-001: add Help-menu "What's New" (help.whats-new,
//                every build — reopens the sheet) and "Rate Mark…"
//                (help.rate, App Store build on macOS only, mirroring
//                the m048 review capability; opens the store review
//                page through the renderer command).
//   - 2026-10-18 C-57: add Help-menu "Support Mark…" (help.support, no
//                accelerator, desktop builds only — cfg(not(app-store)),
//                mirroring the m048 support capability) — id-dispatched
//                to the renderer command that opens ko-fi.com/xronocode
//                in the browser (store builds ship no donation surface).
//   - 2026-10-15 C-40 T-003: add View-menu "Outline" check item
//                (view.outline, no accelerator) — toggles the «On this
//                page» outline rail through the renderer command and the
//                persisted outlineRailVisible preference (default on);
//                ⌘T remains Go to Heading (edit.go-to-heading).
//   - 2026-10-15 C-40 T-004: add View-menu "Status Bar" check item
//                (view.status-bar, no accelerator, default unchecked —
//                macOS default off; the renderer resolves the per-OS
//                default) and "Lock Document" (view.lock-document, plain
//                item, no accelerator) — both id-dispatched to the
//                renderer commands of the same ids. Add Edit-menu
//                "Copy as Markdown" (edit.copy-as-markdown, no
//                accelerator) — the raw-Markdown flavor of R-2's
//                copy-document tools, also in the palette and the tab
//                context menu.
//   - 2026-10-16 C-40 T-005 (F-MENU-WIRE-TAURI follow-up): native
//                View-menu checkmarks follow the real state. New
//                mt_menu_set_checked(id, checked) command finds a
//                CheckMenuItem RECURSIVELY through submenus (tauri 2's
//                Menu::get is top-level-only, which is why the old
//                mt_update_sidebar_menu never worked — store/layout.js
//                carried it as a known stub), restricted to the four
//                view ids (sidebar, tab bar, outline, status bar) so
//                the renderer cannot flip arbitrary items. The renderer
//                pushes the effective state at boot (after preferences
//                and layout hydrate) and on every later change via
//                util/menuChecks.js; mt_update_sidebar_menu reuses the
//                same walker.
// END_CHANGE_SUMMARY

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

const MT_CONTEXT_MENU_INVALID: &str = "MT_CONTEXT_MENU_INVALID";
const MT_CONTEXT_MENU_POPUP_FAILED: &str = "MT_CONTEXT_MENU_POPUP_FAILED";
const CONTEXT_MENU_EVENT_PREFIX: &str = "__mt_context__:";

static NEXT_CONTEXT_MENU_TOKEN: AtomicU64 = AtomicU64::new(1);
static PENDING_CONTEXT_MENUS: OnceLock<Mutex<HashMap<u64, PendingContextMenu>>> = OnceLock::new();

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ContextMenuAppearance {
    Pin,
    Unpin,
    Lock,
    Unlock,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ContextMenuItemSpec {
    pub id: Option<String>,
    pub label: Option<String>,
    #[serde(rename = "type")]
    pub item_type: Option<String>,
    pub enabled: Option<bool>,
    /// C-11: predefined native role ("cut" | "copy" | "paste" |
    /// "select_all") — OS-localized label, native enablement, and
    /// responder-chain action; the click is not reported to JS.
    pub role: Option<String>,
    pub appearance: Option<ContextMenuAppearance>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ContextMenuRole {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ValidatedContextMenuItem {
    Item {
        id: String,
        label: String,
        enabled: bool,
        appearance: Option<ContextMenuAppearance>,
    },
    Role(ContextMenuRole),
    Separator,
}

#[derive(Debug)]
struct PendingContextMenu {
    public_ids: Vec<String>,
    selected: Option<String>,
}

fn pending_context_menus() -> &'static Mutex<HashMap<u64, PendingContextMenu>> {
    PENDING_CONTEXT_MENUS.get_or_init(|| Mutex::new(HashMap::new()))
}

// START_CONTRACT: validate_context_menu_items
//   PURPOSE: Reject malformed or ambiguous renderer context-menu payloads before any native UI is built.
//   INPUTS: { items: Vec<ContextMenuItemSpec> - untrusted renderer menu rows }
//   OUTPUTS: { Result<Vec<ValidatedContextMenuItem>, String> - normalized native-menu rows or MT_CONTEXT_MENU_INVALID }
//   SIDE_EFFECTS: none
//   LINKS: docs/verification-plan.xml V-M-009 scenario-11
// END_CONTRACT: validate_context_menu_items
// START_BLOCK_VALIDATE_CONTEXT_MENU
fn validate_context_menu_items(
    items: Vec<ContextMenuItemSpec>,
) -> Result<Vec<ValidatedContextMenuItem>, String> {
    let mut validated = Vec::with_capacity(items.len());
    let mut seen_ids = HashSet::new();
    let mut actionable_count = 0usize;

    for item in items {
        if item.item_type.as_deref() == Some("separator") {
            validated.push(ValidatedContextMenuItem::Separator);
            continue;
        }
        if item.item_type.is_some() {
            return Err(format!(
                "{MT_CONTEXT_MENU_INVALID}: unsupported context-menu item type"
            ));
        }

        // C-11: predefined roles — id/label/enabled are ignored; the OS
        // supplies the localized label and enablement.
        if let Some(role) = item.role.as_deref() {
            let role = match role {
                "cut" => ContextMenuRole::Cut,
                "copy" => ContextMenuRole::Copy,
                "paste" => ContextMenuRole::Paste,
                "select_all" => ContextMenuRole::SelectAll,
                other => {
                    return Err(format!(
                        "{MT_CONTEXT_MENU_INVALID}: unsupported context-menu role `{other}`"
                    ))
                }
            };
            actionable_count += 1;
            validated.push(ValidatedContextMenuItem::Role(role));
            continue;
        }

        let id = item.id.unwrap_or_default().trim().to_string();
        let label = item.label.unwrap_or_default().trim().to_string();
        if id.is_empty() || label.is_empty() || id.len() > 128 || label.len() > 512 {
            return Err(format!(
                "{MT_CONTEXT_MENU_INVALID}: item id or label is empty or too long"
            ));
        }
        if !seen_ids.insert(id.clone()) {
            return Err(format!(
                "{MT_CONTEXT_MENU_INVALID}: duplicate context-menu item id"
            ));
        }

        actionable_count += 1;
        validated.push(ValidatedContextMenuItem::Item {
            id,
            label,
            enabled: item.enabled.unwrap_or(true),
            appearance: item.appearance,
        });
    }

    if actionable_count == 0 {
        return Err(format!(
            "{MT_CONTEXT_MENU_INVALID}: at least one actionable item is required"
        ));
    }

    Ok(validated)
}
// END_BLOCK_VALIDATE_CONTEXT_MENU

// START_BLOCK_SIDEBAR_CONTEXT_ICONS
// Each 16×16 alpha mask comes from the corresponding named symbol in the
// approved 2026-11-24 sidebar mock. The renderer can select only a known ID
// and one of the finite pin/lock states, never an asset path or icon bytes.
#[repr(usize)]
enum SidebarMenuGlyph {
    Close, CloseOthers, CloseSaved, CloseAll, Lock, Unlock, Split, Copy,
    Rename, Path, Reveal, Export, NewFile, NewFolder, Cut, Paste, Trash, Pin, PinSolid,
}

fn sidebar_menu_glyph(id: &str, appearance: Option<ContextMenuAppearance>) -> Option<SidebarMenuGlyph> {
    use ContextMenuAppearance::{Unlock, Unpin};
    use SidebarMenuGlyph as Glyph;
    Some(match (id, appearance) {
        ("pinFile", Some(Unpin)) => Glyph::PinSolid,
        ("pinFile", _) => Glyph::Pin,
        ("closeThisTab", _) => Glyph::Close,
        ("closeOtherTabs", _) => Glyph::CloseOthers,
        ("closeSavedTabs", _) => Glyph::CloseSaved,
        ("closeAllTabs", _) => Glyph::CloseAll,
        ("lockDocument", Some(Unlock)) => Glyph::Unlock,
        ("lockDocument", _) => Glyph::Lock,
        ("splitView", _) => Glyph::Split,
        ("copyAsMarkdown" | "copyAsHtml" | "copyAsStructuredText" | "copyMenuItem", _) => Glyph::Copy,
        ("renameFile" | "renameMenuItem", _) => Glyph::Rename,
        ("copyPath", _) => Glyph::Path,
        ("showInFolder" | "showInFolderMenuItem", _) => Glyph::Reveal,
        ("tabExportPdf" | "tabExportHtml" | "tabExportDocx", _) => Glyph::Export,
        ("newFileMenuItem", _) => Glyph::NewFile,
        ("newDirectoryMenuItem", _) => Glyph::NewFolder,
        ("cutMenuItem", _) => Glyph::Cut,
        ("pasteMenuItem", _) => Glyph::Paste,
        ("deleteMenuItem", _) => Glyph::Trash,
        _ => return None,
    })
}

impl SidebarMenuGlyph {
    fn image(self, dark: bool) -> tauri::image::Image<'static> {
        const SIZE: usize = 16;
        const PIXELS: usize = SIZE * SIZE;
        const MASKS: &[u8; PIXELS * (SidebarMenuGlyph::PinSolid as usize + 1)] =
            &include!("../icons/sidebar-context-menu-alpha.in");
        let offset = self as usize * PIXELS;
        let gray = if dark { 232 } else { 47 };
        let rgba = MASKS[offset..offset + PIXELS]
            .iter()
            .flat_map(|alpha| [gray, gray, gray, *alpha])
            .collect();
        tauri::image::Image::new_owned(rgba, SIZE as u32, SIZE as u32)
    }
}
// END_BLOCK_SIDEBAR_CONTEXT_ICONS

fn context_menu_native_id(token: u64, item_index: usize) -> String {
    format!("{CONTEXT_MENU_EVENT_PREFIX}{token}:{item_index}")
}

fn register_pending_context_menu(token: u64, public_ids: Vec<String>) {
    let mut pending = pending_context_menus()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    pending.insert(
        token,
        PendingContextMenu {
            public_ids,
            selected: None,
        },
    );
}

// START_BLOCK_AWAIT_CONTEXT_SELECTION
// The selected item's MenuEvent is delivered through the event loop after
// popup_at returns, so the pending entry must outlive the popup briefly.
// A dismissed menu never gets an event and resolves after the grace period.
const CONTEXT_MENU_SELECTION_GRACE: std::time::Duration = std::time::Duration::from_millis(250);
const CONTEXT_MENU_SELECTION_POLL: std::time::Duration = std::time::Duration::from_millis(5);

fn pending_context_menu_has_selection(token: u64) -> bool {
    let pending = pending_context_menus()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    pending
        .get(&token)
        .is_some_and(|entry| entry.selected.is_some())
}

async fn await_pending_context_menu(token: u64, grace: std::time::Duration) -> Option<String> {
    let deadline = tokio::time::Instant::now() + grace;
    while !pending_context_menu_has_selection(token) && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(CONTEXT_MENU_SELECTION_POLL).await;
    }
    take_pending_context_menu(token)
}
// END_BLOCK_AWAIT_CONTEXT_SELECTION

fn take_pending_context_menu(token: u64) -> Option<String> {
    let mut pending = pending_context_menus()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    pending.remove(&token).and_then(|entry| entry.selected)
}

// START_CONTRACT: capture_context_menu_selection
//   PURPOSE: Capture an internal dynamic context-menu event for its pending invoke instead of broadcasting it as an application command.
//   INPUTS: { native_id: &str - Tauri MenuId received by the global menu callback }
//   OUTPUTS: { bool - true only when the event belongs to a currently pending dynamic context menu }
//   SIDE_EFFECTS: Stores the corresponding public renderer item id in the pending-menu registry.
//   LINKS: docs/verification-plan.xml V-M-009 scenario-11
// END_CONTRACT: capture_context_menu_selection
// START_BLOCK_CAPTURE_CONTEXT_SELECTION
pub fn capture_context_menu_selection(native_id: &str) -> bool {
    let Some(encoded) = native_id.strip_prefix(CONTEXT_MENU_EVENT_PREFIX) else {
        return false;
    };
    let Some((token, item_index)) = encoded.split_once(':') else {
        return false;
    };
    let (Ok(token), Ok(item_index)) = (token.parse::<u64>(), item_index.parse::<usize>()) else {
        return false;
    };

    let mut pending = pending_context_menus()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(entry) = pending.get_mut(&token) else {
        return false;
    };
    let Some(public_id) = entry.public_ids.get(item_index) else {
        return false;
    };
    entry.selected = Some(public_id.clone());
    true
}
// END_BLOCK_CAPTURE_CONTEXT_SELECTION

/// A single menu item. `id` is the dispatch handle the renderer
/// receives via the `mt::menu-invoked` event AND the command-id used
/// in `src/renderer/src/commands/index.js`. `accelerator` is the
/// shortcut string per Tauri's parser ("CmdOrCtrl+S", "Cmd+Shift+O").
/// `command` is the v1.2.3-compatible command name retained for the
/// renderer's older command dispatcher; alpha+ uses `id` directly.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MenuItem {
    pub id: String,
    pub label: String,
    pub command: Option<String>,
    pub accelerator: Option<String>,
    pub items: Option<Vec<MenuItem>>,
}

/// Standard top-level menus for v2.0. Order matches v1.2.3 templates
/// (file → edit → view → help). On macOS a "Mark" application menu
/// prepends with About / Settings / Quit per HIG (C-38 N1: "Settings…",
/// current macOS naming; id file.preferences unchanged).
///
/// IDs use dashed convention so they map 1:1 to renderer command ids
/// (file.new-tab, file.open-folder, file.save-as, view.toggle-sidebar,
/// view.source-code-mode, etc) — the menu-bridge in main.js looks
/// them up directly in `src/renderer/src/commands/index.js`.
pub fn standard_menu() -> Vec<MenuItem> {
    vec![
        // macOS application menu — only on macOS.
        #[cfg(target_os = "macos")]
        MenuItem {
            id: "app".to_string(),
            label: "Mark".to_string(),
            command: None,
            accelerator: None,
            items: Some(vec![
                MenuItem {
                    id: "about".to_string(),
                    label: "About Mark".to_string(),
                    command: Some("about".to_string()),
                    accelerator: None,
                    items: None,
                },
                MenuItem {
                    id: "file.preferences".to_string(),
                    label: "Settings…".to_string(),
                    command: Some("openPreferences".to_string()),
                    accelerator: Some("Cmd+,".to_string()),
                    items: None,
                },
                MenuItem {
                    id: "file.quit".to_string(),
                    label: "Quit Mark".to_string(),
                    command: Some("quit".to_string()),
                    accelerator: Some("Cmd+Q".to_string()),
                    items: None,
                },
            ]),
        },
        MenuItem {
            id: "file".to_string(),
            label: "File".to_string(),
            command: None,
            accelerator: None,
            items: Some(vec![
                MenuItem {
                    id: "file.new-tab".to_string(),
                    label: "New Tab".to_string(),
                    command: Some("newTab".to_string()),
                    accelerator: Some("CmdOrCtrl+N".to_string()),
                    items: None,
                },
                MenuItem {
                    id: "file.new-window".to_string(),
                    label: "New Window".to_string(),
                    command: Some("newWindow".to_string()),
                    accelerator: Some("CmdOrCtrl+Shift+N".to_string()),
                    items: None,
                },
                MenuItem {
                    id: "file.open-file".to_string(),
                    label: "Open File…".to_string(),
                    command: Some("openFile".to_string()),
                    accelerator: Some("CmdOrCtrl+O".to_string()),
                    items: None,
                },
                // C-MULTI-SOURCE-WORKSPACE: explicit Add Folder… (appends
                // a workspace root) and Replace Workspace… (replaces the
                // root set) — id-dispatched to the renderer commands of
                // the same ids like their C-40/FIX-010 siblings; the
                // overloaded single "Open Folder…" item is retired.
                MenuItem {
                    id: "file.add-folder".to_string(),
                    label: "Add Folder…".to_string(),
                    command: None,
                    accelerator: Some("CmdOrCtrl+Shift+O".to_string()),
                    items: None,
                },
                MenuItem {
                    id: "file.replace-workspace".to_string(),
                    label: "Replace Workspace…".to_string(),
                    command: None,
                    accelerator: None,
                    items: None,
                },
                // C-52 R-1: reads the clipboard — a folder opens as the
                // workspace (replace), a Markdown file opens in a tab.
                MenuItem {
                    id: "file.open-from-clipboard".to_string(),
                    label: "Open from Clipboard".to_string(),
                    command: Some("openFromClipboard".to_string()),
                    accelerator: Some("Alt+CmdOrCtrl+V".to_string()),
                    items: None,
                },
                MenuItem {
                    id: "file.open-recent".to_string(),
                    label: "Open Recent".to_string(),
                    command: None,
                    accelerator: None,
                    // Submenu populated dynamically from M-017.
                    items: Some(vec![]),
                },
                MenuItem {
                    id: "file.save".to_string(),
                    label: "Save".to_string(),
                    command: Some("save".to_string()),
                    accelerator: Some("CmdOrCtrl+S".to_string()),
                    items: None,
                },
                MenuItem {
                    id: "file.save-as".to_string(),
                    label: "Save As…".to_string(),
                    command: Some("saveAs".to_string()),
                    accelerator: Some("CmdOrCtrl+Shift+S".to_string()),
                    items: None,
                },
                MenuItem {
                    id: "file.save-all".to_string(),
                    label: "Save All".to_string(),
                    command: Some("saveAll".to_string()),
                    accelerator: None,
                    items: None,
                },
                MenuItem {
                    id: "file.rename-file".to_string(),
                    label: "Rename…".to_string(),
                    command: Some("renameFile".to_string()),
                    accelerator: None,
                    items: None,
                },
                MenuItem {
                    id: "file.move-file".to_string(),
                    label: "Move To…".to_string(),
                    command: Some("moveFile".to_string()),
                    accelerator: None,
                    items: None,
                },
                MenuItem {
                    id: "file.close-tab".to_string(),
                    label: "Close Tab".to_string(),
                    command: Some("closeTab".to_string()),
                    accelerator: Some("CmdOrCtrl+W".to_string()),
                    items: None,
                },
                // C-FIX-009-RECENTLY-CLOSED: taxonomy parity with the
                // built menu's File › Reopen Closed Tab.
                MenuItem {
                    id: "file.reopen-closed-tab".to_string(),
                    label: "Reopen Closed Tab".to_string(),
                    command: Some("reopenClosedTab".to_string()),
                    accelerator: Some("Shift+CmdOrCtrl+T".to_string()),
                    items: None,
                },
                MenuItem {
                    id: "file.share".to_string(),
                    label: "Share…".to_string(),
                    command: Some("share".to_string()),
                    accelerator: None,
                    items: None,
                },
                MenuItem {
                    id: "file.print".to_string(),
                    label: "Print…".to_string(),
                    command: Some("print".to_string()),
                    accelerator: Some("CmdOrCtrl+P".to_string()),
                    items: None,
                },
                MenuItem {
                    id: "file.export-file-pdf".to_string(),
                    label: "Export to PDF…".to_string(),
                    command: Some("exportPdf".to_string()),
                    accelerator: None,
                    items: None,
                },
                MenuItem {
                    id: "file.export-file-html".to_string(),
                    label: "Export to HTML…".to_string(),
                    command: Some("exportHtml".to_string()),
                    accelerator: None,
                    items: None,
                },
                MenuItem {
                    id: "file.export-file-docx".to_string(),
                    label: "Export to Word…".to_string(),
                    command: Some("exportDocx".to_string()),
                    accelerator: None,
                    items: None,
                },
            ]),
        },
        MenuItem {
            id: "edit".to_string(),
            label: "Edit".to_string(),
            command: None,
            accelerator: None,
            items: Some(vec![
                MenuItem {
                    id: "edit.select-all".to_string(),
                    label: "Select All".to_string(),
                    command: Some("selectAll".to_string()),
                    accelerator: Some("CmdOrCtrl+A".to_string()),
                    items: None,
                },
                MenuItem {
                    id: "edit.find".to_string(),
                    label: "Find".to_string(),
                    command: Some("find".to_string()),
                    accelerator: Some("CmdOrCtrl+F".to_string()),
                    items: None,
                },
                MenuItem {
                    id: "edit.find-next".to_string(),
                    label: "Find Next".to_string(),
                    command: Some("findNext".to_string()),
                    accelerator: Some("CmdOrCtrl+G".to_string()),
                    items: None,
                },
                MenuItem {
                    id: "edit.find-previous".to_string(),
                    label: "Find Previous".to_string(),
                    command: Some("findPrevious".to_string()),
                    accelerator: Some("CmdOrCtrl+Shift+G".to_string()),
                    items: None,
                },
                MenuItem {
                    id: "edit.replace".to_string(),
                    label: "Replace".to_string(),
                    command: Some("replace".to_string()),
                    accelerator: Some("CmdOrCtrl+H".to_string()),
                    items: None,
                },
                MenuItem {
                    id: "edit.find-in-folder".to_string(),
                    label: "Find in Folder".to_string(),
                    command: Some("findInFolder".to_string()),
                    accelerator: Some("CmdOrCtrl+Shift+F".to_string()),
                    items: None,
                },
            ]),
        },
        MenuItem {
            id: "view".to_string(),
            label: "View".to_string(),
            command: None,
            accelerator: None,
            items: Some(vec![
                // FIX-SIDEBAR-BOLD-CONFLICT: plain CmdOrCtrl+B belongs to
                // bold text in the editor (the format picker advertises it);
                // the native menu was intercepting the chord before the
                // webview could apply strong emphasis.
                MenuItem {
                    id: "view.toggle-sidebar".to_string(),
                    label: "Toggle Sidebar".to_string(),
                    command: Some("toggleSidebar".to_string()),
                    accelerator: Some("CmdOrCtrl+Shift+B".to_string()),
                    items: None,
                },
                MenuItem {
                    id: "view.toggle-tabbar".to_string(),
                    label: "Toggle Tab Bar".to_string(),
                    command: Some("toggleTabBar".to_string()),
                    accelerator: None,
                    items: None,
                },
                MenuItem {
                    id: "view.open-documents".to_string(),
                    label: "Open documents".to_string(),
                    command: None,
                    accelerator: None,
                    items: None,
                },
                // C-40 T-003: View › Outline toggles the «On this page»
                // outline rail — id-dispatched to the renderer view.outline
                // command (persisted outlineRailVisible preference). No
                // accelerator: ⌘T is Go to Heading (edit.go-to-heading).
                MenuItem {
                    id: "view.outline".to_string(),
                    label: "Outline".to_string(),
                    command: None,
                    accelerator: None,
                    items: None,
                },
                // C-40 T-004: View › Status Bar toggles the optional
                // status bar — id-dispatched to the renderer
                // view.status-bar command (persisted statusBarVisibility
                // preference; default off on macOS, on elsewhere).
                MenuItem {
                    id: "view.status-bar".to_string(),
                    label: "Status Bar".to_string(),
                    command: None,
                    accelerator: None,
                    items: None,
                },
                #[cfg(target_os = "macos")]
                MenuItem {
                    id: "view.command-palette".to_string(),
                    label: "Command Palette…".to_string(),
                    command: None,
                    accelerator: Some("Cmd+Shift+P".to_string()),
                    items: None,
                },
                // FIX-021: View › Standard View — the one-click full reset
                // the titlebar chip menu's Standard row performs (owner
                // amendment of 2026-10-27), reachable from the native
                // menu. Id-dispatched to the renderer view.standard-mode
                // command, which reuses the five shipped toggles; no
                // accelerator — the chip menu's Standard carries none.
                MenuItem {
                    id: "view.standard-mode".to_string(),
                    label: "Standard View".to_string(),
                    command: None,
                    accelerator: None,
                    items: None,
                },
                MenuItem {
                    id: "view.source-code-mode".to_string(),
                    label: "Source Code Mode".to_string(),
                    command: Some("toggleSourceMode".to_string()),
                    accelerator: Some("CmdOrCtrl+Alt+S".to_string()),
                    items: None,
                },
                MenuItem {
                    id: "view.split-view".to_string(),
                    label: "Split View".to_string(),
                    command: Some("toggleSplitView".to_string()),
                    accelerator: Some("CmdOrCtrl+Alt+\\".to_string()),
                    items: None,
                },
                // C-40 T-004: View › Lock Document toggles the per-tab
                // read-only lock — id-dispatched to the renderer
                // view.lock-document command (no accelerator; the lock
                // is also reachable from the palette and the tab
                // context menu).
                MenuItem {
                    id: "view.lock-document".to_string(),
                    label: "Lock Document".to_string(),
                    command: None,
                    accelerator: None,
                    items: None,
                },
                MenuItem {
                    id: "view.typewriter-mode".to_string(),
                    label: "Typewriter Mode".to_string(),
                    command: Some("toggleTypewriter".to_string()),
                    accelerator: None,
                    items: None,
                },
                MenuItem {
                    id: "view.focus-mode".to_string(),
                    label: "Focus Mode".to_string(),
                    command: Some("toggleFocus".to_string()),
                    accelerator: None,
                    items: None,
                },
                MenuItem {
                    id: "view.diff-mode".to_string(),
                    label: "Diff Mode".to_string(),
                    command: Some("toggleDiffMode".to_string()),
                    accelerator: Some("CmdOrCtrl+D".to_string()),
                    items: None,
                },
                // C-49: unified zoom — id-dispatched only (like tab cycling):
                // the menu-bridge routes view.zoom-in/out/actual-size to the
                // renderer command registry, which runs the same preferences
                // zoom actions as the ⌘+/⌘−/⌘0 keys.
                MenuItem {
                    id: "view.zoom-in".to_string(),
                    label: "Zoom In".to_string(),
                    command: None,
                    accelerator: Some("CmdOrCtrl+=".to_string()),
                    items: None,
                },
                MenuItem {
                    id: "view.zoom-out".to_string(),
                    label: "Zoom Out".to_string(),
                    command: None,
                    accelerator: Some("CmdOrCtrl+-".to_string()),
                    items: None,
                },
                MenuItem {
                    id: "view.actual-size".to_string(),
                    label: "Actual Size".to_string(),
                    command: None,
                    accelerator: Some("CmdOrCtrl+0".to_string()),
                    items: None,
                },
                // C-PAGE-WIDTH-TABLES T-010 (spec R-13): View › Page Width —
                // the width surfacing beyond the titlebar panel. Four preset
                // rows carry the checkmarks (renderer-synced through
                // mt_menu_set_checked, following the EFFECTIVE value —
                // document entry > global setting); Custom… opens the
                // panel. All five ids dispatch to the renderer commands of
                // the same ids — id-dispatched only, no accelerator.
                MenuItem {
                    id: "view.page-width".to_string(),
                    label: "Page Width".to_string(),
                    command: None,
                    accelerator: None,
                    items: Some(vec![
                        MenuItem {
                            id: "view.page-width.compact".to_string(),
                            label: "Compact 60 ch".to_string(),
                            command: None,
                            accelerator: None,
                            items: None,
                        },
                        MenuItem {
                            id: "view.page-width.standard".to_string(),
                            label: "Standard 80 ch".to_string(),
                            command: None,
                            accelerator: None,
                            items: None,
                        },
                        MenuItem {
                            id: "view.page-width.wide".to_string(),
                            label: "Wide 110 ch".to_string(),
                            command: None,
                            accelerator: None,
                            items: None,
                        },
                        MenuItem {
                            id: "view.page-width.full".to_string(),
                            label: "Full window".to_string(),
                            command: None,
                            accelerator: None,
                            items: None,
                        },
                        MenuItem {
                            id: "view.page-width.custom".to_string(),
                            label: "Custom…".to_string(),
                            command: None,
                            accelerator: None,
                            items: None,
                        },
                    ]),
                },
                MenuItem {
                    id: "view.theme".to_string(),
                    label: "Theme".to_string(),
                    command: None,
                    accelerator: None,
                    items: Some(vec![]), // populated from prefs
                },
            ]),
        },
        MenuItem {
            id: "window".to_string(),
            label: "Window".to_string(),
            command: None,
            accelerator: None,
            items: Some(vec![
                MenuItem {
                    id: "tabs.cycleForward".to_string(),
                    label: "Select Next Tab".to_string(),
                    command: None,
                    accelerator: Some("Ctrl+Tab".to_string()),
                    items: None,
                },
                MenuItem {
                    id: "tabs.cycleBackward".to_string(),
                    label: "Select Previous Tab".to_string(),
                    command: None,
                    accelerator: Some("Ctrl+Shift+Tab".to_string()),
                    items: None,
                },
                MenuItem {
                    id: "window.minimize".to_string(),
                    label: "Minimize".to_string(),
                    command: Some("minimize".to_string()),
                    accelerator: Some("CmdOrCtrl+M".to_string()),
                    items: None,
                },
                MenuItem {
                    id: "window.toggle-full-screen".to_string(),
                    label: "Toggle Full Screen".to_string(),
                    command: Some("toggleFullScreen".to_string()),
                    accelerator: Some("Ctrl+CmdOrCtrl+F".to_string()),
                    items: None,
                },
            ]),
        },
        MenuItem {
            id: "help".to_string(),
            label: "Help".to_string(),
            command: None,
            accelerator: None,
            items: Some(vec![
                MenuItem {
                    id: "docs.user-guide".to_string(),
                    label: "Documentation".to_string(),
                    command: Some("openDocs".to_string()),
                    accelerator: None,
                    items: None,
                },
                // C-40 G-3: opens the localized in-app guide document as a
                // temporary tab — id-dispatched only (no legacy v1 command).
                MenuItem {
                    id: "help.guide".to_string(),
                    label: "Mark Guide".to_string(),
                    command: None,
                    accelerator: None,
                    items: None,
                },
                // C-48: reopens the What's New sheet any time (all builds).
                MenuItem {
                    id: "help.whats-new".to_string(),
                    label: "What's New".to_string(),
                    command: Some("openWhatsNew".to_string()),
                    accelerator: None,
                    items: None,
                },
                // C-48: Rate Mark… — App Store build on macOS only (the
                // m048 `review` capability gates the renderer side).
                #[cfg(all(feature = "app-store", target_os = "macos"))]
                MenuItem {
                    id: "help.rate".to_string(),
                    label: "Rate Mark…".to_string(),
                    command: Some("rateMark".to_string()),
                    accelerator: None,
                    items: None,
                },
                // C-57: Support Mark… — desktop builds only (the m048
                // `support` capability gates the renderer side); opens
                // ko-fi.com/xronocode — id-dispatched only.
                #[cfg(not(feature = "app-store"))]
                MenuItem {
                    id: "help.support".to_string(),
                    label: "Support Mark…".to_string(),
                    command: None,
                    accelerator: None,
                    items: None,
                },
                #[cfg(not(feature = "app-store"))]
                MenuItem {
                    id: "file.check-update".to_string(),
                    label: "Check for Updates…".to_string(),
                    command: Some("checkForUpdates".to_string()),
                    accelerator: None,
                    items: None,
                },
                // C-UPDATER-ROLLBACK: one-step rollback — the native item
                // exists only when a valid snapshot set exists at menu
                // build; id-dispatched only (the renderer opens the
                // shared confirmation card). English label per the m009
                // convention (app-specific labels are not localized).
                #[cfg(not(feature = "app-store"))]
                MenuItem {
                    id: "help.rollback".to_string(),
                    label: "Roll Back to Mark {version}…".to_string(),
                    command: None,
                    accelerator: None,
                    items: None,
                },
            ]),
        },
    ]
}

/// Tauri command exposing the menu structure to the renderer. Renderer
/// uses this to build the in-window menu UI (sidebar, command palette
/// search, breadcrumb). Native OS menu rendering happens in
/// `build_native_menu`.
#[tauri::command]
pub async fn mt_menu_taxonomy() -> Result<Vec<MenuItem>, String> {
    Ok(standard_menu())
}

// ─────────────────────────────────────────────────────────────────────
// START_BLOCK build_native_menu
// PURPOSE:    Construct the Tauri Menu<R> wired to the macOS app
//             menu bar (and falls back to in-window menu on Linux/
//             Windows). Wire this from main.rs setup() via
//             app.set_menu(menu)?.
// MENU EVENTS: each .item() with `with_id(...)` becomes a MenuId that
//             on_menu_event will receive; main.rs forwards by id via
//             `mt::menu-invoked` event broadcast.
// EDIT BASICS: undo/redo use explicit IDs and renderer dispatch because
//             the macOS responder chain cannot reach Muya history;
//             cut/copy/paste remain predefined responder-chain items.
// ─────────────────────────────────────────────────────────────────────

/// Build the native application menu. Call once in Builder.setup with
/// `app.set_menu(m009_menu::build_native_menu(app.handle())?)`.
///
/// Returns a `Menu<R>` ready to be installed. Errors propagate from
/// MenuItemBuilder/SubmenuBuilder construction (rare — typically
/// indicates a Tauri runtime startup problem).
pub fn build_native_menu<R: tauri::Runtime>(
    handle: &tauri::AppHandle<R>,
) -> tauri::Result<tauri::menu::Menu<R>> {
    use tauri::menu::{MenuBuilder, MenuItemBuilder, SubmenuBuilder};
    use tauri::Manager;

    let tab_bar_checked = handle.state::<crate::m005_prefs::PrefsState>().startup_tab_bar_visibility();

    // ── File menu ────────────────────────────────────────────────────
    let file_submenu = SubmenuBuilder::with_id(handle, "file", "File")
        .item(
            &MenuItemBuilder::with_id("file.new-tab", "New Tab")
                .accelerator("CmdOrCtrl+N")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("file.new-window", "New Window")
                .accelerator("CmdOrCtrl+Shift+N")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("file.open-file", "Open File…")
                .accelerator("CmdOrCtrl+O")
                .build(handle)?,
        )
        // C-MULTI-SOURCE-WORKSPACE: File › Add Folder… (⌘⇧O / Ctrl+Shift+O)
        // appends a workspace root; File › Replace Workspace… replaces the
        // root set (dirty-guarded in the renderer). Both dispatch their id
        // through the renderer menu bridge.
        .item(
            &MenuItemBuilder::with_id("file.add-folder", "Add Folder…")
                .accelerator("CmdOrCtrl+Shift+O")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("file.replace-workspace", "Replace Workspace…")
                .build(handle)?,
        )
        // C-52 R-1: File › Open from Clipboard (⌥⌘V / Ctrl+Alt+V) —
        // dispatched by id to the renderer command like its siblings.
        .item(
            &MenuItemBuilder::with_id("file.open-from-clipboard", "Open from Clipboard")
                .accelerator("Alt+CmdOrCtrl+V")
                .build(handle)?,
        )
        .separator()
        .item(
            &MenuItemBuilder::with_id("file.save", "Save")
                .accelerator("CmdOrCtrl+S")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("file.save-as", "Save As…")
                .accelerator("CmdOrCtrl+Shift+S")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("file.save-all", "Save All")
                .build(handle)?,
        )
        .separator()
        .item(
            &MenuItemBuilder::with_id("file.rename-file", "Rename…")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("file.move-file", "Move To…")
                .build(handle)?,
        )
        .separator()
        .item(
            &MenuItemBuilder::with_id("file.close-tab", "Close Tab")
                .accelerator("CmdOrCtrl+W")
                .build(handle)?,
        )
        .item(
            // C-FIX-009-RECENTLY-CLOSED: reopens the newest closed-tab
            // history entry; the renderer command owns the empty-history
            // no-op semantics.
            &MenuItemBuilder::with_id("file.reopen-closed-tab", "Reopen Closed Tab")
                .accelerator("Shift+CmdOrCtrl+T")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("file.share", "Share…")
                .build(handle)?,
        )
        .separator()
        .item(
            &MenuItemBuilder::with_id("file.print", "Print…")
                .accelerator("CmdOrCtrl+P")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("file.export-file-pdf", "Export to PDF…")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("file.export-file-html", "Export to HTML…")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("file.export-file-docx", "Export to Word…")
                .build(handle)?,
        )
        .separator()
        .item(
            &SubmenuBuilder::new(handle, "Line Ending")
                .item(
                    &tauri::menu::CheckMenuItemBuilder::with_id("file.line-ending-lf", "LF")
                        .checked(true)
                        .build(handle)?,
                )
                .item(
                    &tauri::menu::CheckMenuItemBuilder::with_id("file.line-ending-crlf", "CRLF")
                        .checked(false)
                        .build(handle)?,
                )
                .build()?,
        );

    #[cfg(not(target_os = "macos"))]
    let file_submenu = file_submenu.separator().item(
        &MenuItemBuilder::with_id("file.quit", "Quit Mark").build(handle)?,
    );

    let file_submenu = file_submenu.build()?;

    // ── Edit menu ────────────────────────────────────────────────────
    let edit_submenu = SubmenuBuilder::new(handle, "Edit")
        .item(
            &MenuItemBuilder::with_id("edit.undo", "Undo")
                .accelerator("CmdOrCtrl+Z")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("edit.redo", "Redo")
                .accelerator("CmdOrCtrl+Shift+Z")
                .build(handle)?,
        )
        .separator()
        .cut()
        .copy()
        .paste()
        .item(
            &MenuItemBuilder::with_id("edit.copy-as-html", "Copy as HTML")
                .accelerator("CmdOrCtrl+Shift+C")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("edit.copy-as-plain-text", "Copy as Plain Text")
                .accelerator("CmdOrCtrl+Alt+Shift+C")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("edit.copy-as-structured-text", "Copy as Structured Text")
                .build(handle)?,
        )
        .item(
            // C-40 T-004: raw-Markdown clipboard write (selection or whole
            // document) — id-dispatched to the renderer command, like its
            // HTML/plain/structured siblings; no accelerator.
            &MenuItemBuilder::with_id("edit.copy-as-markdown", "Copy as Markdown")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("edit.select-all", "Select All")
                .accelerator("CmdOrCtrl+A")
                .build(handle)?,
        )
        .separator()
        .item(
            &MenuItemBuilder::with_id("edit.find", "Find")
                .accelerator("CmdOrCtrl+F")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("edit.find-next", "Find Next")
                .accelerator("CmdOrCtrl+G")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("edit.find-previous", "Find Previous")
                .accelerator("CmdOrCtrl+Shift+G")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("edit.go-to-heading", "Go to Heading…")
                .accelerator("CmdOrCtrl+T")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("edit.format-document", "Format Document")
                .accelerator("Shift+Alt+F")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("edit.replace", "Replace")
                .accelerator("CmdOrCtrl+H")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("edit.find-in-folder", "Find in Folder")
                .accelerator("CmdOrCtrl+Shift+F")
                .build(handle)?,
        )
        .build()?;

    // ── View menu ────────────────────────────────────────────────────
    // C-41 T-002: the theme submenu lists the kept family members only —
    // the 13 retired ids are gone (stored preferences migrate renderer-side
    // via util/themeMigration.js); the six C-41 T-003 members join with
    // that task. Ids match the renderer command registry
    // (window.change-theme-*) enforced by menu-consistency tests.
    // C-41 T-003: six new family members — one-light, alucard, nord-light,
    // kanagawa-lotus (light group), graphite-dark, ulysses-dark (dark group).
    // C-51 T-007: the Docs and macOS family members (docs, macos light;
    // docs-dark, macos-dark dark).
    let theme_submenu = SubmenuBuilder::new(handle, "Theme")
        .items(&[
            &MenuItemBuilder::with_id("window.change-theme-paper", "Paper").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-ink", "Ink").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-docs", "Docs").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-macos", "macOS").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-github", "GitHub").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-graphite", "Graphite").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-graphite-dark", "Graphite Dark").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-ulysses", "Ulysses").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-ulysses-dark", "Ulysses Dark").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-alucard", "Alucard").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-ayu-light", "Ayu Light").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-catppuccin-latte", "Catppuccin Latte").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-everforest-light", "Everforest Light").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-gruvbox-light", "Gruvbox Light").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-kanagawa-lotus", "Kanagawa Lotus").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-nord-light", "Nord Light").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-one-light", "One Light").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-rose-pine-dawn", "Rosé Pine Dawn").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-solarized-light", "Solarized Light").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-tokyo-night-light", "Tokyo Night Light").build(handle)?,
        ])
        .separator()
        .items(&[
            &MenuItemBuilder::with_id("window.change-theme-docs-dark", "Docs Dark").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-macos-dark", "macOS Dark").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-github-dark", "GitHub Dark").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-one-dark", "One Dark").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-ayu-dark", "Ayu Dark").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-catppuccin-mocha", "Catppuccin Mocha").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-dracula", "Dracula").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-everforest-dark", "Everforest Dark").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-gruvbox-dark", "Gruvbox Dark").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-kanagawa", "Kanagawa").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-nord", "Nord").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-rose-pine", "Rosé Pine").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-solarized-dark", "Solarized Dark").build(handle)?,
            &MenuItemBuilder::with_id("window.change-theme-tokyo-night", "Tokyo Night").build(handle)?,
        ])
        .build()?;

    // C-PAGE-WIDTH-TABLES T-010: View › Page Width — four preset
    // CheckMenuItems (built unchecked; the renderer pushes the effective
    // value through mt_menu_set_checked / util/menuChecks.js at boot and
    // on every later width change) plus the plain Custom… item that opens
    // the quick-settings panel. English labels per the m009 convention.
    let page_width_submenu = SubmenuBuilder::new(handle, "Page Width")
        .items(&[
            &tauri::menu::CheckMenuItemBuilder::with_id(
                "view.page-width.compact",
                "Compact 60 ch",
            )
            .checked(false)
            .build(handle)?,
            &tauri::menu::CheckMenuItemBuilder::with_id(
                "view.page-width.standard",
                "Standard 80 ch",
            )
            .checked(false)
            .build(handle)?,
            &tauri::menu::CheckMenuItemBuilder::with_id(
                "view.page-width.wide",
                "Wide 110 ch",
            )
            .checked(false)
            .build(handle)?,
            &tauri::menu::CheckMenuItemBuilder::with_id(
                "view.page-width.full",
                "Full window",
            )
            .checked(false)
            .build(handle)?,
            &MenuItemBuilder::with_id("view.page-width.custom", "Custom…").build(handle)?,
        ])
        .build()?;

    let view_submenu = SubmenuBuilder::with_id(handle, "view", "View")
        .item(
            &tauri::menu::CheckMenuItemBuilder::with_id("view.toggle-sidebar", "Toggle Sidebar")
                .checked(true)
                .accelerator("CmdOrCtrl+B")
                .build(handle)?,
        )
        .item(
            &tauri::menu::CheckMenuItemBuilder::with_id("view.toggle-tabbar", "Toggle Tab Bar")
                .checked(tab_bar_checked)
                .build(handle)?,
        )
        .item(&MenuItemBuilder::with_id("view.open-documents", "Open documents").build(handle)?)
        .item(
            // C-40 T-003: the «On this page» outline rail (default on —
            // matches the renderer's outlineRailVisible default). The
            // checkmark re-syncs from stored prefs and later toggles via
            // mt_menu_set_checked + util/menuChecks.js (C-40 T-005, the
            // F-MENU-WIRE-TAURI follow-up). Id-dispatched to the
            // renderer view.outline command; ⌘T stays Go to Heading.
            &tauri::menu::CheckMenuItemBuilder::with_id("view.outline", "Outline")
                .checked(true)
                .build(handle)?,
        )
        .item(
            // C-40 T-004: the optional status bar. The native app menu is
            // macOS-only, where the default is off (Windows/Linux default
            // on — the renderer resolves the per-OS default). The
            // checkmark re-syncs from stored prefs and later toggles via
            // mt_menu_set_checked + util/menuChecks.js (C-40 T-005, the
            // F-MENU-WIRE-TAURI follow-up). Id-dispatched to the renderer
            // view.status-bar command.
            &tauri::menu::CheckMenuItemBuilder::with_id("view.status-bar", "Status Bar")
                .checked(false)
                .build(handle)?,
        );

    #[cfg(target_os = "macos")]
    let view_submenu = view_submenu.item(
        // FIX-010: macOS-only until the owner separately authorizes
        // Windows/Linux scope. Native and renderer paths share this id.
        &MenuItemBuilder::with_id("view.command-palette", "Command Palette…")
            .accelerator("Cmd+Shift+P")
            .build(handle)?,
    );

    let view_submenu = view_submenu
        .separator()
        .item(
            // FIX-021: the chip menu's one-click Standard full reset
            // (view + both writing modes), reached through the native
            // View menu. Plain item, like the five mode toggles below —
            // the renderer's view.standard-mode command decides what to
            // turn off by reading the live flags.
            &MenuItemBuilder::with_id("view.standard-mode", "Standard View")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("view.source-code-mode", "Source Code Mode")
                .accelerator("CmdOrCtrl+Alt+S")
                .build(handle)?,
        )
        .item(
            // C-29: Split View (source + rendered side by side) for the
            // current tab. Cmd+Backslash stays the in-editor sidebar toggle.
            &MenuItemBuilder::with_id("view.split-view", "Split View")
                .accelerator("CmdOrCtrl+Alt+\\")
                .build(handle)?,
        )
        .item(
            // C-40 T-004: per-tab read-only lock. Plain item (not a check
            // item): the lock state is per-tab and lives in the renderer —
            // the tab's lock badge is the state indicator. Id-dispatched to
            // the renderer view.lock-document command.
            &MenuItemBuilder::with_id("view.lock-document", "Lock Document")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("view.typewriter-mode", "Typewriter Mode")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("view.focus-mode", "Focus Mode")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("view.diff-mode", "Diff Mode")
                .accelerator("CmdOrCtrl+D")
                .build(handle)?,
        )
        .separator()
        // C-49: unified zoom — ids dispatch to the renderer commands
        // view.zoom-in/out/actual-size (menu-bridge → preferences store
        // zoom actions, same code as the ⌘+/⌘−/⌘0 keys). The native menu
        // claims the accelerators, so the keys never double-apply.
        .item(
            &MenuItemBuilder::with_id("view.zoom-in", "Zoom In")
                .accelerator("CmdOrCtrl+=")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("view.zoom-out", "Zoom Out")
                .accelerator("CmdOrCtrl+-")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("view.actual-size", "Actual Size")
                .accelerator("CmdOrCtrl+0")
                .build(handle)?,
        )
        .separator()
        // C-PAGE-WIDTH-TABLES T-010: the Page Width presets ride the same
        // renderer dispatch as the zoom trio (menu-bridge → renderer
        // commands view.page-width.*); the checkmarks follow the effective
        // value through mt_menu_set_checked.
        .item(&page_width_submenu)
        .item(&theme_submenu)
        .build()?;

    // ── Window menu ──────────────────────────────────────────────────
    let window_submenu = SubmenuBuilder::new(handle, "Window")
        .item(
            &MenuItemBuilder::with_id("tabs.cycleForward", "Select Next Tab")
                .accelerator("Ctrl+Tab")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("tabs.cycleBackward", "Select Previous Tab")
                .accelerator("Ctrl+Shift+Tab")
                .build(handle)?,
        )
        .separator()
        .item(
            &MenuItemBuilder::with_id("window.minimize", "Minimize")
                .accelerator("CmdOrCtrl+M")
                .build(handle)?,
        )
        .item(
            &MenuItemBuilder::with_id("window.toggle-full-screen", "Toggle Full Screen")
                .accelerator("Ctrl+CmdOrCtrl+F")
                .build(handle)?,
        )
        .build()?;

    // ASC 2.4.5(vii): App Store builds hide the update item entirely.
    #[cfg(feature = "app-store")]
    fn cfg_helper_check_update<R: tauri::Runtime>(
        handle: &tauri::AppHandle<R>,
    ) -> tauri::Result<tauri::menu::MenuItem<R>> {
        MenuItemBuilder::with_id("help.update-hidden", "").build(handle)
    }
    #[cfg(not(feature = "app-store"))]
    fn cfg_helper_check_update<R: tauri::Runtime>(
        handle: &tauri::AppHandle<R>,
    ) -> tauri::Result<tauri::menu::MenuItem<R>> {
        MenuItemBuilder::with_id("file.check-update", "Check for Updates…").build(handle)
    }

    // C-UPDATER-ROLLBACK: the rollback item exists only when a valid
    // snapshot set exists at menu build (boot reconciliation has already
    // run); otherwise a hidden placeholder keeps the builder shape
    // uniform — mirroring the update-hidden pattern above.
    #[cfg(feature = "app-store")]
    fn cfg_helper_rollback<R: tauri::Runtime>(
        handle: &tauri::AppHandle<R>,
    ) -> tauri::Result<tauri::menu::MenuItem<R>> {
        MenuItemBuilder::with_id("help.rollback-hidden", "").build(handle)
    }
    #[cfg(not(feature = "app-store"))]
    fn cfg_helper_rollback<R: tauri::Runtime>(
        handle: &tauri::AppHandle<R>,
    ) -> tauri::Result<tauri::menu::MenuItem<R>> {
        if let Some((_, m)) = crate::m068_rollback::load_valid_live(env!("CARGO_PKG_VERSION")) {
            let label = format!("Roll Back to Mark {}…", m.previous_version);
            MenuItemBuilder::with_id("help.rollback", &label).build(handle)
        } else {
            MenuItemBuilder::with_id("help.rollback-hidden", "").build(handle)
        }
    }

    // ── Help menu ────────────────────────────────────────────────────
    // ASC 2.2: the App Store build must not surface "-beta" — take the
    // version from the tauri package info (mas.conf overlay carries the
    // clean numeric version); desktop keeps the full Cargo string.
    let version_label = {
        #[cfg(feature = "app-store")]
        {
            format!("Version {}", handle.package_info().version)
        }
        #[cfg(not(feature = "app-store"))]
        {
            format!("Version {}", env!("CARGO_PKG_VERSION"))
        }
    };
    // C-48: What's New (reopen the sheet) ships in every build; Rate
    // Mark… exists only where the system rating sheet exists (App Store
    // build on macOS — mirrors the m048 `review` capability). The cfg
    // reassignment pattern matches the macOS app-menu block below.
    #[cfg_attr(
        not(all(feature = "app-store", target_os = "macos")),
        allow(unused_mut)
    )]
    let mut help_submenu = SubmenuBuilder::new(handle, "Help")
        .text("help.version", &version_label)
        .separator()
        .item(&MenuItemBuilder::with_id("docs.user-guide", "Documentation").build(handle)?)
        // C-40 G-3: Mark Guide opens the localized guide document as a
        // temporary untitled tab in the renderer (help.guide command).
        .item(&MenuItemBuilder::with_id("help.guide", "Mark Guide").build(handle)?)
        .item(&MenuItemBuilder::with_id("help.whats-new", "What's New").build(handle)?)
        // ASC 2.4.5(vii): no update checks in the App Store build —
        // the store owns updates. Desktop keeps the in-app updater.
        .item(
            &cfg_helper_check_update(handle)?,
        )
        // C-UPDATER-ROLLBACK: one-step rollback when a snapshot exists.
        .item(
            &cfg_helper_rollback(handle)?,
        );

    // C-57: Support Mark… ships only in desktop builds (the m048
    // `support` capability gates the renderer side) — no donation
    // surface in store builds.
    #[cfg(not(feature = "app-store"))]
    {
        help_submenu = help_submenu.item(
            &MenuItemBuilder::with_id("help.support", "Support Mark…").build(handle)?,
        );
    }

    #[cfg(all(feature = "app-store", target_os = "macos"))]
    {
        help_submenu = help_submenu.item(
            &MenuItemBuilder::with_id("help.rate", "Rate Mark…").build(handle)?,
        );
    }

    let help_submenu = help_submenu.build()?;

    // ── Top-level builder; macOS prepends app menu ───────────────────
    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut top = MenuBuilder::new(handle);

    #[cfg(target_os = "macos")]
    {
        // IDs use renderer-command convention so menu-bridge dispatches
        // them via the existing static command list. Tauri's predefined
        // .about() / .quit() are NOT used here because we want clicks
        // routed through MenuInvoked → renderer (consistent dispatch
        // path for telemetry + extensibility).
        let app_submenu = SubmenuBuilder::new(handle, "Mark")
            .item(&MenuItemBuilder::with_id("about", "About Mark").build(handle)?)
            .separator()
            .item(
                &MenuItemBuilder::with_id("file.preferences", "Settings…")
                    .accelerator("Cmd+,")
                    .build(handle)?,
            )
            .separator()
            .services()
            .separator()
            .hide()
            .hide_others()
            .show_all()
            .separator()
            // C-MULTI-SOURCE-WORKSPACE fix wave: CUSTOM quit item
            // dispatching the renderer's guarded file.quit (QUIT_APP —
            // Save & Quit / Don't Save / stay). The previously used
            // predefined `.quit()` was assumed to fire each window's
            // CloseRequested before terminate; probed 2026-10-22 it
            // does NOT (instant exit, zero lifecycle markers, unsaved
            // tabs dropped). The W4 note that macOS ignores a custom
            // Cmd+Q accelerator is re-tested in the fix-wave
            // verification; the click path works regardless.
            .item(
                &MenuItemBuilder::with_id("file.quit", "Quit Mark")
                    .accelerator("CmdOrCtrl+Q")
                    .build(handle)?,
            )
            .build()?;
        top = top.item(&app_submenu);
    }

    top.item(&file_submenu)
        .item(&edit_submenu)
        .item(&view_submenu)
        .item(&window_submenu)
        .item(&help_submenu)
        .build()
}

// END_BLOCK build_native_menu

pub(crate) fn dispatch_application_menu(
    app: &tauri::AppHandle,
    command: &str,
    origin: Option<&crate::m001_editor_windows::EditorTarget>,
) {
    use tauri::Manager;

    let editors = app.state::<crate::m001_editor_windows::EditorWindows>();
    if origin.is_some_and(|editor| editors.ready_target(editor.label()).as_ref() != Some(editor)) {
        return;
    }
    if command == "file.new-window" {
        let handle = app.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(error) = crate::m_v1_compat::mt_cmd_new_editor_window(handle).await {
                safe_eprintln!("[menu][new_window][BLOCK_CREATE_FAILED reason={error}]");
            }
        });
        return;
    }
    if command == "file.quit" {
        let quit = crate::m001_save_close::run_application_quit(app.clone());
        tauri::async_runtime::spawn(async move {
            if let Err(error) = quit.await {
                safe_eprintln!("[menu][quit][BLOCK_QUIT_FAILED reason={error}]");
            }
        });
        return;
    }
    if command == "file.preferences" {
        let handle = app.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(error) = crate::m_v1_compat::mt_open_setting_window(handle).await {
                safe_eprintln!("[menu][settings][BLOCK_OPEN_FAILED reason={error}]");
            }
        });
        return;
    }

    if origin.is_none() {
        if let Some(settings) = app.get_webview_window("settings").filter(|window| window.is_focused().unwrap_or(false)) {
            if command == "file.close-tab" {
                let _ = settings.close();
            }
            return;
        }
    }
    dispatch_focused_editor_command(app, command, origin);
}

pub(crate) fn dispatch_focused_editor_command<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    command: &str,
    origin: Option<&crate::m001_editor_windows::EditorTarget>,
) {
    use tauri::Manager;

    let editors = app.state::<crate::m001_editor_windows::EditorWindows>();
    let target = origin.cloned().or_else(|| editors.attention_target());
    let Some(target) = target else { return; };
    let event = match command {
        "view.open-documents" => "mt::open-documents-menu-invoked",
        "view.toggle-tabbar" => "mt::toggle-tabbar-menu-invoked",
        _ => "mt::editor-menu-invoked",
    };
    if let Err(error) = target.emit_private(app, event, command) {
        safe_eprintln!("[menu][focused_editor][BLOCK_EMIT_FAILED reason={error}]");
    }
}

fn valid_native_command_label(label: &str) -> bool {
    !label.trim().is_empty() && label.chars().count() <= 80 && !label.chars().any(char::is_control)
}

#[tauri::command]
pub async fn mt_menu_set_open_documents_label(
    app: tauri::AppHandle,
    label: String,
) -> Result<(), String> {
    if !valid_native_command_label(&label) {
        return Err("invalid Open documents menu label".into());
    }
    let menu = app.menu().ok_or("no app menu")?;
    let view = menu.get("view").ok_or("missing View menu")?;
    let submenu = view.as_submenu().ok_or("invalid View menu")?;
    let item = submenu.get("view.open-documents").ok_or("missing Open documents menu item")?;
    let command = item.as_menuitem().ok_or("invalid Open documents menu item")?;
    command.set_text(label).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn mt_menu_set_new_window_label(app: tauri::AppHandle, label: String) -> Result<(), String> {
    if !valid_native_command_label(&label) {
        return Err("invalid New Window menu label".into());
    }
    let menu = app.menu().ok_or("no app menu")?;
    let file = menu.get("file").ok_or("missing File menu")?;
    let submenu = file.as_submenu().ok_or("invalid File menu")?;
    let item = submenu.get("file.new-window").ok_or("missing New Window menu item")?;
    item.as_menuitem().ok_or("invalid New Window menu item")?
        .set_text(label).map_err(|error| error.to_string())
}

fn is_application_action(command: &str) -> bool {
    matches!(command, "file.new-window" | "file.preferences" | "file.quit")
}

fn copy_application_popup_item<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    item: &tauri::menu::MenuItemKind<R>,
    token: u64,
    commands: &mut Vec<String>,
    can_edit: bool,
) -> tauri::Result<tauri::menu::MenuItemKind<R>> {
    use tauri::menu::{CheckMenuItemBuilder, MenuItemBuilder, MenuItemKind, Submenu};
    let command = item.id().as_ref();
    let enabled = can_edit || is_application_action(command);
    match item {
        MenuItemKind::Submenu(original) => {
            let submenu = Submenu::new(app, original.text()?, original.is_enabled()?)?;
            for child in original.items()? {
                submenu.append(&copy_application_popup_item(app, &child, token, commands, can_edit)?)?;
            }
            Ok(MenuItemKind::Submenu(submenu))
        }
        MenuItemKind::MenuItem(original) => {
            let id = context_menu_native_id(token, commands.len());
            let copy = MenuItemBuilder::with_id(id, original.text()?)
                .enabled(enabled && original.is_enabled()?).build(app)?;
            commands.push(command.into());
            Ok(MenuItemKind::MenuItem(copy))
        }
        MenuItemKind::Check(original) => {
            let id = context_menu_native_id(token, commands.len());
            let copy = CheckMenuItemBuilder::with_id(id, original.text()?)
                .enabled(enabled && original.is_enabled()?).checked(original.is_checked()?).build(app)?;
            commands.push(command.into());
            Ok(MenuItemKind::Check(copy))
        }
        _ => Ok(item.clone()),
    }
}

#[tauri::command]
pub async fn mt_window_popup_app_menu(
    app: tauri::AppHandle,
    window: tauri::Window,
    x: f64,
    y: f64,
) -> Result<(), String> {
    use tauri::menu::{ContextMenu, Menu};
    use tauri::{LogicalPosition, Manager, Position};

    let installed = app.menu().ok_or("no app menu set")?;
    let editors = app.state::<crate::m001_editor_windows::EditorWindows>();
    let origin = editors.ready_target(window.label());
    let token = NEXT_CONTEXT_MENU_TOKEN.fetch_add(1, Ordering::Relaxed);
    let mut commands = Vec::new();
    let mut run = || -> tauri::Result<_> {
        let popup = Menu::new(&app)?;
        for item in installed.items()? {
            popup.append(&copy_application_popup_item(&app, &item, token, &mut commands, origin.is_some())?)?;
        }
        Ok(popup)
    };
    let menu = run().map_err(|error| format!("popup setup failed: {error}"))?;
    register_pending_context_menu(token, commands);
    let pos = Position::Logical(LogicalPosition::new(x, y));
    if let Err(error) = menu.popup_at(window, pos) {
        take_pending_context_menu(token);
        return Err(format!("popup failed: {error}"));
    }
    if let Some(command) = await_pending_context_menu(token, CONTEXT_MENU_SELECTION_GRACE).await {
        if origin.is_some() || is_application_action(&command) {
            dispatch_application_menu(&app, &command, origin.as_ref());
        }
    }
    Ok(())
}

// START_CONTRACT: mt_window_popup_context_menu
//   PURPOSE: Build and show a native context menu requested by the renderer, then return only the selected renderer-facing item id.
//   INPUTS: { app: AppHandle - Tauri menu owner; window: Window - popup target; items: Vec<ContextMenuItemSpec> - rows; x/y: f64 - logical client coordinates }
//   OUTPUTS: { Result<Option<String>, String> - selected public id, null on dismissal, or a stable MT_CONTEXT_MENU_* error }
//   SIDE_EFFECTS: Shows native UI and temporarily registers internal MenuIds until the popup closes.
//   LINKS: docs/development-plan.xml M-009.fn-window_popup_context_menu; docs/verification-plan.xml V-M-009 scenario-11
// END_CONTRACT: mt_window_popup_context_menu
// START_BLOCK_POPUP_CONTEXT_MENU
#[tauri::command]
pub async fn mt_window_popup_context_menu(
    app: tauri::AppHandle,
    window: tauri::Window,
    items: Vec<ContextMenuItemSpec>,
    x: f64,
    y: f64,
    with_icons: Option<bool>,
) -> Result<Option<String>, String> {
    use tauri::menu::{ContextMenu, IconMenuItemBuilder, Menu, MenuItemBuilder, PredefinedMenuItem};
    use tauri::{LogicalPosition, Position};

    let validated = validate_context_menu_items(items)?;
    let token = NEXT_CONTEXT_MENU_TOKEN.fetch_add(1, Ordering::Relaxed);
    let menu = Menu::new(&app)
        .map_err(|error| format!("{MT_CONTEXT_MENU_POPUP_FAILED}: {error}"))?;
    let mut public_ids = Vec::new();
    let dark = with_icons == Some(true) && window.theme().ok() == Some(tauri::Theme::Dark);

    for item in validated {
        match item {
            ValidatedContextMenuItem::Separator => {
                let separator = PredefinedMenuItem::separator(&app)
                    .map_err(|error| format!("{MT_CONTEXT_MENU_POPUP_FAILED}: {error}"))?;
                menu.append(&separator)
                    .map_err(|error| format!("{MT_CONTEXT_MENU_POPUP_FAILED}: {error}"))?;
            }
            // C-11: roles act through the responder chain (identical to
            // the Edit menu's native items) and never map to a pending
            // public id — dismissal still resolves Ok(None).
            ValidatedContextMenuItem::Role(role) => {
                let native_item = match role {
                    ContextMenuRole::Cut => PredefinedMenuItem::cut(&app, None),
                    ContextMenuRole::Copy => PredefinedMenuItem::copy(&app, None),
                    ContextMenuRole::Paste => PredefinedMenuItem::paste(&app, None),
                    ContextMenuRole::SelectAll => PredefinedMenuItem::select_all(&app, None),
                }
                .map_err(|error| format!("{MT_CONTEXT_MENU_POPUP_FAILED}: {error}"))?;
                menu.append(&native_item)
                    .map_err(|error| format!("{MT_CONTEXT_MENU_POPUP_FAILED}: {error}"))?;
            }
            ValidatedContextMenuItem::Item { id, label, enabled, appearance } => {
                let native_id = context_menu_native_id(token, public_ids.len());
                let glyph = if with_icons == Some(true) { sidebar_menu_glyph(&id, appearance) } else { None };
                let icon_item = glyph.and_then(|glyph| {
                    IconMenuItemBuilder::with_id(native_id.clone(), label.clone())
                        .enabled(enabled)
                        .icon(glyph.image(dark))
                        .build(&app)
                        .ok()
                });
                let append = if let Some(icon_item) = icon_item {
                    menu.append(&icon_item)
                } else {
                    let native_item = MenuItemBuilder::with_id(native_id, label)
                        .enabled(enabled)
                        .build(&app)
                        .map_err(|error| format!("{MT_CONTEXT_MENU_POPUP_FAILED}: {error}"))?;
                    menu.append(&native_item)
                };
                append.map_err(|error| format!("{MT_CONTEXT_MENU_POPUP_FAILED}: {error}"))?;
                public_ids.push(id);
            }
        }
    }

    register_pending_context_menu(token, public_ids);
    let position = Position::Logical(LogicalPosition::new(x.max(0.0), y.max(0.0)));
    let popup_result = menu.popup_at(window, position);
    let selected = if popup_result.is_ok() {
        await_pending_context_menu(token, CONTEXT_MENU_SELECTION_GRACE).await
    } else {
        take_pending_context_menu(token)
    };
    popup_result.map_err(|error| format!("{MT_CONTEXT_MENU_POPUP_FAILED}: {error}"))?;

    safe_eprintln!(
        "[Menu][context][BLOCK_CONTEXT_MENU_RESULT selected={}]",
        selected.is_some()
    );
    Ok(selected)
}
// END_BLOCK_POPUP_CONTEXT_MENU

#[tauri::command]
pub async fn mt_update_line_ending_menu(
    app: tauri::AppHandle,
    line_ending: String,
) -> Result<(), String> {
    use tauri::menu::MenuItemKind;
    let menu = app.menu().ok_or("no app menu")?;
    let is_lf = line_ending == "lf";
    for item in menu.items().map_err(|e| e.to_string())? {
        if let MenuItemKind::Submenu(sub) = item {
            for child in sub.items().map_err(|e| e.to_string())? {
                if let MenuItemKind::Submenu(inner) = child {
                    for inner_child in inner.items().map_err(|e| e.to_string())? {
                        if let MenuItemKind::Check(check) = inner_child {
                            let id = check.id().as_ref();
                            if id == "file.line-ending-lf" {
                                let _ = check.set_checked(is_lf);
                            } else if id == "file.line-ending-crlf" {
                                let _ = check.set_checked(!is_lf);
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────
// C-40 T-005: View-menu checkmark re-sync (F-MENU-WIRE-TAURI follow-up)
// ─────────────────────────────────────────────────────────────────────

// START_BLOCK_MENU_CHECK_ALLOW_LIST
/// The only CheckMenuItem ids the renderer may re-sync through
/// mt_menu_set_checked. The four original view ids live in the View
/// submenu and mirror renderer state (layout store sidebar/tab bar,
/// outlineRailVisible, statusBarVisibility preferences). The four
/// C-PAGE-WIDTH-TABLES T-010 page-width preset ids (View › Page Width)
/// mirror the effective document width — exactly one of them is checked
/// at a time; the Custom… row is a plain item and never syncable. The
/// allow-list keeps the recursive walker from becoming a general-purpose
/// remote control for arbitrary native items (the LF/CRLF pair, future
/// check items).
const SYNCABLE_CHECK_IDS: &[&str] = &[
    "view.toggle-sidebar",
    "view.toggle-tabbar",
    "view.outline",
    "view.status-bar",
    // C-PAGE-WIDTH-TABLES T-010: the effective-width presets.
    "view.page-width.compact",
    "view.page-width.standard",
    "view.page-width.wide",
    "view.page-width.full",
];

fn is_syncable_check_id(id: &str) -> bool {
    SYNCABLE_CHECK_IDS.contains(&id)
}
// END_BLOCK_MENU_CHECK_ALLOW_LIST

// START_BLOCK_FIND_CHECK_ITEM_RECURSIVE
// tauri 2's Menu::get only matches TOP-LEVEL items (it iterates
// self.items() with no descent — verified against tauri-2.11.2
// src/menu/menu.rs), so every id that lives inside a submenu — all
// four syncable view ids live in View — needs this recursive walk over
// MenuItemKind::Submenu children. The walker stays thin (no item
// construction, no platform calls beyond items()/id()) so the pure
// allow-list above carries the testable policy; submenu enumeration
// errors are treated as "no children" so one broken branch cannot
// abort the whole lookup.
fn find_check_item_recursive<R: tauri::Runtime>(
    items: Vec<tauri::menu::MenuItemKind<R>>,
    id: &str,
) -> Option<tauri::menu::CheckMenuItem<R>> {
    for item in items {
        if let Some(check) = item.as_check_menuitem() {
            if check.id().as_ref() == id {
                return Some(check.clone());
            }
        }
        if let Some(submenu) = item.as_submenu() {
            if let Ok(children) = submenu.items() {
                if let Some(found) = find_check_item_recursive(children, id) {
                    return Some(found);
                }
            }
        }
    }
    None
}
// END_BLOCK_FIND_CHECK_ITEM_RECURSIVE

// START_CONTRACT: set_app_menu_check
//   PURPOSE: Locate a CheckMenuItem by id anywhere in the installed application menu and set its checked state.
//   INPUTS: { app: &AppHandle<R> - menu owner; id: &str - allow-listed CheckMenuItem id; checked: bool - new state }
//   OUTPUTS: { Result<bool, String> - Ok(true) applied; Ok(false) benign miss (no menu / id not allow-listed / no such check item, e.g. Windows/Linux hidden bar or a non-check id); Err only real menu failures }
//   SIDE_EFFECTS: Mutates the native menu item; logs BLOCK_MENU_CHECK_SYNCED / BLOCK_MENU_CHECK_NOT_FOUND.
//   LINKS: mt_menu_set_checked command; m_v1_compat::mt_update_sidebar_menu reuse; .grace/verification/runtime.xml V-M-009 scenario-16
// END_CONTRACT: set_app_menu_check
// START_BLOCK_SYNC_MENU_CHECK
pub(crate) fn set_app_menu_check<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    id: &str,
    checked: bool,
) -> Result<bool, String> {
    if !is_syncable_check_id(id) {
        safe_eprintln!("[menu][check][BLOCK_MENU_CHECK_NOT_FOUND id={id} reason=not_syncable]");
        return Ok(false);
    }
    let Some(menu) = app.menu() else {
        safe_eprintln!("[menu][check][BLOCK_MENU_CHECK_NOT_FOUND id={id} reason=no_menu]");
        return Ok(false);
    };
    let items = menu.items().map_err(|e| e.to_string())?;
    match find_check_item_recursive(items, id) {
        Some(check) => {
            check.set_checked(checked).map_err(|e| e.to_string())?;
            safe_eprintln!("[menu][check][BLOCK_MENU_CHECK_SYNCED id={id} checked={checked}]");
            Ok(true)
        }
        None => {
            safe_eprintln!("[menu][check][BLOCK_MENU_CHECK_NOT_FOUND id={id}]");
            Ok(false)
        }
    }
}
// END_BLOCK_SYNC_MENU_CHECK

// START_CONTRACT: mt_menu_set_checked
//   PURPOSE: Renderer-facing command that re-syncs one native View-menu CheckMenuItem to the real renderer state.
//   INPUTS: { id: String - CheckMenuItem id (must be one of the four view ids); checked: bool - new state }
//   OUTPUTS: { Result<bool, String> - whether the checkmark was applied (Ok(false): benign miss; Err: menu failure) }
//   SIDE_EFFECTS: Mutates the native menu item; logs the menu-check markers.
//   LINKS: util/menuChecks.js syncViewMenuChecks / pushViewMenuCheck (renderer); .grace/verification/runtime.xml V-M-009 scenario-16
// END_CONTRACT: mt_menu_set_checked
// START_BLOCK_MT_MENU_SET_CHECKED
#[tauri::command]
pub async fn mt_menu_set_checked(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    checked: bool,
) -> Result<bool, String> {
    use tauri::Manager;

    let editors = app.state::<crate::m001_editor_windows::EditorWindows>();
    if editors.attention_target().as_ref().is_none_or(|editor| editor.label() != window.label()) {
        return Ok(false);
    }
    set_app_menu_check(&app, &id, checked)
}

// END_BLOCK_MT_MENU_SET_CHECKED

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_command_label_checks_blank_controls_and_unicode_length() {
        assert!(valid_native_command_label("New Window"));
        assert!(valid_native_command_label("Открытые документы…"));
        let limit = "文".repeat(80);
        assert!(valid_native_command_label(&limit));
        assert!(!valid_native_command_label(&(limit + "文")));

        assert!(!valid_native_command_label(""));
        assert!(!valid_native_command_label("    "));
        assert!(!valid_native_command_label("Open\nDocuments"));
        assert!(!valid_native_command_label("New\u{007f}Window"));
    }

    // C-SETTINGS-ONLY-NEW-WINDOW: New Window is an application action,
    // so it stays reachable when no editor window is focused.
    #[test]
    fn new_window_is_an_application_action_without_an_editor() {
        assert!(is_application_action("file.new-window"));
        assert!(is_application_action("file.preferences"));
        assert!(!is_application_action("file.save"));
    }

    fn ctx_item(id: &str, label: &str) -> ContextMenuItemSpec {
        ContextMenuItemSpec {
            id: Some(id.to_string()),
            label: Some(label.to_string()),
            item_type: None,
            enabled: None,
            role: None,
            appearance: None,
        }
    }

    fn ctx_role(role: &str) -> ContextMenuItemSpec {
        ContextMenuItemSpec {
            id: None,
            label: None,
            item_type: None,
            enabled: None,
            role: Some(role.to_string()),
            appearance: None,
        }
    }

    fn flatten(items: &[MenuItem]) -> Vec<&MenuItem> {
        let mut out = Vec::new();
        fn walk<'a>(items: &'a [MenuItem], out: &mut Vec<&'a MenuItem>) {
            for it in items {
                out.push(it);
                if let Some(sub) = &it.items {
                    walk(sub, out);
                }
            }
        }
        walk(items, &mut out);
        out
    }

    #[test]
    fn standard_menu_has_top_level_groups() {
        let menu = standard_menu();
        let labels: Vec<_> = menu.iter().map(|i| i.label.as_str()).collect();
        assert!(labels.contains(&"File"));
        assert!(labels.contains(&"Edit"));
        assert!(labels.contains(&"View"));
        assert!(labels.contains(&"Help"));
    }

    #[test]
    fn no_duplicate_ids() {
        let menu = standard_menu();
        let flat = flatten(&menu);
        let mut seen = std::collections::HashSet::new();
        for item in &flat {
            assert!(
                seen.insert(item.id.clone()),
                "duplicate menu id: {}",
                item.id
            );
        }
    }

    #[test]
    fn every_leaf_has_command_or_is_dynamic_submenu() {
        // Leaf = no items OR empty items (dynamic). All leaves must have
        // a command except dynamic-submenu placeholders.
        let menu = standard_menu();
        let flat = flatten(&menu);
        for item in &flat {
            let has_static_children = item
                .items
                .as_ref()
                .map(|c| !c.is_empty())
                .unwrap_or(false);
            let dynamic_submenu = matches!(
                item.id.as_str(),
                "file.open-recent" | "view.theme"
            );
            // C-8: tab-cycling leaves are id-dispatched only — they have
            // no legacy v1 command name (the menu-bridge looks them up by
            // id in the renderer command registry).
            // C-49: the zoom trio is id-dispatched the same way.
            // C-40: help.guide opens the in-app guide document via the
            // help.guide renderer command — also id-dispatched only.
            // C-40 T-003: view.outline toggles the outline rail through
            // the renderer view.outline command — id-dispatched only.
            // C-40 T-004: view.status-bar / view.lock-document toggle the
            // status bar and the per-tab lock through the renderer
            // commands of the same ids — id-dispatched only.
            // C-57: help.support opens the Ko-fi page via the renderer
            // help.support command — id-dispatched only.
            // FIX-010: the macOS-only Command Palette row dispatches its
            // view.command-palette id through the renderer menu bridge.
            // C-MULTI-SOURCE-WORKSPACE: File › Add Folder… / Replace
            // Workspace… dispatch their ids to the renderer commands of
            // the same names — id-dispatched only.
            // FIX-021: View › Standard View dispatches its id to the
            // renderer view.standard-mode command — id-dispatched only.
            // C-PAGE-WIDTH-TABLES T-010: the View › Page Width submenu —
            // the four preset check rows and Custom… dispatch their ids
            // to the renderer view.page-width.* commands (Custom… opens
            // the quick-settings panel) — id-dispatched only.
            let id_dispatched_only = matches!(
                item.id.as_str(),
                "tabs.cycleForward"
                    | "tabs.cycleBackward"
                    | "view.zoom-in"
                    | "view.zoom-out"
                    | "view.actual-size"
                    | "help.guide"
                    | "help.support"
                    // C-UPDATER-ROLLBACK: the rollback item dispatches by
                    // id to the renderer help.rollback command.
                    | "help.rollback"
                    | "view.command-palette"
                    | "view.open-documents"
                    | "view.outline"
                    | "view.status-bar"
                    | "view.lock-document"
                    | "file.add-folder"
                    | "file.replace-workspace"
                    | "view.standard-mode"
                    | "view.page-width.compact"
                    | "view.page-width.standard"
                    | "view.page-width.wide"
                    | "view.page-width.full"
                    | "view.page-width.custom"
            );
            if !has_static_children && !dynamic_submenu && !id_dispatched_only {
                assert!(
                    item.command.is_some(),
                    "leaf {} should have a command",
                    item.id
                );
            }
        }
    }

    #[test]
    fn save_uses_cmd_s() {
        let menu = standard_menu();
        let flat = flatten(&menu);
        let save = flat.iter().find(|i| i.id == "file.save").unwrap();
        assert_eq!(save.accelerator.as_deref(), Some("CmdOrCtrl+S"));
        assert_eq!(save.command.as_deref(), Some("save"));
    }

    #[test]
    fn view_menu_outline_item_is_id_dispatched_check_item() {
        // C-40 T-003: View › Outline toggles the «On this page» outline
        // rail. No accelerator (⌘T is Go to Heading), no legacy v1 command
        // name — the renderer menu-bridge dispatches by id to the
        // view.outline command (persisted outlineRailVisible preference).
        let menu = standard_menu();
        let flat = flatten(&menu);
        let item = flat
            .iter()
            .find(|i| i.id == "view.outline")
            .unwrap_or_else(|| panic!("menu missing view.outline"));
        assert_eq!(item.label, "Outline");
        assert!(item.command.is_none(), "view.outline must be id-dispatched only");
        assert!(item.accelerator.is_none(), "view.outline has no accelerator (⌘T is Go to Heading)");
    }

    // START_BLOCK_C40_T004_MENU_TESTS
    #[test]
    fn view_menu_status_bar_item_is_id_dispatched_check_item() {
        // C-40 T-004: View › Status Bar toggles the optional status bar
        // (persisted statusBarVisibility preference). Id-dispatched only,
        // no accelerator; the built (macOS) menu item is a CheckMenuItem
        // defaulting to unchecked (macOS default off — Windows/Linux
        // default on is resolved renderer-side).
        let menu = standard_menu();
        let flat = flatten(&menu);
        let item = flat
            .iter()
            .find(|i| i.id == "view.status-bar")
            .unwrap_or_else(|| panic!("menu missing view.status-bar"));
        assert_eq!(item.label, "Status Bar");
        assert!(item.command.is_none(), "view.status-bar must be id-dispatched only");
        assert!(item.accelerator.is_none(), "view.status-bar has no accelerator");
    }

    #[test]
    fn view_menu_lock_document_item_is_id_dispatched() {
        // C-40 T-004: View › Lock Document toggles the per-tab read-only
        // lock (renderer view.lock-document command; also palette + tab
        // context menu). Plain item — the lock state is per-tab and shown
        // by the tab's lock badge, so no check item, no accelerator.
        let menu = standard_menu();
        let flat = flatten(&menu);
        let item = flat
            .iter()
            .find(|i| i.id == "view.lock-document")
            .unwrap_or_else(|| panic!("menu missing view.lock-document"));
        assert_eq!(item.label, "Lock Document");
        assert!(item.command.is_none(), "view.lock-document must be id-dispatched only");
        assert!(item.accelerator.is_none(), "view.lock-document has no accelerator");
    }

    // START_BLOCK_C_PAGE_WIDTH_T010_MENU_TEST
    #[test]
    fn view_menu_page_width_submenu_is_id_dispatched_check_rows() {
        // C-PAGE-WIDTH-TABLES T-010 (spec R-13): View › Page Width — the
        // four preset rows (Compact 60 ch / Standard 80 ch / Wide 110 ch /
        // Full window) carry renderer-synced checkmarks (SYNCABLE_CHECK_IDS
        // + util/menuChecks.js) and Custom… opens the quick-settings panel.
        // All five are id-dispatched only, no accelerator (the zoom trio
        // keeps its chords).
        let menu = standard_menu();
        let flat = flatten(&menu);
        let submenu = flat
            .iter()
            .find(|i| i.id == "view.page-width")
            .unwrap_or_else(|| panic!("menu missing view.page-width"));
        assert_eq!(submenu.label, "Page Width");
        assert!(submenu.command.is_none(), "the parent submenu dispatches nothing itself");
        let children = submenu
            .items
            .as_ref()
            .unwrap_or_else(|| panic!("view.page-width must be a static submenu"));
        let expected = [
            ("view.page-width.compact", "Compact 60 ch"),
            ("view.page-width.standard", "Standard 80 ch"),
            ("view.page-width.wide", "Wide 110 ch"),
            ("view.page-width.full", "Full window"),
            ("view.page-width.custom", "Custom…"),
        ];
        assert_eq!(children.len(), expected.len(), "exactly the five R-13 rows");
        for (item, (id, label)) in children.iter().zip(expected.iter()) {
            assert_eq!(item.id, *id, "row order and id");
            assert_eq!(item.label, *label, "row label");
            assert!(item.command.is_none(), "{id} must be id-dispatched only");
            assert!(item.accelerator.is_none(), "{id} has no accelerator");
        }
        // The four presets (not Custom… — a plain row) are check-syncable.
        for (id, _) in expected.iter().take(4) {
            assert!(
                is_syncable_check_id(id),
                "{id} must be renderer-syncable through mt_menu_set_checked"
            );
        }
        assert!(
            !is_syncable_check_id("view.page-width.custom"),
            "Custom… is a plain item — nothing to sync"
        );
    }
    // END_BLOCK_C_PAGE_WIDTH_T010_MENU_TEST
    // END_BLOCK_C40_T004_MENU_TESTS

    #[test]
    fn view_menu_standard_view_item_is_id_dispatched() {
        // FIX-021: View › Standard View is the native-menu route to the
        // chip menu's one-click full reset. Plain item — like the five
        // mode toggles, no check item (the renderer command reads the
        // live flags) and no accelerator (the chip menu's Standard row
        // carries none).
        let menu = standard_menu();
        let flat = flatten(&menu);
        let item = flat
            .iter()
            .find(|i| i.id == "view.standard-mode")
            .unwrap_or_else(|| panic!("menu missing view.standard-mode"));
        assert_eq!(item.label, "Standard View");
        assert!(item.command.is_none(), "view.standard-mode must be id-dispatched only");
        assert!(item.accelerator.is_none(), "view.standard-mode has no accelerator");
    }

    #[test]
    fn view_menu_standard_view_sits_at_the_head_of_the_mode_group() {
        // FIX-021: the reset leads the mode group in both surfaces — the
        // chip menu lists Standard first, and the native View menu must
        // place Standard View before Source Code Mode (menu order is the
        // built submenu's, asserted here through the taxonomy's view
        // child order, which the builder mirrors).
        let menu = standard_menu();
        let view = menu
            .iter()
            .find(|i| i.id == "view")
            .unwrap_or_else(|| panic!("menu missing view group"));
        let items = view.items.as_ref().expect("view group has children");
        let pos = |id: &str| items.iter().position(|i| i.id == id)
            .unwrap_or_else(|| panic!("view group missing {id}"));
        assert!(pos("view.standard-mode") < pos("view.source-code-mode"));
    }

    #[test]
    fn view_menu_zoom_items_dispatch_by_id_with_accelerators() {
        // C-49: Zoom In / Zoom Out / Actual Size live in the View menu with
        // CmdOrCtrl+= / - / 0 accelerators. They carry no legacy v1 command
        // name — the renderer menu-bridge dispatches them by id to
        // view.zoom-in / view.zoom-out / view.actual-size, which run the
        // same preferences zoom actions as the ⌘+/⌘−/⌘0 keys.
        let menu = standard_menu();
        let flat = flatten(&menu);
        for (id, label, accelerator) in [
            ("view.zoom-in", "Zoom In", "CmdOrCtrl+="),
            ("view.zoom-out", "Zoom Out", "CmdOrCtrl+-"),
            ("view.actual-size", "Actual Size", "CmdOrCtrl+0"),
        ] {
            let item = flat
                .iter()
                .find(|i| i.id == id)
                .unwrap_or_else(|| panic!("menu missing {id}"));
            assert_eq!(item.label, label, "{id} label");
            assert_eq!(item.accelerator.as_deref(), Some(accelerator), "{id} accelerator");
            assert!(item.command.is_none(), "{id} must be id-dispatched only");
        }
    }

    #[test]
    fn open_recent_is_dynamic_empty_submenu() {
        let menu = standard_menu();
        let flat = flatten(&menu);
        let recent = flat.iter().find(|i| i.id == "file.open-recent").unwrap();
        assert!(recent.command.is_none());
        assert!(recent.items.as_ref().is_some_and(|s| s.is_empty()));
    }

    #[test]
    fn ids_use_dashed_renderer_convention() {
        // B4-pre-alpha-step-1 alignment: every menu id with a dot must
        // use dashes for multi-word segments so it matches the renderer
        // command registry verbatim (no translation layer needed).
        let menu = standard_menu();
        let flat = flatten(&menu);
        for item in &flat {
            if !item.id.contains('.') {
                continue;
            }
            // C-8: tabs.cycleForward/Backward predate this convention in
            // the renderer command registry; they stay camelCase to match
            // src/renderer/src/commands/index.js verbatim for menu-bridge
            // dispatch.
            if matches!(
                item.id.as_str(),
                "tabs.cycleForward" | "tabs.cycleBackward"
            ) {
                continue;
            }
            // Reject camelCase: any uppercase letter after the first
            // segment indicates the legacy convention.
            for (idx, segment) in item.id.split('.').enumerate() {
                if idx == 0 {
                    continue;
                }
                assert!(
                    segment.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
                    "menu id {} segment {} should be lowercase-with-dashes",
                    item.id,
                    segment
                );
            }
        }
    }

    #[test]
    fn key_alpha_blockers_present() {
        // Smoke for 2026-05-08 user-smoke regression: menu MUST have
        // Save, Open Folder, Find, and Close Tab so Cmd+S, Cmd+Shift+O,
        // Cmd+F, and Cmd+W all bind to commands the renderer dispatches.
        let menu = standard_menu();
        let flat = flatten(&menu);
        for required in &[
            "file.save",
            "file.add-folder",
            "file.replace-workspace",
            "file.open-file",
            "file.close-tab",
            "edit.find",
        ] {
            assert!(
                flat.iter().any(|i| i.id == *required),
                "menu missing required alpha-ship id: {}",
                *required
            );
        }
    }

    // START_BLOCK_OPEN_FROM_CLIPBOARD_TEST
    // C-52 R-1: File › Open from Clipboard sits right after the folder
    // commands with the ⌥⌘V / Ctrl+Alt+V accelerator, in the taxonomy the
    // renderer command registry mirrors (the native builder adds the same
    // id). C-MULTI-SOURCE-WORKSPACE: its predecessor row became the
    // Add Folder… / Replace Workspace… pair.
    #[test]
    fn file_menu_has_open_from_clipboard_with_alt_cmd_v() {
        let menu = standard_menu();
        let flat = flatten(&menu);
        let item = flat
            .iter()
            .find(|i| i.id == "file.open-from-clipboard")
            .expect("file.open-from-clipboard must be in the taxonomy");
        assert_eq!(item.label, "Open from Clipboard");
        assert_eq!(item.accelerator.as_deref(), Some("Alt+CmdOrCtrl+V"));
        assert_eq!(item.command.as_deref(), Some("openFromClipboard"));

        // It sits directly after Replace Workspace… in the File submenu.
        let file_menu = menu
            .iter()
            .find(|m| m.id == "file")
            .and_then(|m| m.items.as_ref())
            .expect("File submenu");
        let ids: Vec<&str> = file_menu.iter().map(|i| i.id.as_str()).collect();
        let folder_idx = ids
            .iter()
            .position(|id| *id == "file.replace-workspace")
            .unwrap();
        assert_eq!(
            ids.get(folder_idx + 1),
            Some(&"file.open-from-clipboard"),
            "open-from-clipboard must follow replace-workspace"
        );
    }
    // END_BLOCK_OPEN_FROM_CLIPBOARD_TEST

    // START_BLOCK_MULTI_SOURCE_WORKSPACE_MENU_TEST
    // C-MULTI-SOURCE-WORKSPACE: File › Add Folder… (⌘⇧O / Ctrl+Shift+O,
    // appends a workspace root) and File › Replace Workspace… (no
    // accelerator, replaces the root set) — id-dispatched to the renderer
    // commands of the same ids; the overloaded single "Open Folder…" item
    // is retired everywhere in the same change.
    #[test]
    fn file_menu_has_add_folder_and_replace_workspace() {
        let menu = standard_menu();
        let flat = flatten(&menu);
        let add = flat
            .iter()
            .find(|i| i.id == "file.add-folder")
            .expect("file.add-folder must be in the taxonomy");
        assert_eq!(add.label, "Add Folder…");
        assert_eq!(add.accelerator.as_deref(), Some("CmdOrCtrl+Shift+O"));
        assert!(add.command.is_none(), "file.add-folder is id-dispatched only");

        let replace = flat
            .iter()
            .find(|i| i.id == "file.replace-workspace")
            .expect("file.replace-workspace must be in the taxonomy");
        assert_eq!(replace.label, "Replace Workspace…");
        assert!(replace.accelerator.is_none(), "replace-workspace has no accelerator in v1");
        assert!(replace.command.is_none(), "file.replace-workspace is id-dispatched only");

        assert!(
            !flat.iter().any(|i| i.id == "file.open-folder"),
            "the retired file.open-folder id must be gone"
        );

        // Order: Open File… → Add Folder… → Replace Workspace… → Open from
        // Clipboard.
        let file_menu = menu
            .iter()
            .find(|m| m.id == "file")
            .and_then(|m| m.items.as_ref())
            .expect("File submenu");
        let ids: Vec<&str> = file_menu.iter().map(|i| i.id.as_str()).collect();
        let file_idx = ids.iter().position(|id| *id == "file.open-file").unwrap();
        assert_eq!(ids.get(file_idx + 1), Some(&"file.add-folder"));
        assert_eq!(ids.get(file_idx + 2), Some(&"file.replace-workspace"));
        assert_eq!(ids.get(file_idx + 3), Some(&"file.open-from-clipboard"));
    }
    // END_BLOCK_MULTI_SOURCE_WORKSPACE_MENU_TEST

    // START_BLOCK_HELP_C48_TESTS
    // C-48: What's New is a Help leaf in EVERY build with a dispatch
    // command; Rate Mark… exists only in the App Store build on macOS
    // (mirrors the m048 `review` capability — the non-eligible builds
    // compile this test with the absence assertion).
    #[test]
    fn help_menu_has_whats_new_in_every_build() {
        let menu = standard_menu();
        let flat = flatten(&menu);
        let whats_new = flat
            .iter()
            .find(|i| i.id == "help.whats-new")
            .expect("help.whats-new must be in the taxonomy in every build");
        assert_eq!(whats_new.label, "What's New");
        assert!(whats_new.command.is_some());
        assert!(whats_new.accelerator.is_none());
    }

    #[test]
    fn help_menu_rate_mark_is_app_store_macos_only() {
        let menu = standard_menu();
        let flat = flatten(&menu);
        let has_rate = flat.iter().any(|i| i.id == "help.rate");
        #[cfg(all(feature = "app-store", target_os = "macos"))]
        {
            assert!(has_rate, "the MAS build on macOS ships Rate Mark…");
            let rate = flat.iter().find(|i| i.id == "help.rate").unwrap();
            assert_eq!(rate.label, "Rate Mark…");
            assert!(rate.command.is_some());
        }
        #[cfg(not(all(feature = "app-store", target_os = "macos")))]
        {
            assert!(
                !has_rate,
                "desktop / non-mac builds must not show Rate Mark…"
            );
        }
    }
    // END_BLOCK_HELP_C48_TESTS

    // START_BLOCK_HELP_C57_TESTS
    #[test]
    fn help_menu_support_mark_is_desktop_only() {
        // C-57: the Ko-fi support link ships only in desktop builds —
        // store builds must not show a donation surface (ASC review
        // risk). cargo test without features pins the desktop variant;
        // the MAS CI build compiles the mirror assertion.
        let menu = standard_menu();
        let flat = flatten(&menu);
        let has_support = flat.iter().any(|i| i.id == "help.support");
        #[cfg(not(feature = "app-store"))]
        {
            assert!(has_support, "desktop builds ship Support Mark…");
            let support = flat.iter().find(|i| i.id == "help.support").unwrap();
            assert_eq!(support.label, "Support Mark…");
            assert!(
                support.command.is_none(),
                "help.support is id-dispatched only"
            );
            assert!(support.accelerator.is_none());
        }
        #[cfg(feature = "app-store")]
        {
            assert!(
                !has_support,
                "store builds must not show a donation surface"
            );
        }
    }
    // END_BLOCK_HELP_C57_TESTS

    #[test]
    fn sidebar_context_icons_are_fixed_and_preserve_pin_state() {
        let normal = sidebar_menu_glyph("pinFile", Some(ContextMenuAppearance::Pin))
            .unwrap().image(false);
        let dark = sidebar_menu_glyph("pinFile", Some(ContextMenuAppearance::Pin))
            .unwrap().image(true);
        let pinned = sidebar_menu_glyph("pinFile", Some(ContextMenuAppearance::Unpin))
            .unwrap().image(false);
        assert_eq!((normal.width(), normal.height()), (16, 16));
        assert_eq!((dark.width(), dark.height()), (16, 16));
        assert_ne!(normal.rgba(), pinned.rgba());
        assert!(normal.rgba().chunks_exact(4).any(|pixel| pixel[3] > 0));
        for (light_pixel, dark_pixel) in normal.rgba().chunks_exact(4).zip(dark.rgba().chunks_exact(4)) {
            assert_eq!(light_pixel[3], dark_pixel[3]);
            assert_eq!(light_pixel[..3], [47; 3]);
            assert_eq!(dark_pixel[..3], [232; 3]);
        }
        assert!(sidebar_menu_glyph("other", Some(ContextMenuAppearance::Unpin)).is_none());
    }

    #[test]
    fn context_menu_payload_preserves_item_separator_and_enabled_state() {
        let items = vec![
            ContextMenuItemSpec {
                id: Some("copyPath".into()),
                label: Some("Copy Path".into()),
                item_type: None,
                role: None,
                appearance: None,
                enabled: Some(false),
            },
            ContextMenuItemSpec {
                id: None,
                label: None,
                item_type: Some("separator".into()),
                role: None,
                appearance: None,
                enabled: None,
            },
        ];

        assert_eq!(
            validate_context_menu_items(items).unwrap(),
            vec![
                ValidatedContextMenuItem::Item {
                    id: "copyPath".into(),
                    label: "Copy Path".into(),
                    enabled: false,
                    appearance: None,
                },
                ValidatedContextMenuItem::Separator,
            ]
        );
    }

    #[test]
    fn context_menu_payload_rejects_duplicate_ids_and_separator_only_menus() {
        let duplicate = ContextMenuItemSpec {
            id: Some("copyPath".into()),
            label: Some("Copy Path".into()),
            item_type: None,
            role: None,
            appearance: None,
            enabled: None,
        };
        let duplicate_error = validate_context_menu_items(vec![duplicate.clone(), duplicate])
            .unwrap_err();
        assert!(duplicate_error.starts_with(MT_CONTEXT_MENU_INVALID));
        assert!(duplicate_error.contains("duplicate"));

        let separator_error = validate_context_menu_items(vec![ContextMenuItemSpec {
            id: None,
            label: None,
            item_type: Some("separator".into()),
            role: None,
            appearance: None,
            enabled: None,
        }])
        .unwrap_err();
        assert!(separator_error.starts_with(MT_CONTEXT_MENU_INVALID));
        assert!(separator_error.contains("actionable"));
    }

    #[test]
    fn context_menu_event_is_captured_without_app_menu_dispatch() {
        let token = NEXT_CONTEXT_MENU_TOKEN.fetch_add(1, Ordering::Relaxed);
        register_pending_context_menu(token, vec!["copyPath".into()]);
        let native_id = context_menu_native_id(token, 0);

        assert!(capture_context_menu_selection(&native_id));
        assert_eq!(take_pending_context_menu(token).as_deref(), Some("copyPath"));
        assert!(!capture_context_menu_selection("file.save"));
        assert!(!capture_context_menu_selection(&native_id));
    }

    #[test]
    fn popup_view_selections_stay_with_their_own_invocations() {
        let first = NEXT_CONTEXT_MENU_TOKEN.fetch_add(1, Ordering::Relaxed);
        let second = NEXT_CONTEXT_MENU_TOKEN.fetch_add(1, Ordering::Relaxed);
        let view_items = vec!["view.toggle-tabbar".into(), "view.open-documents".into()];
        register_pending_context_menu(first, view_items.clone());
        register_pending_context_menu(second, view_items);

        assert!(capture_context_menu_selection(&context_menu_native_id(second, 1)));
        assert!(!pending_context_menu_has_selection(first));
        assert!(capture_context_menu_selection(&context_menu_native_id(first, 0)));
        assert_eq!(take_pending_context_menu(first).as_deref(), Some("view.toggle-tabbar"));
        assert_eq!(take_pending_context_menu(second).as_deref(), Some("view.open-documents"));
    }

    #[tokio::test]
    async fn context_menu_selection_arriving_after_popup_close_is_kept() {
        let token = NEXT_CONTEXT_MENU_TOKEN.fetch_add(1, Ordering::Relaxed);
        register_pending_context_menu(token, vec!["rename".into()]);
        let native_id = context_menu_native_id(token, 0);
        // The MenuEvent lands after popup_at has already returned.
        let late = tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            capture_context_menu_selection(&native_id)
        });
        let selected = await_pending_context_menu(token, CONTEXT_MENU_SELECTION_GRACE).await;
        assert!(late.await.unwrap());
        assert_eq!(selected.as_deref(), Some("rename"));
    }

    #[tokio::test]
    async fn dismissed_context_menu_resolves_none_and_releases_entry() {
        let token = NEXT_CONTEXT_MENU_TOKEN.fetch_add(1, Ordering::Relaxed);
        register_pending_context_menu(token, vec!["rename".into()]);
        let started = std::time::Instant::now();
        let selected = await_pending_context_menu(token, std::time::Duration::from_millis(40)).await;
        assert_eq!(selected, None);
        assert!(started.elapsed() >= std::time::Duration::from_millis(40));
        // A click event arriving after the grace window is no longer captured.
        assert!(!capture_context_menu_selection(&context_menu_native_id(token, 0)));
    }

    #[test]
    fn context_menu_roles_validate_and_count_as_actionable() {
        // C-11: every whitelisted role validates without id/label and
        // alone satisfies the at-least-one-actionable rule.
        let validated = validate_context_menu_items(vec![
            ctx_role("cut"),
            ctx_role("copy"),
            ctx_role("paste"),
            ctx_role("select_all"),
        ])
        .expect("roles must validate");
        assert_eq!(
            validated,
            vec![
                ValidatedContextMenuItem::Role(ContextMenuRole::Cut),
                ValidatedContextMenuItem::Role(ContextMenuRole::Copy),
                ValidatedContextMenuItem::Role(ContextMenuRole::Paste),
                ValidatedContextMenuItem::Role(ContextMenuRole::SelectAll),
            ]
        );
    }

    #[test]
    fn context_menu_unknown_role_rejected() {
        let err = validate_context_menu_items(vec![ctx_role("undo")])
            .expect_err("undo is deliberately not a role (Muya history owns it)");
        assert!(err.contains(MT_CONTEXT_MENU_INVALID));
        assert!(err.contains("unsupported context-menu role"));
    }

    #[test]
    fn context_menu_roles_mix_with_id_items() {
        let validated = validate_context_menu_items(vec![
            ctx_role("copy"),
            ContextMenuItemSpec {
                id: Some("copyAsHtml".to_string()),
                label: Some("Copy as HTML".to_string()),
                item_type: None,
                enabled: None,
                role: None,
                appearance: None,
            },
            ContextMenuItemSpec {
                id: None,
                label: None,
                item_type: Some("separator".to_string()),
                enabled: None,
                role: None,
                appearance: None,
            },
        ])
        .expect("mixed spec must validate");
        assert_eq!(validated.len(), 3);
        assert!(matches!(validated[0], ValidatedContextMenuItem::Role(_)));
        assert!(matches!(validated[2], ValidatedContextMenuItem::Separator));
    }

    // START_BLOCK_C40_T005_CHECK_SYNC_TESTS
    // C-40 T-005: the recursive walker itself needs a live app menu
    // (items()/set_checked run on the main thread of a real runtime),
    // so these unit tests pin the pure allow-list policy and its parity
    // with the shipped taxonomy; the walker is kept deliberately thin
    // (START_BLOCK_FIND_CHECK_ITEM_RECURSIVE) around that policy.
    #[test]
    fn syncable_check_ids_are_exactly_the_view_and_page_width_items() {
        // C-PAGE-WIDTH-TABLES T-010: the closed allow-list is the four
        // C-40 T-005 view toggles plus the four View › Page Width preset
        // rows (Custom… is a plain item and stays out).
        assert_eq!(SYNCABLE_CHECK_IDS.len(), 8, "the allow-list must stay closed");
        for id in [
            "view.toggle-sidebar",
            "view.toggle-tabbar",
            "view.outline",
            "view.status-bar",
            "view.page-width.compact",
            "view.page-width.standard",
            "view.page-width.wide",
            "view.page-width.full",
        ] {
            assert!(is_syncable_check_id(id), "{id} must be syncable");
        }
    }

    #[test]
    fn non_syncable_ids_are_rejected_by_the_allow_list() {
        // Other check items that exist but must NOT be renderer-flippable
        // (the File › Line Ending pair is owned by
        // mt_update_line_ending_menu).
        assert!(!is_syncable_check_id("file.line-ending-lf"));
        assert!(!is_syncable_check_id("file.line-ending-crlf"));
        // Plain items, dynamic-submenu placeholders, arbitrary ids.
        assert!(!is_syncable_check_id("file.save"));
        assert!(!is_syncable_check_id("view.lock-document"));
        assert!(!is_syncable_check_id("view.theme"));
        assert!(!is_syncable_check_id("file.quit"));
        assert!(!is_syncable_check_id(""));
        assert!(!is_syncable_check_id("view.toggle-sidebar "));
        assert!(!is_syncable_check_id("VIEW.TOGGLE-SIDEBAR"));
    }

    #[test]
    fn syncable_check_ids_exist_in_the_menu_taxonomy() {
        // The allow-list must never drift from the shipped taxonomy:
        // every syncable id is a real View leaf, so the recursive walk
        // can actually find a CheckMenuItem with that id.
        let menu = standard_menu();
        let flat = flatten(&menu);
        for id in SYNCABLE_CHECK_IDS {
            assert!(
                flat.iter().any(|i| i.id == *id),
                "syncable id {id} missing from standard_menu()"
            );
        }
    }

    #[test]
    fn view_menu_builds_all_syncable_ids_as_check_items() {
        // Parity with build_native_menu: each allow-listed id must be
        // constructed as a CheckMenuItemBuilder (a plain
        // MenuItemBuilder with the same id would make set_app_menu_check
        // silently return Ok(false) forever). Whitespace-insensitive so
        // the builder's argument wrapping stays free.
        let source = include_str!("m009_menu.rs");
        let compact = source.split_whitespace().collect::<Vec<_>>().join("");
        for id in SYNCABLE_CHECK_IDS {
            let pattern = format!("CheckMenuItemBuilder::with_id(\"{id}\"");
            assert!(
                compact.contains(&pattern),
                "build_native_menu must build {id} via CheckMenuItemBuilder"
            );
        }
    }
    // END_BLOCK_C40_T005_CHECK_SYNC_TESTS
}
