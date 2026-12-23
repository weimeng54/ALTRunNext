// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WallpaperFraming {
    pub x: i32,
    pub y: i32,
    pub zoom: i32,
}

impl WallpaperFraming {
    /// Position of the image center, in hundredths of a percent of the panel.
    pub const UNIT: i32 = 10_000;
    pub const MIN_ZOOM: i32 = 10;
    pub const MAX_ZOOM: i32 = 300;

    pub fn parse(value: &str) -> Option<Self> {
        let mut parts = value.split(',');
        let x = parts.next()?.parse().ok()?;
        let y = parts.next()?.parse().ok()?;
        let zoom = parts.next()?.parse().ok()?;
        let frame = Self { x, y, zoom };
        (parts.next().is_none() && frame == frame.clamped()).then_some(frame)
    }

    pub fn clamped(self) -> Self {
        Self {
            x: self.x.clamp(-2 * Self::UNIT, 3 * Self::UNIT),
            y: self.y.clamp(-2 * Self::UNIT, 3 * Self::UNIT),
            zoom: self.zoom.clamp(Self::MIN_ZOOM, Self::MAX_ZOOM),
        }
    }
}

impl std::fmt::Display for WallpaperFraming {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{},{},{}", self.x, self.y, self.zoom)
    }
}
