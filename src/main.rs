//! Live download and upload speed on the Windows taskbar.
//!
//! Two windows do the work. A hidden one owns the timer and hears Windows'
//! announcements; it outlives Explorer. The visible `Widget` lives inside the
//! taskbar and is created again whenever Explorer restarts.
#![windows_subsystem = "windows"]

#[cfg(not(windows))]
compile_error!("This app only runs on Windows. Build it there, or for an x86_64-pc-windows-* target.");

mod config;
mod format;
mod layout;
mod net;
mod registry;
mod widget;

use config::{Config, INTERVALS};
use format::Unit;
use net::{Rate, Sampler};
use std::cell::RefCell;
use std::sync::OnceLock;
use std::time::Instant;
use widget::{Content, Widget};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

const CONTROLLER_CLASS: PCWSTR = w!("SpeedMonitorProMaxController");
const TIMER: usize = 1;
/// Something about the taskbar changed: reposition and redraw.
const MSG_REFRESH: u32 = WM_APP;
/// The widget was right-clicked.
const MSG_MENU: u32 = WM_APP + 1;
/// The app was started a second time: bring the widget back to its home spot.
const MSG_RESET: u32 = WM_APP + 2;

struct App {
    config: Config,
    controller: HWND,
    sampler: Sampler,
    rate: Option<Rate>,
    widget: Option<Widget>,
    drag: Option<Drag>,
}

struct Drag {
    from: POINT,
    offset: i32,
    dpi: i32,
    vertical: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `f` on the app state. Windows can call back into our window procedures
/// in the middle of an API call; if the state is already in use then, skip.
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|app| app.try_borrow_mut().ok()?.as_mut().map(f))
}

impl App {
    fn tick(&mut self) {
        self.rate = self.sampler.update(net::read(self.config.adapter.as_deref()), Instant::now());
        self.refresh();
    }

    fn refresh(&mut self) {
        let Some(taskbar) = widget::find_taskbar() else {
            self.widget = None;
            return;
        };
        if self.widget.as_ref().is_none_or(|w| !w.is_in(taskbar)) {
            self.drag = None;
            self.widget = Widget::new(taskbar).ok();
        }
        let show = |bytes: fn(&Rate) -> f64| match &self.rate {
            Some(rate) => format::rate(bytes(rate), self.config.unit),
            None => "offline".to_owned(),
        };
        let content = Content {
            down: show(|r| r.down),
            up: show(|r| r.up),
            widest: format::widest(self.config.unit),
            dark_text: registry::light_taskbar(),
        };
        if let Some(widget) = &mut self.widget {
            // A failed redraw is retried on the next tick.
            if let Ok(offset) = widget.update(&content, self.config.offset)
                && self.drag.is_some()
            {
                self.config.offset = offset;
            }
        }
    }

    fn start_timer(&self) {
        unsafe { SetTimer(Some(self.controller), TIMER, self.config.interval * 1000, None) };
    }

    fn save(&self) {
        // Losing a preference is not worth interrupting anyone for.
        let _ = self.config.save();
    }

    fn start_drag(&mut self) {
        if let Some((dpi, vertical)) = self.widget.as_ref().and_then(Widget::orientation) {
            self.drag = Some(Drag { from: cursor(), offset: self.config.offset, dpi, vertical });
        }
    }

    fn move_drag(&mut self) {
        let Some(drag) = &self.drag else { return };
        let now = cursor();
        let moved = if drag.vertical { drag.from.y - now.y } else { drag.from.x - now.x };
        // Ignore the tiny movement of an ordinary click.
        if moved.abs() < 4 && self.config.offset == drag.offset {
            return;
        }
        self.config.offset = drag.offset + moved * 96 / drag.dpi;
        self.refresh();
    }

    fn end_drag(&mut self) {
        if self.drag.take().is_some_and(|d| d.offset != self.config.offset) {
            self.save();
        }
    }
}

fn cursor() -> POINT {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    p
}

#[derive(Clone)]
enum Command {
    Unit(Unit),
    Interval(u32),
    Adapter(Option<String>),
    Startup(bool),
    ResetPosition,
    Exit,
}

/// A popup menu that remembers which command each item stands for.
struct Menu {
    handle: HMENU,
    commands: Vec<Command>,
}

impl Menu {
    fn item(&mut self, menu: HMENU, text: &str, checked: bool, command: Command) -> Result<()> {
        self.commands.push(command);
        let flags = if checked { MF_STRING | MF_CHECKED } else { MF_STRING };
        // "&" would otherwise be taken as a keyboard shortcut marker.
        let text = HSTRING::from(text.replace('&', "&&"));
        unsafe { AppendMenuW(menu, flags, self.commands.len(), &text) }
    }

    fn submenu(&self, text: PCWSTR) -> Result<HMENU> {
        unsafe {
            let menu = CreatePopupMenu()?;
            AppendMenuW(self.handle, MF_POPUP, menu.0 as usize, text)?;
            Ok(menu)
        }
    }

    fn build(config: &Config) -> Result<Self> {
        let mut m = Self { handle: unsafe { CreatePopupMenu() }?, commands: Vec::new() };
        let root = m.handle;

        let units = m.submenu(w!("Units"))?;
        for (text, unit) in [("Bytes (KB/s, MB/s)", Unit::Bytes), ("Bits (Kbps, Mbps)", Unit::Bits)] {
            m.item(units, text, config.unit == unit, Command::Unit(unit))?;
        }

        let intervals = m.submenu(w!("Update every"))?;
        for seconds in INTERVALS {
            let text = if seconds == 1 { "1 second".to_owned() } else { format!("{seconds} seconds") };
            m.item(intervals, &text, config.interval == seconds, Command::Interval(seconds))?;
        }

        let list = m.submenu(w!("Network adapter"))?;
        m.item(list, "Automatic", config.adapter.is_none(), Command::Adapter(None))?;
        unsafe { AppendMenuW(list, MF_SEPARATOR, 0, PCWSTR::null()) }?;
        for a in net::adapters() {
            let chosen = config.adapter.as_ref().is_some_and(|guid| guid.eq_ignore_ascii_case(&a.guid));
            if a.up || chosen {
                let text = if a.up { a.name } else { format!("{} (disconnected)", a.name) };
                m.item(list, &text, chosen, Command::Adapter(Some(a.guid)))?;
            }
        }

        unsafe { AppendMenuW(root, MF_SEPARATOR, 0, PCWSTR::null()) }?;
        let startup = registry::starts_with_windows();
        m.item(root, "Start with Windows", startup, Command::Startup(!startup))?;
        m.item(root, "Reset position", false, Command::ResetPosition)?;
        unsafe { AppendMenuW(root, MF_SEPARATOR, 0, PCWSTR::null()) }?;
        m.item(root, "Exit", false, Command::Exit)?;
        Ok(m)
    }

    /// Shows the menu at the mouse and waits for a choice.
    fn choose(&self, owner: HWND) -> Option<Command> {
        let at = cursor();
        let id = unsafe {
            // Without these two calls the menu would not close on a click elsewhere.
            let _ = SetForegroundWindow(owner);
            let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN;
            let id = TrackPopupMenuEx(self.handle, flags.0, at.x, at.y, owner, None);
            let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
            id.0 as usize
        };
        self.commands.get(id.checked_sub(1)?).cloned()
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        let _ = unsafe { DestroyMenu(self.handle) };
    }
}

/// The menu runs its own message loop, so the app state must not be held while it is open.
fn show_menu(owner: HWND) {
    let Some(config) = with_app(|app| app.config.clone()) else { return };
    let Some(command) = Menu::build(&config).ok().and_then(|menu| menu.choose(owner)) else { return };
    match command {
        Command::Exit => {
            let _ = unsafe { DestroyWindow(owner) };
            return;
        }
        Command::Startup(on) => {
            if let Err(e) = registry::set_start_with_windows(on) {
                show_error(&format!("Could not change \"Start with Windows\".\n\n{}", e.message()));
            }
            return;
        }
        _ => {}
    }
    with_app(|app| {
        match command {
            Command::Unit(unit) => app.config.unit = unit,
            Command::Adapter(guid) => app.config.adapter = guid,
            Command::ResetPosition => app.config.offset = 0,
            Command::Interval(seconds) => {
                app.config.interval = seconds;
                app.start_timer();
            }
            Command::Startup(_) | Command::Exit => {}
        }
        app.save();
        app.refresh();
    });
}

fn show_error(text: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(text), w!("Speed Monitor Pro Max"), MB_OK | MB_ICONERROR) };
}

/// Explorer broadcasts this when it has (re)built the taskbar.
fn taskbar_created() -> u32 {
    static ID: OnceLock<u32> = OnceLock::new();
    *ID.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

extern "system" fn controller_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            with_app(App::tick);
        }
        MSG_REFRESH => {
            with_app(App::refresh);
        }
        MSG_MENU => show_menu(hwnd),
        MSG_RESET => {
            with_app(|app| {
                app.config.offset = 0;
                app.save();
                app.refresh();
            });
        }
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => {
            // These are broadcasts that may arrive mid-call, so handle them later.
            if msg == taskbar_created() || matches!(msg, WM_SETTINGCHANGE | WM_DISPLAYCHANGE) {
                let _ = unsafe { PostMessageW(Some(hwnd), MSG_REFRESH, WPARAM(0), LPARAM(0)) };
            }
            return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
        }
    }
    LRESULT(0)
}

extern "system" fn widget_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            with_app(App::start_drag);
            unsafe { SetCapture(hwnd) };
        }
        WM_MOUSEMOVE => {
            with_app(App::move_drag);
        }
        WM_LBUTTONUP => {
            with_app(App::end_drag);
            let _ = unsafe { ReleaseCapture() };
        }
        WM_CAPTURECHANGED => {
            with_app(App::end_drag);
        }
        WM_RBUTTONUP => {
            if let Some(controller) = with_app(|app| app.controller) {
                let _ = unsafe { PostMessageW(Some(controller), MSG_MENU, WPARAM(0), LPARAM(0)) };
            }
        }
        // Passing this on would open the taskbar's own menu as well.
        WM_CONTEXTMENU => {}
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

fn run() -> Result<()> {
    unsafe {
        let _only_one = CreateMutexW(None, false, w!(r"Local\SpeedMonitorProMax"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(running) = FindWindowW(CONTROLLER_CLASS, None) {
                let _ = PostMessageW(Some(running), MSG_RESET, WPARAM(0), LPARAM(0));
            }
            return Ok(());
        }

        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let classes: [(PCWSTR, WNDPROC); 2] =
            [(CONTROLLER_CLASS, Some(controller_proc)), (widget::CLASS, Some(widget_proc))];
        for (name, proc) in classes {
            let class = WNDCLASSW {
                lpfnWndProc: proc,
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: name,
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(windows::core::Error::from_thread());
            }
        }

        // A hidden but ordinary window: message-only windows do not get broadcasts.
        let controller = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CONTROLLER_CLASS,
            w!("Speed Monitor Pro Max"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )?;

        registry::repair_startup_path();
        let mut app = App {
            config: Config::load(),
            controller,
            sampler: Sampler::default(),
            rate: None,
            widget: None,
            drag: None,
        };
        app.start_timer();
        app.tick();
        APP.set(Some(app));

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        // Take the widget out of the taskbar before leaving.
        drop(APP.take());
        Ok(())
    }
}

fn main() {
    if let Err(e) = run() {
        show_error(&format!("Speed Monitor Pro Max could not start.\n\n{}", e.message()));
    }
}
