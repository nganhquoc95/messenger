use tauri::image::Image;

const OVERLAY_BYTES: [&[u8]; 11] = [
    include_bytes!("../icons/badges/overlay-0.png"),
    include_bytes!("../icons/badges/overlay-1.png"),
    include_bytes!("../icons/badges/overlay-2.png"),
    include_bytes!("../icons/badges/overlay-3.png"),
    include_bytes!("../icons/badges/overlay-4.png"),
    include_bytes!("../icons/badges/overlay-5.png"),
    include_bytes!("../icons/badges/overlay-6.png"),
    include_bytes!("../icons/badges/overlay-7.png"),
    include_bytes!("../icons/badges/overlay-8.png"),
    include_bytes!("../icons/badges/overlay-9.png"),
    include_bytes!("../icons/badges/overlay-9plus.png"),
];

const TRAY_BYTES: [&[u8]; 11] = [
    include_bytes!("../icons/badges/tray-0.png"),
    include_bytes!("../icons/badges/tray-1.png"),
    include_bytes!("../icons/badges/tray-2.png"),
    include_bytes!("../icons/badges/tray-3.png"),
    include_bytes!("../icons/badges/tray-4.png"),
    include_bytes!("../icons/badges/tray-5.png"),
    include_bytes!("../icons/badges/tray-6.png"),
    include_bytes!("../icons/badges/tray-7.png"),
    include_bytes!("../icons/badges/tray-8.png"),
    include_bytes!("../icons/badges/tray-9.png"),
    include_bytes!("../icons/badges/tray-9plus.png"),
];

const WINDOW_DOT_BYTES: &[u8] = include_bytes!("../icons/badges/window-dot.png");

fn index_for(count: u32) -> usize {
    if count > 9 {
        10
    } else {
        count as usize
    }
}

pub fn overlay_image(count: u32) -> Image<'static> {
    Image::from_bytes(OVERLAY_BYTES[index_for(count)]).expect("valid overlay badge icon")
}

pub fn tray_image(count: u32) -> Image<'static> {
    Image::from_bytes(TRAY_BYTES[index_for(count)]).expect("valid tray badge icon")
}

pub fn window_dot_image() -> Image<'static> {
    Image::from_bytes(WINDOW_DOT_BYTES).expect("valid window badge icon")
}