//! PRNG propio (xorshift64*) con semilla fija, para pruebas reproducibles sin `rand` (PLAN-IA, M2).
pub struct Prng(u64);

impl Prng {
    pub fn nuevo(semilla: u64) -> Self {
        // una semilla en 0 dejaría el generador clavado en 0
        Self(semilla ^ 0x9e37_79b9_7f4a_7c15)
    }

    pub fn u64(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    pub fn u32(&mut self) -> u32 {
        (self.u64() >> 32) as u32
    }

    /// Uniforme en [0, 1).
    pub fn unidad(&mut self) -> f64 {
        (self.u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Uniforme en [a, b).
    pub fn entre(&mut self, a: f32, b: f32) -> f32 {
        (f64::from(a) + (f64::from(b) - f64::from(a)) * self.unidad()) as f32
    }

    pub fn vector(&mut self, n: usize, a: f32, b: f32) -> Vec<f32> {
        (0..n).map(|_| self.entre(a, b)).collect()
    }
}
