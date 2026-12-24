//! Open a local folder with the platform file manager.

/// Show `folder` in the system's file manager. False where none could be
/// started: the browser build has none.
pub fn open_folder(folder: &std::path::Path) -> bool {
    let folder = folder.to_string_lossy();
    // Explorer takes a path with `/` in it for no path and shows Documents.
    #[cfg(target_os = "windows")]
    let folder = folder.replace('/', "\\");
    #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
    return open_with_system(&folder);
    #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
    {
        log::warn!("Cannot open {folder}");
        false
    }
}

/// Hand `target`, a web address or a folder, to the system's opener. False
/// when the opener could not be started.
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
fn open_with_system(target: &str) -> bool {
    use std::process::{Command, Stdio};
    let opener = if cfg!(target_os = "windows") {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let opened = Command::new(opener)
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match opened {
        Ok(mut child) => {
            log::info!("Opening {target}");
            // xdg-open may run the browser itself: reap it when it ends.
            let _ = std::thread::Builder::new()
                .name("vera-web-link".into())
                .spawn(move || child.wait());
            true
        }
        Err(error) => {
            log::warn!("Cannot open {target}: {error}");
            false
        }
    }
}

