//! Girdi olayları ve pencere kısayolları.
//!
//! OSR'de CEF penceresi yoktur: fare, tekerlek ve klavye olayları GTK'dan
//! alınıp `send_*` çağrılarıyla elle iletilir. GDK keyval → Windows sanal tuş
//! kodu çevrimi CEF'in beklediği biçimdedir.

use cef::*;
use gtk::prelude::*;

use super::render::boost_fps;
use super::storage::add_bookmark;
use super::tabs::{CLOSED, close_tab, current_page, cycle_tab, new_tab};
use super::{STATE, open_panel, with_active_browser, with_browser};

// ---------------------------------------------------------------- fare

/// Fare olaylarını CEF'e iletir (OSR'de pencere yok, girdi elle gider).
pub fn mouse_event(tab_id: u64, x: i32, y: i32, kind: MouseKind) {
    boost_fps();
    with_browser(tab_id, |browser| {
        if let Some(host) = browser.host() {
            let event = MouseEvent { x, y, modifiers: 0 };
            match kind {
                MouseKind::Move => {
                    host.send_mouse_move_event(Some(&event), 0);
                }
                MouseKind::Down(button) => {
                    host.send_mouse_click_event(Some(&event), button, 0, 1);
                }
                MouseKind::Up(button) => {
                    host.send_mouse_click_event(Some(&event), button, 1, 1);
                }
            }
        }
    });
}

#[derive(Clone, Copy)]
pub enum MouseKind {
    Move,
    Down(MouseButtonType),
    Up(MouseButtonType),
}

// ---------------------------------------------------------------- klavye

/// GDK tuş olayını CEF'e çevirir (OSR'de pencere yok).
pub fn key_event(tab_id: u64, ev: &gtk::gdk::EventKey, down: bool) {
    boost_fps();
    let keyval = ev.keyval();
    let text = keyval.to_unicode();
    let vk = vk_for(keyval);
    let mods = modifiers(ev.state());

    let base = KeyEvent {
        size: std::mem::size_of::<KeyEvent>(),
        type_: if down {
            KeyEventType::KEYDOWN
        } else {
            KeyEventType::KEYUP
        },
        modifiers: mods,
        windows_key_code: vk,
        native_key_code: 0,
        is_system_key: 0,
        character: 0,
        unmodified_character: 0,
        focus_on_editable_field: 0,
    };

    with_browser(tab_id, |browser| {
        if let Some(host) = browser.host() {
            host.send_key_event(Some(&base));
            if down && let Some(ch) = text.filter(|c| !c.is_control()) {
                let mut char_event = base.clone();
                char_event.type_ = KeyEventType::CHAR;
                char_event.character = ch as u16;
                char_event.unmodified_character = ch as u16;
                host.send_key_event(Some(&char_event));
            }
        }
    });
}

fn modifiers(state: gtk::gdk::ModifierType) -> u32 {
    let mut out = 0u32;
    if state.contains(gtk::gdk::ModifierType::SHIFT_MASK) {
        out |= 1 << 1;
    }
    if state.contains(gtk::gdk::ModifierType::CONTROL_MASK) {
        out |= 1 << 2;
    }
    if state.contains(gtk::gdk::ModifierType::MOD1_MASK) {
        out |= 1 << 3;
    }
    out
}

/// GDK keyval -> Windows sanal tuş kodu (CEF bunu bekler).
fn vk_for(keyval: gtk::gdk::keys::Key) -> i32 {
    use gtk::gdk::keys::constants as kv;
    if keyval == kv::Return || keyval == kv::KP_Enter {
        return 13;
    }
    if keyval == kv::BackSpace {
        return 8;
    }
    if keyval == kv::Tab || keyval == kv::ISO_Left_Tab {
        return 9;
    }
    if keyval == kv::Escape {
        return 27;
    }
    if keyval == kv::space {
        return 32;
    }
    if keyval == kv::Home {
        return 36;
    }
    if keyval == kv::End {
        return 35;
    }
    if keyval == kv::Page_Up {
        return 33;
    }
    if keyval == kv::Page_Down {
        return 34;
    }
    if keyval == kv::Delete {
        return 46;
    }
    if keyval == kv::Left {
        return 37;
    }
    if keyval == kv::Up {
        return 38;
    }
    if keyval == kv::Right {
        return 39;
    }
    if keyval == kv::Down {
        return 40;
    }
    match keyval.to_unicode() {
        Some(c) if c.is_ascii_alphabetic() => c.to_ascii_uppercase() as i32,
        Some(c) if c.is_ascii_digit() => c as i32,
        _ => 0,
    }
}

pub fn wheel_event(tab_id: u64, x: i32, y: i32, delta_x: i32, delta_y: i32) {
    boost_fps();
    with_browser(tab_id, |browser| {
        if let Some(host) = browser.host() {
            let event = MouseEvent { x, y, modifiers: 0 };
            host.send_mouse_wheel_event(Some(&event), delta_x, delta_y);
        }
    });
}

// ---------------------------------------------------------------- kısayollar

pub(super) fn wire_shortcuts() {
    let Some(window) = STATE.with(|s| s.borrow().ui.as_ref().map(|u| u.window.clone())) else {
        return;
    };
    window.connect_key_press_event(|_, event| {
        use gtk::gdk::keys::constants as kv;
        let state = event.state();
        let ctrl = state.contains(gtk::gdk::ModifierType::CONTROL_MASK);
        let shift = state.contains(gtk::gdk::ModifierType::SHIFT_MASK);
        let alt = state.contains(gtk::gdk::ModifierType::MOD1_MASK);
        // Caps Lock açıkken keyval büyük harf gelir; harf kısayolları küçük
        // harfe indirilerek eşleştirilir.
        let keyval = event.keyval();
        let key = keyval
            .to_lower()
            .to_unicode()
            .map(|c| c.to_ascii_lowercase());

        // Escape: açık arama çubuğunu kapatır. Çubuk zaten kapalıysa olay
        // CEF'e bırakılır; böylece sayfa kendi Escape davranışını (ileti
        // kapatma, tam ekrandan çıkma) korur.
        if keyval == kv::Escape && super::close_find_bar() {
            return gtk::glib::Propagation::Stop;
        }
        // F12: geliştirici araçları.
        if keyval == kv::F12 {
            super::open_dev_tools();
            return gtk::glib::Propagation::Stop;
        }
        // F9: okuma modu (aç/kapa). Sayfa odaklıyken de çalışsın diye
        // Ctrl kontrolünden önce bakılır.
        if keyval == kv::F9 {
            super::toggle_reader_mode();
            return gtk::glib::Propagation::Stop;
        }

        // Ctrl+Tab: sonraki, Ctrl+Shift+Tab: önceki sekme. X11/GTK'de Shift+Tab
        // "ISO_Left_Tab" olarak gelir; iki keyval'i de eşleştiriyoruz.
        if ctrl && (keyval == kv::Tab || keyval == kv::ISO_Left_Tab) {
            cycle_tab(!shift);
            return gtk::glib::Propagation::Stop;
        }
        if (ctrl && key == Some('r')) || keyval == kv::F5 {
            with_active_browser(|browser| browser.reload());
            return gtk::glib::Propagation::Stop;
        }
        if alt {
            // Alt+Left/Right: gezinme geçmişinde geri/ileri.
            if keyval == kv::Left {
                with_active_browser(|browser| browser.go_back());
                return gtk::glib::Propagation::Stop;
            }
            if keyval == kv::Right {
                with_active_browser(|browser| browser.go_forward());
                return gtk::glib::Propagation::Stop;
            }
        }
        if !ctrl {
            return gtk::glib::Propagation::Proceed;
        }
        // Harf olmayan kısayollar keyval ile eşleştirilir: bazı düzenlerde
        // Ctrl ile birlikte '+' karakteri hiç üretilmez, yalnızca keyval gelir.
        if keyval == kv::comma {
            super::open_settings();
            return gtk::glib::Propagation::Stop;
        }
        if keyval == kv::plus || keyval == kv::equal || keyval == kv::KP_Add {
            super::zoom_active(0.5);
            return gtk::glib::Propagation::Stop;
        }
        if keyval == kv::minus || keyval == kv::KP_Subtract {
            super::zoom_active(-0.5);
            return gtk::glib::Propagation::Stop;
        }
        if keyval == kv::_0 || keyval == kv::KP_0 {
            super::zoom_reset_active();
            return gtk::glib::Propagation::Stop;
        }
        match key {
            Some('t') if shift => {
                let url = CLOSED.with(|c| c.borrow_mut().pop());
                if let Some(url) = url {
                    new_tab(Some(&url));
                }
                gtk::glib::Propagation::Stop
            }
            Some('t') => {
                new_tab(None);
                gtk::glib::Propagation::Stop
            }
            Some('w') => {
                let active = STATE.with(|s| s.borrow().ui.as_ref().and_then(|u| u.active));
                if let Some(id) = active {
                    close_tab(id);
                }
                gtk::glib::Propagation::Stop
            }
            Some('l') => {
                let entry = STATE.with(|s| s.borrow().ui.as_ref().map(|u| u.url_entry.clone()));
                if let Some(entry) = entry {
                    entry.grab_focus();
                    entry.select_region(0, -1);
                }
                gtk::glib::Propagation::Stop
            }
            Some('d') => {
                if let Some((url, title)) = current_page() {
                    let _ = add_bookmark(&url, &title);
                    // Yıldız ve yer imi paneli aynı anda tazelensin.
                    STATE.with(|s| {
                        if let Some(ui) = s.borrow_mut().ui.as_mut() {
                            ui.sync_toolbar();
                            ui.panel_view.refresh();
                        }
                    });
                }
                gtk::glib::Propagation::Stop
            }
            // Ctrl+H: geçmiş paneli.
            Some('h') => {
                open_panel(crate::panel::PanelPage::History);
                gtk::glib::Propagation::Stop
            }
            // Ctrl+Shift+O: yer imleri paneli.
            Some('o') if shift => {
                open_panel(crate::panel::PanelPage::Bookmarks);
                gtk::glib::Propagation::Stop
            }
            // Ctrl+J: indirmeler paneli.
            Some('j') => {
                super::open_panel(crate::panel::PanelPage::Downloads);
                gtk::glib::Propagation::Stop
            }
            // Ctrl+F: sayfa içi arama çubuğu.
            Some('f') => {
                super::open_find_bar();
                gtk::glib::Propagation::Stop
            }
            // Ctrl+Shift+I: geliştirici araçları (F12'nin eşi).
            Some('i') if shift => {
                super::open_dev_tools();
                gtk::glib::Propagation::Stop
            }
            _ => gtk::glib::Propagation::Proceed,
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vk_mapping_covers_common_keys() {
        use gtk::gdk::keys::constants as kv;
        assert_eq!(vk_for(kv::Return), 13);
        assert_eq!(vk_for(kv::BackSpace), 8);
        assert_eq!(vk_for(kv::space), 32);
        assert_eq!(vk_for(kv::Escape), 27);
        assert_eq!(vk_for(kv::Left), 37);
    }
}
