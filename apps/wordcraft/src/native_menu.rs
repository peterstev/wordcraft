//! The macOS menu catalog from #4303, backed by the shared Craft native menu.
//! Menu declarations are tested against WordCraft's command registry.

/// One item of a menu.
#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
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
    Cmd("insert.dateTime"),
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
#[cfg(all(test, target_os = "macos"))]
pub(crate) use appkit::FakeBackend;

#[cfg(target_os = "macos")]
mod appkit {
    use super::{Entry, MENUS};
    use craft::keymap::{Chord, Key, Keymap, Mods};
    use craft::menu::{
        Builtin, CommandRef, Gate, Item, ItemRole, ItemState, Layout, LayoutOptions, Menu, MenuBar, MenuRole, ModalRules, NativeMenu, Node,
        apply_state, mac_layout,
    };
    use craft::ui::contract::Tracked;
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
        let direct = matches!(id, "file.new" | "file.open");
        let document_shortcut = matches!(id, "file.new" | "file.open" | "file.close" | "file.save" | "file.saveAs" | "file.print" | "edit.find")
            && command.params.is_null();
        let shortcut = if let Some(chord) = field_shortcut(id) {
            Some(chord)
        } else if document_shortcut || document_format(id) {
            keymap.and_then(|map| map.shown_chord(&command))
        } else {
            None
        };
        let mut item = Item::new(command, tr(label)).english(label);
        item.layout_shortcut = direct;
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
        let about = Item::new(CommandRef::with_params("ui.dialog", json!({"name": "about"})), tr("About WordCraft")).role(ItemRole::About);
        let settings = Item::new(CommandRef::new("file.options"), tr("Settings…")).role(ItemRole::Settings);
        let quit = Item::new(CommandRef::new("ui.quit"), tr(QUIT)).role(ItemRole::Quit);
        let mut menus = vec![Menu::new(APP_NAME, vec![about.into(), settings.into(), quit.into()]).role(MenuRole::App)];
        menus.extend(MENUS.iter().map(|&(title, entries)| {
            let role = match title {
                "File" => MenuRole::File,
                "Edit" => MenuRole::Edit,
                "View" => MenuRole::View,
                "Window" => MenuRole::Window,
                "Help" => MenuRole::Help,
                _ => MenuRole::Other,
            };
            Menu::new(tr(title), entries.iter().filter_map(|&entry| menu_item(entry, app, tr, keymap)).collect()).english(title).role(role)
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
            "edit.undo" => app.session.can_undo() && app.native_menu_command_enabled("edit.undo"),
            "edit.redo" => app.session.can_redo() && app.native_menu_command_enabled("edit.redo"),
            // Thesaurus returns synonyms to automation. The desktop app has no results view for them.
            "review.thesaurus" => false,
            "ui.dialog" if command.params.get("name").and_then(serde_json::Value::as_str) == Some("insertTable") => {
                app.native_menu_command_enabled("insert.table")
            }
            id => app.native_menu_command_enabled(id),
        }
    }

    fn update_model(bar: &mut Tracked<MenuBar>, app: &WordApp, typing: bool) {
        let picker_open = app.file_dialog_open();
        apply_state(bar, |command| {
            if picker_open {
                // The native file picker owns the keys while it is open, including editing shortcuts.
                return ItemState::default().enabled(command.id == "ui.quit");
            }
            // When a dialog's text field has focus these items go to the field via craft-menu's
            // key handling rather than using the document's selection and undo history.
            let enabled = if typing && document_format(&command.id) {
                false
            } else if typing && field_shortcut(&command.id).is_some() {
                true
            } else {
                available(app, command)
            };
            ItemState::default().enabled(enabled)
        });
    }

    fn field_shortcut(id: &str) -> Option<Chord> {
        let key = match id {
            "edit.undo" | "edit.redo" => Key::Z,
            "edit.cut" => Key::X,
            "edit.copy" => Key::C,
            "edit.paste" => Key::V,
            "select.all" => Key::A,
            _ => return None,
        };
        Some(Chord::new(Mods { shift: id == "edit.redo", ..Mods::CMD }, key))
    }

    fn modal_rules() -> ModalRules {
        // Quit asks about unsaved documents through `WordApp::quit`, even while a modal is open.
        ModalRules::default().in_dialogs(["ui.quit", MINIMIZE])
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
            update_model(&mut bar, app, false);
            let native = craft::menu::mac::install(ctx, &layout(&bar, &tr, &|chord| shortcut_holder(ctx, chord), false).bar);
            let Some(mut native) = native else {
                log::warn!("the WordCraft application menu could not be installed");
                return None;
            };
            native.set_modal_rules(modal_rules());
            Some(Self { native, bar, lang, keymap_generation: commands::keymap_generation(ctx), recent: app.ui.recent.clone() })
        }

        pub(crate) fn poll(&mut self, ctx: &egui::Context) {
            self.native.poll(ctx);
        }

        pub(crate) fn update(&mut self, app: &mut WordApp, ctx: &egui::Context) {
            let host = WindowHost::of(ctx);
            let typing = host.typing();
            self.native.set_gate(gate(app, typing));
            for command in self.native.take_clicks(ctx) {
                // A preceding selection can have opened a dialog during this batch.
                if !gate(app, typing).allows_under(&modal_rules(), &command) {
                    continue;
                }
                if command.id == MINIMIZE {
                    host.act(host.key_window(), WindowAction::Minimize);
                } else if !(typing && (field_shortcut(&command.id).is_some() || document_format(&command.id))) && available(app, &command) {
                    app.run_native_menu_command(ctx, command);
                }
            }
            self.sync(app, ctx);
        }

        pub(crate) fn sync(&mut self, app: &mut WordApp, ctx: &egui::Context) {
            let typing = WindowHost::of(ctx).typing();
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
            native.set_modal_rules(modal_rules());
            let lang = i18n::Lang::from_pref(&app.ui.language);
            let bar = Tracked::new(model(&|s| i18n::tr(lang, s).to_owned(), app, None));
            Self { native, bar, lang, keymap_generation: 0, recent: app.ui.recent.clone() }
        }
    }

    #[cfg(test)]
    #[derive(Default)]
    pub(crate) struct FakeBackend {
        pub(crate) synced: std::rc::Rc<std::cell::RefCell<Vec<MenuBar>>>,
        pub(crate) events: std::rc::Rc<std::cell::RefCell<Vec<craft::menu::Event>>>,
        pub(crate) dispatch: std::rc::Rc<std::cell::RefCell<Option<craft::menu::Dispatch>>>,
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
mod tests {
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
