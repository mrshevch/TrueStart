//! How things move: the capsule, the oil in it, a list that comes as a drop of water. Pure. Lengths are drawing units (`mod.rs`).

pub type Box4 = [f32; 4];

pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// 0 below `a`, 1 above `b`, soft in between.
pub fn soft(a: f32, b: f32, x: f32) -> f32 {
    let u = ((x - a) / (b - a)).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// How many steps of at most `most` seconds make up `dt`, and how long each is.
fn parts(dt: f32, most: f32) -> (usize, f32) {
    let n = (dt / most).ceil().max(1.0);
    (n as usize, dt / n)
}

#[derive(Clone, Copy, Default)]
pub struct Spring {
    pub x: f32,
    pub to: f32,
    pub v: f32,
    /// Frequency and damping.
    w: f32,
    z: f32,
}

impl Spring {
    pub fn new(x: f32, w: f32, z: f32) -> Self {
        Spring { x, to: x, v: 0.0, w, z }
    }

    pub fn step(&mut self, dt: f32) {
        let (n, h) = parts(dt, 0.009);
        for _ in 0..n {
            self.v += (self.w * self.w * (self.to - self.x) - 2.0 * self.z * self.w * self.v) * h;
            self.x += self.v * h;
        }
    }

    pub fn still(&self) -> bool {
        (self.to - self.x).abs() < 0.004 && self.v.abs() < 0.04
    }

    pub fn arrive(&mut self) {
        (self.x, self.v) = (self.to, 0.0);
    }
}

/// One side of the capsule: a goal behind a low-pass, then a spring that does not swing past it.
#[derive(Clone, Copy, Default)]
pub struct Glide {
    pub x: f32,
    soft: f32,
    pub to: f32,
    pub v: f32,
}

impl Glide {
    pub fn new(x: f32) -> Self {
        Glide { x, soft: x, to: x, v: 0.0 }
    }

    pub fn step(&mut self, dt: f32, w: f32) {
        let (n, h) = parts(dt, 0.005);
        for _ in 0..n {
            self.soft += 32.0 * (self.to - self.soft) * h;
            self.v += (w * w * (self.soft - self.x) - 2.0 * w * self.v) * h;
            self.x += self.v * h;
        }
        if (self.to - self.x).abs() < 0.03 && (self.to - self.soft).abs() < 0.03 && self.v.abs() < 0.6 {
            self.arrive();
        }
    }

    pub fn still(&self) -> bool {
        self.x == self.to && self.v == 0.0
    }

    pub fn arrive(&mut self) {
        *self = Glide::new(self.to);
    }
}

/// The three waves of the line: frequency and damping.
const ROLL: [[f32; 2]; 3] = [[4.2, 0.72], [5.4, 0.78], [6.8, 0.85]];

/// The oil in the capsule. Only a change of the capsule's speed moves it.
#[derive(Clone, Copy, Default)]
pub struct Oil {
    wave: [f32; 3],
    speed: [f32; 3],
    low: f32,
    low_v: f32,
}

impl Oil {
    /// `v`: the change of the speed downwards, `side`: to the right; `at`: where in the capsule the pointer is, 0 to 1.
    pub fn jerk(&mut self, v: f32, side: f32, at: f32) {
        let off = (at - 0.5) * 2.0;
        self.low_v -= v * 0.26;
        self.speed[0] += side * 0.5 - v * 0.16 * off;
        self.speed[1] -= v * 0.13;
        self.speed[2] -= v * 0.10 * off + v * 0.05;
    }

    pub fn step(&mut self, dt: f32) {
        let (n, h) = parts(dt, 0.01);
        for _ in 0..n {
            for (i, [w, z]) in ROLL.iter().enumerate() {
                self.speed[i] += (-w * w * self.wave[i] - 2.0 * z * w * self.speed[i]) * h;
                self.wave[i] += self.speed[i] * h;
            }
            self.low_v += (-5.4 * 5.4 * self.low - 2.0 * 5.4 * self.low_v) * h;
            self.low += self.low_v * h;
            // The last trace of a roll, less than a px, dies away sooner: nobody sees it, and drawing can stop.
            if self.wave.iter().chain([&self.low]).all(|x| x.abs() < 0.8) && self.speed.iter().chain([&self.low_v]).all(|v| v.abs() < 4.0) {
                let k = 1.0 - 12.0 * h;
                self.wave.iter_mut().chain(&mut self.speed).chain([&mut self.low, &mut self.low_v]).for_each(|v| *v *= k);
            }
        }
    }

    /// Less than a quarter of a px from the resting line.
    pub fn still(&self) -> bool {
        self.wave.iter().chain([&self.low]).all(|x| x.abs() < 0.2) && self.speed.iter().chain([&self.low_v]).all(|v| v.abs() < 1.2)
    }

    /// The waves and the height of the line in a capsule of this size.
    pub fn line(&self, w: f32, h: f32) -> Box4 {
        let long = ((w / h - 1.0) / 3.0).clamp(0.0, 1.0);
        let part = [0.5 + 0.5 * long, 0.45 + 0.55 * long, long];
        let limit = |a: f32, most: f32| most * h * (a / (most * h)).tanh();
        let [a, b, c] = [0, 1, 2].map(|i| limit(self.wave[i] * part[i], [0.12, 0.10, 0.07][i]));
        [a, b, c, limit(self.low, if self.low < 0.0 { 0.16 } else { 0.10 })]
    }
}

/// On which side of its row a list lies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Right,
    Left,
    Up,
    Down,
}

/// Where a drop hangs: the point, and the plate it leaves with its corner.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Root {
    pub x: f32,
    pub y: f32,
    pub side: Side,
    pub plate: Box4,
    pub corner: f32,
}

#[derive(Clone, Copy, Default)]
struct Bead {
    x: f32,
    y: f32,
    v: f32,
    t: f32,
}

/// The skin of a drop swings in two, three and four lobes: frequency and damping.
const LOBES: [[f32; 2]; 3] = [[11.5, 3.0], [21.0, 4.4], [32.0, 7.0]];
/// The corner of a list.
pub const CORNER: f32 = 22.0;
/// How long the bubble rises.
const RISE: f32 = 1.15;

/// A list that comes as a drop of water, hangs, tears off, swings and is a sheet; or runs back.
#[derive(Clone)]
pub struct Drop {
    pub goal: Box4,
    pub root: Root,
    /// How much of its water is there, how much of a sheet it is, how far it is from the root; each with its speed.
    full: [f32; 2],
    flat: [f32; 2],
    gap: [f32; 2],
    lobes: [[f32; 2]; 3],
    neck: f32,
    ends: f32,
    torn: bool,
    thin: f32,
    bead: Option<Bead>,
    /// 0: clear as water, 1: frosted.
    pub matt: f32,
    /// 0 to 1: how far the lines have come.
    pub lines: f32,
    left_for: f32,
    pub leaving: bool,
    /// Its water is back in the row.
    pub gone: bool,
    pub still: bool,
    size: [Spring; 2],
    along: Spring,
    /// It is on its way from another row.
    flows: bool,
}

/// What the shader needs to draw a drop.
#[derive(Clone, Copy, Default)]
pub struct Skin {
    pub at: Box4,
    pub corner: f32,
    pub root: Box4,
    pub wave: Box4,
    pub bead: Box4,
    pub off: Box4,
}

impl Drop {
    pub fn new(goal: Box4, root: Root) -> Drop {
        let from = if root.upright() { root.x } else { root.y };
        Drop {
            goal,
            root,
            full: [0.004, 0.0],
            flat: [0.0; 2],
            gap: [0.0; 2],
            lobes: [[0.0; 2]; 3],
            neck: 0.0,
            ends: 0.0,
            torn: false,
            thin: 0.0,
            bead: None,
            matt: 0.0,
            lines: 0.0,
            left_for: 0.0,
            leaving: false,
            gone: false,
            still: false,
            size: [Spring::new(goal[2], 13.0, 0.55), Spring::new(goal[3], 13.0, 0.55)],
            along: Spring::new(from, 12.0, 0.62),
            flows: false,
        }
    }

    /// It turns round, or its water flows over into a list at another place.
    pub fn come(&mut self, goal: Box4, root: Root) {
        if self.leaving {
            (self.leaving, self.torn, self.thin) = (false, self.full[0] > 0.8, 0.0);
        }
        self.flows |= self.goal != goal;
        (self.goal, self.root, self.lines, self.still) = (goal, root, 0.0, false);
        (self.size[0].to, self.size[1].to) = (goal[2], goal[3]);
    }

    pub fn leave(&mut self) {
        if !self.leaving {
            (self.leaving, self.torn, self.still, self.left_for, self.lines) = (true, false, false, 0.0, 0.0);
        }
    }

    /// At once a sheet at rest.
    pub fn arrive(&mut self) {
        let mut d = Drop::new(self.goal, self.root);
        let g = d.goal;
        d.along = Spring::new(if d.root.upright() { g[0] + g[2] / 2.0 } else { g[1] + g[3] / 2.0 }, 12.0, 0.62);
        (d.full, d.flat, d.gap, d.neck) = ([1.0, 0.0], [1.0, 0.0], [d.far(), 0.0], -1.0);
        (d.torn, d.matt, d.lines, d.still) = (true, 1.0, 1.0, true);
        *self = d;
    }

    /// From the root to the list.
    fn far(&self) -> f32 {
        let (g, r) = (self.goal, self.root);
        match r.side {
            Side::Right => g[0] - r.x,
            Side::Left => r.x - g[0] - g[2],
            Side::Up => r.y - g[1] - g[3],
            Side::Down => g[1] - r.y,
        }
    }

    pub fn step(&mut self, dt: f32) {
        if self.still {
            return;
        }
        let (n, h) = parts(dt, 0.004);
        for _ in 0..n {
            self.part(h);
        }
        if self.leaving {
            self.gone = self.full[0] <= 0.002;
        } else if self.quiet() {
            self.arrive();
        }
    }

    fn part(&mut self, h: f32) {
        let (goal, upright) = (self.goal, self.root.upright());
        let far = self.far();
        // A small list swings less.
        let small = (goal[3] / 170.0).min(1.0);
        let before = self.full[0];
        if self.leaving {
            self.left_for += h;
            self.full = [(before - 2.7 * (self.left_for / 0.12).min(1.0) * h).max(0.0), 0.0];
        } else {
            pull(&mut self.full, 1.0, 44.0, 10.4, h);
        }
        let full = self.full[0];
        pull(&mut self.flat, if self.leaving { soft(0.1, 0.95, full) } else { soft(0.07, 0.5, full) }, 240.0, 13.5, h);
        let flat = self.flat[0];
        let (at, _) = self.sheet();
        let thick = at[2].min(at[3]);
        let mut gap = far;
        if self.torn {
            self.neck -= 150.0 * h;
            self.ends -= self.ends * 13.0 * h;
            if self.ends < 0.3 {
                self.ends = 0.0;
            }
        } else if self.leaving {
            let hangs = full < 0.5;
            gap = if full < 0.45 { 0.0 } else { far };
            (self.neck, self.ends) = if hangs { ((thick * 0.4).min(11.0), (thick * 0.45).min(13.0)) } else { (-1.0, 0.0) };
        } else if full < 0.66 {
            gap = 1.0;
            (self.neck, self.ends, self.thin) = ((thick * 0.36).min(12.0), (thick * 0.44).min(15.0), 0.0);
        } else {
            self.thin += h;
            gap = far + 9.0;
            let left = (1.0 - self.thin / 0.15).max(0.0);
            (self.neck, self.ends) = (12.0 * left.powf(2.0 / 3.0) - 0.3, 9.0 + 6.0 * left);
            if left <= 0.0 {
                self.tear(small);
            }
        }
        pull(&mut self.gap, gap, 270.0, 12.5, h);
        // Along the edge it stays at its row as long as it is small.
        let (len, low, all, from) = if upright { (at[2], goal[0], goal[2], self.root.x) } else { (at[3], goal[1], goal[3], self.root.y) };
        // The row may lie beside the end of the list, where the screen has pushed it along.
        let from = from.min(low + all - 9.0).max(low + 9.0);
        let room = 9.0 * (1.0 - flat.clamp(0.0, 1.0));
        let (first, last) = (low + len / 2.0 - room, low + all - len / 2.0 + room);
        self.along.to = if len < all { from.min(last).max(first) } else { low + all / 2.0 };
        self.along.step(h);
        if len < all {
            let (least, most) = (first.max(from - len / 2.0 + 9.0), last.min(from + len / 2.0 - 9.0));
            let x = if least > most { (least + most) / 2.0 } else { self.along.x.min(most).max(least) };
            if x == self.along.x {
                self.flows = false;
            } else if !self.flows {
                (self.along.x, self.along.v) = (x, self.along.v * 0.9);
            }
        }
        for s in &mut self.size {
            s.step(h);
        }
        let push = [
            if self.torn { -(self.along.v * 0.016).clamp(-7.0, 7.0) * small } else { 0.0 },
            if self.torn { 0.0 } else { (thick * 0.055).min(6.0) },
            ((full - before) / h * 2.8).clamp(-3.0, 8.0) * small * (flat * 1.4 - 0.4).clamp(0.0, 1.0),
        ];
        for (i, [w, z]) in LOBES.iter().enumerate() {
            pull(&mut self.lobes[i], push[i], w * w, 2.0 * z, h);
        }
        if let Some(b) = &mut self.bead {
            b.t += h;
            b.v += (-460.0 - 5.5 * b.v) * h;
            b.y += b.v * h;
            b.x += (b.t * 15.0).cos() * 20.0 * h;
            if b.t > RISE {
                self.bead = None;
            }
        }
        let matt = if self.leaving { soft(0.2, 0.9, full) } else { soft(0.45, 0.95, full) };
        self.matt += (matt - self.matt) * (9.0 * h).min(1.0);
        if !self.leaving && full > 0.72 && flat > 0.7 {
            self.lines = (self.lines + h / 0.5).min(1.0);
        }
    }

    fn quiet(&self) -> bool {
        let near = |x: f32, to: f32| (x - to).abs() < 0.08;
        (self.full[0] - 1.0).abs() < 0.001
            && (self.flat[0] - 1.0).abs() < 0.002
            && near(self.gap[0], self.far())
            && self.gap[1].abs() < 2.0
            && self.lobes.iter().all(|[x, v]| x.abs() < 0.06 && v.abs() < 1.2)
            && self.size.iter().chain([&self.along]).all(|s| near(s.x, s.to))
            && self.bead.is_none()
            && self.ends == 0.0
            && self.lines >= 1.0
            && self.matt > 0.995
    }

    fn tear(&mut self, small: f32) {
        let half = self.gap[0] / 2.0;
        let (x, y) = match self.root.side {
            Side::Right => (half, 0.0),
            Side::Left => (-half, 0.0),
            Side::Up => (0.0, -half),
            Side::Down => (0.0, half),
        };
        (self.torn, self.neck) = (true, -1.0);
        self.gap[1] += 95.0;
        self.lobes[0][1] += 95.0 * small;
        self.lobes[1][1] += 150.0 * small;
        self.bead = Some(Bead { x: self.root.x + x, y: self.root.y + y, v: -20.0, t: 0.0 });
    }

    /// Its body without neck and swings, and the corner.
    fn sheet(&self) -> (Box4, f32) {
        let (full, flat) = (self.full[0].max(0.0005), self.flat[0]);
        let (w0, h0) = (self.size[0].x, self.size[1].x);
        let (ball, s) = ((4.0 * w0 * h0 * full / std::f32::consts::PI).max(0.0).sqrt(), full.sqrt());
        let (w, h, u) = (mix(ball, w0 * s, flat).max(3.0), mix(ball, h0 * s, flat).max(3.0), flat.clamp(0.0, 1.0));
        let round = w.min(h) / 2.0;
        let (r, gap, along) = (self.root, self.gap[0], self.along.x);
        let (x, y) = match r.side {
            Side::Right => (r.x + gap, along - h / 2.0),
            Side::Left => (r.x - gap - w, along - h / 2.0),
            Side::Up => (along - w / 2.0, r.y - gap - h),
            Side::Down => (along - w / 2.0, r.y + gap),
        };
        ([x, y, w, h], mix(round, round.min(CORNER), u * u))
    }

    pub fn skin(&self) -> Skin {
        use std::f32::consts::{FRAC_PI_2, PI};
        if self.still {
            return Skin { at: self.goal, corner: CORNER.min(self.goal[2] / 2.0).min(self.goal[3] / 2.0), ..Skin::default() };
        }
        let (at, corner) = self.sheet();
        let bead = self.bead.map_or([0.0, 0.0, 0.0], |b| [b.x, b.y, 4.4 * ((RISE - b.t) / 0.45).clamp(0.0, 1.0).sqrt()]);
        // From the drop to its root.
        let back = match self.root.side {
            Side::Right => PI,
            Side::Left => 0.0,
            Side::Up => FRAC_PI_2,
            Side::Down => -FRAC_PI_2,
        };
        // It comes out from under the plate, unless the list will lie on it.
        let (p, g) = (self.root.plate, self.goal);
        let over = g[0] < p[0] + p[2] && p[0] < g[0] + g[2] && g[1] < p[1] + p[3] && p[1] < g[1] + g[3];
        Skin {
            at,
            corner,
            root: [self.root.x, self.root.y, self.root.corner.max(1.0), back],
            wave: [self.lobes[0][0], self.lobes[1][0], self.lobes[2][0], self.neck],
            bead: [bead[0], bead[1], bead[2], self.ends],
            off: if over { [0.0; 4] } else { p },
        }
    }
}

impl Root {
    fn upright(&self) -> bool {
        matches!(self.side, Side::Up | Side::Down)
    }
}

/// A spring by its stiffness and brake: `s` is place and speed.
fn pull(s: &mut [f32; 2], to: f32, stiff: f32, brake: f32, h: f32) {
    s[1] += (stiff * (to - s[0]) - brake * s[1]) * h;
    s[0] += s[1] * h;
}
