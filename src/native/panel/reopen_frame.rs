// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::*;
use crate::ui::PaintBuffer;

struct Frame {
    pixels: PaintBuffer,
    layout: PanelLayout,
    size: (i32, i32),
    rows: Vec<usize>,
}

thread_local! {
    static FRAME: RefCell<Option<Frame>> = const { RefCell::new(None) };
}

pub(in crate::native) fn invalidate() {
    FRAME.take();
}

pub(super) fn paint(list: HWND, target: HDC, dirty: RECT, draw: impl FnOnce(HDC, RECT)) -> bool {
    let Some((layout, has_rows)) = STATE.with(|cell| {
        let state = cell.borrow();
        let s = state.as_ref()?;
        (s.default_list_ready && s.selected == 0 && !s.error)
            .then_some((s.layout?, !s.hits.is_empty()))
    }) else {
        return false;
    };
    let mut client = RECT::default();
    unsafe {
        if GetFocus() == list
            || (has_rows
                && (SendMessageW(list, LB_GETTOPINDEX, 0, 0) != 0
                    || SendMessageW(list, LB_GETCURSEL, 0, 0) != 0))
            || GetClientRect(list, &mut client) == 0
        {
            return false;
        }
    }
    let size = (client.right, client.bottom);
    // Keep the resident allocation small even with an oversized panel on a high-DPI display.
    if size.0 <= 0 || size.1 <= 0 || i64::from(size.0) * i64::from(size.1) > 2_097_152 {
        return false;
    }
    let rows = STATE.with(|cell| {
        let state = cell.borrow();
        let s = state.as_ref().unwrap();
        let row = scaled(layout.row, layout.dpi).max(1);
        // Include a partial row and its successor, which controls the last divider.
        let count = ((size.1 + row - 1) / row + 1) as usize;
        let rows = &s.hits[..s.hits.len().min(count)];
        let reused = FRAME.with(|frame| {
            frame.borrow().as_ref().is_some_and(|frame| {
                frame.layout == layout
                    && frame.size == size
                    && frame.rows.as_slice() == rows
                    && frame.pixels.present(target, dirty)
            })
        });
        (!reused).then(|| rows.to_vec())
    });
    let Some(rows) = rows else {
        return true;
    };
    // A small incidental repaint can use the live path without building a full surface.
    if dirty.left != 0 || dirty.top != 0 || dirty.right != size.0 || dirty.bottom != size.1 {
        return false;
    }
    let Some(pixels) = PaintBuffer::new(target, size.0, size.1) else {
        return false;
    };
    draw(pixels.dc, client);
    if !pixels.present(target, dirty) {
        return false;
    }
    FRAME.set(Some(Frame {
        pixels,
        layout,
        size,
        rows,
    }));
    true
}
