// Copyright (c) 2026 GPT-6
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use altrun_probe::installed_profile::InstalledProfile;

pub(crate) fn configure_integrations(options: u8) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(crate::localization::io_reason)?;
    let profile = InstalledProfile::for_executable(&exe).ok_or("Expected an installed copy")?;
    let integration = altrun_probe::integration::Integration::for_data(&profile.data)?;
    integration.apply(options & 1 != 0, options & 2 != 0)
}
