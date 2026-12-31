// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::{Palette, rgb};
use altrun_probe::preferences::Preferences;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LauncherPreset {
    Theme,
    Garnet,
    Clay,
    Lemon,
    Lagoon,
    Mist,
    Sand,
    Moss,
    Dusk,
    Graphite,
}

pub(crate) const LAUNCHER_PRESETS: [LauncherPreset; 10] = [
    LauncherPreset::Theme,
    LauncherPreset::Garnet,
    LauncherPreset::Clay,
    LauncherPreset::Lemon,
    LauncherPreset::Moss,
    LauncherPreset::Lagoon,
    LauncherPreset::Mist,
    LauncherPreset::Dusk,
    LauncherPreset::Sand,
    LauncherPreset::Graphite,
];

impl LauncherPreset {
    pub(crate) fn read(prefs: &Preferences) -> Self {
        let selected = prefs.get("LauncherPalette");
        LAUNCHER_PRESETS
            .into_iter()
            .find(|preset| preset.value() == selected)
            .unwrap_or(Self::Theme)
    }

    pub(crate) fn value(self) -> &'static str {
        match self {
            Self::Theme => "theme",
            Self::Garnet => "garnet",
            Self::Clay => "clay",
            Self::Lemon => "lemon",
            Self::Lagoon => "lagoon",
            Self::Mist => "mist",
            Self::Sand => "sand",
            Self::Moss => "moss",
            Self::Dusk => "dusk",
            Self::Graphite => "graphite",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Theme => "ui.palette_theme",
            Self::Garnet => "ui.palette_garnet",
            Self::Clay => "ui.palette_clay",
            Self::Lemon => "ui.palette_lemon",
            Self::Lagoon => "ui.palette_lagoon",
            Self::Mist => "ui.palette_mist",
            Self::Sand => "ui.palette_sand",
            Self::Moss => "ui.palette_moss",
            Self::Dusk => "ui.palette_dusk",
            Self::Graphite => "ui.palette_graphite",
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
            (Self::Garnet, false) => Colours {
                surface: 0xffeeef,
                paper: 0xfff8f9,
                text: 0x3d2124,
                muted: 0x6b494d,
                selected: 0xfed3d7,
                accent: 0xa42444,
                border: 0xa06b71,
                divider: 0xe4b9bd,
            },
            (Self::Garnet, true) => Colours {
                surface: 0x291719,
                paper: 0x321f21,
                text: 0xfeebed,
                muted: 0xd7aeb2,
                selected: 0x632b34,
                accent: 0xfeabb4,
                border: 0xad757b,
                divider: 0x845359,
            },
            (Self::Clay, false) => Colours {
                surface: 0xffefe7,
                paper: 0xfff9f6,
                text: 0x3b2317,
                muted: 0x694c3d,
                selected: 0xfed6c2,
                accent: 0x93420a,
                border: 0x9e6f58,
                divider: 0xe1bdab,
            },
            (Self::Clay, true) => Colours {
                surface: 0x281911,
                paper: 0x312118,
                text: 0xffece3,
                muted: 0xd5b2a0,
                selected: 0x632f10,
                accent: 0xffb088,
                border: 0xab7a61,
                divider: 0x825842,
            },
            (Self::Lemon, false) => Colours {
                surface: 0xf7f4dd,
                paper: 0xfcfaf1,
                text: 0x2f2b10,
                muted: 0x595436,
                selected: 0xece19e,
                accent: 0x6a5e04,
                border: 0x857d4c,
                divider: 0xcdc7a3,
            },
            (Self::Lemon, true) => Colours {
                surface: 0x201d0b,
                paper: 0x292614,
                text: 0xf4f1df,
                muted: 0xc1bc99,
                selected: 0x494002,
                accent: 0xdac751,
                border: 0x918855,
                divider: 0x6c6436,
            },
            (Self::Lagoon, false) => Colours {
                surface: 0xe4f7f6,
                paper: 0xf1fdfc,
                text: 0x093130,
                muted: 0x335c5b,
                selected: 0xadeeeb,
                accent: 0x086b69,
                border: 0x458987,
                divider: 0xa1d0ce,
            },
            (Self::Lagoon, true) => Colours {
                surface: 0x0b2120,
                paper: 0x122a29,
                text: 0xdff6f5,
                muted: 0x97c5c3,
                selected: 0x014a49,
                accent: 0x43dfdc,
                border: 0x4e9492,
                divider: 0x2e6f6e,
            },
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
            (Self::Moss, false) => Colours {
                surface: 0xeff5ef,
                paper: 0xf8fbf7,
                text: 0x23392c,
                muted: 0x486151,
                selected: 0xdbeade,
                accent: 0x28623e,
                border: 0x718d76,
                divider: 0xb8cebb,
            },
            (Self::Moss, true) => Colours {
                surface: 0x19231d,
                paper: 0x1d2a22,
                text: 0xe9f3eb,
                muted: 0xb8cbbd,
                selected: 0x304a38,
                accent: 0xa2d6b1,
                border: 0x698877,
                divider: 0x50725c,
            },
            (Self::Dusk, false) => Colours {
                surface: 0xf5f2f9,
                paper: 0xfcf9fe,
                text: 0x362a47,
                muted: 0x60536f,
                selected: 0xe8ddf3,
                accent: 0x67448e,
                border: 0x8b78a1,
                divider: 0xcdbbdf,
            },
            (Self::Dusk, true) => Colours {
                surface: 0x221e2b,
                paper: 0x292333,
                text: 0xf3edf8,
                muted: 0xcdbfd8,
                selected: 0x443653,
                accent: 0xd7b9f1,
                border: 0x847196,
                divider: 0x69547e,
            },
            (Self::Graphite, false) => Colours {
                surface: 0xf0f1f2,
                paper: 0xfafafa,
                text: 0x282b2f,
                muted: 0x55595e,
                selected: 0xe0e2e4,
                accent: 0x464d55,
                border: 0x7c8085,
                divider: 0xc5c8cb,
            },
            (Self::Graphite, true) => Colours {
                surface: 0x1d1f21,
                paper: 0x242629,
                text: 0xf0f1f3,
                muted: 0xc3c6cb,
                selected: 0x383c41,
                accent: 0xcad0da,
                border: 0x777e85,
                divider: 0x585f67,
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

    fn contrast(a: u32, b: u32) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn launcher_presets_keep_text_focus_and_edge_contrast_in_both_themes() {
        for preset in LAUNCHER_PRESETS
            .into_iter()
            .filter(|preset| *preset != LauncherPreset::Theme)
        {
            for dark in [false, true] {
                let colours = preset.colours(dark).unwrap();
                for fill in [colours.surface, colours.paper, colours.selected] {
                    for ink in [colours.text, colours.muted, colours.accent] {
                        assert!(contrast(fill, ink) >= 4.5, "{} {dark}", preset.value());
                    }
                }
                for fill in [colours.surface, colours.paper] {
                    assert!(
                        contrast(fill, colours.border) >= 3.0,
                        "{} {dark}",
                        preset.value()
                    );
                }
            }
        }
    }
}
