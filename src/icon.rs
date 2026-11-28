use crate::config::{Colours, Config, Rgb};
use core::f64::consts::TAU;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Normal,
    Warn,
    Critical,
}

impl Level {
    pub fn of(percent: Option<f64>, config: &Config) -> Self {
        match percent {
            Some(it) if it >= config.critical_percent => Self::Critical,
            Some(it) if it >= config.warn_percent => Self::Warn,
            _ => Self::Normal,
        }
    }

    pub fn colour(self, colours: &Colours) -> Rgb {
        let Colours {
            normal,
            warn,
            critical,
        } = *colours;
        match self {
            Self::Normal => normal,
            Self::Warn => warn,
            Self::Critical => critical,
        }
    }
}

/// Subsamples per axis, for antialiased edges.
const SAMPLES: u32 = 4;
/// Peak alpha when the reading failed.
const DIM_ALPHA: f64 = 110.0;

/// RGBA pixels of a ring whose centre fills clockwise from 12 o'clock.
pub fn render(percent: Option<f64>, colour: Rgb, size: u32, dim: bool) -> Vec<u8> {
    let Rgb([r, g, b]) = colour;
    let side = f64::from(size);
    let centre = side / 2.0;
    let ring = side / 11.0;
    let outer = centre - side / 10.0;
    let ring_inner = outer - ring;
    let pie = ring_inner - ring;
    let fraction = percent.unwrap_or(0.0).clamp(0.0, 100.0) / 100.0;
    let peak = match dim {
        true => DIM_ALPHA,
        false => 255.0,
    };
    let inside = |dx: f64, dy: f64| {
        let distance = dx.hypot(dy);
        // With y pointing down, atan2(dx, -dy) runs clockwise from 12 o'clock.
        let turn = (dx.atan2(-dy) / TAU).rem_euclid(1.0);
        (ring_inner..=outer).contains(&distance) || (distance <= pie && turn < fraction)
    };
    let step = 1.0 / f64::from(SAMPLES);
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let covered = (0..SAMPLES * SAMPLES)
                .filter(|ix| {
                    let dx = f64::from(x) + (f64::from(ix % SAMPLES) + 0.5) * step - centre;
                    let dy = f64::from(y) + (f64::from(ix / SAMPLES) + 0.5) * step - centre;
                    inside(dx, dy)
                })
                .count();
            let alpha = peak * covered as f64 / f64::from(SAMPLES * SAMPLES);
            pixels.extend([r, g, b, alpha.round() as u8]);
        }
    }
    pixels
}

#[test]
fn the_centre_fills_clockwise_from_twelve() {
    const SIZE: u32 = 44;
    let alpha = |pixels: &[u8], x: u32, y: u32| pixels[((y * SIZE + x) * 4 + 3) as usize];
    // Points inside the pie, a quarter of the way out from the centre.
    let (top_right, bottom_right, bottom_left) = ((26, 18), (26, 26), (18, 26));
    let white = Rgb([255; 3]);

    let quarter = render(Some(25.0), white, SIZE, false);
    assert_eq!(alpha(&quarter, top_right.0, top_right.1), 255);
    assert_eq!(alpha(&quarter, bottom_right.0, bottom_right.1), 0);

    let three_quarters = render(Some(74.0), white, SIZE, false);
    assert_eq!(alpha(&three_quarters, bottom_left.0, bottom_left.1), 255);

    let empty = render(None, white, SIZE, false);
    assert_eq!(alpha(&empty, top_right.0, top_right.1), 0);
    // The ring is always drawn.
    assert_eq!(alpha(&empty, SIZE / 2, 6), 255);

    let dimmed = render(Some(100.0), white, SIZE, true);
    assert_eq!(alpha(&dimmed, bottom_left.0, bottom_left.1), 110);
}
