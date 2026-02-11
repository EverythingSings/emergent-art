/// A 2D scalar field stored row-major with toroidal (wrapping) boundary conditions.
#[derive(Clone)]
pub struct Field {
    pub width: usize,
    pub height: usize,
    pub data: Vec<f64>,
}

impl Field {
    pub fn new(width: usize, height: usize, fill: f64) -> Self {
        Self {
            width,
            height,
            data: vec![fill; width * height],
        }
    }

    #[inline]
    pub fn idx(&self, x: usize, y: usize) -> usize {
        y * self.width + x
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize) -> f64 {
        self.data[self.idx(x, y)]
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, val: f64) {
        let i = self.idx(x, y);
        self.data[i] = val;
    }

    /// Wrap x coordinate toroidally.
    #[inline]
    pub fn wrap_x(&self, x: isize) -> usize {
        x.rem_euclid(self.width as isize) as usize
    }

    /// Wrap y coordinate toroidally.
    #[inline]
    pub fn wrap_y(&self, y: isize) -> usize {
        y.rem_euclid(self.height as isize) as usize
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn fill(&mut self, val: f64) {
        self.data.fill(val);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_indexing() {
        let mut f = Field::new(10, 10, 0.0);
        f.set(3, 5, 42.0);
        assert_eq!(f.get(3, 5), 42.0);
        assert_eq!(f.data[5 * 10 + 3], 42.0);
    }

    #[test]
    fn toroidal_wrap() {
        let f = Field::new(10, 10, 0.0);
        assert_eq!(f.wrap_x(-1), 9);
        assert_eq!(f.wrap_x(10), 0);
        assert_eq!(f.wrap_y(-1), 9);
        assert_eq!(f.wrap_y(10), 0);
    }

    #[test]
    fn field_fill() {
        let mut f = Field::new(4, 4, 1.0);
        assert_eq!(f.get(0, 0), 1.0);
        f.fill(5.0);
        assert_eq!(f.get(2, 3), 5.0);
    }
}
