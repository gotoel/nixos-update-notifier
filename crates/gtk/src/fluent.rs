//! The look shared by every window of the GTK client: the stylesheet,
//! a custom title bar, and the card rows the updates window and flyout are built from.

use gtk::prelude::*;
use gtk::{Align, Orientation};
use std::cell::Cell;

const CSS: &str = include_str!("fluent.css");

/// The daemon's check interval when the config file does not set one (see config.rs).
pub const DEFAULT_INTERVAL_SECS: u64 = 6 * 60 * 60;

thread_local! {
    static INSTALLED: Cell<bool> = const { Cell::new(false) };
}

/// Load the stylesheet once per process. Call after GTK is initialised (in `activate`).
///
/// The stylesheet is written against GTK's built-in Adwaita, so the system GTK theme is
/// set aside for this app: a KDE session hands GTK apps Breeze, whose own rules would show
/// through every gap in ours.
pub fn install() {
    if INSTALLED.with(|i| i.replace(true)) {
        return;
    }
    // Every window's icon (taskbar, Alt+Tab), from share/icons/hicolor/scalable/apps.
    gtk::Window::set_default_icon_name("nixos-update-notifier");
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_theme_name(Some("Adwaita"));
        settings.set_gtk_application_prefer_dark_theme(true);
    }
    let provider = gtk::CssProvider::new();
    // load_from_string needs GTK 4.12 bindings; this crate targets 4.10.
    provider.load_from_data(CSS);
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_USER,
        );
    }
}

/// A custom title bar: the app's icon and name on the left, square caption
/// buttons on the right.
///
/// The caption buttons are our own rather than GTK's: GTK draws its window controls with
/// the icon theme's glyphs (Breeze's are chevrons), and an icon theme cannot be overridden
/// from CSS for them.
pub fn titlebar(name: &str) -> gtk::HeaderBar {
    let bar = gtk::HeaderBar::new();
    bar.set_show_title_buttons(false);
    let start = gtk::Box::new(Orientation::Horizontal, 10);
    let icon = gtk::Image::from_icon_name("view-refresh-symbolic");
    icon.add_css_class("accent");
    start.append(&icon);
    let label = gtk::Label::new(Some(name));
    label.add_css_class("fl-app-name");
    start.append(&label);
    bar.pack_start(&start);
    // An empty title widget keeps the name on the left, next to the icon.
    bar.set_title_widget(Some(&gtk::Box::new(Orientation::Horizontal, 0)));

    // pack_end places right to left.
    bar.pack_end(&caption_button(Glyph::Close, "Close", |w| w.close()));
    bar.pack_end(&caption_button(Glyph::Maximize, "Maximize", |w| {
        if w.is_maximized() {
            w.unmaximize()
        } else {
            w.maximize()
        }
    }));
    bar.pack_end(&caption_button(Glyph::Minimize, "Minimize", |w| w.minimize()));
    bar
}

#[derive(Clone, Copy)]
enum Glyph {
    Minimize,
    Maximize,
    Close,
}

fn caption_button(glyph: Glyph, label: &str, act: fn(&gtk::Window)) -> gtk::Button {
    let area = gtk::DrawingArea::new();
    area.set_content_width(10);
    area.set_content_height(10);
    area.set_halign(Align::Center);
    area.set_valign(Align::Center);
    area.set_draw_func(move |a, cr, w, h| {
        let c = a.color();
        cr.set_source_rgba(c.red().into(), c.green().into(), c.blue().into(), c.alpha().into());
        cr.set_line_width(1.0);
        let (w, h) = (w as f64, h as f64);
        match glyph {
            Glyph::Minimize => {
                cr.move_to(0.0, h / 2.0 + 0.5);
                cr.line_to(w, h / 2.0 + 0.5);
            }
            Glyph::Maximize => cr.rectangle(0.5, 0.5, w - 1.0, h - 1.0),
            Glyph::Close => {
                cr.move_to(0.0, 0.0);
                cr.line_to(w, h);
                cr.move_to(w, 0.0);
                cr.line_to(0.0, h);
            }
        }
        let _ = cr.stroke();
    });
    let b = gtk::Button::new();
    b.set_child(Some(&area));
    b.add_css_class("fl-caption-button");
    if matches!(glyph, Glyph::Close) {
        b.add_css_class("close");
    }
    b.set_tooltip_text(Some(label));
    b.update_property(&[gtk::accessible::Property::Label(label)]);
    b.connect_clicked(move |b| {
        if let Some(w) = b.root().and_downcast::<gtk::Window>() {
            act(&w);
        }
    });
    b
}

/// The status icon in a tinted circle. `tone` is "", "ok", "warn" or "err".
pub fn status_icon(icon: &str, tone: &str, small: bool) -> gtk::Box {
    let circle = gtk::Box::new(Orientation::Horizontal, 0);
    circle.add_css_class("fl-hero-icon");
    if small {
        circle.add_css_class("small");
    }
    circle.set_valign(Align::Center);
    circle.set_halign(Align::Center);
    // The centred image asks to expand; the circle itself must stay its own size.
    circle.set_hexpand(false);
    let image = gtk::Image::from_icon_name(icon);
    image.set_pixel_size(if small { 22 } else { 34 });
    image.set_hexpand(true);
    image.set_halign(Align::Center);
    circle.append(&image);
    set_status_icon(&circle, icon, tone);
    circle
}

/// Change the icon and tone of a circle made by [`status_icon`].
pub fn set_status_icon(circle: &gtk::Box, icon: &str, tone: &str) {
    for t in ["ok", "warn", "err"] {
        circle.remove_css_class(t);
    }
    if !tone.is_empty() {
        circle.add_css_class(tone);
    }
    if let Some(image) = circle.first_child().and_downcast::<gtk::Image>() {
        image.set_icon_name(Some(icon));
    }
}

/// One card row: an icon, a title over a caption, and an optional widget on the right.
pub fn card(icon: &str, title: &str, caption: &str, trailing: Option<&gtk::Widget>) -> gtk::Box {
    let row = gtk::Box::new(Orientation::Horizontal, 16);
    row.add_css_class("fl-card");
    let image = gtk::Image::from_icon_name(icon);
    image.set_pixel_size(20);
    row.append(&image);
    let text = gtk::Box::new(Orientation::Vertical, 2);
    text.set_valign(Align::Center);
    text.set_hexpand(true);
    let t = gtk::Label::new(Some(title));
    t.set_xalign(0.0);
    text.append(&t);
    if !caption.is_empty() {
        let c = gtk::Label::new(Some(caption));
        c.set_xalign(0.0);
        c.set_wrap(true);
        c.add_css_class("fl-caption");
        text.append(&c);
    }
    row.append(&text);
    if let Some(w) = trailing {
        w.set_valign(Align::Center);
        row.append(w);
    }
    row
}

/// A right-pointing chevron for rows that open something.
pub fn chevron() -> gtk::Widget {
    let i = gtk::Image::from_icon_name("go-next-symbolic");
    i.set_pixel_size(12);
    i.upcast()
}

/// A list styled as cards.
pub fn card_list(separate: bool) -> gtk::ListBox {
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("fl-cards");
    if separate {
        list.add_css_class("separate");
    }
    list
}

/// "In 5 h 08 min" style wording for a duration in seconds.
pub fn duration_words(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    match (h, m) {
        (0, 0) => "less than a minute".into(),
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m:02} min"),
    }
}
