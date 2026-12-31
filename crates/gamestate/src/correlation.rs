//! How alike two pictures are.

/// What the correlation of two pictures `a` and `b` is made of, summed over their pixels.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Sums {
    pub n: f32,
    pub a: f32,
    pub b: f32,
    pub aa: f32,
    pub bb: f32,
    pub ab: f32,
}

impl Sums {
    /// Their normalized correlation: 1 for the same picture whatever its brightness and
    /// contrast (a list dimmed behind a panel), 0 for unrelated ones or a flat one.
    pub fn correlation(&self) -> f32 {
        if self.n <= 0.0 {
            return 0.0;
        }
        let va = self.aa - self.a * self.a / self.n;
        let vb = self.bb - self.b * self.b / self.n;
        if va <= self.n * 1e-4 || vb <= self.n * 1e-4 {
            return 0.0;
        }
        (self.ab - self.a * self.b / self.n) / (va * vb).sqrt()
    }
}
