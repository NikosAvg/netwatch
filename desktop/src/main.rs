//! The desktop app: the engine plus a window and a tray icon. No network port is
//! opened; the page talks to the engine through a private `netwatch://` scheme.

// Keeps a console window from appearing next to the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use netwatch::{Engine, Options};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{http, AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn main() {
    let demo = std::env::args().any(|a| a == "--demo");
    let engine: std::sync::Arc<std::sync::OnceLock<Engine>> = Default::default();
    let served = engine.clone();
    tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol("netwatch", move |_context, request, responder| {
            let engine = served.clone();
            // Some requests run other programs, so none of them block the window.
            std::thread::spawn(move || {
                let post = request.method() == http::Method::POST;
                let url = request.uri().path_and_query().map(|p| p.as_str()).unwrap_or("/");
                let body = String::from_utf8_lossy(request.body());
                let answer = engine.wait().handle(post, url, &body);
                let response = http::Response::builder()
                    .status(answer.status)
                    .header("Content-Type", answer.kind)
                    // The page is one file and only ever talks to itself.
                    .header("Content-Security-Policy", "default-src 'self' 'unsafe-inline'")
                    .body(answer.body)
                    .expect("static headers");
                responder.respond(response);
            });
        })
        .setup(move |app| {
            let data = app.path().app_data_dir()?;
            engine.get_or_init(|| Engine::start(Options { data, demo, dns: false, notify: false }));
            let url = WebviewUrl::CustomProtocol("netwatch://localhost/".parse()?);
            WebviewWindowBuilder::new(app, "main", url)
                .title("Netwatch")
                .inner_size(1280.0, 800.0)
                .min_inner_size(900.0, 600.0)
                .build()?;
            let open = MenuItem::with_id(app, "open", "Open Netwatch", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit Netwatch", true, None::<&str>)?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().expect("bundled icon").clone())
                .tooltip("Netwatch is recording")
                .menu(&Menu::with_items(app, &[&open, &quit])?)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;
            Ok(())
        })
        // Closing the window keeps recording; Quit is in the tray menu.
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .build(tauri::generate_context!())
        .expect("could not start netwatch")
        .run(|_app, _event| {
            // Clicking the Dock icon brings the window back.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                show(_app);
            }
        });
}
