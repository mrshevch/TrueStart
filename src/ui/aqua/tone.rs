//! The colour of the water, chosen once per opening from what lies behind the menu. Pure.

/// Water: its colour above and below, and how it falls from one to the other (0: evenly).
struct Sea {
    above: [f32; 3],
    below: [f32; 3],
    fall: f32,
    /// The brightest the live picture may get where the water is darkest: white letters keep 4.5:1 on it, wherever they stand.
    most: [f32; 3],
}

const DARK: Sea = Sea { above: [0.118, 0.345, 0.465], below: [0.043, 0.150, 0.270], fall: 4.0, most: [0.17, 0.25, 0.36] };
/// The head of the Start menu of Windows XP.
const BRIGHT: Sea = Sea { above: [0.047, 0.369, 0.788], below: [0.133, 0.447, 0.843], fall: 0.0, most: [0.06, 0.37, 0.80] };
/// How much of each colour of the picture behind comes through the water.
const LETS: [f32; 3] = [0.55, 0.9, 1.05];

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Tone {
    /// Behind the panel: the mean colour, the mean and the highest brightness, 0 to 1.
    pub mean: [f32; 3],
    level: f32,
    high: f32,
    pub bright: bool,
    /// Transparency is off: the dark water, and nothing is seen through it.
    pub solid: bool,
}

impl Tone {
    pub const SOLID: Tone = Tone { mean: [0.0; 3], level: 0.0, high: 0.0, bright: false, solid: true };

    /// From cells of the picture behind. In between it stays as it was `last` time.
    pub fn of(cells: &[[f32; 3]], last: bool) -> Tone {
        let n = cells.len().max(1) as f32;
        let light = |c: &[f32; 3]| c[0] * 0.30 + c[1] * 0.59 + c[2] * 0.11;
        let level = cells.iter().map(light).sum::<f32>() / n;
        let bright = level > 0.55 || last && level >= 0.45;
        Tone { mean: [0, 1, 2].map(|i| cells.iter().map(|c| c[i]).sum::<f32>() / n), level, high: cells.iter().map(light).fold(0.0, f32::max), bright, solid: false }
    }

    fn sea(&self) -> &'static Sea {
        if self.bright { &BRIGHT } else { &DARK }
    }

    /// Above, below, fall.
    pub fn water(&self) -> ([f32; 3], [f32; 3], f32) {
        let s = self.sea();
        (s.above, s.below, s.fall)
    }

    /// The colour the live picture has where it is as bright as the mean.
    pub fn base(&self) -> [f32; 3] {
        let s = self.sea();
        [0, 1, 2].map(|i| s.above[i].min(s.below[i]))
    }

    /// How much brighter than its own colour the water may get.
    pub fn room(&self) -> [f32; 3] {
        let (most, base) = (self.sea().most, self.base());
        [0, 1, 2].map(|i| most[i] - base[i])
    }

    /// How strongly differences behind the glass are seen.
    pub fn shows(&self) -> f32 {
        if self.solid {
            return 0.0;
        }
        (0.14 / (self.high - self.level).max(0.01)).min(1.0) * if self.bright { 0.5 } else { 1.0 }
    }

    /// The two steps that colour the live picture, each a gain and an addition per channel whose result is cut to 0..1. The first cut
    /// keeps it between the darkest and the brightest it may be, whatever comes by behind the menu.
    pub fn steps(&self) -> [([f32; 3], [f32; 3]); 2] {
        let (base, most, shows) = (self.base(), self.sea().most, self.shows());
        let low = base.map(|v| v * 0.45);
        let range = [0, 1, 2].map(|i| most[i] - low[i]);
        let gain = [0, 1, 2].map(|i| LETS[i] * shows / range[i]);
        let add = [0, 1, 2].map(|i| (base[i] - self.mean[i] * LETS[i] * shows - low[i]) / range[i]);
        [(gain, add), (range, low)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_light_is_chosen_with_a_memory() {
        let bright = |grey: f32, last| Tone::of(&[[grey; 3]; 4], last).bright;
        assert!(bright(0.56, false) && !bright(0.44, true));
        assert!(bright(0.5, true) && !bright(0.5, false));
        assert!(!Tone::of(&[], false).bright);
    }
}
