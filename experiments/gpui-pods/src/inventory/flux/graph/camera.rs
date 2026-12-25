use super::{CARD_H, CARD_W, Card, Diagram};

const MIN_SCALE: f32 = 0.28;
const MAX_SCALE: f32 = 1.6;

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            x: 0.,
            y: 0.,
            scale: 1.,
        }
    }
}
impl Camera {
    pub fn fit(d: &Diagram, w: f32, h: f32) -> Self {
        let scale = ((w - 52.) / d.width.max(1.))
            .min((h - 56.) / d.height.max(1.))
            .clamp(MIN_SCALE, 1.);
        Self {
            x: ((w - scale * d.width) * 0.5).max(22.),
            y: ((h - scale * d.height) * 0.5).max(20.),
            scale,
        }
    }
    pub fn center(&mut self, card: &Card, w: f32, h: f32) {
        self.scale = self.scale.max(0.9);
        self.x = 0.5 * w - (card.x() + 0.5 * CARD_W) * self.scale;
        self.y = 0.5 * h - (card.y() + 0.5 * CARD_H) * self.scale;
    }
    pub fn world(&self, x: f32, y: f32) -> (f32, f32) {
        ((x - self.x) / self.scale, (y - self.y) / self.scale)
    }
    pub fn screen(&self, x: f32, y: f32) -> (f32, f32) {
        (x * self.scale + self.x, y * self.scale + self.y)
    }
    pub fn zoom(&mut self, factor: f32, x: f32, y: f32) {
        let (a, b) = self.world(x, y);
        self.scale = (self.scale * factor).clamp(MIN_SCALE, MAX_SCALE);
        self.x = x - a * self.scale;
        self.y = y - b * self.scale;
    }
    pub fn constrain(&mut self, d: &Diagram, w: f32, h: f32) {
        let margin = 42f32.min(w * 0.25).min(h * 0.25);
        self.x = self.x.clamp(margin - d.width * self.scale, w - margin);
        self.y = self.y.clamp(margin - d.height * self.scale, h - margin);
    }
}
