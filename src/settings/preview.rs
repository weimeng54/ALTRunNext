// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use crate::{
    settings::layout::PREVIEW,
    skin, theme, ui,
    ui::geometry::BoxRect,
    ui::{make_font, scaled},
};
use altrun_probe::preferences::{Font, Preferences, WallpaperFraming};
use std::{path::Path, ptr::null_mut, sync::mpsc};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Controls::*, WindowsAndMessaging::*},
};

pub const READY: u32 = WM_APP + 2;
type ResultImage = (skin::Request, Result<skin::Bitmap, String>);

pub struct Preview {
    result_dividers: ui::ResultDividers,
    request: Option<skin::Request>,
    bitmap: Option<skin::Bitmap>,
    sender: mpsc::Sender<ResultImage>,
    results: mpsc::Receiver<ResultImage>,
    pub(super) palette: theme::Snapshot,
    pub prefs: Preferences,
    pub selected: usize,
    pub input_colours: (u32, u32, u32),
    pub(super) framing: Option<super::framing::Session>,
    canvas_limits: (i32, i32),
}

impl Preview {
    pub fn new(prefs: Preferences) -> Self {
        let (sender, results) = mpsc::channel();
        let canvas_limits = (prefs.number("FormWidth"), prefs.number("MaxRows"));
        Self {
            palette: theme::Snapshot::capture(),
            result_dividers: ui::ResultDividers::from_preferences(&prefs),
            request: None,
            bitmap: None,
            sender,
            results,
            prefs,
            selected: 0,
            input_colours: (theme::surface(), theme::paper(), theme::text()),
            framing: None,
            canvas_limits,
        }
    }

    pub fn update(&mut self, prefs: Preferences, data: &Path, hwnd: HWND) {
        let previous = theme::Snapshot::capture();
        theme::install(&prefs);
        self.palette = theme::Snapshot::capture();
        self.input_colours = (
            theme::surface(),
            theme::keyword(),
            theme::font_colour(&prefs.get("KeywordFont")),
        );
        let request = skin::Request::for_settings(&prefs, data, theme::surface());
        previous.install();
        self.result_dividers = ui::ResultDividers::from_preferences(&prefs);
        self.canvas_limits = ui::geometry::launcher_limits(
            hwnd,
            ui::geometry::window_dpi(hwnd),
            prefs.number("FormWidth"),
            prefs.number("RowHeight"),
            prefs.number("MaxRows"),
        );
        if let Some(session) = &mut self.framing {
            session.update_image(&prefs);
        }
        self.prefs = prefs;
        if request == self.request {
            return;
        }
        self.bitmap = None;
        self.request = request.clone();
        let Some(request) = request else {
            self.bitmap = None;
            return;
        };
        let sender = self.sender.clone();
        let owner = hwnd as usize;
        std::thread::spawn(move || {
            let result = skin::load(&request);
            if sender.send((request, result)).is_ok() {
                unsafe {
                    PostMessageW(owner as HWND, READY, 0, 0);
                }
            }
        });
    }

    pub fn complete(&mut self) -> Option<String> {
        let mut error = None;
        while let Ok((request, result)) = self.results.try_recv() {
            if self.request.as_ref() != Some(&request) {
                continue;
            }
            match result {
                Ok(bitmap) => self.bitmap = Some(bitmap),
                Err(reason) => error = Some(reason),
            }
        }
        error
    }

    pub fn paint_thumb(&self, item: &DRAWITEMSTRUCT, dpi: i32) {
        let rect = item.rcItem;
        ui::fill(item.hDC, &rect, theme::control_surface());
        ui::rounded(
            item.hDC,
            rect,
            scaled(8, dpi),
            theme::selection(),
            theme::border(),
        );
        if let Some(bitmap) = &self.bitmap {
            let inner = RECT {
                left: rect.left + 1,
                top: rect.top + 1,
                right: rect.right - 1,
                bottom: rect.bottom - 1,
            };
            bitmap.draw_thumb(item.hDC, inner, self.prefs.number("BGStrength"));
        }
    }

    pub fn matches(&self, query: &str) -> Vec<(&'static str, &'static str, &'static str)> {
        let query = query.to_ascii_lowercase();
        let mut results: Vec<_> = [
            ("calc", "ui.calculator", "calc.exe"),
            ("control", "ui.control_panel", "control.exe"),
            ("download", "ui.downloads", r"%USERPROFILE%\Downloads"),
            ("desktop", "ui.desktop", r"%USERPROFILE%\Desktop"),
            ("notepad", "ui.notepad", "notepad.exe"),
            ("paint", "ui.paint", "mspaint.exe"),
        ]
        .into_iter()
        .filter_map(|entry| {
            let alias = entry.0.to_ascii_lowercase();
            let rank = if query.is_empty() || alias == query {
                0
            } else if alias.starts_with(&query) {
                1
            } else if alias.contains(&query) {
                2
            } else {
                let mut remain = query.chars().peekable();
                for ch in alias.chars() {
                    if remain.peek() == Some(&ch) {
                        remain.next();
                    }
                }
                if remain.peek().is_some() {
                    return None;
                }
                3
            };
            Some((rank, entry))
        })
        .collect();
        results.sort_by_key(|(rank, _)| *rank);
        results
            .into_iter()
            .map(|(_, entry)| entry)
            .take(self.visible_rows() as usize)
            .collect()
    }

    fn visible_rows(&self) -> i32 {
        if self.full_panel() {
            self.canvas_limits.1
        } else {
            self.prefs.number("MaxRows").clamp(1, 5)
        }
    }

    pub(super) fn initial_framing(&self) -> Option<WallpaperFraming> {
        let (width, height) = self.canvas_size();
        let bitmap = self.bitmap.as_ref()?;
        Some(bitmap.initial_framing(width, height, &self.prefs.get("BGCrop")))
    }

    pub(super) fn composes_wallpaper(&self) -> bool {
        self.framing.is_some() && self.prefs.flag("ShowSkin")
    }

    fn full_panel(&self) -> bool {
        self.composes_wallpaper()
            || (self.prefs.flag("ShowSkin")
                && self
                    .prefs
                    .values
                    .get("BGFraming")
                    .is_some_and(|value| !value.is_empty()))
    }

    fn canvas_size(&self) -> (i32, i32) {
        let chrome = if self.prefs.flag("ShowCommandLine") {
            theme::BASE_HEIGHT
        } else {
            70
        };
        (
            self.canvas_limits.0,
            chrome + self.visible_rows() * self.prefs.number("RowHeight"),
        )
    }

    fn scale(&self) -> f64 {
        if !self.full_panel() {
            return 1.0;
        }
        let (width, height) = self.canvas_size();
        (f64::from(PREVIEW.w - 32) / f64::from(width))
            .min(f64::from(PREVIEW.h - 24) / f64::from(height))
            .min(1.0)
    }

    fn units(&self, value: i32) -> i32 {
        (f64::from(value) * self.scale()).round() as i32
    }

    pub(super) fn font_dpi(&self, dpi: i32) -> i32 {
        self.units(dpi).max(16)
    }

    pub(super) fn list_top(&self, input: i32) -> i32 {
        if self.full_panel() {
            self.units(theme::LIST_Y)
        } else {
            39 + input
        }
    }

    fn footer_top(&self, input: i32, row: i32) -> i32 {
        if self.full_panel() {
            self.units(72 + self.visible_rows() * self.prefs.number("RowHeight"))
        } else {
            self.list_top(input) + self.visible_rows() * row
        }
    }

    pub(super) fn input_box(&self) -> BoxRect {
        let (bounds, height, _) = self.geometry();
        let inset = self.units(9);
        BoxRect::new(
            bounds.x + inset,
            bounds.y + self.units(if self.full_panel() { 29 } else { 35 }),
            bounds.w - inset * 2,
            height,
        )
    }

    pub fn geometry(&self) -> (BoxRect, i32, i32) {
        if self.full_panel() {
            let (width, height) = self.canvas_size();
            let (width, height) = (self.units(width), self.units(height));
            return (
                BoxRect::new(
                    (PREVIEW.w - width) / 2,
                    (PREVIEW.h - height) / 2,
                    width,
                    height,
                ),
                self.units(31),
                self.units(self.prefs.number("RowHeight")),
            );
        }
        let width = self.prefs.number("FormWidth").clamp(240, PREVIEW.w - 32);
        let input = Font::parse(&self.prefs.get("KeywordFont")).map_or(17, |font| font.size_dip());
        let input_height = (input + 10).clamp(33, 54);
        let command_height = if self.prefs.flag("ShowCommandLine") {
            25
        } else {
            0
        };
        let row_max =
            ((PREVIEW.h - 24 - 46 - input_height - command_height) / self.visible_rows()).max(18);
        let row_height = self.prefs.number("RowHeight").clamp(18, row_max);
        let height = 39 + input_height + self.visible_rows() * row_height + command_height + 8;
        (
            BoxRect::new(
                (PREVIEW.w - width) / 2,
                (PREVIEW.h - height) / 2,
                width,
                height,
            ),
            input_height,
            row_height,
        )
    }

    pub(super) fn wallpaper(&self, dpi: i32) -> HBRUSH {
        let Some(bitmap) = &self.bitmap else {
            return null_mut();
        };
        let _palette = self.palette.enter();
        let (bounds, input_height, row_height) = self.geometry();
        let input = self.input_box();
        let panel = bounds.pixels(dpi);
        let relative = |x, y, width, height| {
            let mut rect = BoxRect::new(bounds.x + x, bounds.y + y, width, height).pixels(dpi);
            unsafe { OffsetRect(&mut rect, -panel.left, -panel.top) };
            rect
        };
        let footer = if self.prefs.flag("ShowCommandLine") {
            relative(
                self.units(9),
                self.footer_top(input_height, row_height) + 1,
                bounds.w - self.units(18),
                self.units(24),
            )
        } else {
            RECT::default()
        };
        bitmap.brush(
            skin::Layout::new(panel.right - panel.left, panel.bottom - panel.top, dpi).with_bands(
                relative(input.x - bounds.x, input.y - bounds.y, input.w, input.h),
                scaled(self.units(12), dpi),
                footer,
            ),
            &self.prefs.get("BGCrop"),
            self.prefs.number("BGStrength"),
            self.framing
                .as_ref()
                .and_then(|session| session.pending)
                .or_else(|| WallpaperFraming::parse(&self.prefs.get("BGFraming"))),
        )
    }

    pub(super) fn input_origin(&self, dpi: i32, input: HWND, preview: HWND, client: bool) -> POINT {
        let panel = self.geometry().0.pixels(dpi);
        let mut offset = POINT::default();
        unsafe {
            if client {
                MapWindowPoints(input, preview, &mut offset, 1);
            } else {
                let mut window = RECT::default();
                GetWindowRect(input, &mut window);
                offset = POINT {
                    x: window.left,
                    y: window.top,
                };
                MapWindowPoints(null_mut(), preview, &mut offset, 1);
            }
        }
        POINT {
            x: panel.left - offset.x,
            y: panel.top - offset.y,
        }
    }

    pub(super) fn has_wallpaper(&self) -> bool {
        self.bitmap.is_some()
    }

    pub fn paint(&self, item: &DRAWITEMSTRUCT, dpi: i32, query: &str) {
        let _preview = self.palette.enter();
        let dc = item.hDC;
        let px = |n| scaled(n, dpi);
        let rect = item.rcItem;
        ui::fill(dc, &rect, theme::surface());
        ui::rounded(dc, rect, px(16), theme::chrome(), theme::divider());
        let matches = self.matches(if self.composes_wallpaper() { "" } else { query });
        let (bounds, input_height, row_height) = self.geometry();
        let area = |x, y, w, h| BoxRect::new(bounds.x + x, bounds.y + y, w, h).pixels(dpi);
        let panel = bounds.pixels(dpi);
        let shadow = area(-2, 3, bounds.w + 4, bounds.h + 3);
        ui::rounded(dc, shadow, px(16), theme::chrome(), theme::chrome());
        ui::rounded(dc, panel, px(16), theme::surface(), theme::border());
        let wallpaper = self.wallpaper(dpi);
        if !wallpaper.is_null() {
            unsafe {
                let saved = SaveDC(dc);
                if saved != 0 {
                    // The settings buffer can shift the viewport. Region
                    // clipping takes device coordinates, unlike FillRect.
                    let mut corners = [
                        POINT {
                            x: panel.left,
                            y: panel.top,
                        },
                        POINT {
                            x: panel.right + 1,
                            y: panel.bottom + 1,
                        },
                    ];
                    if LPtoDP(dc, corners.as_mut_ptr(), 2) != 0 {
                        let diameter = px(16);
                        let region = CreateRoundRectRgn(
                            corners[0].x,
                            corners[0].y,
                            corners[1].x,
                            corners[1].y,
                            diameter,
                            diameter,
                        );
                        if !region.is_null() {
                            ExtSelectClipRgn(dc, region, RGN_AND);
                            skin::fill_at(dc, panel, wallpaper, panel.left, panel.top);
                            DeleteObject(region);
                        }
                    }
                    RestoreDC(dc, saved);
                }
            }
        }
        if self.composes_wallpaper() {
            let search = self.input_box().pixels(dpi);
            let diameter = px(self.units(12)).max(2);
            if wallpaper.is_null() {
                ui::rounded(dc, search, diameter, theme::keyword(), theme::border());
            } else {
                ui::rounded_outline(dc, search, diameter, theme::border());
            }
        }
        let selected = matches.get(self.selected).or_else(|| matches.first());
        let title = selected.map_or("ALTRunNext", |row| row.1);
        let font_dpi = self.font_dpi(dpi);
        let full = self.full_panel();
        let inset = self.units(if full { 8 } else { 9 });
        let alias_left = self.units(if full { 42 } else { 43 });
        let name_left = if full {
            self.units(158)
        } else {
            43 + (bounds.w - 68) * 3 / 7
        };
        let draw_font = |key: &str, fallback| {
            Font::parse(&self.prefs.get(key)).ok().map_or_else(
                || make_font(fallback, 400, "Microsoft YaHei UI", font_dpi),
                |font| make_font(font.size_dip(), font.weight, &font.name, font_dpi),
            )
        };
        let title_font = draw_font("TitleFont", 14);
        let row_font = draw_font("ListFont", 14);
        let alias_font = Font::parse(&self.prefs.get("ListFont")).ok().map_or_else(
            || make_font(14, 600, "Microsoft YaHei UI", font_dpi),
            |font| make_font(font.size_dip(), font.weight.max(600), &font.name, font_dpi),
        );
        let command_font = make_font(12, 400, "Consolas", font_dpi);
        unsafe {
            let old = SelectObject(dc, title_font);
            ui::launcher_title(
                dc,
                area(
                    self.units(12),
                    self.units(1),
                    bounds.w - self.units(24),
                    self.units(33),
                ),
                &crate::localization::tr(title),
                theme::font_colour(&self.prefs.get("TitleFont")),
                font_dpi,
            );
            SelectObject(dc, row_font);
            let mut y = self.list_top(input_height);
            let list_height = self.visible_rows() * row_height;
            if wallpaper.is_null() {
                ui::fill(
                    dc,
                    &area(inset, y, bounds.w - inset * 2, list_height),
                    theme::paper(),
                );
            }
            for (i, (alias, name, _)) in matches.iter().enumerate() {
                let active = selected.is_some_and(|row| row.0 == *alias);
                let row = area(inset, y, bounds.w - inset * 2, row_height);
                if active && (wallpaper.is_null() || !skin::highlight_selection(dc, row)) {
                    ui::fill(dc, &row, theme::selection());
                }
                self.result_dividers.draw(
                    dc,
                    row,
                    [
                        area(self.units(if full { 38 } else { 39 }), y, 0, 0).left,
                        area(name_left - self.units(4), y, 0, 0).left,
                    ],
                    dpi,
                    active,
                    i + 1 < matches.len(),
                );
                if active {
                    let pad = self.units(4).max(1);
                    if row_height > pad * 2 {
                        ui::fill(
                            dc,
                            &area(inset, y + pad, self.units(3).max(1), row_height - pad * 2),
                            theme::accent(),
                        );
                    }
                }
                ui::line_text(
                    dc,
                    area(self.units(16), y, self.units(19), row_height),
                    &(i + 1).to_string(),
                    theme::row_ink(active, theme::muted()),
                    0,
                );
                SelectObject(dc, alias_font);
                ui::line_text(
                    dc,
                    area(alias_left, y, name_left - alias_left, row_height),
                    alias,
                    theme::row_ink(active, theme::font_colour(&self.prefs.get("ListFont"))),
                    0,
                );
                SelectObject(dc, row_font);
                ui::line_text(
                    dc,
                    area(
                        name_left,
                        y,
                        (bounds.w - name_left - self.units(25)).max(1),
                        row_height,
                    ),
                    &crate::localization::tr(name),
                    theme::row_ink(active, theme::font_colour(&self.prefs.get("ListFont"))),
                    0,
                );
                y += row_height;
            }
            if matches.is_empty() && !query.trim().is_empty() {
                ui::line_text(
                    dc,
                    area(16, y, bounds.w - 32, row_height),
                    &crate::localization::tr("ui.press_enter_to_add_launch_item"),
                    theme::muted(),
                    0,
                );
            }
            if self.prefs.flag("ShowCommandLine") {
                let y = self.footer_top(input_height, row_height);
                SelectObject(dc, command_font);
                ui::fill(dc, &area(9, y, bounds.w - 18, 1), theme::divider());
                if wallpaper.is_null() {
                    ui::fill(
                        dc,
                        &area(9, y + 1, bounds.w - 18, self.units(24)),
                        theme::control_surface(),
                    );
                }
                if let Some((_, _, path)) = selected {
                    ui::line_text(
                        dc,
                        area(16, y + 1, bounds.w - 32, self.units(24)),
                        &format!("{}  {path}", crate::localization::tr("ui.command_label")),
                        theme::muted(),
                        0,
                    );
                }
            }
            SelectObject(dc, old);
            DeleteObject(title_font);
            DeleteObject(row_font);
            DeleteObject(alias_font);
            DeleteObject(command_font);
        }
    }
}
