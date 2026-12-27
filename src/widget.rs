//! The little window that sits inside the taskbar and draws the two speeds.

use crate::layout::{Rect, Taskbar};
use std::ffi::c_void;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

pub const CLASS: PCWSTR = w!("SpeedMonitorProMaxWidget");

/// What is on screen; the widget is only redrawn when this changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Content {
    pub down: String,
    pub up: String,
    /// The widest value to leave room for.
    pub widest: &'static str,
    pub dark_text: bool,
}

pub struct Widget {
    hwnd: HWND,
    taskbar: HWND,
    /// False if Windows would not let us into the taskbar; the widget then
    /// floats on top of it instead.
    embedded: bool,
    drawn: Option<(Content, Rect, i32)>,
}

/// The primary taskbar, or `None` while Explorer is starting or restarting.
pub fn find_taskbar() -> Option<HWND> {
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.ok()
}

fn window_rect(hwnd: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut r) }.ok()?;
    (r.right > r.left && r.bottom > r.top).then_some(r)
}

/// Measures the taskbar. Also returns its top-left corner on the screen.
fn measure(taskbar: HWND) -> Option<(Taskbar, POINT)> {
    let bar = window_rect(taskbar)?;
    let child = |class: PCWSTR| {
        let hwnd = unsafe { FindWindowExW(Some(taskbar), None, class, None) }.ok()?;
        let r = window_rect(hwnd)?;
        Some(Rect { x: r.left - bar.left, y: r.top - bar.top, w: r.right - r.left, h: r.bottom - r.top })
    };
    let dpi = match unsafe { GetDpiForWindow(taskbar) } {
        0 => 96,
        dpi => dpi as i32,
    };
    let info = Taskbar {
        w: bar.right - bar.left,
        h: bar.bottom - bar.top,
        dpi,
        tray: child(w!("TrayNotifyWnd")),
        start: child(w!("Start")),
    };
    Some((info, POINT { x: bar.left, y: bar.top }))
}

impl Widget {
    /// Creates the window and moves it into the taskbar.
    pub fn new(taskbar: HWND) -> Result<Self> {
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOPARENTNOTIFY,
                CLASS,
                w!("Speed Monitor Pro Max"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(GetModuleHandleW(None)?.into()),
                None,
            )?;
            // Windows wants the style changed to "child" before the parent is set.
            let popup = GetWindowLongPtrW(hwnd, GWL_STYLE);
            let child = (popup & !(WS_POPUP.0 as isize)) | (WS_CHILD | WS_CLIPSIBLINGS).0 as isize;
            SetWindowLongPtrW(hwnd, GWL_STYLE, child);
            let embedded = SetParent(hwnd, Some(taskbar)).is_ok();
            if !embedded {
                SetWindowLongPtrW(hwnd, GWL_STYLE, popup);
            }
            Ok(Self { hwnd, taskbar, embedded, drawn: None })
        }
    }

    /// True while the window exists and belongs to this taskbar. Restarting
    /// Explorer destroys our window along with the old taskbar.
    pub fn is_in(&self, taskbar: HWND) -> bool {
        self.taskbar == taskbar && self.exists()
    }

    fn exists(&self) -> bool {
        unsafe { IsWindow(Some(self.hwnd)) }.as_bool()
    }

    /// The taskbar's DPI, and whether it stands vertically.
    pub fn orientation(&self) -> Option<(i32, bool)> {
        measure(self.taskbar).map(|(bar, _)| (bar.dpi, bar.vertical()))
    }

    /// Positions and, if anything changed, redraws. Returns the drag offset
    /// after keeping the widget inside the taskbar.
    pub fn update(&mut self, content: &Content, offset: i32) -> Result<i32> {
        let Some((bar, corner)) = measure(self.taskbar) else { return Ok(offset) };
        let mut canvas = Canvas::new()?;
        let text = TextLayout::fit(&mut canvas, &bar, content.widest);
        let (rect, offset) = bar.place(text.w, text.line * 2, offset);

        let changed = match &self.drawn {
            Some((c, r, dpi)) => {
                (c != content || (r.w, r.h) != (rect.w, rect.h) || *dpi != bar.dpi, *r != rect)
            }
            None => (true, true),
        };
        if changed.0 {
            self.draw(&canvas, &text, content, rect)?;
        }
        // Explorer sometimes raises its own windows above ours; go back on top.
        let covered = unsafe { GetWindow(self.hwnd, GW_HWNDPREV) }.is_ok();
        if changed.1 || covered {
            let (origin, above) =
                if self.embedded { (POINT::default(), HWND_TOP) } else { (corner, HWND_TOPMOST) };
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    Some(above),
                    origin.x + rect.x,
                    origin.y + rect.y,
                    rect.w,
                    rect.h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )?;
            }
        }
        self.drawn = Some((content.clone(), rect, bar.dpi));
        Ok(offset)
    }

    fn draw(&self, canvas: &Canvas, text: &TextLayout, content: &Content, rect: Rect) -> Result<()> {
        let bitmap = Bitmap::new(canvas, rect.w, rect.h)?;
        let left = (rect.w - text.w) / 2 + text.pad;
        let right = (rect.w + text.w) / 2 - text.pad;
        let top = (rect.h - text.line * 2) / 2;
        for (row, arrow, value) in [(0, "↑", &content.up), (1, "↓", &content.down)] {
            let mut area =
                RECT { left, right, top: top + row * text.line, bottom: top + (row + 1) * text.line };
            canvas.text(arrow, &mut area, DT_LEFT);
            canvas.text(value, &mut area, DT_RIGHT);
        }
        bitmap.tint(content.dark_text);

        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                None,
                None,
                Some(&SIZE { cx: rect.w, cy: rect.h }),
                Some(canvas.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
    }
}

impl Drop for Widget {
    fn drop(&mut self) {
        if self.exists() {
            let _ = unsafe { DestroyWindow(self.hwnd) };
        }
    }
}

/// An off-screen drawing surface and the font selected into it.
struct Canvas {
    dc: HDC,
    font: HFONT,
}

impl Canvas {
    fn new() -> Result<Self> {
        let dc = unsafe { CreateCompatibleDC(None) };
        if dc.is_invalid() {
            return Err(windows::core::Error::from_thread());
        }
        unsafe {
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0x00FF_FFFF));
        }
        Ok(Self { dc, font: HFONT::default() })
    }

    fn set_font(&mut self, height: i32) {
        unsafe {
            let font = CreateFontW(
                -height,
                0,
                0,
                0,
                FW_NORMAL.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                0,
                w!("Segoe UI"),
            );
            // A font can only be deleted once nothing has it selected.
            SelectObject(self.dc, font.into());
            let _ = DeleteObject(std::mem::replace(&mut self.font, font).into());
        }
    }

    fn text(&self, s: &str, area: &mut RECT, align: DRAW_TEXT_FORMAT) {
        let mut wide: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            DrawTextW(self.dc, &mut wide, area, align | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_NOCLIP)
        };
    }

    fn width(&self, s: &str) -> i32 {
        let wide: Vec<u16> = s.encode_utf16().collect();
        let mut size = SIZE::default();
        let _ = unsafe { GetTextExtentPoint32W(self.dc, &wide, &mut size) };
        size.cx
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.font.into());
        }
    }
}

/// The space the text needs, once the font has been sized for the taskbar.
struct TextLayout {
    w: i32,
    line: i32,
    pad: i32,
}

impl TextLayout {
    fn fit(canvas: &mut Canvas, bar: &Taskbar, widest: &str) -> Self {
        // 12 px at 100% scaling is what the taskbar clock uses. Two lines must
        // fit in a small taskbar, and the width in a vertical one.
        let room = bar.thickness();
        let mut height = if bar.vertical() { bar.px(12) } else { bar.px(12).min(room * 10 / 27) }.max(6);
        let pad = bar.px(4);
        loop {
            canvas.set_font(height);
            let w = canvas.width("↓") + bar.px(4) + canvas.width(widest) + pad * 2;
            if !bar.vertical() || w <= room || height <= 6 {
                return Self { w, line: height * 4 / 3, pad };
            }
            height -= 1;
        }
    }
}

/// 32-bit pixels, selected into a canvas for as long as this lives.
struct Bitmap<'a> {
    canvas: &'a Canvas,
    handle: HBITMAP,
    previous: HGDIOBJ,
    pixels: *mut u32,
    len: usize,
}

impl<'a> Bitmap<'a> {
    fn new(canvas: &'a Canvas, w: i32, h: i32) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top row first
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels: *mut c_void = std::ptr::null_mut();
        let handle =
            unsafe { CreateDIBSection(Some(canvas.dc), &info, DIB_RGB_COLORS, &mut pixels, None, 0) }?;
        let previous = unsafe { SelectObject(canvas.dc, handle.into()) };
        Ok(Self { canvas, handle, previous, pixels: pixels.cast(), len: (w * h) as usize })
    }

    /// GDI knows nothing about transparency, so the text was drawn white on
    /// black. Use that brightness as opacity and apply the real colour.
    fn tint(&self, dark: bool) {
        let _ = unsafe { GdiFlush() };
        let pixels = unsafe { std::slice::from_raw_parts_mut(self.pixels, self.len) };
        for p in pixels {
            let [b, g, r, _] = p.to_le_bytes();
            let coverage = b.max(g).max(r);
            // Opacity 1 looks invisible but still receives mouse clicks; 0 would not.
            let alpha = coverage.max(1);
            let c = if dark { 0 } else { coverage };
            *p = u32::from_le_bytes([c, c, c, alpha]);
        }
    }
}

impl Drop for Bitmap<'_> {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.canvas.dc, self.previous);
            let _ = DeleteObject(self.handle.into());
        }
    }
}
