// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::*;

pub(super) fn extra_color(key: &str) -> bool {
    matches!(
        key,
        "TitleColor" | "KeywordColor" | "ListColor" | "SelectionColor"
    )
}

pub(super) fn background_image() -> bool {
    unsafe { SendMessageW(field("ShowSkin").value, BM_GETCHECK, 0, 0) != 0 }
}

pub(super) fn preset(index: usize) -> String {
    if index == 0 {
        return SPECS[spec_index("TitleColor")].default.into();
    }
    let (_, light, dark) = PRESETS[index - 1];
    let _preview = EDITOR.with(|state| state.borrow().as_ref().unwrap().preview.palette.enter());
    if theme::is_dark() { dark } else { light }.into()
}

pub(super) fn swatch_colour(key: &str, value: &str) -> u32 {
    let (preview, custom_text) = EDITOR.with(|cell| {
        let state = cell.borrow();
        let s = state.as_ref().unwrap();
        (s.preview.palette, s.draft.flag("UseCustomTextColor"))
    });
    let _preview = preview.enter();
    if key == "TextColor" {
        return if custom_text && !theme::high_contrast() {
            altrun_probe::preferences::parse_colour(value).unwrap_or_else(|_| theme::text())
        } else {
            theme::text()
        };
    }
    if value == SPECS[spec_index(key)].default {
        match key {
            "TitleColor" => theme::surface(),
            "SelectionColor" => theme::selection(),
            "KeywordColor" | "ListColor" => theme::paper(),
            "ResultDividerColor" => theme::divider(),
            _ => altrun_probe::preferences::parse_colour(value).unwrap_or_else(|_| theme::text()),
        }
    } else {
        altrun_probe::preferences::parse_colour(value).unwrap_or_else(|_| theme::text())
    }
}

pub(super) fn set_colour(key: &str, value: &str) {
    let colour = field(key);
    unsafe {
        SetWindowTextW(colour.value, wide(value).as_ptr());
        InvalidateRect(colour.pick, std::ptr::null(), 0);
        if key == "TextColor" {
            SendMessageW(field("UseCustomTextColor").value, BM_SETCHECK, 1, 0);
        }
        if key == "TitleColor" {
            let window = GetParent(colour.value);
            for id in SOLID_DEFAULT..=SOLID_PICK {
                InvalidateRect(GetDlgItem(window, id as i32), std::ptr::null(), 0);
            }
        }
    }
    if key == "TextColor" {
        form::commit_fields(&[key, "UseCustomTextColor"]);
    } else {
        form::commit_fields(&[key]);
    }
}

pub(super) fn choose_colour(hwnd: HWND, key: &str) {
    let current = text(field(key).value);
    let rgb = swatch_colour(key, &current);
    let initial = format!(
        "#{:02X}{:02X}{:02X}",
        rgb & 255,
        (rgb >> 8) & 255,
        (rgb >> 16) & 255
    );
    if let Some(chosen) = pickers::choose(hwnd, key, &initial) {
        set_colour(key, &chosen);
    }
}

pub(super) fn update_background_mode() {
    let (window, page, dpi, children) = EDITOR.with(|c| {
        let state = c.borrow();
        let s = state.as_ref().unwrap();
        (s.hwnd, s.page, s.dpi, s.appearance_children.clone())
    });
    if page != 3 {
        return;
    }
    framing::sync(window);
    let image = background_image();
    update_visibility(children.into_iter().filter_map(|child| {
        let id = unsafe { GetDlgCtrlID(child) } as usize;
        (image_control(id) || solid_control(id))
            .then(|| (child, shows_in_background_mode(id, image)))
    }));
    repaint_section(window, layout::IMAGE_BACKGROUND, dpi);
    repaint_section(window, framing::HINT, dpi);
}

// Apply sibling visibility together so switching pages requires one layout pass.
pub(super) fn update_visibility(items: impl IntoIterator<Item = (HWND, bool)>) {
    let mut changes = Vec::new();
    for (child, show) in items {
        if child.is_null()
            || (unsafe { GetWindowLongW(child, GWL_STYLE) } as u32 & WS_VISIBLE != 0) == show
        {
            continue;
        }
        let flags = SWP_NOMOVE
            | SWP_NOSIZE
            | SWP_NOACTIVATE
            | SWP_NOZORDER
            | SWP_NOREDRAW
            | if show { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
        changes.push((child, flags));
    }
    if changes.is_empty() {
        return;
    }
    unsafe {
        let mut batch = BeginDeferWindowPos(changes.len() as i32);
        for &(child, flags) in &changes {
            if batch.is_null() {
                break;
            }
            batch = DeferWindowPos(batch, child, null_mut(), 0, 0, 0, 0, flags);
        }
        if batch.is_null() || EndDeferWindowPos(batch) == 0 {
            for (child, flags) in changes {
                SetWindowPos(child, null_mut(), 0, 0, 0, 0, flags);
            }
        }
    }
}

fn repaint_section(window: HWND, bounds: BoxRect, dpi: i32) {
    unsafe {
        RedrawWindow(
            window,
            &bounds.pixels(dpi),
            null_mut(),
            RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_NOERASE,
        );
    }
}

pub(super) fn toggle_extra_colors(window: HWND) {
    let (expanded, dpi) = EDITOR.with(|c| {
        let mut state = c.borrow_mut();
        let s = state.as_mut().unwrap();
        s.more_colors = !s.more_colors;
        (s.more_colors, s.dpi)
    });
    update_visibility(
        SPECS
            .iter()
            .zip(fields())
            .filter(|(spec, _)| extra_color(spec.key))
            .flat_map(|(_, field)| [(field.label, expanded), (field.pick, expanded)]),
    );
    repaint_section(window, layout::EXTRA_COLORS, dpi);
    unsafe {
        InvalidateRect(GetDlgItem(window, MORE_COLORS as i32), std::ptr::null(), 0);
    }
}

pub(super) fn align_preview() {
    if framing::active() {
        let query = EDITOR.with(|c| {
            let mut state = c.borrow_mut();
            let s = state.as_mut().unwrap();
            s.preview_position = None;
            s.preview_controls[2]
        });
        update_visibility([(query, false)]);
        return;
    }
    let (query, dpi, footer) = EDITOR.with(|c| {
        let state = c.borrow();
        let s = state.as_ref().unwrap();
        (
            s.preview_controls[2],
            s.dpi,
            s.height - scaled(layout::FOOTER, s.dpi),
        )
    });
    let input = EDITOR.with(|c| {
        let state = c.borrow();
        state.as_ref().unwrap().preview.input_box()
    });
    let px = |value| scaled(value, dpi);
    let x = px(layout::PREVIEW.x + input.x);
    let y = px(layout::PREVIEW.y + input.y);
    let height = px(input.h);
    let width = px(input.w);
    let top = (px(150) - y).max(0);
    let bottom = height.min(footer - y);
    let position = (x, y, width, height, top, bottom);
    if !EDITOR.with(|c| {
        let mut state = c.borrow_mut();
        let s = state.as_mut().unwrap();
        s.preview_position.replace(position) != Some(position)
    }) {
        return;
    }
    unsafe {
        let visible = top < bottom;
        if visible {
            SetWindowPos(query, HWND_TOP, x, y, width, height, SWP_NOACTIVATE);
            let clip = if top != 0 || bottom != height {
                CreateRectRgn(0, top, width, bottom)
            } else {
                null_mut()
            };
            if SetWindowRgn(query, clip, 0) == 0 && !clip.is_null() {
                DeleteObject(clip);
            }
        }
        ShowWindow(query, if visible { SW_SHOWNA } else { SW_HIDE });
        if visible {
            RedrawWindow(
                query,
                std::ptr::null(),
                null_mut(),
                RDW_INVALIDATE | RDW_FRAME,
            );
        }
    }
}

pub(super) fn update_preview() {
    refresh_preview(false);
}

pub(super) fn refresh_preview(force: bool) {
    let (page, controls, dpi) = EDITOR.with(|c| {
        let editor = c.borrow();
        let editor = editor.as_ref().unwrap();
        (editor.page, editor.preview_controls, editor.dpi)
    });
    if !force && !matches!(page, 3 | 4) {
        return;
    }
    let prefs = form::draft();
    if !force
        && EDITOR.with(|c| {
            let state = c.borrow();
            let s = state.as_ref().unwrap();
            s.preview.prefs == prefs && !s.preview_font.is_null()
        })
    {
        return;
    }
    let input_changed = EDITOR.with(|c| {
        let mut editor = c.borrow_mut();
        let editor = editor.as_mut().unwrap();
        let previous = editor.preview.input_colours;
        let had_wallpaper = editor.preview.has_wallpaper();
        editor
            .preview
            .update(prefs.clone(), &editor.data, editor.hwnd);
        if editor.preview_paper.is_null() || previous.1 != editor.preview.input_colours.1 {
            unsafe {
                if !editor.preview_paper.is_null() {
                    DeleteObject(editor.preview_paper);
                }
                editor.preview_paper = CreateSolidBrush(editor.preview.input_colours.1);
            }
        }
        previous != editor.preview.input_colours || had_wallpaper || editor.preview.has_wallpaper()
    });
    if matches!(page, 3 | 4) {
        align_preview();
    }
    framing::sync(unsafe { GetParent(controls[1]) });
    unsafe {
        let key = prefs.get("KeywordFont");
        let font_dpi = EDITOR.with(|c| c.borrow().as_ref().unwrap().preview.font_dpi(dpi));
        let signature = format!("{font_dpi}:{key}");
        let changed = EDITOR.with(|c| c.borrow().as_ref().unwrap().preview_font_key != signature);
        if changed && let Ok(font) = altrun_probe::preferences::Font::parse(&key) {
            let font = make_font(font.size_dip(), font.weight, &font.name, font_dpi);
            if !font.is_null() {
                SendMessageW(controls[2], WM_SETFONT, font as usize, 1);
                let old = EDITOR.with(|c| {
                    let mut state = c.borrow_mut();
                    let s = state.as_mut().unwrap();
                    s.preview_font_key = signature;
                    std::mem::replace(&mut s.preview_font, font)
                });
                if !old.is_null() {
                    DeleteObject(old);
                }
            }
        }
        InvalidateRect(controls[1], std::ptr::null(), 0);
        if page == 3 {
            let thumb = GetDlgItem(GetParent(controls[1]), IMAGE_THUMB as i32);
            InvalidateRect(thumb, std::ptr::null(), 0);
        }
        if input_changed && !framing::active() {
            RedrawWindow(
                controls[2],
                std::ptr::null(),
                null_mut(),
                RDW_INVALIDATE | RDW_FRAME,
            );
        }
    }
}

pub(super) fn strength_label(field: Field, strength: i32) {
    unsafe {
        let value = GetDlgItem(GetParent(field.value), STRENGTH_VALUE as i32);
        let formatted = strength.to_string();
        if text(value) != formatted {
            SetWindowTextW(value, wide(&formatted).as_ptr());
        }
    }
}

pub(super) fn refresh_font_family(prefs: &Preferences) {
    let hwnd = EDITOR.with(|c| c.borrow().as_ref().unwrap().hwnd);
    for (button, key) in [(FONT_FAMILY, "TitleFont"), (MENU_FONT_FAMILY, "MenuFont")] {
        if let Ok(font) = altrun_probe::preferences::Font::parse(&prefs.get(key)) {
            unsafe { SetWindowTextW(GetDlgItem(hwnd, button as i32), wide(&font.name).as_ptr()) };
        }
    }
}

pub(super) fn choose_font_family(hwnd: HWND, button: usize) {
    let keys: &[&str] = if button == MENU_FONT_FAMILY {
        &["MenuFont"]
    } else {
        &["TitleFont", "KeywordFont", "ListFont"]
    };
    let draft = EDITOR.with(|c| c.borrow().as_ref().unwrap().draft.clone());
    if let Some(choice) = pickers::choose(hwnd, keys[0], &draft.get(keys[0]))
        && let Ok(font) = altrun_probe::preferences::Font::parse(&choice)
    {
        let mut prefs = form::draft();
        for &key in keys {
            let value = prefs.get(key);
            if let Some((_, rest)) = value.split_once('|')
                && let Err(error) = prefs.set(key, &format!("{}|{rest}", font.name))
            {
                status(&error);
                return;
            }
        }
        refresh_font_family(&prefs);
        super::apply::submit(prefs);
        update_preview();
    }
}

pub(super) fn adjust_number(hwnd: HWND, id: usize, delta: i32) {
    let (control, fallback, min, max) = if id == STRENGTH_VALUE {
        let slider = field("BGStrength").value;
        let value = unsafe { SendMessageW(slider, TBM_GETPOS, 0, 0) } as i32;
        (unsafe { GetDlgItem(hwnd, id as i32) }, value, 0, 100)
    } else {
        let Some(index) = id.checked_sub(FIELD) else {
            return;
        };
        let Some(spec) = SPECS.get(index) else { return };
        let value = EDITOR.with(|state| state.borrow().as_ref().unwrap().draft.get(spec.key));
        let (fallback, min, max) = match spec.kind {
            Kind::Font => (
                altrun_probe::preferences::Font::parse(&value).map_or(13, |font| font.size_dip()),
                6,
                128,
            ),
            Kind::Number(min, max) => (value.parse().unwrap_or(min as i32), min as i32, max as i32),
            _ => return,
        };
        (fields()[index].value, fallback, min, max)
    };
    let old = text(control);
    let value = old
        .trim()
        .parse::<i32>()
        .unwrap_or(fallback)
        .saturating_add(delta)
        .clamp(min, max)
        .to_string();
    if old != value {
        unsafe {
            SetWindowTextW(control, wide(&value).as_ptr());
        }
    }
    if let Some(key) = form::edit_key(hwnd, control) {
        form::commit_fields(&[key]);
    }
}

pub(super) fn refresh_style() {
    let colours = chrome_colors();
    EDITOR.with(|state| {
        let mut editor = state.borrow_mut();
        let editor = editor.as_mut().unwrap();
        if editor.chrome_colors == colours {
            return;
        }
        editor.chrome_colors = colours;
        unsafe {
            for (slot, colour) in [
                (&mut editor.background, theme::surface()),
                (&mut editor.paper, theme::paper()),
                (&mut editor.rail, theme::chrome()),
            ] {
                DeleteObject(std::mem::replace(slot, CreateSolidBrush(colour)));
            }
        }
    });
}

pub(super) fn chrome_colors() -> [u32; 5] {
    [
        theme::surface(),
        theme::paper(),
        theme::chrome(),
        theme::text(),
        theme::accent(),
    ]
}
