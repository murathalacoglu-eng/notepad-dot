//! Coalesce pointer events and move only the small guide and four thin edges.
use super::{
    ACTIVE, Active, EDGE, POINT, RECT, area, create, cursor, destroy, nearby, repaint, sample,
};
use std::{cell::RefCell, sync::mpsc};
use windows_sys::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, DeleteObject, RGN_DIFF, SetWindowRgn, UpdateWindow,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClientRect, HWND_TOPMOST, KillTimer, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetTimer, SetWindowPos,
};

pub(super) const FRAME: usize = 3;
const GUIDE_WIDTH: i32 = 298;
const GUIDE_HEIGHT: i32 = 70;

pub(super) fn guide_rect(p: POINT) -> RECT {
    nearby(p, GUIDE_WIDTH, GUIDE_HEIGHT)
}

struct Picker {
    request: mpsc::SyncSender<()>,
    results: mpsc::Receiver<u32>,
}
thread_local! {
    static PICKER: RefCell<Option<Picker>> = const { RefCell::new(None) };
}

pub(super) fn start_picker() {
    let owner = super::super::MAIN.get();
    let (request, input) = mpsc::sync_channel(1);
    let (output, results) = mpsc::channel();
    // The worker takes the latest cursor position when ready, so a slow GPU
    // cannot build up a queue of obsolete pixel reads on the UI thread.
    if std::thread::Builder::new()
        .name("pixel-preview".into())
        .spawn(move || {
            let mut previous = u32::MAX;
            while input.recv().is_ok() {
                let rgb = sample(cursor());
                if rgb != previous {
                    if output.send(rgb).is_err() {
                        break;
                    }
                    previous = rgb;
                    super::super::notify(owner, super::super::COLOR_READY);
                }
            }
        })
        .is_ok()
    {
        PICKER.set(Some(Picker { request, results }));
        request_pixel();
    }
}

fn request_pixel() {
    PICKER.with_borrow(|picker| {
        if let Some(picker) = picker {
            let _ = picker.request.try_send(());
        }
    });
}

pub(in crate::win_ffi::desktop) fn color_ready() {
    if let Some(mut a) = ACTIVE.get()
        && a.tool == 0
        && let Some(rgb) = PICKER.with_borrow(|p| p.as_ref()?.results.try_iter().last())
    {
        a.rgb = rgb;
        ACTIVE.set(Some(a));
        repaint(a.visual);
    }
}

pub(super) fn stop(a: Active) {
    PICKER.set(None);
    for hwnd in a.edges {
        destroy(hwnd);
    }
}

// The frame sits outside the measured area so it never covers small text.
const STROKE: i32 = 4;
const fn outline(r: RECT) -> [RECT; 4] {
    let left = r.left - STROKE;
    let right = r.right + STROKE;
    let top = r.top - STROKE;
    let bottom = r.bottom + STROKE;
    [
        RECT {
            left,
            top,
            right,
            bottom: r.top,
        },
        RECT {
            left,
            top: r.bottom,
            right,
            bottom,
        },
        RECT {
            left,
            top,
            right: r.left,
            bottom,
        },
        RECT {
            left: r.right,
            top,
            right,
            bottom,
        },
    ]
}

#[allow(unsafe_code)]
fn shade(input: super::HWND, origin: POINT, r: RECT) {
    let mut client = RECT::default();
    // SAFETY: cut a hole in the dimmed input surface, using client coordinates.
    // Windows takes ownership of the outer region only on success.
    unsafe {
        if GetClientRect(input, &raw mut client) == 0 {
            return;
        }
        let mask = CreateRectRgn(0, 0, client.right, client.bottom);
        if mask.is_null() {
            return;
        }
        let hole = CreateRectRgn(
            r.left - origin.x,
            r.top - origin.y,
            r.right - origin.x,
            r.bottom - origin.y,
        );
        if hole.is_null() {
            DeleteObject(mask);
            return;
        }
        let ok = CombineRgn(mask, mask, hole, RGN_DIFF) != 0;
        DeleteObject(hole);
        if !ok || SetWindowRgn(input, mask, 1) == 0 {
            DeleteObject(mask);
        }
    }
}

#[allow(unsafe_code)]
fn place(hwnd: super::HWND, r: RECT) {
    // SAFETY: each non-activating surface is positioned on its owning thread.
    unsafe {
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        repaint(hwnd);
        UpdateWindow(hwnd);
    }
}

fn position(a: Active) {
    if let Some(anchor) = a.anchor.filter(|_| a.tool != 0) {
        let selection = area(anchor, a.mouse);
        shade(a.input, a.origin, selection);
        for (hwnd, r) in a.edges.into_iter().zip(outline(selection)) {
            place(hwnd, r);
        }
    }
    place(a.visual, guide_rect(a.mouse));
}

#[allow(unsafe_code)]
pub(super) fn schedule(mut a: Active) {
    if !a.pending {
        a.pending = true;
        ACTIVE.set(Some(a));
        // SAFETY: one pending timer per input window, removed on draw or destruction.
        if unsafe { SetTimer(a.input, FRAME, 10, None) } == 0 {
            draw(a);
        }
    }
}

#[allow(unsafe_code)]
pub(super) fn draw(mut a: Active) {
    if a.pending {
        // SAFETY: the timer belongs to the current input window.
        unsafe {
            KillTimer(a.input, FRAME);
        }
        a.pending = false;
    }
    let p = cursor();
    if a.anchor.is_some() && a.tool != 0 && a.edges[0].is_null() {
        a.edges = outline(area(p, p)).map(|r| create(r, EDGE));
        if a.edges.iter().any(|e| e.is_null()) {
            ACTIVE.set(Some(a));
            super::close(true);
            super::notice("Seçim çerçevesi açılamadı.");
            return;
        }
    } else if a.mouse.x == p.x && a.mouse.y == p.y {
        ACTIVE.set(Some(a));
        return;
    }
    a.mouse = p;
    ACTIVE.set(Some(a));
    position(a);
    if a.tool == 0 {
        request_pixel();
    }
}

#[test]
fn moving_surfaces_are_bounded_by_perimeter() {
    let r = area(POINT { x: 1920, y: 2160 }, POINT { x: -1920, y: 0 });
    let pixels = |r: RECT| (r.right - r.left) * (r.bottom - r.top);
    let edges: i32 = outline(r).into_iter().map(pixels).sum();
    assert_eq!(edges, 8 * (3840 + 2160 + 16));
    assert!(edges + GUIDE_WIDTH * GUIDE_HEIGHT < pixels(r) / 100);
    let point = POINT { x: -20, y: 5 };
    assert!(
        outline(area(point, point))
            .into_iter()
            .all(|e| pixels(e) == 32)
    );
}

#[test]
#[ignore = "requires Windows desktop"]
#[allow(unsafe_code)]
fn native_selection_has_clear_interior_and_visible_frame() {
    use windows_sys::Win32::{
        Graphics::Gdi::{GetWindowRgn, PtInRegion},
        UI::WindowsAndMessaging::{GetWindowRect, IsWindowVisible},
    };
    // Place only the non-activating test edges beyond the virtual screen.
    let x = super::desktop().right + 80;
    let bounds = RECT {
        left: x,
        top: 50,
        right: x + 640,
        bottom: 530,
    };
    let input = create(bounds, super::INPUT);
    assert!(!input.is_null());
    let r = RECT {
        left: x + 120,
        top: 160,
        right: x + 380,
        bottom: 290,
    };
    shade(input, POINT { x, y: 50 }, r);
    // SAFETY: only test-owned window geometry and region handles are queried.
    unsafe {
        let mask = CreateRectRgn(0, 0, 0, 0);
        assert_ne!(GetWindowRgn(input, mask), 0);
        assert_ne!(PtInRegion(mask, 10, 10), 0);
        assert_eq!(PtInRegion(mask, 150, 130), 0);
        DeleteObject(mask);
    }
    destroy(input);
    for side in outline(r) {
        let edge = create(side, EDGE);
        place(edge, side);
        let mut actual = RECT::default();
        // SAFETY: test window is still alive and the output is initialized.
        unsafe {
            assert_ne!(IsWindowVisible(edge), 0);
            assert_ne!(GetWindowRect(edge, &raw mut actual), 0);
        }
        destroy(edge);
        assert_eq!(
            (side.left, side.top, side.right, side.bottom),
            (actual.left, actual.top, actual.right, actual.bottom)
        );
    }
}
