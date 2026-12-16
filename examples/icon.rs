//! Writes the icon files that packaging needs, from the drawing in `ui::mark`:
//! `cargo run --example icon`

use std::{fs, io::Cursor};

use image::ImageFormat;
use spark_mediaflyout::ui::mark;

fn png(size: u32) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    mark::render(size).write_to(&mut out, ImageFormat::Png).expect("encoding to memory");
    out.into_inner()
}

fn main() -> std::io::Result<()> {
    fs::create_dir_all("packaging/linux")?;
    fs::write("packaging/linux/app.spark.MediaFlyout.png", png(256))?;

    let images: Vec<_> = [16, 20, 24, 32, 40, 48, 64, 128, 256].map(|s| (s, png(s))).into();
    let mut ico = vec![0, 0, 1, 0, images.len() as u8, 0];
    let mut at = 6 + 16 * images.len();
    for (size, data) in &images {
        let side = *size as u8; // 256 is written as 0
        ico.extend([side, side, 0, 0, 1, 0, 32, 0]);
        ico.extend((data.len() as u32).to_le_bytes());
        ico.extend((at as u32).to_le_bytes());
        at += data.len();
    }
    images.iter().for_each(|(_, data)| ico.extend(data));
    fs::write("assets/icon.ico", ico)
}
