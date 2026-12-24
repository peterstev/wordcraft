//! The macOS menu catalog from #4303, backed by the shared Craft native menu.
//! Menu declarations are tested against WordCraft's command registry.

use craft::keymap::{Chord, Key, Keymap, Mods};
use craft::menu::{CommandRef, Item, ItemRole, Menu, MenuRole, ModalRules, Node};
#[cfg(test)]
use craft::menu::{Gate, Layout, LayoutOptions, MenuBar, NativeMenu, mac_layout};
use craft::ui::runtime::windows::KeyEquivalent;
#[cfg(target_os = "macos")]
use craft::ui::runtime::windows::WindowHost;
use serde_json::json;
#[cfg(target_os = "macos")]
use wordcraft_ui_egui::WordApp;

const APP_NAME: &str = "WordCraft";
const ABOUT: &str = "About WordCraft";
const QUIT: &str = "Quit WordCraft";

/// Edit menu entries: `(command id, English label, default macOS chord)`.
const EDIT_ITEMS: [Option<(&str, &str, Option<Chord>)>; 9] = [
    Some(("edit.undo", "Undo", Some(Chord::new(Mods::CMD, Key::Z)))),
    Some(("edit.redo", "Redo", Some(Chord::new(Mods { shift: true, ..Mods::CMD }, Key::Z)))),
    None,
    Some(("edit.cut", "Cut", Some(Chord::new(Mods::CMD, Key::X)))),
    Some(("edit.copy", "Copy", Some(Chord::new(Mods::CMD, Key::C)))),
    Some(("edit.paste", "Paste", Some(Chord::new(Mods::CMD, Key::V)))),
    Some(("text.delete", "Delete", None)),
    None,
    Some(("select.all", "Select All", Some(Chord::new(Mods::CMD, Key::A)))),
];

/// Bitmask of enabled states for the 7 commands in [`EDIT_ITEMS`].
const ALL_EDIT_ENABLED: u8 = (1 << 7) - 1;

/// Whether a real text field (a dialog input, the navigation search box) has the keys. The document page does not
/// count: the framework treats it as a text editor (`WindowHost::typing` is true on it), but its Edit commands are
/// the engine's, run by id and enabled by the selection.
fn in_field(typing: bool, page_has_keys: bool) -> bool {
    typing && !page_has_keys
}

/// The enabled states of the commands in [`EDIT_ITEMS`]: all of them in a text field, which decides for itself, else
/// as `enabled` says of each command. In Read Mode the page ignores every editing key but Copy, so only Copy and
/// Select All stay on.
fn enabled_mask(field: bool, read_mode: bool, enabled: impl Fn(&str) -> bool) -> u8 {
    if field {
        return ALL_EDIT_ENABLED;
    }
    let mut mask = 0_u8;
    for (bit, (id, _, _)) in EDIT_ITEMS.into_iter().flatten().enumerate() {
        if enabled(id) && (!read_mode || matches!(id, "edit.copy" | "select.all")) {
            mask |= 1 << bit;
        }
    }
    mask
}

#[cfg(target_os = "macos")]
fn edit_enabled_mask(app: &WordApp, field: bool) -> u8 {
    enabled_mask(field, app.session.view.read_mode, |id| app.command_enabled(id))
}

fn edit_chords(keymap: Option<&Keymap>) -> [Option<Chord>; 7] {
    let mut chords = [None; 7];
    for (i, (id, _, default)) in EDIT_ITEMS.into_iter().flatten().enumerate() {
        chords[i] = keymap.map_or(default, |km| {
            use craft::ui::runtime::commands::{CommandSet as _, EditCommands};
            let command = CommandRef::new(id);
            let shown = km.shown_chord(&command);
            match id {
                // The editor also registers Select All. Its binding can own the same shortcut as the document.
                "select.all" if km.bindings(&command) == km.default_bindings(&command) => {
                    shown.or_else(|| km.shown_chord(&CommandRef::new(EditCommands::SelectAll.id())))
                }
                // Both ⌘Y and ⇧⌘Z are defaults. Show the Mac convention if it still runs Redo.
                "edit.redo" if km.bindings(&command) == km.default_bindings(&command) => {
                    default.filter(|key| km.holder(key).as_ref() == Some(&command)).or(shown)
                }
                _ => shown,
            }
        });
    }
    chords
}

/// The application and Edit menus, with `tr` the translation of an English string.
#[cfg(test)]
pub(super) fn layout(tr: &dyn Fn(&'static str) -> String) -> Layout {
    layout_with(tr, ALL_EDIT_ENABLED, &edit_chords(None))
}

fn standard_menus(tr: &dyn Fn(&'static str) -> String, enabled_mask: u8, chords: &[Option<Chord>; 7]) -> [Menu; 2] {
    let about = Item::new(CommandRef::with_params("ui.dialog", json!({"name": "about"})), tr(ABOUT)).role(ItemRole::About);
    // Without its own Quit `mac_layout` adds one whose click only closes the root window: it must ask about every document.
    let quit = Item::new(CommandRef::new("ui.quit"), tr(QUIT)).role(ItemRole::Quit);
    let app_menu = Menu::new(APP_NAME, vec![about.into(), quit.into()]).role(MenuRole::App);

    let mut edit_children = Vec::with_capacity(EDIT_ITEMS.len());
    let mut bit = 0_usize;
    for entry in EDIT_ITEMS {
        match entry {
            None => edit_children.push(Node::Separator),
            Some((id, name, _)) => {
                let mut item = Item::new(CommandRef::new(id), tr(name)).enabled((enabled_mask & (1 << bit)) != 0);
                if let Some(chord) = chords[bit] {
                    item = item.shortcut(chord);
                }
                edit_children.push(item.into());
                bit += 1;
            }
        }
    }
    let edit_menu = Menu::new(tr("Edit"), edit_children).role(MenuRole::Edit);

    [app_menu, edit_menu]
}

#[cfg(test)]
fn layout_with(tr: &dyn Fn(&'static str) -> String, enabled_mask: u8, chords: &[Option<Chord>; 7]) -> Layout {
    let bar = MenuBar::new(standard_menus(tr, enabled_mask, chords).into());
    // `mac_layout` words About as the template; WordCraft's catalogs translate the whole label.
    let label = |s: &'static str| {
        tr(match s {
            "About {app}" => ABOUT,
            "Quit {app}" => QUIT,
            s => s,
        })
    };
    let mut layout = mac_layout(&bar, &LayoutOptions::new(APP_NAME).label(&label));
    // Isolate the two standard menus here. The desktop tests cover the expanded menu bar.
    layout.bar.menus.retain(|menu| matches!(menu.role, MenuRole::App | MenuRole::Edit));
    layout
}

/// Without a document there may be no window to receive shortcuts or display the ribbon.
/// Dispatch these as commands, including when AppKit invokes a key equivalent.
#[derive(Clone, Copy)]
struct FileActions {
    close: bool,
    chords: [Option<Chord>; 3],
}

impl FileActions {
    const ITEMS: [(&'static str, &'static str, Key); 3] =
        [("file.new", "New", Key::N), ("file.open", "Open…", Key::O), ("file.close", "Close", Key::W)];

    fn new(close: bool, keymap: Option<&Keymap>) -> Self {
        let chords = Self::ITEMS.map(|(id, _, key)| keymap.map_or(Some(Chord::new(Mods::CMD, key)), |km| km.shown_chord(&CommandRef::new(id))));
        Self { close, chords }
    }

    fn items(self, tr: &dyn Fn(&'static str) -> String) -> impl Iterator<Item = Item> {
        Self::ITEMS.into_iter().zip(self.chords).map(move |((id, label, _), shortcut)| {
            let mut item = Item::new(CommandRef::new(id), tr(label)).english(label).enabled(id != "file.close" || self.close);
            item.shortcut = shortcut;
            item.layout_shortcut = true;
            item
        })
    }

    #[cfg(test)]
    fn insert(self, layout: &mut Layout, tr: &dyn Fn(&'static str) -> String) {
        let children = self.items(tr).map(Node::from).collect();
        // Insert after mac_layout so it cannot append a second, system Close Window.
        layout.bar.menus.insert(1, Menu::new(tr("File"), children).role(MenuRole::File));
    }
}

/// Commands that still run from the application menu while a modal dialog is open: `ui.quit` asks
/// about unsaved documents through `WordApp::quit`, matching the built-in Quit item and the Dock.
/// While a dialog's text field has focus (`field`), the Edit commands that [`field_input`] sends to
/// the field stay enabled too; document actions stay blocked. The revision differs per state so craft applies the change.
fn modal_rules(field: bool) -> ModalRules {
    let edit = EDIT_ITEMS.into_iter().flatten().map(|(id, ..)| id).filter(|id| field && field_input(id).is_some());
    ModalRules::default().in_dialogs(["ui.quit", "ui.minimize"].into_iter().chain(edit)).with_revision(u64::from(field))
}

/// What a focused text field gets for an Edit menu command.
#[derive(Debug, PartialEq)]
enum FieldInput {
    Key(KeyEquivalent),
    Paste,
}

/// The field input for an Edit menu command, by command id so it does not depend on the item's shortcut. Undo and Redo
/// are the fixed ⌘Z and ⇧⌘Z: egui's text edit undoes on those keys only, and craft's keymap never fires a text-editing
/// chord while a field has the keys (`TypingRule::fires`), so rebinding ⌘Z for Undo does not reach the field.
fn field_input(id: &str) -> Option<FieldInput> {
    let tap = |mods, key| FieldInput::Key(KeyEquivalent::Tap(Chord::new(mods, key)));
    Some(match id {
        "edit.cut" => FieldInput::Key(KeyEquivalent::Cut),
        "edit.copy" => FieldInput::Key(KeyEquivalent::Copy),
        "edit.paste" => FieldInput::Paste,
        "text.delete" => tap(Mods::NONE, Key::Delete),
        "edit.undo" => tap(Mods::CMD, Key::Z),
        "edit.redo" => tap(Mods { shift: true, ..Mods::CMD }, Key::Z),
        "select.all" => tap(Mods::CMD, Key::A),
        _ => return None,
    })
}

/// What an Edit menu command does: goes to the focused text field, or runs by id in the app.
#[derive(Debug, PartialEq)]
enum Route {
    Field(FieldInput),
    Command,
}

/// Where Edit menu command `id` goes. In a real field ([`in_field`]) it is the field's; with the page focused, or
/// nothing, it is the engine's command, so a rebound shortcut cannot change what the item does.
fn route(field: bool, id: &str) -> Route {
    match field.then(|| field_input(id)).flatten() {
        Some(input) => Route::Field(input),
        None => Route::Command,
    }
}

/// The command and parameters a click runs by id with the page focused. A menu click carries null params, but
/// `edit.paste` fills them from the system clipboard only when they are an object, as `run_fired` does for the ribbon
/// and shortcuts. While an equation is being edited, Delete is `equation.delete` (as the Delete key runs there) and
/// Paste is `equation.type` with the clipboard's text (as Cmd+V runs in `equation_input`), since `text.delete` and
/// `edit.paste` would leave the equation and act after it; if the clipboard has no text while editing an equation,
/// Paste does nothing rather than leaving the equation.
fn page_command(
    id: &str,
    params: serde_json::Value,
    editing_equation: bool,
    clipboard_text: impl FnOnce() -> Option<String>,
) -> Option<(String, serde_json::Value)> {
    if editing_equation && id == "edit.paste" {
        return clipboard_text().map(|text| ("equation.type".to_owned(), json!({"text": text})));
    }
    let params = if params.is_null() { json!({}) } else { params };
    let id = if editing_equation && id == "text.delete" { "equation.delete" } else { id };
    Some((id.to_owned(), params))
}

/// Whether a real text field has the keys in the window that has them. egui keeps focus per viewport and the menu is
/// updated in the root one, where a field focused in a document window does not show; the page, which the framework
/// counts as a text editor, is told apart by [`WordApp::page_has_keys`].
#[cfg(target_os = "macos")]
fn field_focused(ctx: &egui::Context, app: &WordApp) -> bool {
    let host = WindowHost::of(ctx);
    let key = host.key_window();
    // A field can take focus after the page was drawn. Only the key viewport can
    // answer from live egui focus. Other windows need their own saved page state.
    (key == ctx.viewport_id() && ctx.text_edit_focused()) || in_field(host.typing(), app.page_has_keys(key))
}

/// Sends `input` to the window that has the keys, as craft's menu driver sends key equivalents and ⌘V.
#[cfg(target_os = "macos")]
fn send_to_field(ctx: &egui::Context, input: FieldInput) {
    let host = WindowHost::of(ctx);
    let window = host.key_window();
    match input {
        FieldInput::Key(equivalent) => host.key_equivalent(window, equivalent),
        FieldInput::Paste => ctx.send_viewport_cmd_to(window, egui::ViewportCommand::RequestPaste),
    }
    ctx.request_repaint_of(window);
}

#[cfg(test)]
#[derive(Default)]
pub(super) struct FakeBackend {
    pub(super) synced: std::rc::Rc<std::cell::RefCell<Vec<MenuBar>>>,
    pub(super) events: std::rc::Rc<std::cell::RefCell<Vec<craft::menu::Event>>>,
    pub(super) dispatch: std::rc::Rc<std::cell::RefCell<Option<craft::menu::Dispatch>>>,
}

#[cfg(test)]
impl craft::menu::Backend for FakeBackend {
    fn sync(&mut self, bar: &MenuBar) {
        self.synced.borrow_mut().push(bar.clone());
    }

    fn attach(&mut self, dispatch: craft::menu::Dispatch) {
        *self.dispatch.borrow_mut() = Some(dispatch);
    }

    fn drain(&mut self) -> Vec<craft::menu::Event> {
        std::mem::take(&mut *self.events.borrow_mut())
    }
}

/// One item of a menu.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Entry {
    /// A registered command, run with no parameters, under its registry label.
    Cmd(&'static str),
    /// A command with parameters (JSON) under its own label.
    With(&'static str, &'static str, &'static str),
    /// A command whose standard shortcut also edits a focused text field.
    Input(&'static str, &'static str),
    /// File ▸ Open Recent.
    Recent,
    Sep,
}

use Entry::{Cmd, Input, Recent, Sep, With};

/// A dialog the ribbon opens (`ui.dialog`), under its ribbon label.
macro_rules! dialog {
    ($name:literal, $label:literal) => {
        With("ui.dialog", concat!(r#"{"name":""#, $name, r#""}"#), $label)
    };
}

/// A File (Backstage) page, as the ribbon's File tab opens it.
macro_rules! backstage {
    ($page:literal, $label:literal) => {
        With("ui.backstage", concat!(r#"{"value":true,"page":""#, $page, r#""}"#), $label)
    };
}

// Every item runs the way the ribbon (or the keyboard) runs it: commands that need input go
// through the ribbon's own dialog or Backstage page, never with empty parameters.
pub(crate) const FILE: &[Entry] = &[
    Cmd("file.new"),
    backstage!("new", "New from Template…"),
    Cmd("file.open"),
    Recent,
    Sep,
    Cmd("file.close"),
    Sep,
    Cmd("file.save"),
    Cmd("file.saveAs"),
    Sep,
    backstage!("export", "Export…"),
    backstage!("info", "Info"),
    Sep,
    Cmd("file.print"),
];

pub(crate) const EDIT: &[Entry] = &[
    Input("edit.undo", "Undo"),
    Input("edit.redo", "Redo"),
    Cmd("edit.repeat"),
    Sep,
    Input("edit.cut", "Cut"),
    Input("edit.copy", "Copy"),
    Input("edit.paste", "Paste"),
    Cmd("edit.pasteSpecial"),
    Cmd("edit.pasteText"),
    Cmd("edit.pasteMerge"),
    Input("text.delete", "Delete"),
    Input("select.all", "Select All"),
    Sep,
    Cmd("edit.formatPainter"),
    Sep,
    Cmd("edit.find"),
    dialog!("replace", "Replace…"),
    Cmd("edit.advancedFind"),
    Cmd("edit.findNext"),
    Cmd("edit.findPrevious"),
];

pub(crate) const VIEW: &[Entry] = &[
    Cmd("view.draft"),
    Cmd("view.webLayout"),
    Cmd("view.printLayout"),
    Cmd("view.outline"),
    Cmd("view.readMode"),
    Cmd("view.focus"),
    Cmd("view.immersive"),
    Sep,
    Cmd("view.ruler"),
    Cmd("view.gridlines"),
    Cmd("view.navigationPane"),
    Cmd("view.marks"),
    Cmd("view.hideWhiteSpace"),
    Sep,
    Cmd("view.zoom100"),
    Cmd("view.zoomIn"),
    Cmd("view.zoomOut"),
    Cmd("view.onePage"),
    Cmd("view.multiplePages"),
    Cmd("view.pageWidth"),
    dialog!("zoom", "Zoom…"),
    Sep,
    Cmd("review.changes"),
    Sep,
    Cmd("view.darkMode"),
    Cmd("view.split"),
    With("ui.collapseRibbon", "{}", "Collapse Ribbon"),
];

pub(crate) const GO: &[Entry] = &[
    Cmd("caret.docStart"),
    Cmd("caret.docEnd"),
    Cmd("caret.pageUp"),
    Cmd("caret.pageDown"),
    Cmd("caret.paraUp"),
    Cmd("caret.paraDown"),
    Sep,
    dialog!("goto", "Go To…"),
    Cmd("edit.goBack"),
    Sep,
    Cmd("review.nextComment"),
    Cmd("review.previousComment"),
    Cmd("review.nextChange"),
    Cmd("review.previousChange"),
    Cmd("references.nextFootnote"),
];

pub(crate) const INSERT: &[Entry] = &[
    Cmd("insert.pageBreak"),
    Cmd("insert.blankPage"),
    Cmd("insert.coverPage"),
    Sep,
    dialog!("insertTable", "Insert Table…"),
    Cmd("insert.picture"),
    Cmd("insert.icon"),
    Cmd("insert.smartArt"),
    Cmd("insert.chart"),
    Sep,
    dialog!("link", "Link"),
    dialog!("bookmark", "Bookmark"),
    Cmd("insert.crossReference"),
    Cmd("review.newComment"),
    Sep,
    Cmd("insert.header"),
    Cmd("insert.footer"),
    Cmd("insert.pageNumber"),
    Sep,
    Cmd("insert.textBox"),
    Cmd("insert.dropCap"),
    dialog!("dateTime", "Date & Time…"),
    dialog!("field", "Field…"),
    Cmd("insert.object"),
    Sep,
    Cmd("insert.equation"),
    dialog!("symbol", "Symbol"),
    Sep,
    Cmd("references.footnote"),
    Cmd("references.endnote"),
    Cmd("references.caption"),
    dialog!("toc", "Custom Table of Contents…"),
    Cmd("references.citation"),
    Cmd("references.bibliography"),
];

pub(crate) const FORMAT: &[Entry] = &[
    dialog!("font", "Font"),
    dialog!("paragraph", "Paragraph"),
    Sep,
    Cmd("format.bold"),
    Cmd("format.italic"),
    Cmd("format.underline"),
    Cmd("format.strikethrough"),
    Cmd("format.subscript"),
    Cmd("format.superscript"),
    Cmd("format.clear"),
    Sep,
    Cmd("para.alignLeft"),
    Cmd("para.alignCenter"),
    Cmd("para.alignRight"),
    Cmd("para.justify"),
    Sep,
    Cmd("para.bullets"),
    Cmd("para.numbering"),
    Cmd("para.indent"),
    Cmd("para.outdent"),
    Cmd("para.tabs"),
    Cmd("para.borders"),
    Sep,
    dialog!("newStyle", "Create a Style"),
    dialog!("manageStyles", "Manage Styles"),
    Sep,
    dialog!("watermark", "Custom Watermark…"),
    Cmd("design.pageBorders"),
    dialog!("pageSetup", "Page Setup"),
];

pub(crate) const TOOLS: &[Entry] = &[
    Cmd("review.spelling"),
    Cmd("review.thesaurus"),
    dialog!("wordCount", "Word Count"),
    Cmd("review.language"),
    Cmd("tools.autocorrect"),
    Sep,
    Cmd("review.trackChanges"),
    Cmd("review.acceptAll"),
    Cmd("review.rejectAll"),
    Cmd("review.compare"),
    Sep,
    Cmd("review.readAloud"),
    Cmd("file.accessibility"),
    Sep,
    Cmd("tools.macros"),
    Cmd("tools.templates"),
    dialog!("customizeKeyboard", "Customize Keyboard"),
    dialog!("customizeRibbon", "Customize Ribbon"),
];

pub(crate) const TABLE: &[Entry] = &[
    Cmd("table.draw"),
    Sep,
    dialog!("insertTable", "Insert Table…"),
    Cmd("table.insertRowAbove"),
    Cmd("table.insertRowBelow"),
    Cmd("table.insertColumnLeft"),
    Cmd("table.insertColumnRight"),
    Sep,
    Cmd("table.deleteTable"),
    Cmd("table.deleteRow"),
    Cmd("table.deleteColumn"),
    Cmd("table.deleteCells"),
    Sep,
    Cmd("table.selectTable"),
    Cmd("table.selectRow"),
    Cmd("table.selectColumn"),
    Cmd("table.selectCell"),
    Sep,
    Cmd("table.merge"),
    Cmd("table.split"),
    Cmd("table.splitTable"),
    Sep,
    Cmd("table.fromText"),
    Cmd("table.toText"),
    Sep,
    Cmd("table.properties"),
];

pub(crate) const HELP: &[Entry] = &[Cmd("tools.search")];

/// The menus after the application menu, with their (catalog) titles.
pub(crate) const MENUS: [(&str, &[Entry]); 10] = [
    ("File", FILE),
    ("Edit", EDIT),
    ("View", VIEW),
    ("Go", GO),
    ("Insert", INSERT),
    ("Format", FORMAT),
    ("Tools", TOOLS),
    ("Table", TABLE),
    ("Window", &[Cmd("view.newWindow"), Cmd("view.arrangeAll")]),
    ("Help", HELP),
];

#[cfg(target_os = "macos")]
pub(crate) use appkit::AppMenu;
#[cfg(target_os = "macos")]
mod appkit {
    use super::{
        EDIT_ITEMS, Entry, FileActions, MENUS, Route, edit_chords, edit_enabled_mask, field_focused, modal_rules, page_command, route, send_to_field,
        standard_menus,
    };
    use craft::keymap::{Chord, Key, Keymap, Mods};
    use craft::menu::{
        Builtin, CommandRef, Gate, Item, ItemRole, ItemState, Layout, LayoutOptions, Menu, MenuBar, MenuRole, NativeMenu, Node, apply_state,
        mac_layout,
    };
    use craft::ui::contract::Tracked;
    use craft::ui::runtime::commands::ClipboardHandle;
    use craft::ui::runtime::{
        commands::{self, CommandSet as _},
        windows::{WindowAction, WindowHost},
    };
    use serde_json::json;
    use wordcraft_ui_egui::{WordApp, i18n};

    const APP_NAME: &str = "WordCraft";
    const QUIT: &str = "Quit WordCraft";
    const MINIMIZE: &str = "ui.minimize";

    fn menu_item(entry: Entry, app: &WordApp, tr: &dyn Fn(&'static str) -> String, keymap: Option<&Keymap>) -> Option<Node> {
        let (command, label) = match entry {
            Entry::Cmd(id) => {
                let label = app.session.registry.get(id)?.label;
                (CommandRef::new(id), label)
            }
            Entry::With(id, params, label) => (CommandRef::with_params(id, serde_json::from_str(params).ok()?), label),
            Entry::Input(id, label) => (CommandRef::new(id), label),
            Entry::Recent => return Some(recent_menu(&app.ui.recent, tr)),
            Entry::Sep => return Some(Node::Separator),
        };
        let id = command.id.as_str();

        let document_shortcut = matches!(id, "file.save" | "file.saveAs" | "file.print" | "edit.find") && command.params.is_null();
        let shortcut = if document_shortcut || document_format(id) { keymap.and_then(|map| map.shown_chord(&command)) } else { None };
        let mut item = Item::new(command, tr(label)).english(label);
        item.shortcut = shortcut;
        Some(item.into())
    }

    fn recent_menu(paths: &[String], tr: &dyn Fn(&'static str) -> String) -> Node {
        let mut entries = paths
            .iter()
            .map(|path| {
                let name = std::path::Path::new(path).file_name().map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
                Item::new(CommandRef::with_params("file.open", json!({"path": path})), name).into()
            })
            .collect::<Vec<_>>();
        if entries.is_empty() {
            entries.push(Item::new(CommandRef::new("ui.nativeMenu.noRecent"), tr("No Recent Files")).enabled(false).into());
        }
        Node::submenu(tr("Open Recent"), entries).english("Open Recent").enabled(!paths.is_empty())
    }

    fn model(tr: &dyn Fn(&'static str) -> String, app: &WordApp, keymap: Option<&Keymap>) -> MenuBar {
        let [mut application, edit] = standard_menus(tr, super::ALL_EDIT_ENABLED, &edit_chords(keymap));
        application.children.insert(1, Item::new(CommandRef::new("file.options"), tr("Settings…")).role(ItemRole::Settings).into());
        let file = FileActions::new(app.has_document() || app.can_close_empty_window(), keymap);
        let files = file.items(tr).collect::<Vec<_>>();
        let mut menus = vec![application];
        menus.extend(MENUS.iter().map(|&(title, entries)| {
            let role = match title {
                "File" => MenuRole::File,
                "Edit" => MenuRole::Edit,
                "View" => MenuRole::View,
                "Window" => MenuRole::Window,
                "Help" => MenuRole::Help,
                _ => MenuRole::Other,
            };
            let children = entries
                .iter()
                .filter_map(|&entry| match entry {
                    Entry::Input(id, _) => edit.children.iter().find(|n| matches!(n, Node::Item(item) if item.command.id == id)).cloned(),
                    Entry::Cmd(id @ ("file.new" | "file.open" | "file.close")) => {
                        files.iter().find(|item| item.command.id == id).cloned().map(Node::from)
                    }
                    _ => menu_item(entry, app, tr, keymap),
                })
                .collect();
            Menu::new(tr(title), children).english(title).role(role)
        }));
        MenuBar::new(menus)
    }

    fn document_format(id: &str) -> bool {
        matches!(id, "format.bold" | "format.italic" | "format.underline")
    }

    fn layout(bar: &MenuBar, tr: &dyn Fn(&'static str) -> String, keys: &dyn Fn(&Chord) -> Option<CommandRef>, typing: bool) -> Layout {
        // `mac_layout` words About as the template; WordCraft's catalogs translate the whole label.
        let label = |s: &'static str| {
            tr(match s {
                "About {app}" => "About WordCraft",
                "Quit {app}" => QUIT,
                s => s,
            })
        };
        let mut layout = mac_layout(bar, &LayoutOptions::new(APP_NAME).label(&label).keys(keys));
        // Run the document's rich Paste command directly. A focused text field still needs
        // the framework's clipboard event so it can paste into the field.
        if let Some(edit) = layout.bar.menus.iter_mut().find(|menu| menu.role == MenuRole::Edit) {
            for node in &mut edit.children {
                if let Node::Item(item) = node
                    && item.command.id == "edit.paste"
                {
                    item.layout_shortcut = !typing;
                }
            }
        }
        // File › Close already uses the app's Save Changes flow, even if Cmd+W is unbound.
        if let Some(file) = layout.bar.menus.iter_mut().find(|menu| menu.role == MenuRole::File) {
            file.children.retain(|node| !matches!(node, Node::Standard { kind: craft::menu::Standard::CloseWindow, .. }));
            craft::menu::tidy(&mut file.children);
        }
        // Minimize acts on the focused document window, including with a windowless root.
        if let Some(window) = layout.bar.menus.iter_mut().find(|menu| menu.role == MenuRole::Window) {
            for node in &mut window.children {
                if let Node::Item(item) = node
                    && Builtin::of(&item.command) == Some(Builtin::Minimize)
                {
                    item.command = CommandRef::new(MINIMIZE);
                }
            }
        }
        layout
    }

    fn available(app: &WordApp, command: &CommandRef) -> bool {
        match command.id.as_str() {
            "file.close" => app.has_document() || app.can_close_empty_window(),
            "ui.nativeMenu.noRecent" => false,
            "ui.backstage" => {
                app.has_document()
                    || matches!(command.params.get("page").and_then(serde_json::Value::as_str), Some("home" | "new" | "open" | "options"))
            }
            "ui.dialog" if !app.has_document() => {
                matches!(command.params.get("name").and_then(serde_json::Value::as_str), Some("about" | "commands"))
            }
            "edit.undo" => app.session.can_undo() && app.command_enabled("edit.undo"),
            "edit.redo" => app.session.can_redo() && app.command_enabled("edit.redo"),
            // Thesaurus returns synonyms to automation. The desktop app has no results view for them.
            "review.thesaurus" => false,
            "ui.dialog" if command.params.get("name").and_then(serde_json::Value::as_str) == Some("insertTable") => {
                app.command_enabled("insert.table")
            }
            id => app.command_enabled(id),
        }
    }

    fn update_model(bar: &mut Tracked<MenuBar>, app: &WordApp, typing: bool) {
        let picker_open = app.file_dialog_open();
        let enabled = edit_enabled_mask(app, typing);
        apply_state(bar, |command| {
            if picker_open {
                // The native file picker owns the keys while it is open, including editing shortcuts.
                return ItemState::default().enabled(command.id == "ui.quit");
            }
            // When a dialog's text field has focus these items go to the field via craft-menu's
            // key handling rather than using the document's selection and undo history.
            let enabled = if typing && document_format(&command.id) {
                false
            } else if let Some(bit) = EDIT_ITEMS.into_iter().flatten().position(|(id, ..)| id == command.id) {
                enabled & (1 << bit) != 0 && (typing || available(app, command))
            } else {
                available(app, command)
            };
            ItemState::default().enabled(enabled)
        });
    }

    fn gate(app: &mut WordApp, typing: bool) -> Gate {
        let picker_open = app.file_dialog_open();
        Gate::default()
            .modal(picker_open || app.dialog_host_mut().shows_modal())
            .text_editing(typing && !picker_open)
            .recording_shortcut(app.native_menu_recording_shortcut())
    }

    fn shortcut_holder(ctx: &egui::Context, chord: &Chord) -> Option<CommandRef> {
        // Keep #4303's standard AppKit Hide and Minimize keys.
        if *chord == Chord::new(Mods::CMD, Key::H) || *chord == Chord::new(Mods::CMD, Key::M) {
            return None;
        }
        let holder = commands::holder(ctx, chord)?;
        // Quit is the same action in the framework keymap and the native menu. Let the native row
        // keep Cmd+Q and ask about unsaved documents through `WordApp::quit`.
        Some(if holder.id == commands::QuitCommand::Quit.id() { CommandRef::new("ui.quit") } else { holder })
    }

    pub(crate) struct AppMenu {
        native: NativeMenu,
        bar: Tracked<MenuBar>,
        lang: i18n::Lang,
        keymap_generation: u64,
        recent: Vec<String>,
    }

    impl AppMenu {
        pub(crate) fn install(ctx: &egui::Context, app: &WordApp) -> Option<Self> {
            let lang = i18n::Lang::from_pref(&app.ui.language);
            let tr = |s| i18n::tr(lang, s).to_owned();
            let keymap = commands::keymap(ctx);
            let mut bar = Tracked::new(model(&tr, app, keymap.as_deref()));
            let typing = field_focused(ctx, app);
            update_model(&mut bar, app, typing);
            let native = craft::menu::mac::install(ctx, &layout(&bar, &tr, &|chord| shortcut_holder(ctx, chord), typing).bar);
            let Some(mut native) = native else {
                log::warn!("the WordCraft application menu could not be installed");
                return None;
            };
            native.set_modal_rules(modal_rules(typing));
            Some(Self { native, bar, lang, keymap_generation: commands::keymap_generation(ctx), recent: app.ui.recent.clone() })
        }

        pub(crate) fn poll(&mut self, ctx: &egui::Context) {
            self.native.poll(ctx);
        }

        pub(crate) fn update(&mut self, app: &mut WordApp, ctx: &egui::Context) {
            let host = WindowHost::of(ctx);
            let typing = field_focused(ctx, app);
            self.native.set_modal_rules(modal_rules(typing));
            self.native.set_gate(gate(app, typing));
            for command in self.native.take_clicks(ctx) {
                // Recheck the gate in case an earlier action opened a dialog.
                let field = field_focused(ctx, app);
                if !gate(app, field).allows_under(&modal_rules(field), &command) {
                    continue;
                }
                if command.id == MINIMIZE {
                    host.act(host.key_window(), WindowAction::Minimize);
                } else if let Route::Field(input) = route(field, &command.id) {
                    send_to_field(ctx, input);
                } else if let Some(bit) = EDIT_ITEMS.into_iter().flatten().position(|(id, ..)| id == command.id) {
                    if edit_enabled_mask(app, false) & (1 << bit) != 0
                        && let Some((id, params)) = page_command(&command.id, command.params, app.session.math.is_some(), || {
                            ClipboardHandle::of(ctx).read_text().ok().flatten()
                        })
                        && let Err(error) = app.run(&id, params)
                    {
                        log::warn!("application menu: {error}");
                    }
                } else if !(field && document_format(&command.id)) && available(app, &command) {
                    app.run_native_menu_command(ctx, command);
                }
            }
            self.refresh(app, ctx);
        }

        // Drawing may change the focused window. Synchronize state without dispatching the same action twice.
        pub(crate) fn refresh(&mut self, app: &mut WordApp, ctx: &egui::Context) {
            let typing = field_focused(ctx, app);
            self.native.set_modal_rules(modal_rules(typing));
            self.native.set_gate(gate(app, typing));
            let lang = i18n::Lang::from_pref(&app.ui.language);
            let tr = |s| i18n::tr(lang, s).to_owned();
            let keymap = commands::keymap(ctx);
            let generation = commands::keymap_generation(ctx);
            if self.lang.code() != lang.code() || self.recent != app.ui.recent || self.keymap_generation != generation {
                self.bar = Tracked::new(model(&tr, app, keymap.as_deref()));
                self.lang = lang;
                self.recent.clone_from(&app.ui.recent);
                self.keymap_generation = generation;
            }
            update_model(&mut self.bar, app, typing);
            for clash in
                self.native.sync_with(&(&self.bar, generation, typing), || layout(&self.bar, &tr, &|chord| shortcut_holder(ctx, chord), typing))
            {
                log::warn!("application menu: {clash:?}");
            }
        }

        #[cfg(test)]
        pub(crate) fn with_backend(backend: impl craft::menu::Backend + 'static, app: &WordApp) -> Self {
            let mut native = NativeMenu::new(Box::new(backend));
            native.set_modal_rules(modal_rules(false));
            let lang = i18n::Lang::from_pref(&app.ui.language);
            let bar = Tracked::new(model(&|s| i18n::tr(lang, s).to_owned(), app, None));
            Self { native, bar, lang, keymap_generation: 0, recent: app.ui.recent.clone() }
        }
    }

    #[cfg(test)]
    #[test]
    fn native_paste_shortcut_routes_to_the_document_or_focused_field() {
        use craft::menu::{Dispatch, Event};

        let paste = CommandRef::new("edit.paste");
        let chord = Chord::new(Mods::CMD, Key::V);
        let mut item = Item::new(paste.clone(), "Paste");
        item.shortcut = Some(chord);
        let bar = MenuBar::new(vec![Menu::new("Edit", vec![item.into()]).role(MenuRole::Edit)]);
        let dispatch = Dispatch::default();

        for typing in [false, true] {
            let native = layout(&bar, &str::to_owned, &|_| None, typing);
            let item = native
                .bar
                .menus
                .iter()
                .flat_map(|menu| &menu.children)
                .find_map(|node| match node {
                    Node::Item(item) if item.command.id == "edit.paste" => Some(item),
                    _ => None,
                })
                .expect("the native Edit menu has a Paste command");
            let event = dispatch.chosen(&item.command, item.shortcut.as_ref(), item.layout_shortcut, true, Mods::CMD, None);
            if typing {
                assert!(matches!(event, Event::Key(key) if key == chord));
            } else {
                assert!(matches!(event, Event::Click(command) if command == paste));
            }
        }
    }
}

#[cfg(test)]
mod catalog_tests {
    use super::*;

    /// Every command the menus name is registered (a renamed command would silently vanish).
    /// Reject menu entries that refer to neither an engine nor a UI command.
    #[test]
    fn every_menu_command_is_registered() {
        let reg = wordcraft_engine::cmd::registry();
        let mut missing = Vec::new();
        for (_, entries) in MENUS {
            for e in entries {
                if let Entry::Cmd(id) | Entry::Input(id, _) = e
                    && !id.starts_with("ui.")
                    && reg.get(id).is_none()
                {
                    missing.push(*id);
                }
            }
        }
        assert!(missing.is_empty(), "unregistered menu commands: {missing:?}");
    }

    /// Flatten the menu definitions for registry and parameter validation.
    fn all_entries() -> Vec<Entry> {
        let mut v = vec![dialog!("about", "About WordCraft"), With("file.options", "{}", "Settings…")];
        for (_, entries) in MENUS {
            v.extend_from_slice(entries);
        }
        v
    }

    /// Keep every declarative parameter payload valid JSON.
    #[test]
    fn json_params_parse() {
        for e in all_entries() {
            if let Entry::With(_, p, _) = e {
                assert!(serde_json::from_str::<serde_json::Value>(p).is_ok(), "{p}");
            }
        }
    }

    /// Every item does something on a sample document, as its ribbon button would: no command
    /// fails for want of parameters, and every dialog it names exists.
    #[test]
    fn every_item_runs_on_a_sample_document() {
        use wordcraft_ui_egui::{Services, WordApp};
        // These open the system's file, print or sound services, or end the session.
        const SKIP: &[&str] = &[
            "file.open",
            "file.save",
            "file.saveAs",
            "file.print",
            "file.close",
            "insert.picture",
            "insert.object",
            "review.compare",
            "review.readAloud",
            "table.fromText",
            "table.toText",
        ];
        let mut failures = Vec::new();
        for e in all_entries() {
            let (id, params) = match e {
                Entry::Cmd(id) => (id, serde_json::json!({})),
                Entry::With(id, p, _) => (id, serde_json::from_str(p).unwrap()),
                _ => continue,
            };
            if SKIP.contains(&id) {
                continue;
            }
            let mut app = WordApp::new(wordcraft_engine::Session::new(wordcraft_engine::sample::sample_document()), Services::default());
            let ctx = egui::Context::default();
            app.logic(&ctx);
            let r = app.run(id, params.clone());
            // Commands that need something first (a search, a copy, an edit) say so, as their
            // keys do; that is not a dead item.
            const NEEDS_STATE: &[&str] = &[
                "edit.repeat",
                "edit.pasteText",
                "edit.pasteMerge",
                "edit.findNext",
                "edit.findPrevious",
                "edit.goBack",
                "table.insertRowAbove",
                "table.insertRowBelow",
                "table.insertColumnLeft",
                "table.insertColumnRight",
                "table.deleteTable",
                "table.deleteRow",
                "table.deleteColumn",
                "table.deleteCells",
                "table.selectTable",
                "table.selectRow",
                "table.selectColumn",
                "table.selectCell",
                "table.merge",
                "table.split",
                "table.splitTable",
                "table.properties",
                "view.arrangeAll",
            ];
            if let Err(err) = &r
                && !NEEDS_STATE.contains(&id)
            {
                failures.push(format!("{id} {params}: {err}"));
            } else if id == "ui.dialog" && app.dialog_host_mut().is_empty() {
                failures.push(format!("{id} {params}: no such dialog"));
            }
        }
        assert!(failures.is_empty(), "menu items that do nothing:\n{}", failures.join("\n"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The catalogs translate "About WordCraft" and have no "About {app}" row.
    #[test]
    fn about_shows_the_catalogs_translation() {
        let translate = |s: &'static str| if s == "About WordCraft" { "Über WordCraft".to_owned() } else { s.to_owned() };
        let layout = layout(&translate);
        let about = layout.bar.items().into_iter().find(|item| item.role == Some(ItemRole::About)).unwrap();
        assert_eq!(about.label, "Über WordCraft");
    }

    #[test]
    fn native_edit_shortcuts_follow_custom_assignments_and_removals() {
        use craft::keymap::{Binding, CommandDef, Platform, Policy, Scope, Scopes};
        use craft::ui::runtime::commands::{CommandSet as _, EditCommands};

        let binding = |s| Binding::parse(s).unwrap();
        let defs = vec![
            CommandDef::new(EditCommands::SelectAll.id(), "Select All", Scope::app()).with_default(binding("Cmd+A")),
            CommandDef::new("select.all", "Select All", Scope::app()).with_default(binding("Cmd+A")),
            CommandDef::new("edit.redo", "Redo", Scope::app()).with_default(binding("Cmd+Y")).with_default(binding("Cmd+Shift+Z")),
        ];
        let mut map = Keymap::new(defs, Scopes::new(), Platform::Mac);
        for (id, shortcut) in [("select.all", "Cmd+Shift+A"), ("edit.redo", "Cmd+Alt+Y")] {
            let command = CommandRef::new(id);
            let shown = |map: &Keymap| {
                let layout = layout_with(&str::to_owned, ALL_EDIT_ENABLED, &edit_chords(Some(map)));
                layout.bar.items().into_iter().find(|item| item.command.id == id).unwrap().shortcut
            };
            let custom = binding(shortcut);
            let chord = custom.trigger.chord;
            map.set_bindings(&command, vec![custom], Policy::Steal).unwrap();
            assert_eq!(shown(&map), Some(chord));
            map.set_bindings(&command, vec![], Policy::Steal).unwrap();
            assert_eq!(shown(&map), None);
        }
    }

    #[test]
    fn new_and_open_run_without_a_window_to_receive_keys() {
        let fake = FakeBackend::default();
        let events = fake.events.clone();
        let dispatch = fake.dispatch.clone();
        let mut menu = NativeMenu::new(Box::new(fake));
        let ctx = egui::Context::default();
        let tr = |s: &'static str| s.to_owned();
        let mut bar = layout(&tr);
        FileActions::new(false, None).insert(&mut bar, &tr);
        let items = bar.bar.items();
        let dispatch = dispatch.borrow().as_ref().unwrap().clone();
        for key in [Key::N, Key::O] {
            let chord = Chord::new(Mods::CMD, key);
            let item = items.iter().find(|it| it.shortcut == Some(chord)).unwrap();
            events.borrow_mut().push(dispatch.chosen(&item.command, item.shortcut.as_ref(), item.layout_shortcut, true, chord.mods, None));
        }
        assert!(!items.iter().find(|it| it.command.id == "file.close").unwrap().enabled);
        menu.sync_with("empty", || bar);
        menu.poll(&ctx);
        assert_eq!(menu.take_clicks(&ctx), vec![CommandRef::new("file.new"), CommandRef::new("file.open")]);
    }

    /// ⌘Q and the menu's Quit run `ui.quit`, which asks about unsaved documents; craft's built-in Quit only closes the root window (#8709).
    #[test]
    fn quit_runs_the_command_that_asks_about_documents() {
        let layout = layout(&|s| s.to_owned());
        let quit = layout.bar.items().into_iter().find(|item| item.role == Some(ItemRole::Quit)).unwrap();
        assert_eq!(quit.command.id, "ui.quit");
    }

    /// Quit stays enabled while a modal dialog is open, and both a menu click and ⌘Q pass the gate (#8792).
    #[test]
    fn quit_stays_enabled_and_runs_under_modal_rules() {
        let fake = FakeBackend::default();
        let synced = fake.synced.clone();
        let events = fake.events.clone();
        let dispatch_cell = fake.dispatch.clone();
        let mut menu = NativeMenu::new(Box::new(fake));
        menu.set_modal_rules(modal_rules(false));
        menu.set_gate(Gate::default().modal(true));
        let ctx = egui::Context::default();
        menu.sync_with("en", || layout(&|s| s.to_owned()));

        let bar = synced.borrow();
        let last = bar.last().unwrap();
        let about = last.items().into_iter().find(|item| item.role == Some(ItemRole::About)).unwrap().clone();
        let quit = last.items().into_iter().find(|item| item.role == Some(ItemRole::Quit)).unwrap().clone();
        drop(bar);

        assert!(!about.enabled, "About is greyed while a modal dialog is open");
        assert!(quit.enabled, "Quit stays enabled while a modal dialog is open");

        let dispatch = dispatch_cell.borrow().as_ref().unwrap().clone();
        let cmd_q = quit.shortcut.unwrap();
        events.borrow_mut().extend([
            dispatch.chosen(&about.command, about.shortcut.as_ref(), about.layout_shortcut, false, Default::default(), None),
            dispatch.chosen(&quit.command, Some(&cmd_q), quit.layout_shortcut, false, Default::default(), None),
            dispatch.chosen(&quit.command, Some(&cmd_q), quit.layout_shortcut, true, cmd_q.mods, None),
        ]);
        menu.poll(&ctx);
        assert_eq!(menu.take_clicks(&ctx), vec![quit.command.clone(), quit.command]);
    }

    /// While a dialog's text field has focus the Edit commands stay enabled and clickable under a modal; document actions and
    /// Edit commands without a focused field do not.
    #[test]
    fn edit_commands_pass_modal_rules_while_typing() {
        let click = |typing: bool, id: &str| {
            let fake = FakeBackend::default();
            let synced = fake.synced.clone();
            let events = fake.events.clone();
            let dispatch_cell = fake.dispatch.clone();
            let mut menu = NativeMenu::new(Box::new(fake));
            menu.set_modal_rules(modal_rules(typing));
            menu.set_gate(Gate::default().modal(true).text_editing(typing));
            let ctx = egui::Context::default();
            menu.sync_with("en", || layout(&|s| s.to_owned()));
            let bar = synced.borrow();
            let item = bar
                .last()
                .unwrap()
                .items()
                .into_iter()
                .find(|item| item.command.id == id || item.role == Some(ItemRole::About) && id == "about")
                .unwrap()
                .clone();
            drop(bar);
            let dispatch = dispatch_cell.borrow().as_ref().unwrap().clone();
            events.borrow_mut().push(
                // Without a shortcut the click stays a command click, as for Delete or a rebound Copy.
                dispatch.chosen(&item.command, None, false, false, Default::default(), None),
            );
            menu.poll(&ctx);
            (item.enabled, menu.take_clicks(&ctx).len() == 1)
        };
        for id in ["edit.copy", "edit.cut", "text.delete"] {
            assert_eq!(click(true, id), (true, true), "{id} runs while typing in a dialog");
        }
        assert_eq!(click(true, "about"), (false, false), "About stays blocked while typing in a dialog");
        assert_eq!(click(false, "text.delete"), (false, false), "Delete is blocked under a modal without a focused field");
    }

    /// The macOS menu bar exposes an Edit menu with standard clipboard/editing actions so system
    /// tools like PopClip detect Copy/Cut/Paste (#7712).
    #[test]
    fn edit_menu_exposes_clipboard_and_editing_actions() {
        let layout = layout(&|s| s.to_owned());
        let roles: Vec<_> = layout.bar.menus.iter().map(|m| m.role).collect();
        assert_eq!(roles, [MenuRole::App, MenuRole::Edit]);
        let edit = layout.bar.menus.iter().find(|m| m.role == MenuRole::Edit).unwrap();
        let ids: Vec<_> = edit
            .children
            .iter()
            .filter_map(|n| match n {
                Node::Item(it) => Some(it.command.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(ids, ["edit.undo", "edit.redo", "edit.cut", "edit.copy", "edit.paste", "text.delete", "select.all"]);
    }

    /// Editing commands go to a focused field by command id, also Delete and unbound shortcuts, and other commands do not.
    #[test]
    fn editing_commands_target_the_field_by_id() {
        assert_eq!(field_input("edit.copy"), Some(FieldInput::Key(KeyEquivalent::Copy)));
        assert_eq!(field_input("edit.cut"), Some(FieldInput::Key(KeyEquivalent::Cut)));
        assert_eq!(field_input("edit.paste"), Some(FieldInput::Paste));
        assert_eq!(field_input("text.delete"), Some(FieldInput::Key(KeyEquivalent::Tap(Chord::new(Mods::NONE, Key::Delete)))));
        assert_eq!(field_input("file.save"), None);
    }

    /// The document page is a text editor to the framework, so `typing` is true on it, but it is not a field: Edit commands
    /// run by id (also with Undo's ⌘Z rebound, where a fixed ⌘Z would reach nothing), and Cut and Copy follow the selection.
    #[test]
    fn page_focus_is_not_a_text_field() {
        assert!(in_field(true, false), "a dialog's input is a field");
        assert!(!in_field(true, true), "the page is not");
        assert!(!in_field(false, false));

        let field = in_field(true, true);
        for id in ["edit.undo", "edit.redo", "edit.cut", "edit.copy", "edit.paste", "text.delete", "select.all"] {
            assert_eq!(route(field, id), Route::Command, "{id} runs by id with the page focused");
        }
        assert_eq!(route(true, "edit.undo"), Route::Field(FieldInput::Key(KeyEquivalent::Tap(Chord::new(Mods::CMD, Key::Z)))));
        assert_eq!(route(true, "file.save"), Route::Command);

        // Nothing selected: Cut and Copy are off, Undo is on; a real field leaves all on.
        let no_selection = |id: &str| id != "edit.cut" && id != "edit.copy";
        let mask = enabled_mask(field, false, no_selection);
        let on = |mask: u8, id: &str| {
            let bit = EDIT_ITEMS.into_iter().flatten().position(|(item, ..)| item == id).unwrap();
            mask & (1 << bit) != 0
        };
        assert!(!on(mask, "edit.cut") && !on(mask, "edit.copy"), "Cut and Copy need a selection on the page");
        assert!(on(mask, "edit.undo"));
        assert_eq!(enabled_mask(in_field(true, false), false, no_selection), ALL_EDIT_ENABLED);
    }

    /// In Read Mode only Copy and Select All stay enabled, as the page ignores the other editing keys.
    #[test]
    fn read_mode_greys_every_edit_item_but_copy_and_select_all() {
        let on = |mask: u8, id: &str| {
            let bit = EDIT_ITEMS.into_iter().flatten().position(|(item, ..)| item == id).unwrap();
            mask & (1 << bit) != 0
        };
        let mask = enabled_mask(false, true, |_| true);
        for (id, ..) in EDIT_ITEMS.into_iter().flatten() {
            assert_eq!(on(mask, id), matches!(id, "edit.copy" | "select.all"), "{id} in Read Mode");
        }
        assert_eq!(enabled_mask(false, false, |_| true), ALL_EDIT_ENABLED, "all stay on outside Read Mode");
    }

    /// A menu click's null params become `{}` so Paste reads the system clipboard, and Delete and Paste in an equation
    /// become `equation.delete` and `equation.type` (with clipboard text) so they stay inside the equation.
    #[test]
    fn page_clicks_get_object_params_and_equation_commands() {
        let (id, params) = page_command("edit.paste", serde_json::Value::Null, false, || None).unwrap();
        assert_eq!((id.as_str(), &params), ("edit.paste", &json!({})));
        assert_eq!(page_command("edit.copy", json!({"a": 1}), false, || None).unwrap().1, json!({"a": 1}), "given params are kept");

        assert_eq!(page_command("text.delete", json!({}), true, || None).unwrap().0, "equation.delete");
        assert_eq!(page_command("text.delete", json!({}), false, || None).unwrap().0, "text.delete");
        assert_eq!(page_command("edit.cut", json!({}), true, || None).unwrap().0, "edit.cut", "only Delete and Paste change in an equation");

        let (id, params) = page_command("edit.paste", serde_json::Value::Null, true, || Some("a/b".to_owned())).unwrap();
        assert_eq!((id.as_str(), &params), ("equation.type", &json!({"text": "a/b"})));
        assert_eq!(page_command("edit.paste", serde_json::Value::Null, true, || None), None);
    }

    /// Edit › Cut and Copy follow selection state and dispatch clicks to `WordApp::run` (#7712).
    #[test]
    fn edit_menu_tracks_selection_and_dispatches_copy() {
        let fake = FakeBackend::default();
        let synced = fake.synced.clone();
        let events = fake.events.clone();
        let dispatch_cell = fake.dispatch.clone();
        let mut menu = NativeMenu::new(Box::new(fake));
        let ctx = egui::Context::default();
        let chords = edit_chords(None);

        // With Cut (bit 2) and Copy (bit 3) disabled (no selection):
        let no_sel = ALL_EDIT_ENABLED & !(1 << 2) & !(1 << 3);
        menu.sync_with(&("en", no_sel, chords), || layout_with(&|s| s.to_owned(), no_sel, &chords));
        let bar = synced.borrow();
        let copy_off = bar.last().unwrap().items().into_iter().find(|it| it.command.id == "edit.copy").unwrap().clone();
        assert!(!copy_off.enabled);
        drop(bar);

        // With Cut and Copy enabled (text selected):
        menu.sync_with(&("en", ALL_EDIT_ENABLED, chords), || layout_with(&|s| s.to_owned(), ALL_EDIT_ENABLED, &chords));
        let bar = synced.borrow();
        let copy_on = bar.last().unwrap().items().into_iter().find(|it| it.command.id == "edit.copy").unwrap().clone();
        assert!(copy_on.enabled);
        drop(bar);

        let dispatch = dispatch_cell.borrow().as_ref().unwrap().clone();
        events.borrow_mut().push(dispatch.chosen(
            &copy_on.command,
            copy_on.shortcut.as_ref(),
            copy_on.layout_shortcut,
            false,
            Default::default(),
            None,
        ));
        menu.poll(&ctx);
        assert_eq!(menu.take_clicks(&ctx), vec![CommandRef::new("edit.copy")]);
    }
}
