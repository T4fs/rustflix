//! The server, the window around the page, and the icon beside the clock.

use crate::view::View;
use rustflix::{
    config::Config,
    server::{Server, tie_children_to_this_process},
};
use std::{cell::RefCell, ffi::c_void, path::PathBuf, process::Command, sync::Mutex, time::Duration};
use tokio::{net::TcpListener, sync::oneshot};
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;
use windows::{
    Win32::{
        Foundation::{COLORREF, ERROR_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute},
            Gdi::{BeginPaint, CreateSolidBrush, EndPaint, GetMonitorInfoW, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, MonitorFromWindow, PAINTSTRUCT},
        },
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
            LibraryLoader::GetModuleHandleW,
            Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW},
            Threading::CreateMutexW,
        },
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, GetDpiForWindow, SetProcessDpiAwarenessContext},
            Shell::{NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW},
            WindowsAndMessaging::*,
        },
    },
    core::{HSTRING, PCWSTR, w},
};

const CLASS: PCWSTR = w!("RustflixWindow");
/// The colour of the page, so window, frame and page look like one piece.
const DARK: COLORREF = COLORREF(0x000a_0808);
const WM_TRAY: u32 = WM_APP + 1;
/// The server is ready; the port is in `wparam`, and `lparam` is 1 when another Rustflix program runs it.
const WM_READY: u32 = WM_APP + 2;
const WM_FAILED: u32 = WM_APP + 3;
/// Sent by a second start of the app.
pub const WM_SHOW: u32 = WM_APP + 4;

const OPEN: usize = 1;
const DEVICES: usize = 2;
const AUTOSTART: usize = 3;
const QUIT: usize = 4;

struct State {
    data: PathBuf,
    address: String,
    /// False when the page comes from a Rustflix that was already running.
    hosting: bool,
    hidden: bool,
    view: Option<View>,
    /// Size and place of the window before it filled the screen.
    before_full: Option<(WINDOWPLACEMENT, i32)>,
    stop: Option<oneshot::Sender<()>>,
    server: Option<std::thread::JoinHandle<()>>,
    problem: String,
    taskbar_created: u32,
}

thread_local!(static STATE: RefCell<Option<State>> = const { RefCell::new(None) });

fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok()?.as_mut().map(f))
}

static PROBLEM: Mutex<String> = Mutex::new(String::new());

pub fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    if already_running() {
        return;
    }
    let cfg = config();
    log_to_file(&cfg);
    tie_children_to_this_process();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let window = match create_window(&cfg.data_dir.join("window.txt")) {
        Ok(w) => w,
        Err(e) => {
            message(&format!("Rustflix could not open its window: {e}"));
            return;
        }
    };
    let (stop, stopped) = oneshot::channel();
    let state = State {
        data: cfg.data_dir.clone(),
        address: String::new(),
        hosting: true,
        // Started together with Windows: only the icon.
        hidden: std::env::args().any(|a| a == "--hidden"),
        view: None,
        before_full: None,
        stop: Some(stop),
        server: Some(serve(cfg, window, stopped)),
        problem: String::new(),
        taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
    };
    let hidden = state.hidden;
    STATE.with(|s| *s.borrow_mut() = Some(state));
    if !hidden {
        unsafe {
            let _ = ShowWindow(window, SW_SHOW);
        }
    }
    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    // Conversions are stopped and their files deleted before the program ends.
    let ending = STATE.with(|s| s.borrow_mut().take());
    if let Some(state) = ending {
        if let Some(stop) = state.stop {
            let _ = stop.send(());
        }
        if let Some(server) = state.server {
            let _ = server.join();
        }
    }
}

/// The settings file may lie in the current folder or beside the program. Without one, the data goes where Windows keeps
/// the data of apps.
fn config() -> Config {
    let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("rustflix.env")));
    let files: Vec<PathBuf> = [Some(PathBuf::from("rustflix.env")), beside].into_iter().flatten().collect();
    let home = std::env::var_os("LOCALAPPDATA").map_or_else(|| PathBuf::from("data"), |p| PathBuf::from(p).join("Rustflix"));
    Config::load_from(&files, home)
}

/// Without a console, messages go to a file that starts anew each time.
fn log_to_file(cfg: &Config) {
    let _ = std::fs::create_dir_all(&cfg.data_dir);
    let Ok(file) = std::fs::File::create(cfg.data_dir.join("rustflix.log")) else { return };
    let filter = EnvFilter::try_from_env("RUSTFLIX_LOG").unwrap_or_else(|_| EnvFilter::new("rustflix=info,warn,chromiumoxide=off"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).with_target(false).with_ansi(false).with_writer(Mutex::new(file)).try_init();
}

/// A second double click brings the first window to the front.
fn already_running() -> bool {
    unsafe {
        let mutex = CreateMutexW(None, false, w!("Local\\RustflixApp"));
        let first = GetLastError() != ERROR_ALREADY_EXISTS;
        // Held until the program ends.
        std::mem::forget(mutex);
        if first {
            return false;
        }
        for _ in 0..50 {
            if let Ok(window) = FindWindowW(CLASS, None) {
                let mut process = 0;
                GetWindowThreadProcessId(window, Some(&mut process));
                let _ = AllowSetForegroundWindow(process);
                let _ = PostMessageW(Some(window), WM_SHOW, WPARAM(0), LPARAM(0));
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        true
    }
}

fn message(text: &str) {
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), w!("Rustflix"), MB_OK | MB_ICONWARNING);
    }
}

// ---- the server -----------------------------------------------------------------------------------------------------

enum Port {
    Free(TcpListener),
    /// Another Rustflix answers here.
    Rustflix(u16),
}

/// The wanted port, or the next one that is free. Other programs like 8080 too.
async fn find_port(cfg: &Config) -> Result<Port, String> {
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(3)).build().map_err(|e| e.to_string())?;
    for port in cfg.port..=cfg.port.saturating_add(20) {
        let taken = tokio::time::timeout(Duration::from_millis(400), tokio::net::TcpStream::connect(("127.0.0.1", port))).await;
        if matches!(taken, Ok(Ok(_))) {
            let answer = client.get(format!("http://127.0.0.1:{port}/api/settings")).send().await;
            let text = match answer {
                Ok(r) => r.text().await.unwrap_or_default(),
                Err(_) => String::new(),
            };
            if text.contains("\"playback_mode\"") && text.contains("\"on_this_pc\"") {
                return Ok(Port::Rustflix(port));
            }
            continue;
        }
        if let Ok(listener) = TcpListener::bind((cfg.host.as_str(), port)).await {
            return Ok(Port::Free(listener));
        }
    }
    Err(format!("No free port between {} and {}", cfg.port, cfg.port.saturating_add(20)))
}

/// Runs the server on threads of its own and tells the window when it is ready.
fn serve(cfg: Config, window: HWND, stopped: oneshot::Receiver<()>) -> std::thread::JoinHandle<()> {
    let window = window.0 as isize;
    let tell = move |what: u32, port: usize, other: isize| unsafe {
        let _ = PostMessageW(Some(HWND(window as *mut c_void)), what, WPARAM(port), LPARAM(other));
    };
    std::thread::spawn(move || {
        let failed = |e: String| {
            warn!("{e}");
            if let Ok(mut p) = PROBLEM.lock() {
                *p = e;
            }
            tell(WM_FAILED, 0, 0);
        };
        let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
            Ok(r) => r,
            Err(e) => return failed(e.to_string()),
        };
        runtime.block_on(async move {
            let listener = match find_port(&cfg).await {
                Ok(Port::Free(l)) => l,
                Ok(Port::Rustflix(port)) => {
                    info!("Using the Rustflix that already runs on port {port}");
                    return tell(WM_READY, port as usize, 1);
                }
                Err(e) => return failed(e),
            };
            match Server::start_on(cfg, listener).await {
                Ok(server) => {
                    info!("Ready at http://localhost:{}", server.port);
                    tell(WM_READY, server.port as usize, 0);
                    let stop = async {
                        let _ = stopped.await;
                    };
                    if let Err(e) = server.run(stop).await {
                        failed(e.to_string());
                    }
                }
                Err(e) => failed(e.to_string()),
            }
        });
    })
}

// ---- the window -----------------------------------------------------------------------------------------------------

fn instance() -> HINSTANCE {
    unsafe { GetModuleHandleW(None) }.map(Into::into).unwrap_or_default()
}

/// The icon in the program file, in the wanted size.
fn icon(size: i32) -> HICON {
    #[allow(clippy::manual_dangling_ptr)]
    let name = PCWSTR(1 as *const u16);
    unsafe { LoadImageW(Some(instance()), name, IMAGE_ICON, size, size, LR_DEFAULTCOLOR) }.map(|h| HICON(h.0)).unwrap_or_default()
}

fn scaled(points: i32, dpi: u32) -> i32 {
    points * dpi as i32 / 96
}

/// Where the window was the last time, as long as that place still exists, or else the middle of the main screen.
fn first_place(saved: Option<[i32; 4]>) -> RECT {
    unsafe {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if let Some([x, y, w, h]) = saved {
            let monitor = MonitorFromPoint(POINT { x: x + w / 2, y: y + 40 }, windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONULL);
            if !monitor.is_invalid() && w > 300 && h > 300 {
                return RECT { left: x, top: y, right: x + w, bottom: y + h };
            }
        }
        let _ = GetMonitorInfoW(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), &mut info);
        let (dpi, work) = (GetDpiForSystem(), info.rcWork);
        let (wide, high) = (work.right - work.left, work.bottom - work.top);
        let (w, h) = (scaled(1320, dpi).min(wide * 92 / 100), scaled(840, dpi).min(high * 92 / 100));
        let (left, top) = (work.left + (wide - w) / 2, work.top + (high - h) / 2);
        RECT { left, top, right: left + w, bottom: top + h }
    }
}

fn create_window(place: &std::path::Path) -> windows::core::Result<HWND> {
    let saved = std::fs::read_to_string(place).ok();
    let numbers: Vec<i32> = saved.iter().flat_map(|t| t.split_whitespace()).filter_map(|n| n.parse().ok()).collect();
    let r = first_place(numbers.get(..4).and_then(|n| n.try_into().ok()));
    unsafe {
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(on_message),
            hInstance: instance(),
            hIcon: icon(GetSystemMetrics(SM_CXICON)),
            hIconSm: icon(GetSystemMetrics(SM_CXSMICON)),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: CreateSolidBrush(DARK),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&class);
        let window = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            CLASS,
            w!("Rustflix"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            None,
            None,
            Some(instance()),
            None,
        )?;
        // A dark frame in the colour of the page; older versions of Windows ignore the colour.
        let (on, dark) = (1_i32, DARK);
        let _ = DwmSetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const on).cast(), 4);
        let _ = DwmSetWindowAttribute(window, DWMWA_CAPTION_COLOR, (&raw const dark).cast(), 4);
        if numbers.get(4) == Some(&1) {
            let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            let _ = GetWindowPlacement(window, &mut p);
            p.showCmd = SW_HIDE.0 as u32;
            p.flags = WPF_RESTORETOMAXIMIZED;
            let _ = SetWindowPlacement(window, &p);
        }
        Ok(window)
    }
}

fn save_place(window: HWND) {
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    let maximized = unsafe { GetWindowPlacement(window, &mut p).is_ok() && IsZoomed(window).as_bool() };
    let r = p.rcNormalPosition;
    let text = format!("{} {} {} {} {}", r.left, r.top, r.right - r.left, r.bottom - r.top, i32::from(maximized));
    with(|s| {
        if s.before_full.is_none() {
            let _ = std::fs::write(s.data.join("window.txt"), text);
        }
    });
}

/// Opens the page in the window, or in the ordinary browser where Windows lacks the part that shows pages in apps.
pub fn show(window: HWND, path: &str) {
    let Some((address, data, hidden)) = with(|s| (s.address.clone(), s.data.clone(), std::mem::take(&mut s.hidden))) else { return };
    if address.is_empty() || hidden {
        return;
    }
    let url = format!("{address}{path}");
    unsafe {
        let _ = ShowWindow(window, if IsIconic(window).as_bool() { SW_RESTORE } else { SW_SHOW });
        let _ = SetForegroundWindow(window);
    }
    let open = with(|s| s.view.clone()).flatten();
    match open {
        Some(view) => {
            if path != "/" {
                view.go(&url);
            }
            view.focus();
        }
        None => match View::open(window, &data.join("window"), &url) {
            Ok(view) => {
                with(|s| s.view = Some(view));
            }
            Err(e) => {
                warn!("No window for the page ({e}); using the browser");
                in_browser(window, &url);
            }
        },
    }
}

pub fn in_browser(window: HWND, url: &str) {
    unsafe {
        let _ = ShowWindow(window, SW_HIDE);
    }
    open_outside(url);
}

/// Explorer opens the address in the usual browser, which then does not end together with Rustflix.
pub fn open_outside(url: &str) {
    if url.starts_with("http://") || url.starts_with("https://") {
        let _ = Command::new("explorer.exe").arg(url).spawn();
    }
}

/// A video fills the whole screen, or stops doing so.
pub fn fill_screen(window: HWND, on: bool) {
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_STYLE);
        let frame = WS_OVERLAPPEDWINDOW.0 as isize;
        let is_full = with(|s| s.before_full.is_some()).unwrap_or(false);
        if on && !is_full {
            let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetWindowPlacement(window, &mut p).is_err() || !GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut info).as_bool() {
                return;
            }
            with(|s| s.before_full = Some((p, 0)));
            let m = info.rcMonitor;
            SetWindowLongPtrW(window, GWL_STYLE, style & !frame);
            let _ = SetWindowPos(window, Some(HWND_TOP), m.left, m.top, m.right - m.left, m.bottom - m.top, SWP_NOOWNERZORDER | SWP_FRAMECHANGED);
        } else if !on && is_full {
            let before = with(|s| s.before_full.take()).flatten();
            SetWindowLongPtrW(window, GWL_STYLE, style | frame);
            if let Some((p, _)) = before {
                let _ = SetWindowPlacement(window, &p);
            }
            let _ = SetWindowPos(window, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED);
        }
    }
}

pub fn is_full() -> bool {
    with(|s| s.before_full.is_some()).unwrap_or(false)
}

/// The logo on the dark window, until the page is there.
fn paint(window: HWND) {
    let mut ps = PAINTSTRUCT::default();
    unsafe {
        let dc = BeginPaint(window, &mut ps);
        let mut r = RECT::default();
        let _ = GetClientRect(window, &mut r);
        let size = scaled(112, GetDpiForWindow(window));
        let logo = icon(256);
        if !logo.is_invalid() {
            let _ = DrawIconEx(dc, (r.right - size) / 2, (r.bottom - size) / 2, logo, size, size, 0, None, DI_NORMAL);
            let _ = DestroyIcon(logo);
        }
        let _ = EndPaint(window, &ps);
    }
}

extern "system" fn on_message(window: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_READY => {
            with(|s| {
                s.address = format!("http://localhost:{}", wparam.0);
                s.hosting = lparam.0 == 0;
            });
            if lparam.0 == 0 {
                tray(window, NIM_ADD, None);
            }
            show(window, "/");
        }
        WM_FAILED => {
            let why = PROBLEM.lock().map(|p| p.clone()).unwrap_or_default();
            with(|s| s.problem.clone_from(&why));
            message(&format!("Rustflix could not start.\n\n{why}"));
            unsafe {
                let _ = DestroyWindow(window);
            }
        }
        WM_SHOW => {
            with(|s| s.hidden = false);
            show(window, "/");
        }
        WM_TRAY => match lparam.0 as u32 & 0xffff {
            WM_LBUTTONUP => {
                with(|s| s.hidden = false);
                show(window, "/");
            }
            WM_RBUTTONUP => menu(window),
            _ => {}
        },
        WM_COMMAND => match wparam.0 & 0xffff {
            OPEN => show(window, "/"),
            DEVICES => show(window, "/settings/devices"),
            AUTOSTART => set_autostart(!autostart()),
            QUIT => unsafe {
                let _ = DestroyWindow(window);
            },
            _ => {}
        },
        WM_PAINT => paint(window),
        WM_SIZE => {
            if let Some(view) = with(|s| s.view.clone()).flatten() {
                view.fit();
                view.visible(wparam.0 as u32 != SIZE_MINIMIZED);
            } else {
                unsafe {
                    let _ = InvalidateRect(Some(window), None, true);
                }
            }
        }
        WM_MOVE => {
            if let Some(view) = with(|s| s.view.clone()).flatten() {
                view.moved();
            }
        }
        WM_SETFOCUS => {
            if let Some(view) = with(|s| s.view.clone()).flatten() {
                view.focus();
            }
        }
        WM_DPICHANGED => {
            // Windows proposes the size that looks the same on the other screen.
            let r = unsafe { &*(lparam.0 as *const RECT) };
            unsafe {
                let _ = SetWindowPos(window, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
        WM_GETMINMAXINFO => {
            let info = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
            let dpi = unsafe { GetDpiForWindow(window) }.max(96);
            info.ptMinTrackSize = POINT { x: scaled(380, dpi), y: scaled(480, dpi) };
        }
        WM_CLOSE => {
            save_place(window);
            // The page is closed for good: a hidden window would go on playing, and it needs a lot of memory.
            fill_screen(window, false);
            if let Some(view) = with(|s| s.view.take()).flatten() {
                view.close();
            }
            let hosting = with(|s| s.hosting && !s.address.is_empty()).unwrap_or(false);
            unsafe {
                if hosting {
                    let _ = ShowWindow(window, SW_HIDE);
                    explain_once(window);
                } else {
                    let _ = DestroyWindow(window);
                }
            }
        }
        WM_DESTROY => {
            if let Some(view) = with(|s| s.view.take()).flatten() {
                view.close();
            }
            tray(window, NIM_DELETE, None);
            unsafe { PostQuitMessage(0) };
        }
        _ => {
            // The taskbar was restarted and has forgotten the icon.
            if with(|s| msg == s.taskbar_created && s.hosting && !s.address.is_empty()).unwrap_or(false) {
                tray(window, NIM_ADD, None);
            }
            return unsafe { DefWindowProcW(window, msg, wparam, lparam) };
        }
    }
    LRESULT(0)
}

// ---- the icon beside the clock --------------------------------------------------------------------------------------

fn tray(window: HWND, what: windows::Win32::UI::Shell::NOTIFY_ICON_MESSAGE, info: Option<&str>) {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
        uCallbackMessage: WM_TRAY,
        hIcon: icon(unsafe { GetSystemMetrics(SM_CXSMICON) }),
        ..Default::default()
    };
    let write = |to: &mut [u16], text: &str| {
        let room = to.len() - 1;
        for (slot, unit) in to.iter_mut().zip(text.encode_utf16().take(room).chain([0])) {
            *slot = unit;
        }
    };
    write(&mut data.szTip, "Rustflix is running");
    if let Some(text) = info {
        data.uFlags |= NIF_INFO;
        write(&mut data.szInfoTitle, "Rustflix keeps running");
        write(&mut data.szInfo, text);
    }
    unsafe {
        let _ = Shell_NotifyIconW(what, &data);
    }
}

/// Said only the first time the window is closed.
fn explain_once(window: HWND) {
    let Some(mark) = with(|s| s.data.join("window.told")) else { return };
    if !mark.exists() {
        let _ = std::fs::write(mark, "");
        tray(window, NIM_MODIFY, Some("Your other devices can go on watching. Click the star beside the clock to open Rustflix again, or right-click it to quit."));
    }
}

fn menu(window: HWND) {
    let address = rustflix::discovery::lan_ip().and_then(|ip| with(|s| s.address.replace("http://localhost", &ip.to_string())));
    let devices = address.map_or_else(|| "Watch on another screen".to_string(), |a| format!("Other screens open  {a}"));
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let _ = AppendMenuW(menu, MF_STRING, OPEN, w!("Open Rustflix"));
        let _ = AppendMenuW(menu, MF_STRING, DEVICES, &HSTRING::from(devices));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING | if autostart() { MF_CHECKED } else { MF_UNCHECKED }, AUTOSTART, w!("Start with Windows"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, QUIT, w!("Quit Rustflix"));
        let _ = SetMenuDefaultItem(menu, OPEN as u32, 0);
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        // Without this the menu would stay open after a click elsewhere.
        let _ = SetForegroundWindow(window);
        let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON, at.x, at.y, None, window, None);
        let _ = DestroyMenu(menu);
    }
}

// ---- start with Windows ---------------------------------------------------------------------------------------------

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

fn start_command() -> String {
    std::env::current_exe().map(|p| format!("\"{}\" --hidden", p.display())).unwrap_or_default()
}

fn autostart() -> bool {
    let mut text = [0_u16; 1024];
    let mut bytes = size_of_val(&text) as u32;
    let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, w!("Rustflix"), RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut bytes)) };
    found.is_ok() && String::from_utf16_lossy(&text[..(bytes as usize / 2).saturating_sub(1)]) == start_command()
}

fn set_autostart(on: bool) {
    let result = unsafe {
        if on {
            let text: Vec<u16> = start_command().encode_utf16().chain([0]).collect();
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("Rustflix"), REG_SZ.0, Some(text.as_ptr().cast()), (text.len() * 2) as u32)
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("Rustflix"))
        }
    };
    if result.is_err() {
        message("Windows did not accept this change.");
    }
}
