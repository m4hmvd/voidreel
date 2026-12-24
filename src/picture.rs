//! How the picture is shown: colour adjustments, quarter turns, mirroring, zoom and pan.
//!
//! Rune's element filters don't reach a hosted video surface, so the colour adjustments are a
//! backdrop colour matrix on a layer laid over the picture; turning, mirroring, zooming and
//! panning are transforms on the video element itself.

use rune::ColorMatrix;

/// Colour adjustments, each at 1.0 (hue at 0) when untouched.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Adjust {
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    /// Degrees, −180 to 180.
    pub hue: f32,
}

impl Default for Adjust {
    fn default() -> Self {
        Self {
            brightness: 1.0,
            contrast: 1.0,
            saturation: 1.0,
            hue: 0.0,
        }
    }
}

/// Which colour adjustment a control changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Knob {
    Brightness,
    Contrast,
    Saturation,
    Hue,
}

impl Knob {
    pub(crate) const ALL: [Knob; 4] = [
        Knob::Brightness,
        Knob::Contrast,
        Knob::Saturation,
        Knob::Hue,
    ];

    /// How far one press of − or + moves it.
    fn step(self) -> f32 {
        match self {
            Knob::Hue => 15.0,
            _ => 0.05,
        }
    }

    fn range(self) -> (f32, f32) {
        match self {
            Knob::Brightness => (0.25, 2.0),
            Knob::Contrast => (0.25, 2.0),
            Knob::Saturation => (0.0, 3.0),
            Knob::Hue => (-180.0, 180.0),
        }
    }
}

impl Adjust {
    pub(crate) fn is_identity(&self) -> bool {
        *self == Self::default()
    }

    pub(crate) fn get(&self, knob: Knob) -> f32 {
        match knob {
            Knob::Brightness => self.brightness,
            Knob::Contrast => self.contrast,
            Knob::Saturation => self.saturation,
            Knob::Hue => self.hue,
        }
    }

    /// Moves `knob` by `steps` presses, staying in its range.
    pub(crate) fn nudge(&mut self, knob: Knob, steps: i32) {
        let (lo, hi) = knob.range();
        let value = self.get(knob) + steps as f32 * knob.step();
        // Rounds away the float drift of many small steps, so 1.0 comes back exactly.
        let value = ((value / knob.step()).round() * knob.step() * 100.0).round() / 100.0;
        let value = value.clamp(lo, hi);
        match knob {
            Knob::Brightness => self.brightness = value,
            Knob::Contrast => self.contrast = value,
            Knob::Saturation => self.saturation = value,
            Knob::Hue => self.hue = value,
        }
    }

    /// The value as people read it: a percentage, or degrees for hue.
    pub(crate) fn label(&self, knob: Knob) -> String {
        match knob {
            Knob::Hue => format!("{:+.0}°", self.hue),
            _ => format!("{:.0}%", self.get(knob) * 100.0),
        }
    }

    /// The colour matrix for the layer over the picture.
    pub(crate) fn matrix(&self) -> ColorMatrix {
        ColorMatrix::brightness(self.brightness)
            .then(ColorMatrix::contrast(self.contrast))
            .then(ColorMatrix::saturate(self.saturation))
            .then(ColorMatrix::hue_rotate_deg(self.hue))
    }
}

/// Turning, mirroring, zooming and panning.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct View {
    /// Quarter turns clockwise, 0 to 3.
    pub turns: u8,
    pub mirror: bool,
    /// 1.0 is the whole picture; up to `MAX_ZOOM`.
    pub zoom: f32,
    /// How far the zoomed picture is moved, as a share of the window (−0.5 to 0.5 each way at
    /// most, less when barely zoomed so the picture never leaves an edge uncovered).
    pub pan: (f32, f32),
}

pub(crate) const MAX_ZOOM: f32 = 4.0;
const ZOOM_STEP: f32 = 1.25;

impl Default for View {
    fn default() -> Self {
        Self {
            turns: 0,
            mirror: false,
            zoom: 1.0,
            pan: (0.0, 0.0),
        }
    }
}

impl View {
    pub(crate) fn is_identity(&self) -> bool {
        *self == Self::default()
    }

    /// Turns a quarter clockwise (`by` = 1) or anticlockwise (`by` = −1).
    pub(crate) fn turn(&mut self, by: i32) {
        self.turns = (i32::from(self.turns) + by).rem_euclid(4) as u8;
    }

    pub(crate) fn radians(&self) -> f32 {
        f32::from(self.turns) * std::f32::consts::FRAC_PI_2
    }

    /// Whether the picture lies on its side, so its frame swaps width and height.
    pub(crate) fn sideways(&self) -> bool {
        self.turns % 2 == 1
    }

    /// Zooms in (`steps` > 0) or out, keeping the pan inside the picture.
    pub(crate) fn zoom_by(&mut self, steps: i32) {
        self.zoom_times(ZOOM_STEP.powi(steps));
    }

    /// Zooms by a factor (a wheel's smooth zoom), keeping the pan inside the picture.
    pub(crate) fn zoom_times(&mut self, factor: f32) {
        let zoom = self.zoom * factor;
        // Snaps back to exactly 1 near it, so zooming out always reaches the whole picture.
        self.zoom = if (zoom - 1.0).abs() < 0.01 {
            1.0
        } else {
            zoom.clamp(1.0, MAX_ZOOM)
        };
        self.pan_by(0.0, 0.0);
    }

    /// Moves a zoomed picture by a share of the window.
    pub(crate) fn pan_by(&mut self, dx: f32, dy: f32) {
        self.pan_to(self.pan.0 + dx, self.pan.1 + dy);
    }

    /// Places a zoomed picture, as a share of the window from centred.
    pub(crate) fn pan_to(&mut self, x: f32, y: f32) {
        let room = (self.zoom - 1.0) / 2.0;
        self.pan = (x.clamp(-room, room), y.clamp(-room, room));
    }

    pub(crate) fn zoom_label(&self) -> String {
        format!("{:.0}%", self.zoom * 100.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untouched_adjustments_are_the_identity() {
        assert!(Adjust::default().is_identity());
        assert!(Adjust::default().matrix().is_identity());
    }

    #[test]
    fn nudging_stays_in_range_and_comes_back_exactly() {
        let mut a = Adjust::default();
        for _ in 0..7 {
            a.nudge(Knob::Contrast, 1);
        }
        for _ in 0..7 {
            a.nudge(Knob::Contrast, -1);
        }
        assert!(a.is_identity());
        a.nudge(Knob::Saturation, -100);
        assert_eq!(a.saturation, 0.0);
        a.nudge(Knob::Hue, 100);
        assert_eq!(a.hue, 180.0);
        assert_eq!(a.label(Knob::Hue), "+180°");
        assert_eq!(a.label(Knob::Saturation), "0%");
    }

    #[test]
    fn turning_wraps_both_ways() {
        let mut v = View::default();
        v.turn(-1);
        assert_eq!(v.turns, 3);
        assert!(v.sideways());
        v.turn(1);
        assert!(v.is_identity());
    }

    #[test]
    fn zoom_returns_to_whole_and_keeps_the_pan_inside() {
        let mut v = View::default();
        v.zoom_by(3);
        v.pan_by(5.0, -5.0);
        let room = (v.zoom - 1.0) / 2.0;
        assert_eq!(v.pan, (room, -room));
        v.zoom_by(-3);
        assert_eq!(v.zoom, 1.0);
        assert_eq!(v.pan, (0.0, 0.0));
        v.zoom_by(-2);
        assert_eq!(v.zoom, 1.0);
        v.zoom_by(100);
        assert_eq!(v.zoom, MAX_ZOOM);
    }
}
