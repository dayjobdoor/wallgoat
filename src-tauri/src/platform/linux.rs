//! X11 windows go through the wallpaper plugin. On Wayland only the compositor can put a window
//! behind the others: through layer-shell (KDE, Hyprland, sway, niri, COSMIC and others), or,
//! where that is missing (GNOME), by running as an X11 window under XWayland.

use gtk::{ApplicationWindow, cairo::Region, gdk::Monitor, glib::translate::ToGlibPtr, prelude::*};
use std::{cell::Cell, env, ffi::c_int, fs, os::unix::process::CommandExt, process::Command};
use tauri::{LogicalPosition, WebviewWindow};
use webkit2gtk::WebViewExt;

/// The gtk-layer-shell crate needs an older gtk than Tauri does, and only one may link GTK.
mod ffi {
    use gtk::{ffi::GtkWindow, gdk::ffi::GdkMonitor};
    use std::ffi::{c_char, c_int};

    pub const BACKGROUND: c_int = 0;
    pub const TOP: c_int = 2;
    pub const EDGES: std::ops::Range<c_int> = 0..4;
    pub const KEYBOARD_NONE: c_int = 0;
    pub const KEYBOARD_ON_DEMAND: c_int = 2;

    #[link(name = "gtk-layer-shell")]
    unsafe extern "C" {
        pub fn gtk_layer_is_supported() -> c_int;
        pub fn gtk_layer_is_layer_window(window: *mut GtkWindow) -> c_int;
        pub fn gtk_layer_init_for_window(window: *mut GtkWindow);
        pub fn gtk_layer_set_namespace(window: *mut GtkWindow, name: *const c_char);
        pub fn gtk_layer_set_monitor(window: *mut GtkWindow, monitor: *mut GdkMonitor);
        pub fn gtk_layer_set_anchor(window: *mut GtkWindow, edge: c_int, anchor: c_int);
        pub fn gtk_layer_set_layer(window: *mut GtkWindow, layer: c_int);
        pub fn gtk_layer_set_exclusive_zone(window: *mut GtkWindow, zone: c_int);
        pub fn gtk_layer_set_keyboard_mode(window: *mut GtkWindow, mode: c_int);
    }
}

fn is_wayland() -> bool {
    gtk::gdk::Display::default().is_some_and(|display| display.backend().is_wayland())
}

fn has_layer_shell() -> bool {
    // SAFETY: a display exists, so GTK has started.
    is_wayland() && unsafe { ffi::gtk_layer_is_supported() != 0 }
}

/// Starts again on XWayland when the compositor has no layer-shell. GTK can choose its backend
/// only once per process, and it has to connect before we can ask the compositor.
pub fn prepare() {
    if env::var_os("GDK_BACKEND").is_some() || gtk::init().is_err() {
        return;
    }
    if is_wayland() && !has_layer_shell() {
        let error = env::current_exe().map_or_else(
            |e| e,
            |program| {
                Command::new(program)
                    .args(env::args_os().skip(1))
                    .env("GDK_BACKEND", "x11")
                    .env(super::CHOSE_BACKEND, "1")
                    .exec()
            },
        );
        crate::log(format_args!("cannot restart on XWayland: {error}"));
    }
}

pub fn describe() -> String {
    let release = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let name = release
        .lines()
        .find_map(|line| line.strip_prefix("PRETTY_NAME="));
    let var = |name| env::var(name).unwrap_or_default();
    format!(
        "{}, desktop {}, session {}, backend {}",
        name.map_or("Linux", |name| name.trim_matches('"')),
        var("XDG_CURRENT_DESKTOP"),
        var("XDG_SESSION_TYPE"),
        var("GDK_BACKEND"),
    )
}

pub fn prefers_japanese() -> bool {
    let languages = gtk::glib::language_names();
    super::is_japanese_first(languages.iter().map(|name| name.to_string()))
}

pub fn on_battery() -> bool {
    let supplies = fs::read_dir("/sys/class/power_supply")
        .into_iter()
        .flatten()
        .flatten();
    supplies.map(|entry| entry.path()).any(|path| {
        let is = |file, value| {
            fs::read_to_string(path.join(file)).is_ok_and(|text| text.trim() == value)
        };
        // The scope is `Device` for the battery of a mouse or a headset.
        is("type", "Battery") && is("status", "Discharging") && !is("scope", "Device")
    })
}

pub fn end_page(window: &WebviewWindow) -> tauri::Result<()> {
    window.with_webview(|webview| webview.inner().terminate_web_process())
}

pub fn set_opacity(window: &WebviewWindow, opacity: f64) -> tauri::Result<()> {
    if is_wayland() {
        // No protocol for a whole window: blend the content into a transparent one instead.
        window.default_vbox()?.set_opacity(opacity);
    } else {
        let window = window.gtk_window()?;
        // GTK drops the opacity of a window that has no X11 window yet.
        window.realize();
        window.set_opacity(opacity);
    }
    Ok(())
}

/// The compositor drops the surface with its display. Closing the window tells the engine, which
/// opens another one on a display that is left.
fn close_with(window: &ApplicationWindow, monitor: Monitor) {
    let target = window.downgrade();
    let handler = Cell::new(Some(monitor.connect_invalidate(move |_| {
        if let Some(window) = target.upgrade() {
            window.close();
        }
    })));
    // The monitor outlives the window, and every switch of the site adds a handler.
    window.connect_destroy(move |_| {
        if let Some(handler) = handler.take() {
            monitor.disconnect(handler);
        }
    });
}

pub fn place(
    window: &WebviewWindow,
    position: LogicalPosition<i32>,
    browsing: bool,
) -> tauri::Result<bool> {
    if !has_layer_shell() {
        return Ok(false);
    }
    let window = window.gtk_window()?;
    let raw = window.upcast_ref::<gtk::Window>().to_glib_none().0;
    // SAFETY: `raw` is a live GTK window, and this runs on the main thread.
    if unsafe { ffi::gtk_layer_is_layer_window(raw) } == 0 {
        if let Some(visual) = GtkWindowExt::screen(&window).and_then(|screen| screen.rgba_visual())
        {
            window.set_visual(Some(&visual));
            window.set_app_paintable(true);
        }
        window.set_resizable(true);
        let monitor = window.display().monitor_at_point(position.x, position.y);
        // SAFETY: as above. `monitor` is alive too, and the name is a constant.
        unsafe {
            ffi::gtk_layer_init_for_window(raw);
            ffi::gtk_layer_set_namespace(raw, c"wallgoat".as_ptr());
            if let Some(monitor) = &monitor {
                ffi::gtk_layer_set_monitor(raw, monitor.to_glib_none().0);
            }
            for edge in ffi::EDGES {
                ffi::gtk_layer_set_anchor(raw, edge, 1);
            }
        }
        if let Some(monitor) = monitor {
            close_with(&window, monitor);
        }
    }
    let (layer, zone, keyboard): (c_int, c_int, c_int) = if browsing {
        // Zone 0 leaves the panels free, so the tray menu stays in reach.
        (ffi::TOP, 0, ffi::KEYBOARD_ON_DEMAND)
    } else {
        (ffi::BACKGROUND, -1, ffi::KEYBOARD_NONE)
    };
    // SAFETY: as above, and `raw` is a layer window by now.
    unsafe {
        ffi::gtk_layer_set_layer(raw, layer);
        ffi::gtk_layer_set_exclusive_zone(raw, zone);
        ffi::gtk_layer_set_keyboard_mode(raw, keyboard);
    }
    // An empty input region lets clicks through to the desktop.
    let nothing = Region::create();
    window.input_shape_combine_region((!browsing).then_some(&nothing));
    window.show_all();
    Ok(true)
}
