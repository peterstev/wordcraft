//! The macOS system menu bar. Menu items use the app's existing user commands.

use craft::keymap::{Chord, Key, Keymap, Mods};
use craft::menu::{
    Builtin, CommandRef, Gate, Item, ItemRole, ItemState, Layout, LayoutOptions, Menu, MenuBar, MenuRole, ModalRules, NativeMenu, Node, apply_keymap,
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
const ABOUT: &str = "About WordCraft";
const QUIT: &str = "Quit WordCraft";
const MINIMIZE: &str = "ui.minimize";

/// The app's menus in order, before the platform inserts the system items.
fn model(tr: &dyn Fn(&'static str) -> String) -> MenuBar {
    let item = |label, command: CommandRef| {
        let direct = matches!(command.id.as_str(), "file.new" | "file.open");
        let mut item = Item::new(command, tr(label)).english(label);
        // These application-wide shortcuts also run when there is no document window to receive a key press.
        item.layout_shortcut = direct;
        item
    };
    let action = |label, id| Node::from(item(label, CommandRef::new(id)));
    let dialog = |name| CommandRef::with_params("ui.dialog", json!({"name": name}));
    let submenu = |label, children| Node::submenu(tr(label), children).english(label);
    let menu = |role, title, children| Menu::new(tr(title), children).english(title).role(role);

    let about = item(ABOUT, dialog("about")).role(ItemRole::About);
    let settings = item("Settings…", CommandRef::new("file.options")).role(ItemRole::Settings);
    // Without its own Quit `mac_layout` adds one whose click only closes the root window: it must ask about every document.
    let quit = item(QUIT, CommandRef::new("ui.quit")).role(ItemRole::Quit);
    let insert_table = || Node::from(item("Insert Table…", dialog("insertTable")));
    MenuBar::new(vec![
        menu(MenuRole::App, APP_NAME, vec![about.into(), settings.into(), quit.into()]),
        menu(
            MenuRole::File,
            "File",
            vec![
                action("New", "file.new"),
                action("Open…", "file.open"),
                Node::Separator,
                action("Close", "file.close"),
                action("Save", "file.save"),
                action("Save As…", "file.saveAs"),
                action("Export PDF…", "file.exportPdf"),
                Node::Separator,
                action("Print…", "file.print"),
            ],
        ),
        menu(
            MenuRole::Edit,
            "Edit",
            vec![
                action("Undo", "edit.undo"),
                action("Redo", "edit.redo"),
                Node::Separator,
                action("Cut", "edit.cut"),
                action("Copy", "edit.copy"),
                action("Paste", "edit.paste"),
                action("Paste Special…", "edit.pasteSpecial"),
                action("Select All", "select.all"),
                Node::Separator,
                action("Find", "edit.find"),
                action("Find and Replace…", "edit.findReplace"),
                action("Go To…", "edit.goto"),
            ],
        ),
        menu(
            MenuRole::View,
            "View",
            vec![
                action("Print Layout", "view.printLayout"),
                action("Web Layout", "view.webLayout"),
                action("Outline", "view.outline"),
                action("Draft", "view.draft"),
                Node::Separator,
                action("Ruler", "view.ruler"),
                action("Gridlines", "view.gridlines"),
                action("Navigation Pane", "view.navigationPane"),
                action("Show/Hide ¶", "view.marks"),
                Node::Separator,
                action("Zoom…", "view.zoom"),
                action("Full Screen", "view.fullScreen"),
            ],
        ),
        menu(
            MenuRole::Other,
            "Insert",
            vec![
                action("Blank Page", "insert.blankPage"),
                action("Page Break", "insert.pageBreak"),
                insert_table(),
                action("Pictures…", "insert.picture"),
                action("Chart…", "insert.chart"),
                Node::Separator,
                action("Link…", "insert.link"),
                action("Bookmark…", "insert.bookmark"),
                action("Header", "insert.createHeader"),
                action("Footer", "insert.createFooter"),
                action("Symbol…", "insert.symbol"),
            ],
        ),
        menu(
            MenuRole::Other,
            "Format",
            vec![
                action("Font…", "format.fontDialog"),
                action("Bold", "format.bold"),
                action("Italic", "format.italic"),
                action("Underline", "format.underline"),
                action("Clear All Formatting", "format.clear"),
                Node::Separator,
                action("Paragraph…", "para.dialog"),
                submenu(
                    "Alignment",
                    vec![
                        action("Align Left", "para.alignLeft"),
                        action("Center", "para.alignCenter"),
                        action("Align Right", "para.alignRight"),
                        action("Justify", "para.justify"),
                    ],
                ),
                action("Bullets", "para.bullets"),
                action("Numbering", "para.numbering"),
                action("Styles Pane", "view.stylesPane"),
            ],
        ),
        menu(
            MenuRole::Other,
            "Tools",
            vec![
                action("Spelling & Grammar", "review.spelling"),
                action("Thesaurus", "review.thesaurus"),
                action("Language…", "review.language"),
                action("Word Count…", "review.wordCount"),
                action("Track Changes", "review.trackChanges"),
                action("Check Accessibility", "file.accessibility"),
                Node::Separator,
                action("AutoCorrect Options…", "tools.autocorrect"),
                action("Customize Keyboard…", "tools.customizeKeyboard"),
                action("Macros…", "tools.macros"),
            ],
        ),
        menu(
            MenuRole::Other,
            "Table",
            vec![
                insert_table(),
                submenu(
                    "Insert",
                    vec![
                        action("Insert Above", "table.insertRowAbove"),
                        action("Insert Below", "table.insertRowBelow"),
                        action("Insert Left", "table.insertColumnLeft"),
                        action("Insert Right", "table.insertColumnRight"),
                    ],
                ),
                submenu(
                    "Delete",
                    vec![
                        action("Delete Rows", "table.deleteRow"),
                        action("Delete Columns", "table.deleteColumn"),
                        action("Delete Table", "table.deleteTable"),
                    ],
                ),
                submenu(
                    "Select",
                    vec![
                        action("Select Cell", "table.selectCell"),
                        action("Select Row", "table.selectRow"),
                        action("Select Column", "table.selectColumn"),
                        action("Select Table", "table.selectTable"),
                    ],
                ),
                Node::Separator,
                action("Merge Cells", "table.merge"),
                action("Split Cells…", "table.split"),
                action("Convert Text to Table…", "table.fromText"),
                action("Convert Table to Text…", "table.toText"),
                action("Table Properties…", "table.properties"),
            ],
        ),
        menu(MenuRole::Window, "Window", vec![action("New Window", "view.newWindow"), action("Arrange All", "view.arrangeAll")]),
        menu(
            MenuRole::Help,
            "Help",
            vec![
                item("Commands", dialog("commands")).into(),
                action("Check for Updates…", "ui.checkForUpdates"),
                action("Community Discord", "ui.discord"),
            ],
        ),
    ])
}

fn layout(bar: &MenuBar, tr: &dyn Fn(&'static str) -> String, keys: &dyn Fn(&Chord) -> Option<CommandRef>) -> Layout {
    // `mac_layout` words About as the template; WordCraft's catalogs translate the whole label.
    let label = |s: &'static str| {
        tr(match s {
            "About {app}" => ABOUT,
            "Quit {app}" => QUIT,
            s => s,
        })
    };
    let mut layout = mac_layout(bar, &LayoutOptions::new(APP_NAME).label(&label).keys(keys));
    // File › Close already uses the app's Save Changes flow, even if Cmd+W is unbound.
    if let Some(file) = layout.bar.menus.iter_mut().find(|menu| menu.role == MenuRole::File) {
        file.children.retain(|node| !matches!(node, Node::Standard { kind: craft::menu::Standard::CloseWindow, .. }));
        craft::menu::tidy(&mut file.children);
    }
    // When Cmd+M belongs to Increase Indent, craft-menu adds a Minimize command with a different
    // key. It would act on the hidden root, so route that fallback to the focused window.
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
        "file.close" => app.has_document(),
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

fn update_model(bar: &mut Tracked<MenuBar>, app: &WordApp, keymap: Option<&Keymap>, typing: bool) {
    let picker_open = app.file_dialog_open();
    apply_state(bar, |command| {
        if picker_open {
            // The native file picker owns the keys while it is open, including editing shortcuts.
            return ItemState::default().enabled(command.id == "ui.quit");
        }
        // When a dialog's text field has focus these items go to the field via craft-menu's
        // key handling rather than using the document's selection and undo history.
        let enabled = if let Some(key) = field_key(&command.id).filter(|_| typing) {
            let mods = Mods { shift: command.id == "edit.redo", ..Mods::CMD };
            keymap.and_then(|keys| keys.shown_chord(command)) == Some(Chord::new(mods, key))
        } else {
            available(app, command)
        };
        ItemState::default().enabled(enabled)
    });
}

fn field_key(id: &str) -> Option<Key> {
    Some(match id {
        "edit.undo" | "edit.redo" => Key::Z,
        "edit.cut" => Key::X,
        "edit.copy" => Key::C,
        "edit.paste" => Key::V,
        "select.all" => Key::A,
        _ => return None,
    })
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
    let holder = commands::holder(ctx, chord)?;
    // Quit is the same action in the framework keymap and the native menu. Let the native row
    // keep Cmd+Q and ask about unsaved documents through `WordApp::quit`.
    Some(if holder.id == commands::QuitCommand::Quit.id() { CommandRef::new("ui.quit") } else { holder })
}

pub(super) struct AppMenu {
    native: NativeMenu,
    bar: Tracked<MenuBar>,
    lang: i18n::Lang,
    keymap_generation: u64,
}

impl AppMenu {
    pub(super) fn install(ctx: &egui::Context, app: &WordApp) -> Option<Self> {
        let lang = i18n::Lang::from_pref(&app.ui.language);
        let tr = |s| i18n::tr(lang, s).to_owned();
        let mut bar = Tracked::new(model(&tr));
        let keymap = commands::keymap(ctx);
        if let Some(keymap) = &keymap {
            apply_keymap(&mut bar, keymap);
        }
        update_model(&mut bar, app, keymap.as_deref(), false);
        let native = craft::menu::mac::install(ctx, &layout(&bar, &tr, &|chord| shortcut_holder(ctx, chord)).bar);
        let Some(mut native) = native else {
            log::warn!("the WordCraft application menu could not be installed");
            return None;
        };
        native.set_modal_rules(modal_rules());
        Some(Self { native, bar, lang, keymap_generation: commands::keymap_generation(ctx) })
    }

    pub(super) fn poll(&mut self, ctx: &egui::Context) {
        self.native.poll(ctx);
    }

    pub(super) fn update(&mut self, app: &mut WordApp, ctx: &egui::Context) {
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
            } else if !(typing && field_key(&command.id).is_some()) && available(app, &command) {
                app.run_native_menu_command(ctx, command);
            }
        }
        self.native.set_gate(gate(app, typing));

        let lang = i18n::Lang::from_pref(&app.ui.language);
        let tr = |s| i18n::tr(lang, s).to_owned();
        let changed_language = self.lang.code() != lang.code();
        if changed_language {
            self.bar = Tracked::new(model(&tr));
            self.lang = lang;
        }
        let keymap = commands::keymap(ctx);
        let generation = commands::keymap_generation(ctx);
        if changed_language || self.keymap_generation != generation {
            if let Some(keymap) = &keymap {
                apply_keymap(&mut self.bar, keymap);
            }
            self.keymap_generation = generation;
        }
        update_model(&mut self.bar, app, keymap.as_deref(), typing);
        for clash in self.native.sync_with(&(&self.bar, generation), || layout(&self.bar, &tr, &|chord| shortcut_holder(ctx, chord))) {
            log::warn!("application menu: {clash:?}");
        }
    }

    #[cfg(test)]
    pub(super) fn with_backend(backend: impl craft::menu::Backend + 'static, app: &WordApp) -> Self {
        let mut native = NativeMenu::new(Box::new(backend));
        native.set_modal_rules(modal_rules());
        let lang = i18n::Lang::from_pref(&app.ui.language);
        let bar = Tracked::new(model(&|s| i18n::tr(lang, s).to_owned()));
        Self { native, bar, lang, keymap_generation: 0 }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn test_layout(tr: &dyn Fn(&'static str) -> String) -> Layout {
        layout(&model(tr), tr, &|_| None)
    }

    /// The catalogs translate "About WordCraft" and have no "About {app}" row.
    #[test]
    fn about_shows_the_catalogs_translation() {
        let translate = |s: &'static str| if s == "About WordCraft" { "Über WordCraft".to_owned() } else { s.to_owned() };
        let layout = test_layout(&translate);
        let about = layout.bar.items().into_iter().find(|item| item.role == Some(ItemRole::About)).unwrap();
        assert_eq!(about.label, "Über WordCraft");
    }

    /// ⌘Q and the menu's Quit run `ui.quit`, which asks about unsaved documents; craft's built-in Quit only closes the root window (#8709).
    #[test]
    fn quit_runs_the_command_that_asks_about_documents() {
        let layout = test_layout(&str::to_owned);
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
        menu.set_modal_rules(modal_rules());
        menu.set_gate(Gate::default().modal(true));
        let ctx = egui::Context::default();
        menu.sync_with("en", || test_layout(&str::to_owned));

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
}
