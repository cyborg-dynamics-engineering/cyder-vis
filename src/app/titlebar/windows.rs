// Adapted from JacaPlan, copyright (c) 2026 Ryan Marple. See NOTICE.
//! winit keeps resizable window styles even with decorations off. Identify
//! the native caption, resize borders and Windows 11 Snap Layouts target.
use super::edge;
use eframe::egui::{self, Context, Rect, ResizeDirection, pos2};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::cell::RefCell;
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::ScreenToClient,
    UI::{
        Input::KeyboardAndMouse::{
            ReleaseCapture, SetCapture, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent,
        },
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

struct Frame {
    ctx: Context,
    drag: Rect,
    maximize: Rect,
    scale: f32,
    border: f32,
    hovered: bool,
    pressed: bool,
}

// Only the root window is subclassed. Never hold a borrow across a
// potentially reentrant Win32 call or store a pointer into the app.
thread_local! {
    static FRAME: RefCell<Option<Frame>> = const { RefCell::new(None) };
}

pub(super) fn install(cc: &eframe::CreationContext<'_>) {
    let Ok(handle) = cc.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let hwnd = HWND(handle.hwnd.get() as *mut _);
    // SAFETY: eframe creates the root on this thread. The callback detaches
    // at WM_NCDESTROY. On failure egui's portable handlers stay active.
    if unsafe { SetWindowSubclass(hwnd, Some(subclass), 1, 0) }.as_bool() {
        FRAME.set(Some(Frame {
            ctx: cc.egui_ctx.clone(),
            drag: Rect::NOTHING,
            maximize: Rect::NOTHING,
            scale: 1.0,
            border: 0.0,
            hovered: false,
            pressed: false,
        }));
    }
}

pub(super) fn installed() -> bool {
    FRAME.with_borrow(Option::is_some)
}

pub(super) fn max_hovered() -> bool {
    FRAME.with_borrow(|state| state.as_ref().is_some_and(|frame| frame.hovered))
}

pub(super) fn update(ctx: &Context, drag: Rect, maximize: Rect, fullscreen: bool) {
    let blocked = ctx.memory(|m| m.top_modal_layer().is_some()) || egui::Popup::is_any_open(ctx);
    let scale = ctx.pixels_per_point();
    let border = if fullscreen {
        0.0
    } else {
        5.0 / ctx.zoom_factor()
    };
    FRAME.with_borrow_mut(|state| {
        if let Some(frame) = state {
            frame.drag = if blocked { Rect::NOTHING } else { drag };
            frame.maximize = if blocked { Rect::NOTHING } else { maximize };
            frame.scale = scale;
            frame.border = border;
        }
    });
}

impl Frame {
    fn hit(&self, point: POINT, bounds: RECT, maximized: bool) -> u32 {
        use ResizeDirection::*;
        let pos = pos2(point.x as f32, point.y as f32) / self.scale;
        let rect = Rect::from_min_max(
            egui::Pos2::ZERO,
            pos2(bounds.right as f32, bounds.bottom as f32) / self.scale,
        );
        if !maximized
            && self.border > 0.0
            && let Some(direction) = edge(rect, pos, self.border)
        {
            return match direction {
                NorthWest => HTTOPLEFT,
                North => HTTOP,
                NorthEast => HTTOPRIGHT,
                West => HTLEFT,
                East => HTRIGHT,
                SouthWest => HTBOTTOMLEFT,
                South => HTBOTTOM,
                SouthEast => HTBOTTOMRIGHT,
            };
        }
        if self.maximize.contains(pos) {
            HTMAXBUTTON
        } else if self.drag.contains(pos) {
            HTCAPTION
        } else {
            HTCLIENT
        }
    }
}

unsafe extern "system" fn subclass(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    // SAFETY: Windows supplies a live HWND and value parameters. All
    // out-pointers refer to local variables for the call duration.
    unsafe {
        match msg {
            WM_NCHITTEST => {
                // Screen coordinates may be negative on another monitor.
                let mut point = POINT {
                    x: l.0 as i16 as i32,
                    y: (l.0 >> 16) as i16 as i32,
                };
                let mut bounds = RECT::default();
                if ScreenToClient(hwnd, &mut point).as_bool()
                    && GetClientRect(hwnd, &mut bounds).is_ok()
                {
                    let maximized = IsZoomed(hwnd).as_bool();
                    let hit = FRAME.with_borrow(|state| {
                        state
                            .as_ref()
                            .map(|frame| frame.hit(point, bounds, maximized))
                    });
                    if let Some(hit) = hit {
                        return LRESULT(hit as isize);
                    }
                }
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if w.0 == HTMAXBUTTON as usize => {
                // Keep non-client hover for Snap Layouts, but track clicks
                // against our button's bounds, not the system caption's.
                let _ = SetCapture(hwnd);
                FRAME.with_borrow_mut(|state| {
                    if let Some(frame) = state {
                        frame.pressed = true;
                    }
                });
                return LRESULT(0);
            }
            WM_CAPTURECHANGED | WM_CANCELMODE => {
                FRAME.with_borrow_mut(|state| {
                    if let Some(frame) = state {
                        frame.pressed = false;
                    }
                });
            }
            WM_LBUTTONUP | WM_NCLBUTTONUP => {
                let release = FRAME.with_borrow_mut(|state| {
                    let frame = state.as_mut()?;
                    if !std::mem::take(&mut frame.pressed) {
                        return None;
                    }
                    // Capture reports client coordinates even for a press
                    // that originally landed in the non-client area.
                    let pos = pos2(l.0 as i16 as f32, (l.0 >> 16) as i16 as f32) / frame.scale;
                    Some(if msg == WM_NCLBUTTONUP {
                        w.0 == HTMAXBUTTON as usize
                    } else {
                        frame.maximize.contains(pos)
                    })
                });
                if let Some(inside) = release {
                    let _ = ReleaseCapture();
                    if inside {
                        let command = if IsZoomed(hwnd).as_bool() {
                            SC_RESTORE
                        } else {
                            SC_MAXIMIZE
                        };
                        let _ = PostMessageW(
                            Some(hwnd),
                            WM_SYSCOMMAND,
                            WPARAM(command as usize),
                            LPARAM(0),
                        );
                    }
                    return LRESULT(0);
                }
            }
            WM_NCMOUSEMOVE | WM_NCMOUSELEAVE => {
                let hover = msg == WM_NCMOUSEMOVE && w.0 == HTMAXBUTTON as usize;
                let changed = FRAME.with_borrow_mut(|state| {
                    let frame = state.as_mut()?;
                    if frame.hovered == hover {
                        return None;
                    }
                    frame.hovered = hover;
                    Some(frame.ctx.clone())
                });
                if let Some(ctx) = changed {
                    if hover {
                        let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE | TME_NONCLIENT,
                            hwndTrack: hwnd,
                            ..Default::default()
                        });
                    }
                    ctx.request_repaint();
                }
            }
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(hwnd, Some(subclass), id);
                FRAME.set(None);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}
