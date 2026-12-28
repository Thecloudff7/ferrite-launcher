//! Las cuatro paletas de la app, y su traducción a terminales sin color verdadero.

use ratatui::buffer::Buffer;
use ratatui::style::Color;

#[derive(Clone, Copy)]
pub struct Theme {
    pub id: &'static str,
    pub name: &'static str,
    pub bg: Color,
    pub line: Color,
    pub text: Color,
    pub muted: Color,
    pub faint: Color,
    pub accent: Color,
    pub accent_ink: Color,
}

pub const GOLD: Color = hex(0xfbd043);
pub const WARN: Color = hex(0xf5cd7a);
pub const DANGER: Color = hex(0xff9d9d);

const fn hex(v: u32) -> Color {
    Color::Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Oscurece un 35 %: el fondo es el lateral de la app casi en negro.
const fn dark(v: u32) -> Color {
    const fn part(v: u32) -> u8 {
        ((v & 0xff) * 65 / 100) as u8
    }
    Color::Rgb(part(v >> 16), part(v >> 8), part(v))
}

pub const THEMES: [Theme; 4] = [
    Theme {
        id: "grass",
        name: "Hierba",
        bg: dark(0x19130e),
        line: hex(0x46382c),
        text: hex(0xf7f3ec),
        muted: hex(0xc4b8aa),
        faint: hex(0xa19486),
        accent: hex(0x7fce56),
        accent_ink: hex(0x14270b),
    },
    Theme {
        id: "amber",
        name: "Ámbar",
        bg: dark(0x121622),
        line: hex(0x2b344b),
        text: hex(0xf2f4fb),
        muted: hex(0xabb4cd),
        faint: hex(0x8b95b1),
        accent: hex(0xf4b860),
        accent_ink: hex(0x2a1c05),
    },
    Theme {
        id: "steel",
        name: "Acero",
        bg: dark(0x0f1a22),
        line: hex(0x273c4b),
        text: hex(0xf7f3ec),
        muted: hex(0xa9bcc9),
        faint: hex(0x869cab),
        accent: hex(0x8cc4ff),
        accent_ink: hex(0x0a2036),
    },
    Theme {
        id: "graphite",
        name: "Grafito",
        bg: dark(0x17181a),
        line: hex(0x35373a),
        text: hex(0xf7f3ec),
        muted: hex(0xb3b4b7),
        faint: hex(0x929498),
        accent: hex(0xe6e6e3),
        accent_ink: hex(0x1f2022),
    },
];

/// La terminal avisa con `COLORTERM`; algunas que sí lo soportan no lo hacen.
pub fn truecolor() -> bool {
    let var = |k| std::env::var(k).unwrap_or_default();
    matches!(var("COLORTERM").as_str(), "truecolor" | "24bit")
        || std::env::var_os("WT_SESSION").is_some()
        || ["kitty", "ghostty", "alacritty", "direct"]
            .iter()
            .any(|t| var("TERM").contains(t))
}

/// Color más cercano de la paleta de 256 (cubo de 6×6×6 o rampa de grises).
fn to_256(r: u8, g: u8, b: u8) -> u8 {
    const STEPS: [i32; 6] = [0, 95, 135, 175, 215, 255];
    let nearest = |v: u8| {
        (0..6)
            .min_by_key(|&i| (STEPS[i] - i32::from(v)).abs())
            .unwrap_or(0)
    };
    let dist = |c: [i32; 3]| {
        let d = [
            c[0] - i32::from(r),
            c[1] - i32::from(g),
            c[2] - i32::from(b),
        ];
        d.iter().map(|v| v * v).sum::<i32>()
    };
    let (ri, gi, bi) = (nearest(r), nearest(g), nearest(b));
    let avg = (i32::from(r) + i32::from(g) + i32::from(b)) / 3;
    let gray = ((avg - 8 + 5) / 10).clamp(0, 23);
    if dist([8 + gray * 10; 3]) < dist([STEPS[ri], STEPS[gi], STEPS[bi]]) {
        232 + gray as u8
    } else {
        (16 + 36 * ri + 6 * gi + bi) as u8
    }
}

pub fn downgrade(buf: &mut Buffer) {
    let map = |c: Color| match c {
        Color::Rgb(r, g, b) => Color::Indexed(to_256(r, g, b)),
        c => c,
    };
    for cell in &mut buf.content {
        cell.fg = map(cell.fg);
        cell.bg = map(cell.bg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_256_colors() {
        assert_eq!(to_256(0, 0, 0), 16);
        assert_eq!(to_256(255, 255, 255), 231);
        assert_eq!(to_256(255, 0, 0), 196);
        assert_eq!(to_256(18, 18, 18), 233);
    }
}
