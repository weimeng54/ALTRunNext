// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::{Palette, rgb};
use altrun_probe::preferences::Preferences;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LauncherPreset {
    Theme,
    Mist,
    Sand,
}

pub(crate) const LAUNCHER_PRESETS: [LauncherPreset; 3] = [
    LauncherPreset::Theme,
    LauncherPreset::Mist,
    LauncherPreset::Sand,
];

impl LauncherPreset {
    pub(crate) fn read(prefs: &Preferences) -> Self {
        match prefs.get("LauncherPalette").as_str() {
            "mist" => Self::Mist,
            "sand" => Self::Sand,
            _ => Self::Theme,
        }
    }

    pub(crate) fn value(self) -> &'static str {
        match self {
            Self::Theme => "theme",
            Self::Mist => "mist",
            Self::Sand => "sand",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Theme => "ui.palette_theme",
            Self::Mist => "ui.palette_mist",
            Self::Sand => "ui.palette_sand",
        }
    }

    pub(crate) fn swatches(self, dark: bool) -> [u32; 3] {
        self.colours(dark).map_or_else(
            || [super::paper(), super::text(), super::selection()],
            |colours| [colours.surface, colours.text, colours.selected].map(colour_ref),
        )
    }

    fn colours(self, dark: bool) -> Option<Colours> {
        Some(match (self, dark) {
            (Self::Theme, _) => return None,
            (Self::Mist, false) => Colours {
                surface: 0xf0f5fa,
                paper: 0xf7fafd,
                text: 0x1c3043,
                muted: 0x536576,
                selected: 0xd8e8f7,
                accent: 0x256098,
                border: 0x7089a2,
                divider: 0xb9ccdd,
            },
            (Self::Mist, true) => Colours {
                surface: 0x18212b,
                paper: 0x1b2632,
                text: 0xe9f1fa,
                muted: 0xb6c5d5,
                selected: 0x2b4158,
                accent: 0x8fc5fb,
                border: 0x64809b,
                divider: 0x526b84,
            },
            (Self::Sand, false) => Colours {
                surface: 0xfbf6ed,
                paper: 0xfffbf4,
                text: 0x382e25,
                muted: 0x6a5a4b,
                selected: 0xecdfc8,
                accent: 0x895523,
                border: 0x99816a,
                divider: 0xd8c5ac,
            },
            (Self::Sand, true) => Colours {
                surface: 0x221e1a,
                paper: 0x2a231e,
                text: 0xf6ece0,
                muted: 0xd0c1af,
                selected: 0x48382b,
                accent: 0xecc18c,
                border: 0x92775f,
                divider: 0x735b46,
            },
        })
    }
}

struct Colours {
    surface: u32,
    paper: u32,
    text: u32,
    muted: u32,
    selected: u32,
    accent: u32,
    border: u32,
    divider: u32,
}

fn colour_ref(hex: u32) -> u32 {
    rgb(hex >> 16, (hex >> 8) & 255, hex & 255)
}

pub(super) fn apply(preset: LauncherPreset, dark: bool, palette: &mut Palette) {
    if let Some(colours) = preset.colours(dark) {
        *palette = Palette {
            surface: colour_ref(colours.surface),
            paper: colour_ref(colours.paper),
            text: colour_ref(colours.text),
            muted: colour_ref(colours.muted),
            selection: colour_ref(colours.selected),
            highlight_text: None,
            accent: colour_ref(colours.accent),
            border: colour_ref(colours.border),
            divider: Some(colour_ref(colours.divider)),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(colour: u32) -> f64 {
        let linear = |shift| {
            let value = f64::from((colour >> shift) & 255_u32) / 255.;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(16) + 0.7152 * linear(8) + 0.0722 * linear(0)
    }

    #[test]
    fn launcher_presets_keep_label_contrast_in_both_themes() {
        for preset in [LauncherPreset::Mist, LauncherPreset::Sand] {
            for dark in [false, true] {
                let colours = preset.colours(dark).unwrap();
                for fill in [colours.surface, colours.paper, colours.selected] {
                    for ink in [colours.text, colours.muted, colours.accent] {
                        let (a, b) = (luminance(fill), luminance(ink));
                        assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5);
                    }
                }
            }
        }
    }
}
