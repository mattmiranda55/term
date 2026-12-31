use libghostty_vt::color::{Palette, Rgb};
use rune::Color;

pub const BOLD: f32 = 700.0;
pub const OPACITY: f32 = 0.8;

const COLORS: [u32; 16] = [
    0x4a4a4a, 0xf2665c, 0x5cc46b, 0xdcb544, 0x5f9ff2, 0xc586e8, 0x5fbfd6, 0xcccccc, 0x808080, 0xff8a80, 0x7fe08c,
    0xf5d06a, 0x8dbcff, 0xdda8f7, 0x8fdcee, 0xffffff,
];

pub fn background() -> Color {
    Color::srgb(0x242424)
}

pub fn text() -> Color {
    Color::srgb(0xffffff)
}

pub fn cursor() -> Color {
    Color::srgb(0xd0d0d0)
}

pub fn palette() -> Palette {
    let mut palette = Palette::default();
    for (entry, color) in palette.0.iter_mut().zip(COLORS) {
        let [_, r, g, b] = color.to_be_bytes();
        *entry = Rgb { r, g, b };
    }
    palette
}
