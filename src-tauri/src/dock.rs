use std::sync::Mutex;

use objc2::{AnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSImage, NSImageScaling, NSImageView};
use objc2_foundation::{NSData, NSPoint, NSProcessInfo, NSRect, NSSize, NSString};

static DOCK_ICON: Mutex<Vec<u8>> = Mutex::new(Vec::new());

pub fn set_process_name(name: &str) {
    let name = NSString::from_str(name);
    NSProcessInfo::processInfo().setProcessName(&name);
}

pub fn set_dock_icon(bytes: &[u8]) {
    if let Ok(mut icon) = DOCK_ICON.lock() {
        *icon = bytes.to_vec();
    }
    apply(bytes);
}

pub fn reapply_dock_icon() {
    let Some(bytes) = DOCK_ICON.lock().ok().filter(|icon| !icon.is_empty()) else {
        return;
    };
    apply(&bytes);
}

fn apply(bytes: &[u8]) {
    let Some(marker) = MainThreadMarker::new() else {
        return;
    };
    unsafe {
        let data = NSData::dataWithBytes_length(bytes.as_ptr().cast(), bytes.len());
        let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
            return;
        };
        image.setSize(NSSize::new(128.0, 128.0));
        let app = NSApplication::sharedApplication(marker);
        app.setApplicationIconImage(Some(&image));

        let tile = app.dockTile();
        let tile_size = tile.size();
        let view = NSImageView::initWithFrame(
            NSImageView::alloc(marker),
            NSRect::new(NSPoint::new(0.0, 0.0), tile_size),
        );
        view.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
        view.setImage(Some(&image));
        tile.setContentView(Some(&view));
        tile.display();
    }
}
