use bevy::{prelude::*, window::CursorOptions};
use boltrunner_client::ServerUrl;

pub fn configure(app: &mut App) {
    let window = web_sys::window().unwrap();
    let location = window.location();
    let params =
        web_sys::UrlSearchParams::new_with_str(&location.search().unwrap_or_default()).unwrap();
    let server = params.get("server").unwrap_or_else(|| {
        let scheme = if location.protocol().unwrap_or_default() == "https:" {
            "wss"
        } else {
            "ws"
        };
        format!("{scheme}://{}/ws", location.host().unwrap())
    });
    app.insert_resource(ServerUrl(server)).add_plugins(
        DefaultPlugins
            .set(bevy::asset::io::web::WebAssetPlugin {
                silence_startup_warning: true,
            })
            .set(AssetPlugin {
                file_path: window
                    .document()
                    .unwrap()
                    .get_element_by_id("arena")
                    .unwrap()
                    .get_attribute("data-asset-root")
                    .unwrap(),
                ..default()
            })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Boltrunner".into(),
                    canvas: Some("#game".into()),
                    fit_canvas_to_parent: true,
                    prevent_default_event_handling: true,
                    ..default()
                }),
                ..default()
            }),
    );
}

pub fn pointer_locked(_cursor: &CursorOptions) -> bool {
    web_sys::window()
        .and_then(|w| w.document())
        .is_some_and(|d| d.pointer_lock_element().is_some())
}

// Once Bevy starts, its shared loading screen owns the loading phase.
pub fn show_loading() {
    set_attribute("loading", "style", "display:none");
}

pub fn finished_loading() {}

pub fn set_debug_menu(open: bool) {
    set_attribute(
        "game",
        "data-debug-menu",
        if open { "true" } else { "false" },
    );
    if open && let Some(document) = web_sys::window().and_then(|window| window.document()) {
        document.exit_pointer_lock();
    } else if !open && let Some(document) = web_sys::window().and_then(|window| window.document()) {
        if let Some(canvas) = document.get_element_by_id("game") {
            if canvas.get_attribute("data-playing").as_deref() == Some("true") {
                canvas.request_pointer_lock();
            }
        }
    }
}

fn set_attribute(id: &str, name: &str, value: &str) {
    if let Some(element) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(id))
    {
        element.set_attribute(name, value).unwrap();
    }
}

// Pointer lock is a browser integration detail; Rust owns the current game phase.
pub fn set_playing(playing: bool) {
    set_attribute(
        "game",
        "data-playing",
        if playing { "true" } else { "false" },
    );
    if !playing {
        if let Some(document) = web_sys::window().and_then(|window| window.document()) {
            document.exit_pointer_lock();
        }
    }
}

pub fn load_player_settings() -> Option<String> {
    web_sys::window()?
        .local_storage()
        .ok()??
        .get_item("boltrunner.player-settings")
        .ok()?
}

pub fn save_player_settings(value: &str) -> bool {
    web_sys::window()
        .and_then(|window| window.local_storage().ok().flatten())
        .is_some_and(|storage| {
            storage
                .set_item("boltrunner.player-settings", value)
                .is_ok()
        })
}
