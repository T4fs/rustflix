//! The page inside the window, drawn by WebView2, the part of Microsoft Edge that comes with Windows.

use crate::app;
use std::{path::Path, sync::mpsc};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, ContainsFullScreenElementChangedEventHandler, ContextMenuRequestedEventHandler,
    CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    DocumentTitleChangedEventHandler, Microsoft::Web::WebView2::Win32::*, NewWindowRequestedEventHandler, take_pwstr,
};
use windows::{
    Win32::{
        Foundation::{E_POINTER, HWND, RECT},
        UI::{
            Input::KeyboardAndMouse::{VK_ESCAPE, VK_F11},
            WindowsAndMessaging::{GetClientRect, SetWindowTextW},
        },
    },
    core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR},
};

#[derive(Clone)]
pub struct View {
    window: HWND,
    controller: ICoreWebView2Controller,
    page: ICoreWebView2,
}

fn text(read: impl FnOnce(*mut PWSTR) -> windows::core::Result<()>) -> String {
    let mut value = PWSTR::null();
    if read(&mut value).is_ok() { take_pwstr(value) } else { String::new() }
}

fn yes(read: impl FnOnce(*mut BOOL) -> windows::core::Result<()>) -> bool {
    let mut value = BOOL::default();
    read(&mut value).is_ok() && value.as_bool()
}

impl View {
    /// Fails where WebView2 is missing, as on some older installations of Windows 10.
    pub fn open(window: HWND, data: &Path, url: &str) -> Result<Self, String> {
        Self::create(window, data, url).map_err(|e| format!("{e:?}"))
    }

    fn create(window: HWND, data: &Path, url: &str) -> webview2_com::Result<Self> {
        let options = CoreWebView2EnvironmentOptions::default();
        // The next episode starts by itself, also when nobody has touched the page for a while.
        unsafe { options.set_additional_browser_arguments("--autoplay-policy=no-user-gesture-required".into()) };
        let options: ICoreWebView2EnvironmentOptions = options.into();
        let folder = HSTRING::from(data.as_os_str());

        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
            Box::new(move |done| unsafe {
                CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &folder, &options, &done).map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(move |error, environment| {
                error?;
                let _ = tx.send(environment);
                Ok(())
            }),
        )?;
        let environment = rx.try_recv().ok().flatten().ok_or_else(|| windows::core::Error::from(E_POINTER))?;

        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |done| unsafe { environment.CreateCoreWebView2Controller(window, &done).map_err(webview2_com::Error::WindowsError) }),
            Box::new(move |error, controller| {
                error?;
                let _ = tx.send(controller);
                Ok(())
            }),
        )?;
        let controller: ICoreWebView2Controller = rx.try_recv().ok().flatten().ok_or_else(|| windows::core::Error::from(E_POINTER))?;

        let page = unsafe { controller.CoreWebView2()? };
        let view = Self { window, controller, page };
        view.set_up()?;
        view.fit();
        view.go(url);
        Ok(view)
    }

    fn set_up(&self) -> windows::core::Result<()> {
        let window = self.window;
        let mut token = 0;
        unsafe {
            if let Ok(c) = self.controller.cast::<ICoreWebView2Controller2>() {
                // Dark from the first moment instead of a white flash.
                c.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 255, R: 8, G: 8, B: 10 })?;
            }
            let settings = self.page.Settings()?;
            settings.SetIsStatusBarEnabled(false)?;
            settings.SetAreDevToolsEnabled(false)?;

            let title = DocumentTitleChangedEventHandler::create(Box::new(move |page, _| {
                if let Some(page) = page {
                    let _ = SetWindowTextW(window, &HSTRING::from(text(|v| page.DocumentTitle(v))));
                }
                Ok(())
            }));
            self.page.add_DocumentTitleChanged(&title, &mut token)?;

            let full = ContainsFullScreenElementChangedEventHandler::create(Box::new(move |page, _| {
                if let Some(page) = page {
                    app::fill_screen(window, yes(|v| page.ContainsFullScreenElement(v)));
                }
                Ok(())
            }));
            self.page.add_ContainsFullScreenElementChanged(&full, &mut token)?;

            // Anything that wants a window of its own belongs in the ordinary browser.
            let outside = NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    args.SetHandled(true)?;
                    app::open_outside(&text(|v| args.Uri(v)));
                }
                Ok(())
            }));
            self.page.add_NewWindowRequested(&outside, &mut token)?;

            // The menu of the browser only where it helps: for pasting an address.
            if let Ok(page) = self.page.cast::<ICoreWebView2_11>() {
                let menu = ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let target = args.ContextMenuTarget()?;
                        args.SetHandled(!yes(|v| target.IsEditable(v)))?;
                    }
                    Ok(())
                }));
                page.add_ContextMenuRequested(&menu, &mut token)?;
            }

            let keys = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let (mut key, mut kind) = (0, COREWEBVIEW2_KEY_EVENT_KIND::default());
                args.VirtualKey(&mut key)?;
                args.KeyEventKind(&mut kind)?;
                if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN {
                    if key == u32::from(VK_F11.0) {
                        args.SetHandled(true)?;
                        app::fill_screen(window, !app::is_full());
                    } else if key == u32::from(VK_ESCAPE.0) && app::is_full() {
                        // Not handled: a video in full screen has to hear it as well.
                        app::fill_screen(window, false);
                    }
                }
                Ok(())
            }));
            self.controller.add_AcceleratorKeyPressed(&keys, &mut token)?;
        }
        Ok(())
    }

    pub fn go(&self, url: &str) {
        let _ = unsafe { self.page.Navigate(&HSTRING::from(url)) };
    }

    pub fn fit(&self) {
        let mut r = RECT::default();
        unsafe {
            if GetClientRect(self.window, &mut r).is_ok() && r.right > 0 {
                let _ = self.controller.SetBounds(r);
            }
        }
    }

    /// Menus and lists of the page open in the right place only when it knows that the window has moved.
    pub fn moved(&self) {
        let _ = unsafe { self.controller.NotifyParentWindowPositionChanged() };
    }

    pub fn visible(&self, on: bool) {
        let _ = unsafe { self.controller.SetIsVisible(on) };
    }

    pub fn focus(&self) {
        let _ = unsafe { self.controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
    }

    pub fn close(&self) {
        let _ = unsafe { self.controller.Close() };
    }
}
