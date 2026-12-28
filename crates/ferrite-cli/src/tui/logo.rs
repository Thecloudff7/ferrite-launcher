//! Iconos dibujados con medios bloques: cada celda son dos píxeles, uno encima del otro.

use image::RgbImage;
use image::imageops::FilterType;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

/// Decodifica un icono y lo recorta a un cuadrado de `px` píxeles sobre el color de fondo.
pub fn decode(bytes: &[u8], px: u32, bg: Color) -> Option<RgbImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = img.resize_to_fill(px, px, FilterType::Triangle).to_rgba8();
    let Color::Rgb(r, g, b) = bg else { return None };
    Some(RgbImage::from_fn(px, px, |x, y| {
        let p = img.get_pixel(x, y).0;
        let a = u32::from(p[3]);
        let mix =
            |c: u8, under: u8| ((u32::from(c) * a + u32::from(under) * (255 - a)) / 255) as u8;
        image::Rgb([mix(p[0], r), mix(p[1], g), mix(p[2], b)])
    }))
}

/// Bloque de 8×8 para las instancias sin logo, siempre el mismo para el mismo id.
pub fn block(id: &str, px: u32) -> RgbImage {
    type Tones = [u32; 4];
    const DIRT: Tones = [0x866043, 0x79553a, 0x966c4a, 0x593d29];
    const GRASS: Tones = [0x6aa84a, 0x5c9440, 0x7cbd56, 0x4e8036];
    const STONE: Tones = [0x7d7d7d, 0x747474, 0x8a8a8a, 0x686868];
    // Mena sobre piedra, o el bloque entero de un material
    const ORES: [u32; 4] = [0x6fe0dc, 0xfbd043, 0xd9584b, 0x5fd07a];
    const SOLID: [Tones; 3] = [
        [0x8a63c4, 0x7651ad, 0xa883dd, 0x5f3f92],
        [0x2f57b0, 0x26499a, 0x4b74cf, 0x1d3a7e],
        [0xf0a531, 0xe0921f, 0xfbc25a, 0xc87a14],
    ];
    // FNV-1a: estable entre versiones, al contrario que el hash de la biblioteca estándar
    let hash = |data: &[u8]| {
        data.iter().fold(0x811c_9dc5_u32, |h, b| {
            (h ^ u32::from(*b)).wrapping_mul(0x0100_0193)
        })
    };
    let seed = hash(id.as_bytes());
    let noise = |x: u32, y: u32| {
        let h = hash(&[seed.to_le_bytes(), x.to_le_bytes(), y.to_le_bytes()].concat());
        (h ^ (h >> 15)) as usize
    };
    let kind = (seed ^ (seed >> 11)) as usize % 9;
    RgbImage::from_fn(px, px, |x, y| {
        let (x, y) = (x * 8 / px, y * 8 / px);
        let n = noise(x, y);
        let rgb = match kind {
            0 | 1 => {
                let edge = 2 + noise(x, 99) as u32 % 2;
                if y < edge { GRASS[n % 4] } else { DIRT[n % 4] }
            }
            2..=5 => {
                const SPOTS: [(u32, u32); 9] = [
                    (1, 1),
                    (2, 1),
                    (2, 2),
                    (5, 2),
                    (6, 3),
                    (5, 3),
                    (2, 5),
                    (3, 6),
                    (6, 6),
                ];
                if SPOTS.contains(&(x, y)) {
                    ORES[kind - 2]
                } else {
                    STONE[n % 4]
                }
            }
            k => {
                // Borde oscuro abajo y a la derecha, claro arriba y a la izquierda
                let t = &SOLID[k - 6];
                if x == 7 || y == 7 {
                    t[3]
                } else if x == 0 || y == 0 {
                    t[2]
                } else {
                    t[n % 3]
                }
            }
        };
        image::Rgb([(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8])
    })
}

pub fn draw(img: &RgbImage, area: Rect, buf: &mut Buffer) {
    let color = |x: u16, y: u16| {
        let p = img.get_pixel(x.into(), y.into()).0;
        Color::Rgb(p[0], p[1], p[2])
    };
    let area = area.intersection(buf.area);
    for y in 0..area.height.min(img.height() as u16 / 2) {
        for x in 0..area.width.min(img.width() as u16) {
            buf[(area.x + x, area.y + y)]
                .set_char('▀')
                .set_fg(color(x, y * 2))
                .set_bg(color(x, y * 2 + 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_and_composites() {
        let mut png = std::io::Cursor::new(vec![]);
        image::RgbaImage::from_pixel(4, 2, image::Rgba([255, 0, 0, 0]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        // Transparente del todo: se ve el fondo
        let img = decode(png.get_ref(), 8, Color::Rgb(1, 2, 3)).unwrap();
        assert_eq!((img.width(), img.get_pixel(3, 3).0), (8, [1, 2, 3]));
        assert!(decode(b"nada", 8, Color::Rgb(0, 0, 0)).is_none());
    }

    #[test]
    fn blocks_are_stable() {
        assert_eq!(block("gtnh", 24), block("gtnh", 24));
    }
}
