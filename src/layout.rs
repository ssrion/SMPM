//! Where the widget goes inside the taskbar. Plain arithmetic, no Windows calls.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Everything is in physical pixels, relative to the taskbar's top-left corner.
#[derive(Clone, Copy, Debug)]
pub struct Taskbar {
    pub w: i32,
    pub h: i32,
    pub dpi: i32,
    /// Notification area (tray icons and clock), if Windows reports one.
    pub tray: Option<Rect>,
    /// Start button. On some touch PCs the taskbar window is taller than the
    /// bar you see, and this button gives the height that is really visible.
    pub start: Option<Rect>,
}

impl Taskbar {
    pub fn vertical(&self) -> bool {
        self.h > self.w
    }

    pub fn px(&self, dip: i32) -> i32 {
        (dip * self.dpi + 48).div_euclid(96)
    }

    /// Top and height of the visible bar (horizontal taskbars only).
    fn strip(&self) -> (i32, i32) {
        match self.start {
            Some(s) if s.h >= self.px(20) && s.y >= 0 && s.y + s.h <= self.h => (s.y, s.h),
            _ => (0, self.h),
        }
    }

    /// The most room the text can take across the bar.
    pub fn thickness(&self) -> i32 {
        if self.vertical() { self.w } else { self.strip().1 }
    }

    /// Puts a `w` x `h` widget beside the notification area, moved away from it
    /// by `offset` DIPs. Returns the position and the offset after clamping.
    pub fn place(&self, w: i32, h: i32, offset: i32) -> (Rect, i32) {
        let (length, size) = if self.vertical() { (self.h, h) } else { (self.w, w) };
        let tray_start = self
            .tray
            .map(|t| if self.vertical() { t.y } else { t.x })
            .filter(|&start| start > 0 && start <= length)
            .unwrap_or(length - self.px(240));

        let home = tray_start - self.px(4) - size;
        let along = (home - self.px(offset)).clamp(0, (length - size).max(0));
        let clamped = ((home - along) * 96).div_euclid(self.dpi);

        let rect = if self.vertical() {
            Rect { x: 0, y: along, w: self.w, h }
        } else {
            let (top, height) = self.strip();
            Rect { x: along, y: top, w, h: height }
        };
        (rect, clamped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar() -> Taskbar {
        Taskbar { w: 1920, h: 48, dpi: 96, tray: Some(Rect { x: 1700, y: 0, w: 220, h: 48 }), start: None }
    }

    #[test]
    fn sits_left_of_the_tray() {
        let (r, offset) = bar().place(80, 32, 0);
        assert_eq!(r, Rect { x: 1616, y: 0, w: 80, h: 48 });
        assert_eq!(offset, 0);
    }

    #[test]
    fn offset_moves_it_and_is_clamped() {
        assert_eq!(bar().place(80, 32, 100).0.x, 1516);
        assert_eq!(bar().place(80, 32, 5000), (Rect { x: 0, y: 0, w: 80, h: 48 }, 1616));
        assert_eq!(bar().place(80, 32, -5000).0.x, 1840);
    }

    #[test]
    fn offset_scales_with_dpi() {
        let bar = Taskbar { dpi: 144, ..bar() };
        assert_eq!(bar.place(120, 48, 100).0.x, 1700 - 6 - 120 - 150);
        assert_eq!(bar.place(120, 48, 100).1, 100);
    }

    #[test]
    fn copes_without_a_tray() {
        let bar = Taskbar { tray: None, ..bar() };
        assert_eq!(bar.place(80, 32, 0).0.x, 1920 - 240 - 4 - 80);
    }

    #[test]
    fn follows_the_visible_strip_on_touch_pcs() {
        let start = Some(Rect { x: 0, y: 12, w: 45, h: 48 });
        let bar = Taskbar { h: 60, start, ..bar() };
        let (r, _) = bar.place(80, 32, 0);
        assert_eq!((r.y, r.h), (12, 48));
    }

    #[test]
    fn vertical_taskbar() {
        let bar = Taskbar {
            w: 62,
            h: 1080,
            dpi: 96,
            tray: Some(Rect { x: 0, y: 900, w: 62, h: 180 }),
            start: None,
        };
        let (r, _) = bar.place(80, 32, 0);
        assert_eq!(r, Rect { x: 0, y: 864, w: 62, h: 32 });
    }
}
