//! Sağ yan panel: geçmiş ve yer imleri.
//!
//! Panel yalnızca GTK tarafında yaşar. Veriyi `app` modülünden okur,
//! yalnızca kullanıcı eylemiyle (satıra tıklama, yer imi silme) yazar;
//! CEF'e doğrudan dokunmaz.
//!
//! İndirmeler sayfası `app::downloads_recent` sözleşmesine bağlıdır:
//! `DownloadEntry { filename: String, url: String, dir: PathBuf,
//! status: DownloadStatus, size_bytes: u64 }` ve
//! `DownloadStatus::{Completed, InProgress, Cancelled}`. Durum metni
//! burada üretilir; `app` yalnızca durumu taşır.

use gtk::prelude::*;

use crate::app::{self, DownloadEntry, DownloadStatus};
use crate::ui::set_pointer_cursor;

/// Panelin genişliği (px). Sağ kenara yaslanır.
pub const PANEL_WIDTH: i32 = 360;

/// Bir listede gösterilecek en fazla satır.
const LIST_LIMIT: usize = 100;

/// Panelin açılacağı sayfa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelPage {
    History,
    Bookmarks,
    Downloads,
}

impl PanelPage {
    /// GtkStack sayfa adı.
    fn stack_name(self) -> &'static str {
        match self {
            Self::History => "gecmis",
            Self::Bookmarks => "yer-imleri",
            Self::Downloads => "indirmeler",
        }
    }
}

/// Panelin GTK parçaları.
///
/// Klonlanabilir: sinyal geri çağırmaları kendi kopyasını taşır, hepsi aynı
/// widget'ları gösterir. Paneli açıp kapatmak için `Revealer` paylaşılır.
#[derive(Clone)]
pub struct Panel {
    revealer: gtk::Revealer,
    search: gtk::SearchEntry,
    stack: gtk::Stack,
    history: gtk::ListBox,
    bookmarks: gtk::ListBox,
    downloads: gtk::ListBox,
}

impl Panel {
    /// Paneli kurar ve verilen `revealer` içine yerleştirir.
    pub fn new(revealer: &gtk::Revealer) -> Self {
        revealer.set_transition_type(gtk::RevealerTransitionType::SlideLeft);
        revealer.set_transition_duration(160);
        revealer.set_valign(gtk::Align::Fill);

        let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
        root.style_context().add_class("rastium-panel");
        root.set_size_request(PANEL_WIDTH, -1);

        // --- başlık: Geçmiş / Yer imleri + kapat ---------------------------
        let stack = gtk::Stack::new();
        stack.set_transition_type(gtk::StackTransitionType::Crossfade);
        stack.set_hexpand(true);
        stack.set_vexpand(true);

        let switcher = gtk::StackSwitcher::new();
        switcher.set_stack(Some(&stack));
        switcher.set_halign(gtk::Align::Start);
        // Sekme düğmeleri tıklanabilir: şeridin tamamı el imleci göstersin.
        set_pointer_cursor(&switcher);

        let close = gtk::Button::new();
        close.set_image(Some(&gtk::Image::from_icon_name(
            Some("window-close-symbolic"),
            gtk::IconSize::Menu,
        )));
        close.set_relief(gtk::ReliefStyle::None);
        close.style_context().add_class("panel-close");
        close.set_tooltip_text(Some("Paneli kapat"));
        close.set_valign(gtk::Align::Center);
        set_pointer_cursor(&close);

        let head = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        head.pack_start(&switcher, true, true, 0);
        head.pack_end(&close, false, false, 0);

        // --- arama ---------------------------------------------------------
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some("Geçmiş, yer imleri ve indirmelerde ara"));

        // --- listeler ------------------------------------------------------
        let history = list_box();
        let bookmarks = list_box();
        let downloads = list_box();
        stack.add_titled(&scrolled(&history), "gecmis", "Geçmiş");
        stack.add_titled(&scrolled(&bookmarks), "yer-imleri", "Yer imleri");

        // İndirmeler: listenin üstünde "Temizle" düğmesi.
        let clear_button = gtk::Button::with_label("Temizle");
        clear_button.set_relief(gtk::ReliefStyle::None);
        clear_button.style_context().add_class("flat");
        clear_button.style_context().add_class("panel-clear");
        clear_button.set_valign(gtk::Align::Center);
        clear_button.set_tooltip_text(Some("İndirme listesini temizle"));
        set_pointer_cursor(&clear_button);

        let downloads_head = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        downloads_head.set_halign(gtk::Align::End);
        downloads_head.pack_end(&clear_button, false, false, 0);

        let downloads_page = gtk::Box::new(gtk::Orientation::Vertical, 6);
        downloads_page.pack_start(&downloads_head, false, false, 0);
        downloads_page.pack_start(&scrolled(&downloads), true, true, 0);
        stack.add_titled(&downloads_page, "indirmeler", "İndirmeler");

        root.pack_start(&head, false, false, 0);
        root.pack_start(&search, false, false, 0);
        root.pack_start(&stack, true, true, 0);
        revealer.add(&root);

        let panel = Self {
            revealer: revealer.clone(),
            search,
            stack,
            history,
            bookmarks,
            downloads,
        };

        let close_panel = panel.clone();
        close.connect_clicked(move |_| close_panel.close());

        let search_panel = panel.clone();
        panel
            .search
            .connect_search_changed(move |_| search_panel.refresh());

        // Temizle: kayıtları siler, listeyi bir sonraki döngüde tazeler.
        let clear_panel = panel.clone();
        clear_button.connect_clicked(move |_| {
            app::clear_downloads();
            clear_panel.refresh_later();
        });

        // Panel kapalı başlar; açan taraf `open` çağırır.
        panel.revealer.set_reveal_child(false);
        panel
    }

    /// Paneli açar ve istenen sayfayı gösterir.
    pub fn open(&self, page: PanelPage) {
        self.stack.set_visible_child_name(page.stack_name());
        self.refresh();
        self.revealer.set_reveal_child(true);
    }

    /// Paneli kapatır.
    pub fn close(&self) {
        self.revealer.set_reveal_child(false);
    }

    /// Üç listeyi de yeniden doldurur.
    pub fn refresh(&self) {
        let query = self.search.text().trim().to_owned();
        self.fill_history(&query);
        self.fill_bookmarks(&query.to_lowercase());
        self.fill_downloads(&query.to_lowercase());
    }

    /// Yenilemeyi bir sonraki döngüye erteler: silme düğmesinin kendi
    /// sinyali işlenirken satırları yok etmemek için.
    fn refresh_later(&self) {
        let panel = self.clone();
        gtk::glib::idle_add_local_once(move || panel.refresh());
    }

    /// Geçmiş listesini doldurur (`query` boşsa son ziyaretler).
    fn fill_history(&self, query: &str) {
        clear(&self.history);
        let entries = if query.is_empty() {
            app::history_recent(LIST_LIMIT)
        } else {
            app::history_search(query, LIST_LIMIT)
        };
        if entries.is_empty() {
            let text = if query.is_empty() {
                "Henüz geçmiş yok"
            } else {
                "Sonuç bulunamadı"
            };
            self.history.add(&placeholder_row(text));
            self.history.show_all();
            return;
        }
        let mut last_day = String::new();
        for entry in entries {
            let day = day_label(entry.visited_at);
            if !day.is_empty() && day != last_day {
                self.history.add(&group_row(&day));
                last_day = day;
            }
            let row = entry_row(&title_or_url(&entry.title, &entry.url), &entry.url);
            open_on_middle_click(&row, &entry.url);
            set_pointer_cursor(&row);
            let url = entry.url;
            let panel = self.clone();
            row.connect_activate(move |_| {
                panel.close();
                app::navigate_current(&url);
            });
            self.history.add(&row);
        }
        self.history.show_all();
    }

    /// Yer imleri listesini doldurur (`needle` küçük harfe çevrilmiş arama).
    fn fill_bookmarks(&self, needle: &str) {
        clear(&self.bookmarks);
        let mut items = app::bookmarks(None);
        if !needle.is_empty() {
            items.retain(|b| {
                b.title.to_lowercase().contains(needle) || b.url.to_lowercase().contains(needle)
            });
        }
        if items.is_empty() {
            let text = if needle.is_empty() {
                "Henüz yer imi yok"
            } else {
                "Sonuç bulunamadı"
            };
            self.bookmarks.add(&placeholder_row(text));
            self.bookmarks.show_all();
            return;
        }
        for bookmark in items {
            let row = self.bookmark_row(&bookmark);
            self.bookmarks.add(&row);
        }
        self.bookmarks.show_all();
    }

    /// İndirmeler listesini doldurur (`needle` küçük harfe çevrilmiş arama).
    ///
    /// Durum metni ve boyut biçimi burada üretilir; satıra tıklamak dosyanın
    /// bulunduğu dizini sistem dosya yöneticisinde açar.
    fn fill_downloads(&self, needle: &str) {
        clear(&self.downloads);
        let mut items = app::downloads_recent(LIST_LIMIT);
        if !needle.is_empty() {
            items.retain(|entry| {
                entry.filename.to_lowercase().contains(needle)
                    || entry.url.to_lowercase().contains(needle)
            });
        }
        if items.is_empty() {
            let text = if needle.is_empty() {
                "Henüz indirme yok"
            } else {
                "Sonuç bulunamadı"
            };
            self.downloads.add(&placeholder_row(text));
            self.downloads.show_all();
            return;
        }
        for entry in &items {
            self.downloads.add(&download_row(entry));
        }
        self.downloads.show_all();
    }

    /// Yer imi satırı: başlık + adres + silme düğmesi.
    fn bookmark_row(&self, bookmark: &rastium_store::Bookmark) -> gtk::ListBoxRow {
        let row = gtk::ListBoxRow::new();
        row.style_context().add_class("panel-row");

        let delete = gtk::Button::new();
        delete.set_image(Some(&gtk::Image::from_icon_name(
            Some("user-trash-symbolic"),
            gtk::IconSize::Menu,
        )));
        delete.set_relief(gtk::ReliefStyle::None);
        delete.style_context().add_class("panel-delete");
        delete.set_tooltip_text(Some("Yer imini sil"));
        delete.set_valign(gtk::Align::Center);
        set_pointer_cursor(&delete);

        let url = bookmark.url.clone();
        let panel = self.clone();
        delete.connect_clicked(move |_| {
            if app::remove_bookmark(&url) {
                panel.refresh_later();
            }
        });

        open_on_middle_click(&row, &bookmark.url);
        set_pointer_cursor(&row);
        let navigate_url = bookmark.url.clone();
        let panel = self.clone();
        row.connect_activate(move |_| {
            panel.close();
            app::navigate_current(&navigate_url);
        });

        let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        line.pack_start(&favicon_label(&bookmark.url), false, false, 0);
        line.pack_start(
            &text_block(&title_or_url(&bookmark.title, &bookmark.url), &bookmark.url),
            true,
            true,
            0,
        );
        line.pack_end(&delete, false, false, 0);
        row.add(&line);
        row
    }
}

/// Panel listesi: tek tıkla etkinleşen, seçim göstermeyen kutu.
fn list_box() -> gtk::ListBox {
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.set_activate_on_single_click(true);
    list.style_context().add_class("panel-list");
    list
}

/// Kaydırılabilir liste kapsayıcısı.
fn scrolled(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    let scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_vexpand(true);
    scroll.add(child);
    scroll
}

/// Listeyi boşaltır.
fn clear(list: &gtk::ListBox) {
    for child in list.children() {
        list.remove(&child);
    }
}

/// Boş durum satırı (seçilemez, tıklanamaz).
/// Ziyaret gününe göre grup başlığı ("Bugün", "Dün", "12.03.2026").
fn day_label(secs: i64) -> String {
    let Ok(dt) = gtk::glib::DateTime::from_unix_local(secs) else {
        return String::new();
    };
    let Ok(today) = gtk::glib::DateTime::now_local() else {
        return dt
            .format("%d.%m.%Y")
            .map(|s| s.to_string())
            .unwrap_or_default();
    };
    let same_day = |a: &gtk::glib::DateTime, b: &gtk::glib::DateTime| {
        a.year() == b.year() && a.month() == b.month() && a.day_of_month() == b.day_of_month()
    };
    if same_day(&dt, &today) {
        return "Bugün".to_owned();
    }
    if let Ok(yesterday) = today.add_days(-1)
        && same_day(&dt, &yesterday)
    {
        return "Dün".to_owned();
    }
    dt.format("%d.%m.%Y")
        .map(|s| s.to_string())
        .unwrap_or_default()
}

/// Geçmiş listesinde gün ayırıcı başlık satırı.
fn group_row(text: &str) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.set_activatable(false);
    row.set_selectable(false);
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.style_context().add_class("panel-group");
    row.add(&label);
    row
}

fn placeholder_row(text: &str) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.set_activatable(false);
    row.set_selectable(false);
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.style_context().add_class("panel-empty");
    row.add(&label);
    row
}

/// Site baş harfinden renkli yuvarlak favicon (Chrome'un harf avatarı).
fn favicon_label(url: &str) -> gtk::Label {
    let (letter, idx) = crate::ui::favicon_letter(url);
    let label = gtk::Label::new(Some(&letter));
    label.style_context().add_class("panel-favicon");
    label.style_context().add_class(&format!("fav-{idx}"));
    label.set_size_request(16, 16);
    label.set_xalign(0.5);
    label.set_yalign(0.5);
    label.set_valign(gtk::Align::Start);
    label
}

/// Başlık + adres ikilisi.
fn text_block(title: &str, url: &str) -> gtk::Box {
    let title_label = gtk::Label::new(Some(title));
    title_label.set_xalign(0.0);
    title_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title_label.set_max_width_chars(34);
    title_label.style_context().add_class("panel-title");

    let url_label = gtk::Label::new(Some(url));
    url_label.set_xalign(0.0);
    url_label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    url_label.set_max_width_chars(38);
    url_label.style_context().add_class("panel-url");

    let block = gtk::Box::new(gtk::Orientation::Vertical, 2);
    block.set_hexpand(true);
    block.pack_start(&title_label, false, false, 0);
    block.pack_start(&url_label, false, false, 0);
    block
}

/// Chrome'daki gibi: satıra orta tıkla, adres yeni sekmede açılsın.
fn open_on_middle_click(row: &gtk::ListBoxRow, url: &str) {
    row.add_events(gtk::gdk::EventMask::BUTTON_PRESS_MASK);
    let url = url.to_owned();
    row.connect_button_press_event(move |_, event| {
        if event.button() == 2 {
            app::open_in_new_tab(&url);
            gtk::glib::Propagation::Stop
        } else {
            gtk::glib::Propagation::Proceed
        }
    });
}

/// Geçmiş satırı.
fn entry_row(title: &str, url: &str) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.style_context().add_class("panel-row");
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    line.pack_start(&favicon_label(url), false, false, 0);
    line.pack_start(&text_block(title, url), true, true, 0);
    row.add(&line);
    row
}

/// İndirme satırı: dosya adı + durum/boyut.
fn download_row(entry: &DownloadEntry) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.style_context().add_class("panel-row");

    let title = gtk::Label::new(Some(&entry.filename));
    title.set_xalign(0.0);
    title.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    title.set_max_width_chars(34);
    title.style_context().add_class("panel-title");

    let detail = gtk::Label::new(Some(&download_detail(entry)));
    detail.set_xalign(0.0);
    detail.style_context().add_class("panel-url");

    let block = gtk::Box::new(gtk::Orientation::Vertical, 2);
    block.set_hexpand(true);
    block.pack_start(&title, false, false, 0);
    block.pack_start(&detail, false, false, 0);

    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    line.pack_start(&download_icon(), false, false, 0);
    line.pack_start(&block, true, true, 0);
    row.add(&line);

    set_pointer_cursor(&row);

    // Tıklama: dosyanın indiği dizini dosya yöneticisinde aç.
    let tooltip = entry.dir.to_string_lossy().into_owned();
    row.set_tooltip_text(Some(tooltip.as_str()));
    let dir = entry.dir.clone();
    row.connect_activate(move |_| open_directory(&dir));
    row
}

/// Satır başındaki dosya simgesi.
fn download_icon() -> gtk::Image {
    let image = gtk::Image::from_icon_name(Some("folder-download-symbolic"), gtk::IconSize::Menu);
    image.style_context().add_class("panel-url");
    image.set_valign(gtk::Align::Start);
    image
}

/// Durum ve boyut: "Tamamlandı • 1.2 MB", "İndiriliyor" veya "İptal".
fn download_detail(entry: &DownloadEntry) -> String {
    match entry.status {
        DownloadStatus::Completed => format!("Tamamlandı • {}", format_size(entry.size_bytes)),
        DownloadStatus::InProgress => "İndiriliyor".to_owned(),
        DownloadStatus::Cancelled => "İptal".to_owned(),
    }
}

/// Bayt cinsinden boyutu kısa metne çevirir (1.2 MB).
fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let bytes = bytes as f64;
    if bytes < KB {
        format!("{bytes:.0} B")
    } else if bytes < KB * KB {
        format!("{:.1} KB", bytes / KB)
    } else if bytes < KB * KB * KB {
        format!("{:.1} MB", bytes / (KB * KB))
    } else {
        format!("{:.2} GB", bytes / (KB * KB * KB))
    }
}

/// Dizini sistem dosya yöneticisinde açar; hata günlüğe yazılır.
fn open_directory(dir: &std::path::Path) {
    if let Err(e) = std::process::Command::new("xdg-open").arg(dir).spawn() {
        eprintln!("dizin açılamadı ({}): {e}", dir.display());
    }
}

/// Başlık boşsa adresi başlık yerine kullan.
fn title_or_url(title: &str, url: &str) -> String {
    let title = title.trim();
    if title.is_empty() {
        url.to_owned()
    } else {
        title.to_owned()
    }
}
