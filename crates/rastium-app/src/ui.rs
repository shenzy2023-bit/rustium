//! Chrome'a benzeyen kabuk: sekme şeridi, araç çubuğu, içerik alanı.
//!
//! Bu modül yalnızca GTK bilir; CEF çağrıları `app` içinde yapılır.

use std::time::Instant;

use gtk::prelude::*;

use crate::app;
use crate::panel::{Panel, PanelPage};

pub const WINDOW_TITLE: &str = "Rastium";

pub struct Ui {
    pub window: gtk::Window,
    pub tab_strip: gtk::Box,
    pub stack: gtk::Stack,
    pub url_entry: gtk::Entry,
    pub back: gtk::Button,
    pub forward: gtk::Button,
    pub reload: gtk::Button,
    pub menu_button: gtk::Button,
    /// Sağ yan paneli (geçmiş / yer imleri) açıp kapatan kap.
    pub panel: gtk::Revealer,
    pub tabs: Vec<TabView>,
    pub active: Option<u64>,
    pub next_id: u64,
}

pub struct TabView {
    pub id: u64,
    pub url: String,
    pub title: String,
    pub area: gtk::DrawingArea,
    pub tab_box: gtk::EventBox,
    pub label: gtk::Label,
    pub last_active: Instant,
    pub suspended: bool,
}

pub fn install_css() {
    let css = r#"
    window, window.background { background-color: #202124; color: #e8eaed; }

    headerbar {
        background-color: #202124;
        border: none;
        box-shadow: none;
        min-height: 0;
        padding: 0;
    }

    .chrome-tabs { background-color: #202124; padding: 6px 6px 0 6px; }
    .chrome-tab {
        background-color: transparent;
        border-radius: 8px 8px 0 0;
        padding: 0 6px 0 12px;
        margin-right: 2px;
        min-height: 30px;
    }
    .chrome-tab label { color: #9aa0a6; }
    .chrome-tab:hover { background-color: #2a2b2e; }
    .chrome-tab:hover label { color: #e8eaed; }
    .chrome-tab.active { background-color: #35363a; }
    .chrome-tab.active label { color: #e8eaed; }
    .chrome-tab .tab-close {
        background: transparent; border: none; box-shadow: none;
        color: #9aa0a6; padding: 2px; min-width: 20px; min-height: 20px;
        border-radius: 9999px;
    }
    .chrome-tab .tab-close:hover { background-color: #4a4d51; color: #e8eaed; }

    .chrome-newtab {
        background: transparent; border: none; box-shadow: none;
        color: #e8eaed; border-radius: 9999px; min-width: 28px; min-height: 28px;
        margin: 2px 0 2px 4px;
    }
    .chrome-newtab:hover { background-color: #3c4043; }

    .chrome-toolbar { background-color: #35363a; padding: 7px 8px; }
    .chrome-toolbar button {
        background: transparent; border: none; color: #e8eaed;
        border-radius: 9999px; padding: 6px; min-width: 28px; min-height: 28px;
        box-shadow: none;
    }
    .chrome-toolbar button:hover { background-color: #4a4d51; }
    .chrome-toolbar button:disabled { color: #5f6368; }

    entry.chrome-url {
        background-color: #202124;
        color: #e8eaed;
        border: 1px solid #5f6368;
        border-radius: 9999px;
        padding: 5px 14px;
        min-height: 24px;
        caret-color: #8ab4f8;
    }
    entry.chrome-url:focus { border-color: #8ab4f8; }

    .chrome-view { background-color: #202124; }

    /* --- sağ yan panel (geçmiş / yer imleri) --------------------------- */
    .rastium-panel {
        background-color: #35363a;
        border-left: 1px solid #202124;
        padding: 8px;
    }
    .rastium-panel stackswitcher button {
        background: transparent;
        border: none;
        box-shadow: none;
        color: #9aa0a6;
        padding: 4px 10px;
        min-height: 24px;
        border-radius: 8px;
    }
    .rastium-panel stackswitcher button:checked {
        background-color: #202124;
        color: #e8eaed;
    }
    .rastium-panel stackswitcher button:hover { color: #e8eaed; }

    .panel-close {
        background: transparent; border: none; box-shadow: none;
        color: #9aa0a6; border-radius: 9999px;
        min-width: 26px; min-height: 26px; padding: 2px;
    }
    .panel-close:hover { background-color: #4a4d51; color: #e8eaed; }

    .rastium-panel entry {
        background-color: #202124;
        color: #e8eaed;
        border: 1px solid #5f6368;
        border-radius: 8px;
        padding: 4px 10px;
        min-height: 24px;
        caret-color: #8ab4f8;
    }
    .rastium-panel entry:focus { border-color: #8ab4f8; }

    .panel-list { background: transparent; }

    .panel-row {
        background-color: transparent;
        border-radius: 8px;
        padding: 6px 8px;
    }
    .panel-row:hover { background-color: #3c4043; }

    .panel-title { color: #e8eaed; font-weight: bold; }
    .panel-url { color: #9aa0a6; }
    .panel-empty { color: #9aa0a6; padding: 12px 6px; }

    .panel-delete {
        background: transparent; border: none; box-shadow: none;
        color: #9aa0a6; border-radius: 9999px;
        min-width: 24px; min-height: 24px; padding: 2px;
    }
    .panel-delete:hover { background-color: #4a4d51; color: #f28b82; }

    /* --- sağ üst menü -------------------------------------------------- */
    .rastium-popover {
        background-color: #35363a;
        border: 1px solid #202124;
        border-radius: 8px;
    }
    .rastium-popover.background { background-color: #35363a; }
    .rastium-popover contents { padding: 6px; }

    .rastium-menu button {
        background: transparent;
        border: none;
        box-shadow: none;
        color: #e8eaed;
        border-radius: 8px;
        padding: 6px 10px;
        min-height: 26px;
    }
    .rastium-menu button:hover { background-color: #4a4d51; }
    .rastium-menu button:disabled { color: #5f6368; }

    .menu-accel { color: #9aa0a6; }
    "#;
    let provider = gtk::CssProvider::new();
    if let Err(e) = provider.load_from_data(css.as_bytes()) {
        eprintln!("CSS yüklenemedi: {e}");
    }
    if let Some(screen) = gtk::gdk::Screen::default() {
        gtk::StyleContext::add_provider_for_screen(
            &screen,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn map_button(button: u32) -> Option<cef::MouseButtonType> {
    use cef::MouseButtonType;
    match button {
        1 => Some(MouseButtonType::LEFT),
        2 => Some(MouseButtonType::MIDDLE),
        3 => Some(MouseButtonType::RIGHT),
        _ => None,
    }
}

fn icon_button(icon: &str, tooltip: &str) -> gtk::Button {
    let button = gtk::Button::new();
    let image = gtk::Image::from_icon_name(Some(icon), gtk::IconSize::Button);
    button.set_image(Some(&image));
    button.set_tooltip_text(Some(tooltip));
    button.set_relief(gtk::ReliefStyle::None);
    button
}

/// Menü satırı: solda başlık, sağda kısayol ipucu.
fn menu_item(title: &str, accel: &str) -> gtk::Button {
    let button = gtk::Button::new();
    button.set_relief(gtk::ReliefStyle::None);
    button.set_halign(gtk::Align::Fill);

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    let label = gtk::Label::new(Some(title));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    row.pack_start(&label, true, true, 0);
    if !accel.is_empty() {
        let hint = gtk::Label::new(Some(accel));
        hint.style_context().add_class("menu-accel");
        row.pack_end(&hint, false, false, 0);
    }
    button.add(&row);
    button
}

/// Sağ üst menüyü ve öğelerini bağlar.
///
/// Menü bir `gtk::Popover`dır: `MenuButton` gibi kendi içeriğini yönetmez,
/// böylece Chrome'daki gibi sağa yaslı, koyu ve köşeleri yuvarlak durur.
fn wire_menu(menu_button: &gtk::Button, panel: &Panel, window: &gtk::Window) {
    let popover = gtk::Popover::new(Some(menu_button));
    popover.set_position(gtk::PositionType::Bottom);
    popover.set_modal(true);
    popover.style_context().add_class("rastium-popover");

    let menu = gtk::Box::new(gtk::Orientation::Vertical, 2);
    menu.style_context().add_class("rastium-menu");

    let new_tab = menu_item("Yeni sekme", "Ctrl+T");
    let bookmark = menu_item("Bu sayfayı yer imlerine ekle", "");
    let history = menu_item("Geçmiş", "");
    let bookmarks = menu_item("Yer imleri", "");
    let downloads = menu_item("İndirmeler", "yakında");
    let about = menu_item("Hakkında", "");

    // İndirmeler henüz yok: pasif, sebebi ipucunda.
    downloads.set_sensitive(false);
    downloads.set_tooltip_text(Some("yakında"));

    let separator = || {
        let line = gtk::Separator::new(gtk::Orientation::Horizontal);
        line.set_margin_top(4);
        line.set_margin_bottom(4);
        line
    };

    menu.pack_start(&new_tab, false, false, 0);
    menu.pack_start(&bookmark, false, false, 0);
    menu.pack_start(&separator(), false, false, 0);
    menu.pack_start(&history, false, false, 0);
    menu.pack_start(&bookmarks, false, false, 0);
    menu.pack_start(&downloads, false, false, 0);
    menu.pack_start(&separator(), false, false, 0);
    menu.pack_start(&about, false, false, 0);

    popover.add(&menu);
    popover.show_all();

    let popover_ref = popover.clone();
    new_tab.connect_clicked(move |_| {
        popover_ref.popdown();
        app::new_tab(None);
    });

    let popover_ref = popover.clone();
    let panel_ref = panel.clone();
    bookmark.connect_clicked(move |_| {
        if let Some((url, title)) = app::current_page() {
            app::add_bookmark(&url, &title);
            panel_ref.refresh();
        }
        popover_ref.popdown();
    });

    let popover_ref = popover.clone();
    let panel_ref = panel.clone();
    history.connect_clicked(move |_| {
        popover_ref.popdown();
        panel_ref.open(PanelPage::History);
    });

    let popover_ref = popover.clone();
    let panel_ref = panel.clone();
    bookmarks.connect_clicked(move |_| {
        popover_ref.popdown();
        panel_ref.open(PanelPage::Bookmarks);
    });

    let parent = window.clone();
    about.connect_clicked(move |_| show_about(&parent));

    menu_button.connect_clicked(move |_| popover.popup());
}

/// Hakkında penceresi.
fn show_about(parent: &gtk::Window) {
    let dialog = gtk::AboutDialog::new();
    dialog.set_program_name("Rastium");
    dialog.set_version(Some("0.0.1"));
    dialog.set_comments(Some("Chromium (CEF 158) motoru"));
    dialog.set_license_type(gtk::License::MitX11);
    dialog.set_authors(&["Rastium contributors"]);
    dialog.set_logo_icon_name(Some("web-browser"));
    dialog.set_transient_for(Some(parent));
    dialog.set_modal(true);
    dialog.set_destroy_with_parent(true);
    dialog.connect_response(|dialog, _| dialog.close());
    dialog.present();
}
impl Ui {
    pub fn new() -> Self {
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_title(WINDOW_TITLE);
        window.set_default_size(1280, 860);

        // --- sekme şeridi (pencere başlığı çubuğunun içinde) ---------------
        let tab_strip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        tab_strip.style_context().add_class("chrome-tabs");

        let new_tab = icon_button("list-add-symbolic", "Yeni sekme (Ctrl+T)");
        new_tab.style_context().add_class("chrome-newtab");
        tab_strip.pack_end(&new_tab, false, false, 0);

        let header = gtk::HeaderBar::new();
        header.set_show_close_button(true);
        header.set_custom_title(Some(&tab_strip));
        window.set_titlebar(Some(&header));

        // --- araç çubuğu ---------------------------------------------------
        let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        toolbar.style_context().add_class("chrome-toolbar");

        let back = icon_button("go-previous-symbolic", "Geri");
        let forward = icon_button("go-next-symbolic", "İleri");
        let reload = icon_button("view-refresh-symbolic", "Yenile");

        let url_entry = gtk::Entry::new();
        url_entry.style_context().add_class("chrome-url");
        url_entry.set_placeholder_text(Some("Ara veya adres yaz"));
        url_entry.set_hexpand(true);

        let menu_button = icon_button("open-menu-symbolic", "Menü");

        toolbar.pack_start(&back, false, false, 0);
        toolbar.pack_start(&forward, false, false, 0);
        toolbar.pack_start(&reload, false, false, 0);
        toolbar.pack_start(&url_entry, true, true, 8);
        toolbar.pack_end(&menu_button, false, false, 0);

        // --- içerik --------------------------------------------------------
        let stack = gtk::Stack::new();
        stack.set_transition_type(gtk::StackTransitionType::None);
        stack.style_context().add_class("chrome-view");
        stack.set_hexpand(true);
        stack.set_vexpand(true);

        // --- sağ yan panel (geçmiş / yer imleri) ---------------------------
        // Panel içerikle yan yana durur: açılınca görünüm alanı daralır,
        // kapanınca sıfır genişlik bırakır. CEF tarafında pencere yok,
        // OSR karesi DrawingArea'ya çizildiği için üstte kalmaz.
        let panel = gtk::Revealer::new();
        panel.set_vexpand(true);
        let panel_view = Panel::new(&panel);

        // Panel içeriğin üzerine biner (yan yana koyunca GtkRevealer
        // kapalıyken bile genişlik istiyor ve OSR görünümü yarıya iniyordu).
        let body = gtk::Overlay::new();
        body.add(&stack);
        panel.set_halign(gtk::Align::End);
        panel.set_valign(gtk::Align::Fill);
        body.add_overlay(&panel);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.pack_start(&toolbar, false, false, 0);
        content.pack_start(&body, true, true, 0);
        window.add(&content);

        let ui = Self {
            window,
            tab_strip,
            stack,
            url_entry,
            back,
            forward,
            reload,
            menu_button,
            panel,
            tabs: Vec::new(),
            active: None,
            next_id: 1,
        };

        wire_menu(&ui.menu_button, &panel_view, &ui.window);
        ui.panel.set_reveal_child(false);

        let w = ui.window.clone();
        ui.window
            .connect_destroy(move |_| app::on_window_destroy(&w));
        new_tab.connect_clicked(|_| app::new_tab(None));

        ui
    }

    pub fn add_tab(&mut self, url: &str) -> u64 {
        let id = self.next_id;
        self.next_id += 1;

        let area = gtk::DrawingArea::new();
        area.set_hexpand(true);
        area.set_vexpand(true);
        area.set_can_focus(true);
        area.add_events(
            gtk::gdk::EventMask::BUTTON_PRESS_MASK
                | gtk::gdk::EventMask::BUTTON_RELEASE_MASK
                | gtk::gdk::EventMask::POINTER_MOTION_MASK
                | gtk::gdk::EventMask::SCROLL_MASK,
        );

        let draw_id = id;
        area.connect_draw(move |_, cr| app::draw_tab(draw_id, cr));
        let move_id = id;
        area.connect_motion_notify_event(move |area, ev| {
            let (x, y) = ev.position();
            app::mouse_event(move_id, x as i32, y as i32, app::MouseKind::Move);
            let _ = area;
            gtk::glib::Propagation::Proceed
        });
        let press_id = id;
        area.connect_button_press_event(move |area, ev| {
            area.grab_focus();
            let (x, y) = ev.position();
            if let Some(button) = map_button(ev.button()) {
                app::mouse_event(press_id, x as i32, y as i32, app::MouseKind::Down(button));
            }
            gtk::glib::Propagation::Proceed
        });
        let release_id = id;
        area.connect_button_release_event(move |_, ev| {
            let (x, y) = ev.position();
            if let Some(button) = map_button(ev.button()) {
                app::mouse_event(release_id, x as i32, y as i32, app::MouseKind::Up(button));
            }
            gtk::glib::Propagation::Proceed
        });
        let scroll_id = id;
        area.connect_scroll_event(move |_, ev| {
            let (x, y) = ev.position();
            let (dx, dy) = match ev.direction() {
                gtk::gdk::ScrollDirection::Up => (0, -1),
                gtk::gdk::ScrollDirection::Down => (0, 1),
                gtk::gdk::ScrollDirection::Left => (-1, 0),
                gtk::gdk::ScrollDirection::Right => (1, 0),
                _ => (0, 0),
            };
            app::wheel_event(scroll_id, x as i32, y as i32, dx, dy);
            gtk::glib::Propagation::Proceed
        });
        area.connect_size_allocate(|_, alloc| app::set_view_size(alloc.width(), alloc.height()));
        let key_id = id;
        area.connect_key_press_event(move |area, ev| {
            area.grab_focus();
            app::key_event(key_id, ev, true);
            gtk::glib::Propagation::Proceed
        });
        let key_up_id = id;
        area.connect_key_release_event(move |_, ev| {
            app::key_event(key_up_id, ev, false);
            gtk::glib::Propagation::Proceed
        });
        let name = format!("tab-{id}");
        self.stack.add_named(&area, name.as_str());
        // Pencere görünürken eklenen widget'lar kendiliğinden gösterilmez;
        // gösterilmezse GtkStack sayfayı 1x1 yerleştirir.
        area.show();

        // Sekme: tıklanabilir kutu + başlık + kapat düğmesi.
        let tab_box = gtk::EventBox::new();
        tab_box.set_visible_window(true);
        tab_box.style_context().add_class("chrome-tab");

        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let label = gtk::Label::new(Some("Yeni sekme"));
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        label.set_width_chars(18);
        label.set_xalign(0.0);

        let close = gtk::Button::new();
        close.set_image(Some(&gtk::Image::from_icon_name(
            Some("window-close-symbolic"),
            gtk::IconSize::Menu,
        )));
        close.set_relief(gtk::ReliefStyle::None);
        close.style_context().add_class("tab-close");
        close.set_tooltip_text(Some("Sekmeyi kapat"));

        row.pack_start(&label, true, true, 0);
        row.pack_end(&close, false, false, 0);
        tab_box.add(&row);
        tab_box.show_all();
        self.tab_strip.pack_start(&tab_box, false, false, 0);
        self.tab_strip.reorder_child(&tab_box, 0);

        self.tabs.push(TabView {
            id,
            url: url.to_owned(),
            title: String::from("Yeni sekme"),
            area,
            tab_box: tab_box.clone(),
            label,
            last_active: Instant::now(),
            suspended: false,
        });

        let tab_id = id;
        tab_box.connect_button_press_event(move |_, _| {
            app::activate_tab(tab_id);
            gtk::glib::Propagation::Proceed
        });
        let close_id = id;
        close.connect_clicked(move |_| app::close_tab(close_id));

        self.select(id);
        id
    }

    pub fn select(&mut self, id: u64) {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        for (i, tab) in self.tabs.iter().enumerate() {
            if i == index {
                tab.tab_box.style_context().add_class("active");
            } else {
                tab.tab_box.style_context().remove_class("active");
            }
        }
        self.stack.set_visible_child_name(&format!("tab-{id}"));
        self.active = Some(id);
        if let Some(tab) = self.tabs.get_mut(index) {
            tab.last_active = Instant::now();
        }
        self.sync_toolbar();
    }

    pub fn sync_toolbar(&mut self) {
        if let Some(tab) = self.active_tab() {
            // Yeni sekme sayfası yerel dosya; adres çubuğunda yol gösterme.
            let url = if tab.url.contains("/rastium/newtab.html") {
                String::new()
            } else {
                tab.url.clone()
            };
            if self.url_entry.text().as_str() != url {
                self.url_entry.set_text(&url);
            }
        }
    }

    pub fn active_tab(&self) -> Option<&TabView> {
        let id = self.active?;
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn tab_mut(&mut self, id: u64) -> Option<&mut TabView> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    pub fn set_title(&mut self, id: u64, title: &str) {
        if let Some(tab) = self.tab_mut(id) {
            tab.title = title.to_owned();
            tab.label.set_text(title);
            if self.active == Some(id) {
                self.window.set_title(&format!("{title} — {WINDOW_TITLE}"));
            }
        }
    }

    pub fn set_url(&mut self, id: u64, url: &str) {
        if let Some(tab) = self.tab_mut(id) {
            tab.url = url.to_owned();
        }
        if self.active == Some(id) {
            self.sync_toolbar();
        }
    }

    pub fn remove_tab(&mut self, id: u64) {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        let tab = self.tabs.remove(index);
        self.stack.remove(&tab.area);
        self.tab_strip.remove(&tab.tab_box);
        if self.active == Some(id) {
            let next = self.tabs.get(index.saturating_sub(1)).map(|t| t.id);
            self.active = None;
            if let Some(next) = next {
                self.select(next);
            } else {
                self.url_entry.set_text("");
                self.window.set_title(WINDOW_TITLE);
            }
        }
    }
}
