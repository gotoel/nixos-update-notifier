//! The tray flyout: a small panel above the taskbar, opened by a left-click on the tray
//! icon. It shows the count, the first few updates, and Open / Install all, the way the
//! Windows 11 tray flyouts do. Clicking anywhere outside it (the tray icon too) or pressing
//! Esc closes it.
//!
//! It does not close on losing focus: on KWin a layer surface gets focus as it appears and
//! loses it again a moment later, so a focus rule closed it right after a single click.
//! An invisible full-screen layer behind it catches the click outside instead.

use crate::client::Client;
use crate::fluent;
use crate::ui::{relative_time, spawn_self};
use anyhow::Result;
use gtk::prelude::*;
use gtk::{glib, Align, Application, ApplicationWindow, Orientation};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use nun_core::config::Config;
use nun_core::diff::PackageChange;
use std::cell::Cell;
use std::rc::Rc;

const APP_ID_FLYOUT: &str = "org.nixos.UpdateNotifier.Flyout";
/// How many updates the flyout lists before pointing to the full window.
const SHOWN: usize = 5;
/// A second click this soon after the flyout opened makes a double-click: the full window.
/// Plasma's tray reports only the first click of a double-click, so the second lands on the
/// backdrop over the tray icon (or, from other trays, arrives as a second activation).
const DOUBLE_CLICK: std::time::Duration = std::time::Duration::from_millis(500);

thread_local! {
    static OPENED: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

fn is_double_click() -> bool {
    OPENED.with(|o| o.get()).is_some_and(|t| t.elapsed() < DOUBLE_CLICK)
}

/// Run the flyout. The process stays running after the flyout closes, so the next tray
/// click (an activation over D-Bus from the daemon) shows it without starting a program.
/// With `background`, the first activation (this process's own start) shows nothing.
pub fn run_flyout(background: bool) -> Result<()> {
    let app = Application::builder().application_id(APP_ID_FLYOUT).build();
    app.connect_startup(|app| {
        fluent::install();
        // Keep running with no window open.
        std::mem::forget(app.hold());
    });
    let skip_first = Cell::new(background);
    app.connect_activate(move |app| {
        if skip_first.replace(false) {
            return;
        }
        // Already open (a second activation): close it, as a second tray click does on
        // Windows.
        let open = app.windows();
        if !open.is_empty() {
            if is_double_click() {
                spawn_self(&["updates"]);
            }
            for w in open {
                w.close();
            }
            return;
        }
        OPENED.with(|o| o.set(Some(std::time::Instant::now())));
        build_flyout(app);
    });
    app.run_with_args::<&str>(&[]);
    Ok(())
}

fn build_flyout(app: &Application) {
    let client: Option<Rc<Client>> = Client::connect().ok().map(Rc::new);

    let window = ApplicationWindow::builder()
        .application(app)
        .title("NixOS updates")
        .default_width(360)
        .resizable(false)
        .decorated(false)
        .build();
    window.add_css_class("flyout");

    // Above the taskbar, in the bottom-right corner. Without layer-shell (an X11 session)
    // it is an ordinary small window wherever the window manager puts it.
    if gtk4_layer_shell::is_supported() {
        window.init_layer_shell();
        window.set_namespace(Some("nixos-update-notifier"));
        window.set_layer(Layer::Top);
        window.set_anchor(Edge::Bottom, true);
        window.set_anchor(Edge::Right, true);
        window.set_margin(Edge::Bottom, 12);
        window.set_margin(Edge::Right, 12);
        // Keyboard focus while open, so Esc works; the backdrop takes care of clicks.
        window.set_keyboard_mode(KeyboardMode::Exclusive);
        let backdrop = backdrop(app);
        let w = window.clone();
        backdrop.connect_close_request(move |_| {
            w.close();
            glib::Propagation::Proceed
        });
        let b = backdrop.clone();
        window.connect_close_request(move |_| {
            b.close();
            glib::Propagation::Proceed
        });
    }

    let status = client
        .as_ref()
        .and_then(|c| c.status().ok())
        .map(|(s, _)| s)
        .unwrap_or_default();
    let changes: Vec<PackageChange> = client
        .as_ref()
        .and_then(|c| c.updates().ok())
        .unwrap_or_default();
    let last_check = client.as_ref().and_then(|c| c.last_check());
    let mut installed: Vec<&PackageChange> = changes.iter().filter(|c| c.runtime).collect();
    installed.sort_by_key(|c| c.name.clone());
    let pending = !changes.is_empty()
        || matches!(status.as_str(), "updates" | "system-changes" | "not-applied");

    let (icon, tone, heading) = match (client.is_some(), status.as_str()) {
        (false, _) => ("dialog-warning-symbolic", "warn", "Notifier is not running".to_string()),
        (_, "checking") => ("content-loading-symbolic", "", "Checking for updates…".to_string()),
        (_, "applying") => ("system-software-update-symbolic", "", "Installing updates…".to_string()),
        (_, "error") => ("dialog-warning-symbolic", "warn", "The last check failed".to_string()),
        _ if !installed.is_empty() => (
            "view-refresh-symbolic",
            "",
            format!(
                "{} update{} ready",
                installed.len(),
                if installed.len() == 1 { "" } else { "s" }
            ),
        ),
        _ if pending => ("view-refresh-symbolic", "", "A system update is ready".to_string()),
        _ if last_check.is_none() => ("view-refresh-symbolic", "", "Not checked yet".to_string()),
        _ => ("object-select-symbolic", "ok", "You're up to date".to_string()),
    };

    // Header: status, when it was checked, and a way to the settings.
    let head = gtk::Box::new(Orientation::Horizontal, 12);
    head.set_margin_start(16);
    head.set_margin_end(12);
    head.set_margin_top(16);
    head.set_margin_bottom(14);
    head.append(&fluent::status_icon(icon, tone, true));
    let text = gtk::Box::new(Orientation::Vertical, 2);
    text.set_valign(Align::Center);
    text.set_hexpand(true);
    let title = gtk::Label::new(Some(&heading));
    title.add_css_class("fl-strong");
    title.set_xalign(0.0);
    text.append(&title);
    let checked = gtk::Label::new(Some(&match last_check {
        Some(secs) => format!("Checked {}", relative_time(secs)),
        None => "No check has run yet".to_string(),
    }));
    checked.add_css_class("fl-caption");
    checked.set_xalign(0.0);
    text.append(&checked);
    head.append(&text);
    let settings = gtk::Button::from_icon_name("emblem-system-symbolic");
    settings.add_css_class("fl-icon-button");
    settings.set_tooltip_text(Some("Settings"));
    settings.set_valign(Align::Center);
    {
        let window = window.clone();
        settings.connect_clicked(move |_| {
            spawn_self(&["settings"]);
            window.close();
        });
    }
    head.append(&settings);

    let body = gtk::Box::new(Orientation::Vertical, 0);
    body.append(&head);

    // The first few updates to installed software.
    if !installed.is_empty() {
        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::None);
        list.add_css_class("fl-flyout-list");
        list.set_margin_start(8);
        list.set_margin_end(8);
        for c in installed.iter().take(SHOWN) {
            let row = gtk::Box::new(Orientation::Horizontal, 12);
            let name = gtk::Label::new(Some(&c.name));
            name.set_xalign(0.0);
            name.set_hexpand(true);
            name.set_ellipsize(gtk::pango::EllipsizeMode::End);
            let versions = gtk::Label::new(Some(&c.render_line_versions().replace(" -> ", " → ")));
            versions.add_css_class("fl-caption");
            versions.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            versions.set_max_width_chars(24);
            row.append(&name);
            row.append(&versions);
            row.set_valign(Align::Center);
            list.append(&row);
        }
        body.append(&list);
    }
    let rest = changes.len().saturating_sub(installed.len().min(SHOWN));
    let more_text = if installed.len() > SHOWN {
        format!("{} more in the update window", rest)
    } else if rest > 0 {
        format!("{rest} build-time changes in the update window")
    } else {
        "Open the update window".to_string()
    };
    let more = gtk::Button::with_label(&more_text);
    more.add_css_class("fl-link");
    more.set_halign(Align::Start);
    more.set_margin_start(18);
    more.set_margin_top(10);
    {
        let window = window.clone();
        more.connect_clicked(move |_| {
            spawn_self(&["updates"]);
            window.close();
        });
    }
    body.append(&more);

    // Open / Install all.
    let buttons = gtk::Box::new(Orientation::Horizontal, 8);
    buttons.set_homogeneous(true);
    buttons.set_margin_start(16);
    buttons.set_margin_end(16);
    buttons.set_margin_top(14);
    buttons.set_margin_bottom(16);
    let open = gtk::Button::with_label("Open");
    open.set_size_request(-1, 36);
    {
        let window = window.clone();
        open.connect_clicked(move |_| {
            spawn_self(&["updates"]);
            window.close();
        });
    }
    let install = gtk::Button::with_label(if status == "applying" {
        "Show progress"
    } else {
        "Install all"
    });
    install.add_css_class("suggested-action");
    install.set_size_request(-1, 36);
    install.set_sensitive(client.is_some() && (pending || status == "applying"));
    {
        let window = window.clone();
        let client = client.clone();
        let applying = status == "applying";
        install.connect_clicked(move |_| {
            if applying {
                spawn_self(&["progress"]);
            } else if let Some(c) = &client {
                let _ = c.apply();
            }
            window.close();
        });
    }
    buttons.append(&open);
    buttons.append(&install);
    body.append(&buttons);

    // Footer: when the next check runs.
    let footer = gtk::Box::new(Orientation::Horizontal, 8);
    footer.add_css_class("fl-flyout-footer");
    let interval = Config::resolve_path(None)
        .and_then(|p| Config::load(&p))
        .map(|c| c.interval_secs)
        .unwrap_or(fluent::DEFAULT_INTERVAL_SECS);
    let next = last_check
        .map(|last| {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let due = (last + interval).saturating_sub(now);
            format!("Next check in {}", fluent::duration_words(due))
        })
        .unwrap_or_else(|| "Checks run in the background".to_string());
    let next = gtk::Label::new(Some(&next));
    next.add_css_class("fl-caption");
    next.set_xalign(0.0);
    next.set_hexpand(true);
    footer.append(&next);
    body.append(&footer);

    window.set_child(Some(&body));

    // Close on Esc, and when focus moves elsewhere after the flyout had it.
    let keys = gtk::EventControllerKey::new();
    {
        let window = window.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk::gdk::Key::Escape {
                window.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
    }
    window.add_controller(keys);
    window.present();
}

/// A transparent layer over the whole screen, under the flyout and over the taskbar: a click
/// on it closes the flyout. Shown before the flyout, so the flyout stacks above it.
fn backdrop(app: &Application) -> ApplicationWindow {
    let b = ApplicationWindow::builder()
        .application(app)
        .decorated(false)
        .build();
    b.add_css_class("fl-backdrop");
    // Something to lay out and draw, so the surface is mapped.
    let fill = gtk::Box::new(Orientation::Vertical, 0);
    fill.set_hexpand(true);
    fill.set_vexpand(true);
    b.set_child(Some(&fill));
    b.init_layer_shell();
    b.set_namespace(Some("nixos-update-notifier-backdrop"));
    b.set_layer(Layer::Top);
    for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        b.set_anchor(edge, true);
    }
    // Over panels' reserved space too, so a click on the tray icon lands here.
    b.set_exclusive_zone(-1);
    b.set_keyboard_mode(KeyboardMode::None);
    let click = gtk::GestureClick::new();
    click.set_button(0);
    {
        let b = b.clone();
        click.connect_pressed(move |_, _, _, _| {
            if is_double_click() {
                spawn_self(&["updates"]);
            }
            b.close();
        });
    }
    b.add_controller(click);
    b.present();
    b
}
