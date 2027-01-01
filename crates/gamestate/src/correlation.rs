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

/// The length of a picture's pixels, less their mean, that is all one shade but for noise.
pub(crate) const FLAT: f32 = 1.0;

/// A picture to lay against others of its size: its pixels less their mean and scaled to length 1,
/// so that two pictures' product is their correlation.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Picture(Vec<f32>);

impl Picture {
    /// `None` when it's all one shade.
    pub fn new(pixels: impl IntoIterator<Item = f32>) -> Option<Self> {
        let mut v: Vec<f32> = pixels.into_iter().collect();
        let mean = v.iter().sum::<f32>() / v.len().max(1) as f32;
        v.iter_mut().for_each(|x| *x -= mean);
        let length = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        (length > FLAT).then(|| Self(v.into_iter().map(|x| x / length).collect()))
    }

    pub fn pixels(&self) -> &[f32] {
        &self.0
    }

    /// How alike two pictures are: 1 for the same one, whatever its brightness and contrast.
    pub fn likeness(&self, other: &Self) -> f32 {
        self.0.iter().zip(&other.0).map(|(a, b)| a * b).sum()
    }
}
