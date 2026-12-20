//! DPI scaling primitives: logical vs physical coordinates and scale-change tracking.
//!
//! egui lays out in logical points and presents at `pixels_per_point = zoom_factor *
//! native_pixels_per_point`; the native part changes when a window moves to another monitor or the
//! compositor updates its scale. `Scale` names the factor, the point/size/rect pairs keep logical
//! and physical values apart, and `ScaleTracker` reports changes so widgets can re-rasterise without
//! polling. Coordinates are left-to-right logical coordinates only; the port is English/LTR and
//! has no RTL mirroring.

use serde::{Deserialize, Serialize};

/// Logical-to-physical pixel factor (1.0 at 96 DPI).
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct Scale(f32);

impl Scale {
    /// Builds a scale, falling back to `1.0` for zero, negative or non-finite factors.
    #[must_use]
    pub fn new(factor: f32) -> Self {
        if factor.is_finite() && factor > 0.0 {
            Self(factor)
        } else {
            Self(1.0)
        }
    }

    /// Builds a scale from a DPI value (96 DPI is 100 %).
    #[must_use]
    pub fn from_dpi(dpi: f32) -> Self {
        Self::new(dpi / 96.0)
    }

    /// Builds a scale from egui's `pixels_per_point`.
    #[must_use]
    pub fn from_pixels_per_point(pixels_per_point: f32) -> Self {
        Self::new(pixels_per_point)
    }

    /// The raw factor.
    #[must_use]
    pub const fn factor(self) -> f32 {
        self.0
    }

    /// The equivalent DPI value.
    #[must_use]
    pub fn dpi(self) -> f32 {
        self.0 * 96.0
    }

    /// Converts a logical length to physical pixels.
    #[must_use]
    pub fn logical_to_physical(self, logical: f32) -> f32 {
        logical * self.0
    }

    /// Converts physical pixels to a logical length.
    #[must_use]
    pub fn physical_to_logical(self, physical: f32) -> f32 {
        physical / self.0
    }

    /// Converts a logical point.
    #[must_use]
    pub fn logical_point_to_physical(self, point: LogicalPoint) -> PhysicalPoint {
        PhysicalPoint {
            x: self.logical_to_physical(point.x),
            y: self.logical_to_physical(point.y),
        }
    }

    /// Converts a physical point back to logical coordinates.
    #[must_use]
    pub fn physical_point_to_logical(self, point: PhysicalPoint) -> LogicalPoint {
        LogicalPoint {
            x: self.physical_to_logical(point.x),
            y: self.physical_to_logical(point.y),
        }
    }

    /// Converts a logical size.
    #[must_use]
    pub fn logical_size_to_physical(self, size: LogicalSize) -> PhysicalSize {
        PhysicalSize {
            width: self.logical_to_physical(size.width),
            height: self.logical_to_physical(size.height),
        }
    }

    /// Converts a physical size back to logical units.
    #[must_use]
    pub fn physical_size_to_logical(self, size: PhysicalSize) -> LogicalSize {
        LogicalSize {
            width: self.physical_to_logical(size.width),
            height: self.physical_to_logical(size.height),
        }
    }

    /// Converts a logical rectangle (origin + size) to physical pixels.
    #[must_use]
    pub fn logical_rect_to_physical(self, rect: LogicalRect) -> PhysicalRect {
        let origin = self.logical_point_to_physical(rect.origin);
        let size = self.logical_size_to_physical(rect.size);
        PhysicalRect { origin, size }
    }

    /// Converts a physical rectangle back to logical units.
    #[must_use]
    pub fn physical_rect_to_logical(self, rect: PhysicalRect) -> LogicalRect {
        LogicalRect {
            origin: self.physical_point_to_logical(rect.origin),
            size: self.physical_size_to_logical(rect.size),
        }
    }
}

impl Default for Scale {
    fn default() -> Self {
        Self(1.0)
    }
}

/// A point in logical coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct LogicalPoint {
    /// Horizontal position.
    pub x: f32,
    /// Vertical position.
    pub y: f32,
}

/// A point in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct PhysicalPoint {
    /// Horizontal pixel position.
    pub x: f32,
    /// Vertical pixel position.
    pub y: f32,
}

/// A size in logical units.
#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct LogicalSize {
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

/// A size in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct PhysicalSize {
    /// Width in pixels.
    pub width: f32,
    /// Height in pixels.
    pub height: f32,
}

/// A rectangle in logical coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct LogicalRect {
    /// Top-left corner.
    pub origin: LogicalPoint,
    /// Extent.
    pub size: LogicalSize,
}

/// A rectangle in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct PhysicalRect {
    /// Top-left corner in pixels.
    pub origin: PhysicalPoint,
    /// Extent in pixels.
    pub size: PhysicalSize,
}

/// A change of display scale.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScaleChange {
    /// Scale before the change.
    pub previous: Scale,
    /// Scale after the change.
    pub current: Scale,
    /// Current DPI equivalent.
    pub dpi: f32,
}

impl ScaleChange {
    /// Relative change factor (`current / previous`).
    #[must_use]
    pub fn ratio(self) -> f32 {
        self.current.factor() / self.previous.factor()
    }
}

/// Tracks the last observed scale and reports changes.
///
/// Call [`ScaleTracker::observe`] once per frame with `ctx.pixels_per_point()` (or with the
/// compositor's scale when it arrives over a native event) and relayout when it returns
/// [`Some`]. Observing the same value repeatedly returns `None`; invalid values are ignored.
#[derive(Clone, Debug, PartialEq)]
pub struct ScaleTracker {
    current: Scale,
    last_observed_ppp: f32,
}

impl ScaleTracker {
    /// Starts tracking at the given `pixels_per_point`.
    #[must_use]
    pub fn new(initial_pixels_per_point: f32) -> Self {
        let current = Scale::from_pixels_per_point(initial_pixels_per_point);
        Self {
            current,
            last_observed_ppp: current.factor(),
        }
    }

    /// The currently applied scale.
    #[must_use]
    pub const fn current(&self) -> Scale {
        self.current
    }

    /// Observes a new `pixels_per_point`, returning a change when it differs from the last one.
    pub fn observe(&mut self, pixels_per_point: f32) -> Option<ScaleChange> {
        if !pixels_per_point.is_finite() || pixels_per_point <= 0.0 {
            return None;
        }
        if pixels_per_point == self.last_observed_ppp {
            return None;
        }
        let previous = self.current;
        let current = Scale::from_pixels_per_point(pixels_per_point);
        self.last_observed_ppp = pixels_per_point;
        self.current = current;
        if current == previous {
            return None;
        }
        Some(ScaleChange {
            previous,
            current,
            dpi: current.dpi(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_factors_fall_back_to_one() {
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(Scale::new(bad), Scale::default());
        }
        assert_eq!(Scale::from_dpi(96.0), Scale::new(1.0));
        assert_eq!(Scale::from_dpi(192.0), Scale::new(2.0));
        assert_eq!(Scale::from_dpi(144.0).factor(), 1.5);
        assert_eq!(Scale::new(2.0).dpi(), 192.0);
    }

    #[test]
    fn logical_and_physical_convert_both_ways() {
        let scale = Scale::new(2.0);
        assert_eq!(scale.logical_to_physical(10.0), 20.0);
        assert_eq!(scale.physical_to_logical(20.0), 10.0);

        let point = LogicalPoint { x: 5.0, y: 7.5 };
        let physical = scale.logical_point_to_physical(point);
        assert_eq!(physical, PhysicalPoint { x: 10.0, y: 15.0 });
        assert_eq!(scale.physical_point_to_logical(physical), point);

        let size = LogicalSize {
            width: 40.0,
            height: 24.0,
        };
        let physical_size = scale.logical_size_to_physical(size);
        assert_eq!(
            physical_size,
            PhysicalSize {
                width: 80.0,
                height: 48.0
            }
        );
        assert_eq!(scale.physical_size_to_logical(physical_size), size);

        let rect = LogicalRect {
            origin: LogicalPoint { x: 4.0, y: 8.0 },
            size,
        };
        let physical_rect = scale.logical_rect_to_physical(rect);
        assert_eq!(physical_rect.origin, PhysicalPoint { x: 8.0, y: 16.0 });
        assert_eq!(physical_rect.size, physical_size);
        assert_eq!(scale.physical_rect_to_logical(physical_rect), rect);
    }

    #[test]
    fn tracker_reports_only_real_changes() {
        let mut tracker = ScaleTracker::new(1.0);
        assert_eq!(tracker.current(), Scale::new(1.0));
        assert_eq!(tracker.observe(1.0), None);
        assert_eq!(tracker.observe(f32::NAN), None);
        assert_eq!(tracker.observe(0.0), None);

        let change = tracker.observe(2.0).expect("scale change");
        assert_eq!(change.previous, Scale::new(1.0));
        assert_eq!(change.current, Scale::new(2.0));
        assert_eq!(change.dpi, 192.0);
        assert_eq!(change.ratio(), 2.0);
        assert_eq!(tracker.current(), Scale::new(2.0));
        assert_eq!(tracker.observe(2.0), None);

        let change = tracker.observe(1.5).expect("scale change");
        assert_eq!(change.previous, Scale::new(2.0));
        assert_eq!(change.current, Scale::new(1.5));
        assert_eq!(change.current.dpi(), 144.0);
    }
}
