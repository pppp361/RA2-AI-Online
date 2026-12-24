//! Desktop window and taskbar artwork. Windows also embeds the same image
//! in the executable. Regenerate both with packaging/windows/Draw-Icon.ps1.

use winit::window::{Icon, WindowAttributes};

const ICON_PNG: &[u8] = include_bytes!("vera_icon.png");

pub struct WindowIcon(image::RgbaImage);

impl WindowIcon {
    pub fn bundled() -> Option<Self> {
        if cfg!(target_os = "android") || cfg!(target_arch = "wasm32") {
            return None;
        }
        image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png)
            .inspect_err(|err| log::warn!("Bundled icon unreadable: {err}"))
            .ok()
            .map(|image| Self(image.into_rgba8()))
    }

    fn icon(&self) -> Option<Icon> {
        Icon::from_rgba(self.0.as_raw().clone(), self.0.width(), self.0.height())
            .inspect_err(|err| log::warn!("Window icon rejected: {err}"))
            .ok()
    }

    #[cfg(windows)]
    pub fn publish_windows_icons(window: &winit::window::Window) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetSystemMetrics, SM_CXICON, SM_CXSMICON,
        };
        use winit::dpi::PhysicalSize;
        use winit::platform::windows::{IconExtWindows, WindowExtWindows};

        // Windows 11 can keep a generic taskbar button if both icons are
        // assigned while the window is still hidden. Publish fresh handles
        // after show and the first event-loop turn, including ICON_SMALL.
        let load = |metric| {
            // SAFETY: these fixed system metrics have no pointer arguments.
            let side = unsafe { GetSystemMetrics(metric) }.max(1) as u32;
            // winresource::set_icon embeds the multi-size icon as resource 1.
            Icon::from_resource(1, Some(PhysicalSize::new(side, side)))
        };
        if let Ok(icon) = load(SM_CXICON) {
            window.set_taskbar_icon(Some(icon));
        }
        if let Ok(icon) = load(SM_CXSMICON) {
            window.set_window_icon(Some(icon));
        }
    }

    /// The window icon, and on Windows the taskbar icon. winit ignores both on
    /// macOS; see [`Self::set_dock_icon`].
    pub fn apply(&self, attributes: WindowAttributes) -> WindowAttributes {
        let Some(icon) = self.icon() else {
            return attributes;
        };
        #[cfg(windows)]
        let attributes = {
            use winit::platform::windows::WindowAttributesExtWindows;
            attributes.with_taskbar_icon(Some(icon.clone()))
        };
        attributes.with_window_icon(Some(icon))
    }

    /// macOS has no per-window icon: the Dock and app switcher show the
    /// application's icon image. Call on the main thread once the window exists.
    #[cfg(target_os = "macos")]
    pub fn set_dock_icon(&self) {
        use objc2::{AllocAnyThread, MainThreadMarker};
        use objc2_app_kit::{NSApplication, NSImage};
        use objc2_foundation::NSData;

        let Some(mtm) = MainThreadMarker::new() else {
            log::warn!("Dock icon not set: not on the main thread");
            return;
        };
        let data = NSData::with_bytes(ICON_PNG);
        let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
            log::warn!("Dock icon not set: AppKit could not read the icon");
            return;
        };
        // SAFETY: called on the main thread (checked above) with a valid image;
        // the setter's only documented hazard is passing `None`.
        unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image)) };
    }
}

#[cfg(all(
    test,
    tests_app_leaf,
    not(target_os = "android"),
    not(target_arch = "wasm32")
))]
#[test]
fn desktop_emblem_is_the_largest_windows_icon() {
    let icon = WindowIcon::bundled().expect("the bundled icon decodes").0;
    assert_eq!(icon.dimensions(), (256, 256));
    assert_eq!(icon.get_pixel(0, 0)[3], 0);
    assert_eq!(icon.get_pixel(128, 128)[3], 255);
    let exe_icon = include_bytes!("../../packaging/windows/ra2ai.ico");
    assert!(exe_icon.ends_with(ICON_PNG));
}
