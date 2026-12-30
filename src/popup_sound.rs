// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use crate::preferences::DEFAULT_POPUP_SOUND;

pub struct Builtin {
    pub value: &'static str,
    pub label: &'static str,
    pub audio: &'static [u8],
}

pub const BUILTINS: [Builtin; 4] = [
    Builtin {
        value: "builtin:ceramic",
        label: "ui.sound_ceramic",
        audio: include_bytes!("../assets/popup-sounds/ceramic.wav"),
    },
    Builtin {
        value: "builtin:clear-ping",
        label: "ui.sound_ping",
        audio: include_bytes!("../assets/popup-sounds/clear-ping.wav"),
    },
    Builtin {
        value: "builtin:snap",
        label: "ui.sound_snap",
        audio: include_bytes!("../assets/popup-sounds/snap.wav"),
    },
    Builtin {
        value: "builtin:glass",
        label: "ui.sound_glass",
        audio: include_bytes!("../assets/popup-sounds/glass.wav"),
    },
];

pub fn builtin(value: &str) -> Option<&'static Builtin> {
    BUILTINS.iter().find(|sound| sound.value == value)
}

pub(crate) fn uses_packaged_audio(value: &str) -> bool {
    value.eq_ignore_ascii_case(DEFAULT_POPUP_SOUND) || builtin(value).is_some()
}
