//! WebView2 specifics (Windows): shortcuts, request filtering, popups and
//! page messages, the page context menu, favicons, crashes and the DevTools
//! protocol. All of it runs on the UI thread, inside `with_webview`.

#![allow(unsafe_code)]

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use dsurf_engine::{EngineEvent, FilterDecision, ResourceKind, TabId, WindowId, validate_url};
use serde_json::{Value, json};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    AcceleratorKeyPressedEventHandler, AddScriptToExecuteOnDocumentCreatedCompletedHandler,
    BytesReceivedChangedEventHandler, CallDevToolsProtocolMethodCompletedHandler, CoTaskMemPWSTR,
    ContextMenuRequestedEventHandler, CoreWebView2EnvironmentOptions,
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    CustomItemSelectedEventHandler, DevToolsProtocolEventReceivedEventHandler,
    DownloadStartingEventHandler, FaviconChangedEventHandler, GetFaviconCompletedHandler,
    GetNonDefaultPermissionSettingsCompletedHandler, NavigationCompletedEventHandler,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler, ProcessFailedEventHandler,
    SaveFileSecurityCheckStartingEventHandler, SetPermissionStateCompletedHandler,
    SourceChangedEventHandler, WebMessageReceivedEventHandler, WebResourceRequestedEventHandler,
    WindowCloseRequestedEventHandler,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
};
use windows_core::{BOOL, HSTRING, Interface, PWSTR};

use super::{KeyPress, LINK_MENU, NavCheck, PAGE_MENU, Shared};
use crate::test_hosts;

/// Shortest time between two progress reports of one download.
const PROGRESS_EVERY: Duration = Duration::from_millis(500);

thread_local! {
    /// UI views already hooked (their page-load callback runs per load).
    static UI_HOOKED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    /// dsurf's own pages shown as tabs (Start, Settings…), by view label.
    static UI_TABS: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

pub(crate) fn message_box(text: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            &HSTRING::from("dsurf"),
            MB_OK | MB_ICONERROR,
        );
    }
}

/// End the WebView2 processes an earlier dsurf left behind on the data
/// folders in `root`: their parent is gone, and they lock the folder. A
/// process that still has its parent (another dsurf) is never touched.
/// Returns how many were ended.
pub(crate) fn end_leftovers(root: &std::path::Path) -> usize {
    use std::collections::HashMap;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, TerminateProcess,
    };
    const VIEW: &str = "msedgewebview2.exe";
    let mut all: HashMap<u32, (u32, String)> = HashMap::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return 0;
        };
        let mut e = PROCESSENTRY32W {
            dwSize: u32::try_from(size_of::<PROCESSENTRY32W>()).unwrap_or(0),
            ..Default::default()
        };
        let mut more = Process32FirstW(snap, &raw mut e).is_ok();
        while more {
            let end = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            let name = String::from_utf16_lossy(&e.szExeFile[..end]).to_lowercase();
            all.insert(e.th32ProcessID, (e.th32ParentProcessID, name));
            more = Process32NextW(snap, &raw mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    // The folder as the command line names it: `--user-data-dir="<root>\UI\…`.
    let mut folder = root.to_string_lossy().to_lowercase();
    if !folder.ends_with('\\') {
        folder.push('\\');
    }
    let mut ended = 0;
    for (pid, (parent, name)) in &all {
        if name != VIEW || all.contains_key(parent) {
            continue;
        }
        unsafe {
            let Ok(h) = OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE,
                false,
                *pid,
            ) else {
                continue;
            };
            let ours = command_line(h).is_some_and(|c| c.to_lowercase().contains(&folder));
            if ours && TerminateProcess(h, 1).is_ok() {
                ended += 1;
            }
            let _ = CloseHandle(h);
        }
    }
    ended
}

/// The command line a process was started with.
fn command_line(process: windows::Win32::Foundation::HANDLE) -> Option<String> {
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQueryInformationProcess(
            process: windows::Win32::Foundation::HANDLE,
            class: u32,
            info: *mut core::ffi::c_void,
            len: u32,
            used: *mut u32,
        ) -> i32;
    }
    /// `ProcessCommandLineInformation`: a UNICODE_STRING, then its text.
    const COMMAND_LINE: u32 = 60;
    let mut buf = vec![0u64; 16 * 1024];
    let mut used = 0;
    let ok = unsafe {
        NtQueryInformationProcess(
            process,
            COMMAND_LINE,
            buf.as_mut_ptr().cast(),
            u32::try_from(buf.len() * 8).ok()?,
            &raw mut used,
        )
    };
    if ok < 0 {
        return None;
    }
    let bytes = usize::try_from(buf[0] & 0xFFFF).ok()?;
    let text: Vec<u16> = buf
        .iter()
        .skip(2)
        .flat_map(|w| {
            let b = w.to_le_bytes();
            [0, 2, 4, 6].map(|i| u16::from_le_bytes([b[i], b[i + 1]]))
        })
        .take(bytes / 2)
        .collect();
    Some(String::from_utf16_lossy(&text))
}

thread_local! {
    /// Holds the pages' WebView2 processes until the first page view is made.
    static WARM: RefCell<Option<ICoreWebView2Controller>> = const { RefCell::new(None) };
}

/// How long the warm-up view is kept (the first page view comes well before).
const WARM_MS: u64 = 6_000;

/// Start the WebView2 processes of the pages in `dir` without waiting for
/// them, so they come up while the window and sidebar are being made (one
/// after the other took ~500 ms longer). The options must be the ones wry
/// uses for page views (`create_environment` in its webview2 module):
/// WebView2 refuses a second set of options on a data folder in use.
pub(crate) fn warm_pages(dir: &std::path::Path, args: &str) {
    use windows::Win32::Globalization::{
        GetUserDefaultUILanguage, LCIDToLocaleName, LOCALE_ALLOW_NEUTRAL_NAMES, MAX_LOCALE_NAME,
    };
    use windows::Win32::UI::WindowsAndMessaging::HWND_MESSAGE;
    let options = CoreWebView2EnvironmentOptions::default();
    let started = unsafe {
        // Nothing else has asked for COM on this thread yet this early.
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        );
        options.set_additional_browser_arguments(args.to_owned());
        options.set_are_browser_extensions_enabled(true);
        let mut lang = [0; MAX_LOCALE_NAME as usize];
        LCIDToLocaleName(
            u32::from(GetUserDefaultUILanguage()),
            Some(&mut lang),
            LOCALE_ALLOW_NEUTRAL_NAMES,
        );
        options.set_language(String::from_utf16_lossy(&lang));
        options.set_scroll_bar_style(COREWEBVIEW2_SCROLLBAR_STYLE_DEFAULT);
        CreateCoreWebView2EnvironmentWithOptions(
            windows_core::PCWSTR::null(),
            &HSTRING::from(dir),
            &ICoreWebView2EnvironmentOptions::from(options),
            &CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(|code, env| {
                super::trace(&format!("[warm] environment {code:?}"));
                let Some(env) = env else { return Ok(()) };
                let made = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                    |code, controller| {
                        super::trace(&format!("[warm] view {code:?}"));
                        if let Some(c) = controller {
                            let _ = c.SetIsVisible(false);
                            WARM.with(|w| *w.borrow_mut() = Some(c));
                            super::post_ui_delayed(WARM_MS, || {
                                if let Some(c) = WARM.with(|w| w.borrow_mut().take()) {
                                    let _ = c.Close();
                                }
                            });
                        }
                        Ok(())
                    },
                ));
                let asked = env.CreateCoreWebView2Controller(HWND_MESSAGE, &made);
                super::trace(&format!("[warm] asked {asked:?}"));
                asked
            })),
        )
    };
    super::trace(&format!("[warm] started {started:?}"));
}

/// DevTools events forwarded to outside agents (`devtools_events`).
const FORWARDED_EVENTS: [&str; 11] = [
    "Page.loadEventFired",
    "Page.frameNavigated",
    "Page.javascriptDialogOpening",
    "Page.fileChooserOpened",
    "Page.downloadWillBegin",
    "Runtime.consoleAPICalled",
    "Runtime.exceptionThrown",
    "Network.requestWillBeSent",
    "Network.responseReceived",
    "Network.loadingFinished",
    "Network.loadingFailed",
];

fn take(mut p: PWSTR) -> String {
    let s = CoTaskMemPWSTR::from(std::mem::replace(&mut p, PWSTR::null()));
    s.to_string()
}

fn string(f: impl FnOnce(*mut PWSTR) -> windows_core::Result<()>) -> String {
    let mut p = PWSTR::null();
    if f(&mut p).is_ok() {
        take(p)
    } else {
        String::new()
    }
}

/// The installed WebView2 runtime version.
pub(crate) fn runtime_version() -> Option<String> {
    let mut p = PWSTR::null();
    unsafe {
        GetAvailableCoreWebView2BrowserVersionString(windows_core::PCWSTR::null(), &mut p).ok()?
    };
    let v = take(p);
    (!v.is_empty()).then_some(v)
}

fn key_press(vk: u32) -> KeyPress {
    // The queued state can miss a modifier when the key arrives from the
    // page's process a moment late; the live state covers that.
    let down =
        |k: u16| unsafe { GetKeyState(i32::from(k)) < 0 || GetAsyncKeyState(i32::from(k)) < 0 };
    press_with(vk, down)
}

/// A key that came through the frame's own message queue: the queued
/// state is in step with it. (The live state can still read a modifier as
/// held just after the PC unlocks, which can turn F5 into Alt+F5.)
fn key_press_queued(vk: u32) -> KeyPress {
    press_with(vk, |k: u16| unsafe { GetKeyState(i32::from(k)) < 0 })
}

fn press_with(vk: u32, down: impl Fn(u16) -> bool) -> KeyPress {
    KeyPress {
        key_code: i32::try_from(vk).unwrap_or(0),
        ctrl: down(VK_CONTROL.0),
        shift: down(VK_SHIFT.0),
        alt: down(VK_MENU.0),
        meta: down(VK_LWIN.0),
    }
}

/// Whether a window of this thread is being moved or sized by the user.
pub(crate) fn in_move_loop() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        GUI_INMOVESIZE, GUITHREADINFO, GetGUIThreadInfo,
    };
    let mut i = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    let thread = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
    unsafe { GetGUIThreadInfo(thread, &mut i) }.is_ok() && i.flags.contains(GUI_INMOVESIZE)
}

/// Whether the window frame itself has the keyboard focus (no view does).
pub(crate) fn frame_has_focus(hwnd: HWND) -> bool {
    let focus = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() };
    focus == hwnd
}

/// Keys that land on dsurf's own window frame (no view has the focus, e.g.
/// right after a pop-up closes) still run shortcuts, and the frame hands
/// the focus straight back to the page.
pub(crate) fn hook_frame(hwnd: HWND, shared: Arc<Shared>, window: WindowId) {
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::{
        WM_KEYDOWN, WM_NCDESTROY, WM_SETFOCUS, WM_SYSKEYDOWN,
    };
    unsafe extern "system" fn proc(
        hwnd: HWND,
        msg: u32,
        wp: WPARAM,
        lp: LPARAM,
        id: usize,
        data: usize,
    ) -> LRESULT {
        // SAFETY: `data` is the box made below, freed on WM_NCDESTROY.
        let (shared, window) = unsafe { &*(data as *const (Arc<Shared>, WindowId)) };
        match msg {
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                let vk = wp.0 as u32;
                if !matches!(vk, 0x10..=0x12 | 0x5B | 0x5C)
                    && shared.accelerator(*window, key_press_queued(vk))
                {
                    return LRESULT(0);
                }
            }
            WM_SETFOCUS => {
                let (shared, window) = (shared.clone(), *window);
                super::post_ui_delayed(30, move || {
                    super::WebEngine { shared }.focus_content(window, true);
                });
            }
            WM_NCDESTROY => unsafe {
                let _ = RemoveWindowSubclass(hwnd, Some(proc), id);
                drop(Box::from_raw(data as *mut (Arc<Shared>, WindowId)));
            },
            _ => {}
        }
        unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
    }
    let data = Box::into_raw(Box::new((shared, window))) as usize;
    unsafe {
        let _ = SetWindowSubclass(hwnd, Some(proc), 0xD5F1, data);
    }
}

/// Browser shortcuts pressed in a view of `window`.
fn hook_keys(controller: &ICoreWebView2Controller, shared: Arc<Shared>, window: WindowId) {
    let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
        let mut vk = 0u32;
        unsafe {
            args.KeyEventKind(&mut kind)?;
            args.VirtualKey(&mut vk)?;
        }
        if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
            && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
        {
            return Ok(());
        }
        // Lone modifiers are never shortcuts.
        if matches!(vk, 0x10..=0x12 | 0x5B | 0x5C) {
            return Ok(());
        }
        if shared.accelerator(window, key_press(vk)) {
            unsafe { args.SetHandled(true)? };
        }
        Ok(())
    }));
    let mut token = 0i64;
    unsafe {
        let _ = controller.add_AcceleratorKeyPressed(&handler, &mut token);
    }
}

/// Hook one of dsurf's own views (once): shortcuts and window dragging by
/// CSS `app-region: drag`.
pub(crate) fn attach_ui(view: &tauri::Webview, shared: Arc<Shared>, window: WindowId) {
    let label = view.label().to_owned();
    if UI_HOOKED.with(|h| !h.borrow_mut().insert(label.clone())) {
        return;
    }
    let sidebar = label.ends_with("-ui");
    let _ = view.with_webview(move |pw| {
        let controller = pw.controller();
        hook_keys(&controller, shared.clone(), window);
        if let Ok(core) = unsafe { controller.CoreWebView2() } {
            apply_motion(&core);
        }
        // Files dropped on the sidebar: the page hands them over with
        // `chrome.webview.postMessageWithAdditionalObjects("dsurf-files",
        // files)`, which carries each file's real path.
        if sidebar && let Ok(core) = unsafe { controller.CoreWebView2() } {
            let s = shared.clone();
            let h = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                if string(|p| unsafe { args.TryGetWebMessageAsString(p) }) != "dsurf-files" {
                    return Ok(());
                }
                let Ok(a2) = args.cast::<ICoreWebView2WebMessageReceivedEventArgs2>() else {
                    return Ok(());
                };
                let Ok(objs) = (unsafe { a2.AdditionalObjects() }) else {
                    return Ok(());
                };
                let mut n = 0u32;
                unsafe { objs.Count(&mut n)? };
                let mut paths = Vec::new();
                for i in 0..n.min(10) {
                    if let Ok(f) = unsafe { objs.GetValueAtIndex(i) }
                        .and_then(|o| o.cast::<ICoreWebView2File>())
                    {
                        let p = string(|x| unsafe { f.Path(x) });
                        if !p.is_empty() {
                            paths.push(p);
                        }
                    }
                }
                if !paths.is_empty() {
                    s.emit(EngineEvent::FilesDropped { window, paths });
                }
                Ok(())
            }));
            let mut token = 0i64;
            unsafe {
                let _ = core.add_WebMessageReceived(&h, &mut token);
            }
        }
        unsafe {
            if let Ok(core) = controller.CoreWebView2()
                && let Ok(settings) = core.Settings()
                && let Ok(s9) = settings.cast::<ICoreWebView2Settings9>()
            {
                let _ = s9.SetIsNonClientRegionSupportEnabled(true);
            }
        }
    });
}

fn kind_of(ctx: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> ResourceKind {
    match ctx {
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => ResourceKind::Document,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => ResourceKind::Stylesheet,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => ResourceKind::Script,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => ResourceKind::Image,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => ResourceKind::Font,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => ResourceKind::Media,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH
        | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST => ResourceKind::Xhr,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => ResourceKind::Ping,
        _ => ResourceKind::Other,
    }
}

fn response(
    env: &ICoreWebView2Environment,
    status: i32,
    reason: &str,
    body: &[u8],
    headers: &str,
) -> Option<ICoreWebView2WebResourceResponse> {
    unsafe {
        let stream = SHCreateMemStream(Some(body));
        env.CreateWebResourceResponse(
            stream.as_ref(),
            status,
            &HSTRING::from(reason),
            &HSTRING::from(headers),
        )
        .ok()
    }
}

/// Hook a tab's page view.
pub(crate) fn attach_tab(
    view: &tauri::Webview,
    shared: Arc<Shared>,
    window: WindowId,
    tab: TabId,
    generation: u64,
    ui: bool,
) {
    let _ = view.with_webview(move |pw| {
        let controller = pw.controller();
        let env = pw.environment();
        let Ok(core) = (unsafe { controller.CoreWebView2() }) else {
            return;
        };
        hook_keys(&controller, shared.clone(), window);
        if ui {
            apply_motion(&core);
        }
        let mut token = 0i64;

        // Committed URL → history and NavigationCommitted.
        let page_background = controller.cast::<ICoreWebView2Controller2>().ok();
        let s = shared.clone();
        let h = SourceChangedEventHandler::create(Box::new(move |sender, args| {
            if let Some(core) = sender {
                let url = string(|p| unsafe { core.Source(p) });
                if s.is_current(tab, generation) {
                    s.on_commit(tab, generation, &url);
                    // A page that changes its own address (pushState: YouTube,
                    // DuckDuckGo) keeps its title, and no title event follows:
                    // give the new history entry the page's title now.
                    let mut new_doc = BOOL(1);
                    if let Some(a) = args {
                        let _ = unsafe { a.IsNewDocument(&mut new_doc) };
                    }
                    if new_doc.as_bool() && !ui && url != "about:blank" {
                        // The page is here: pages without a colour of their
                        // own count on white.
                        if let Some(c) = &page_background {
                            let _ = unsafe {
                                c.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                                    A: 255,
                                    R: 255,
                                    G: 255,
                                    B: 255,
                                })
                            };
                        }
                    }
                    if !new_doc.as_bool() {
                        let title = string(|p| unsafe { core.DocumentTitle(p) });
                        if !title.is_empty() {
                            s.on_title(tab, generation, title);
                        }
                    }
                }
            }
            Ok(())
        }));
        unsafe {
            let _ = core.add_SourceChanged(&h, &mut token);
        }

        // Before a main-frame load: tracking-parameter rewrite, then the
        // early document script (scriptlets, Glance hook).
        let s = shared.clone();
        let h = NavigationStartingEventHandler::create(Box::new(move |sender, args| {
            let (Some(core), Some(args)) = (sender, args) else {
                return Ok(());
            };
            let url = string(|p| unsafe { args.Uri(p) });
            super::trace(&format!(
                "[nav] start tab {} gen {generation} current {} {url}",
                tab.0,
                s.is_current(tab, generation)
            ));
            if !s.is_current(tab, generation) {
                return Ok(());
            }
            s.state().last_browse = Some(std::time::Instant::now());
            if let Some(filter) = &s.config.request_filter
                && let Some(clean) = filter.rewrite_navigation(&url)
                && clean != url
                && validate_url(&clean).is_ok()
            {
                unsafe { args.SetCancel(true)? };
                renavigate(&core, &args, tab, generation, clean);
                return Ok(());
            }
            if super::ui_host::is_ui_url(&url) {
                return Ok(());
            }
            match guard_check(&s, (tab.0, generation), &url, sends_data(&args)) {
                NavCheck::Go => {
                    STOPPED.with(|m| m.borrow_mut().remove(&(tab.0, generation)));
                }
                NavCheck::Secure(to) => {
                    stop_request(tab, generation, &url);
                    unsafe { args.SetCancel(true)? };
                    secure_first(&core, &s, tab, generation, &url, &to);
                    renavigate(&core, &args, tab, generation, to);
                    return Ok(());
                }
                NavCheck::Hold(reason) => {
                    stop_request(tab, generation, &url);
                    unsafe { args.SetCancel(true)? };
                    hold(&core, &s, tab, generation, url, reason);
                    return Ok(());
                }
            }
            let changed = set_doc_script(&core, &s, tab, &s.doc_script_for(&url));
            // A script added now is too late for this document: load it
            // again once the script is in (new loads only; history moves
            // and reloads get it next time).
            let new_document = args
                .cast::<ICoreWebView2NavigationStartingEventArgs3>()
                .ok()
                .and_then(|a| {
                    let mut kind = COREWEBVIEW2_NAVIGATION_KIND::default();
                    unsafe { a.NavigationKind(&mut kind) }.ok().map(|()| kind)
                })
                .is_some_and(|k| k == COREWEBVIEW2_NAVIGATION_KIND_NEW_DOCUMENT);
            super::trace(&format!(
                "[nav] script changed {changed} new doc {new_document}"
            ));
            // Never loop: a page restarted for its script a moment ago
            // loads with whatever script it has now.
            if changed && new_document && !renavigated_lately(tab.0, &url) {
                unsafe { args.SetCancel(true)? };
                renavigate(&core, &args, tab, generation, url);
            }
            Ok(())
        }));
        unsafe {
            let _ = core.add_NavigationStarting(&h, &mut token);
        }
        // A load cancelled above starts again once WebView2 is done with
        // the cancelled one (see `renavigate`).
        let s2 = shared.clone();
        let h = NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
            let (Some(core), Some(args)) = (sender, args) else {
                return Ok(());
            };
            let mut id = 0u64;
            let mut ok = BOOL::default();
            let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
            let _ = unsafe { args.IsSuccess(&mut ok) };
            let _ = unsafe { args.WebErrorStatus(&mut status) };
            super::trace(&format!(
                "[nav] completed tab {} gen {generation} ok {} status {}",
                tab.0,
                ok.as_bool(),
                status.0
            ));
            if unsafe { args.NavigationId(&mut id) }.is_ok() {
                renavigate_now(&core, (tab.0, generation), Some(id));
            }
            secure_done(&core, &s2, tab, generation, ok.as_bool(), status.0);
            Ok(())
        }));
        unsafe {
            let _ = core.add_NavigationCompleted(&h, &mut token);
        }

        // The first page's early script, before it starts loading.
        if !ui {
            let first = shared
                .state()
                .tabs
                .get(&tab)
                .and_then(|t| t.history.get(t.index).map(|e| e.url.clone()))
                .unwrap_or_default();
            if !first.is_empty() && !super::ui_host::is_ui_url(&first) {
                let _ = set_doc_script(&core, &shared, tab, &shared.doc_script_for(&first));
            }
        }

        // Popups: dsurf page messages, Glance, or new tabs.
        let s = shared.clone();
        let h = NewWindowRequestedEventHandler::create(Box::new(move |sender, args| {
            let Some(args) = args else { return Ok(()) };
            unsafe { args.SetHandled(true)? };
            if !s.is_current(tab, generation) {
                return Ok(());
            }
            let url = string(|p| unsafe { args.Uri(p) });
            let name = args
                .cast::<ICoreWebView2NewWindowRequestedEventArgs2>()
                .map(|a| string(|p| unsafe { a.Name(p) }))
                .unwrap_or_default();
            let glance = name == super::GLANCE_TARGET;
            if let Some(channel) = name.strip_prefix("_dsurf_").filter(|_| !glance) {
                s.emit(EngineEvent::PageMessage {
                    tab,
                    channel: channel.chars().take(32).collect(),
                    payload: url.chars().take(4096).collect(),
                });
                return Ok(());
            }
            if !glance && wants_popup_window(&args, &url) {
                // A sign-in popup (window.open with a size, or a blank
                // window the opener fills in): it needs `window.opener`
                // and the returned handle, which a fresh tab would lose
                // (sites then say "popup blocked"). dsurf opens a small
                // window whose page view becomes the popup (Shields,
                // passwords and dsurf's look included).
                super::trace(&format!("[popup] window {url}"));
                defer_popup(&s, tab, sender.as_ref(), &args, url);
                return Ok(());
            }
            if validate_url(&url).is_ok() {
                s.emit(EngineEvent::PopupRequested {
                    tab,
                    url,
                    background: false,
                    glance,
                });
            }
            Ok(())
        }));
        unsafe {
            let _ = core.add_NewWindowRequested(&h, &mut token);
        }

        // window.close() (a popup done signing in).
        let s = shared.clone();
        let h = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
            if s.is_current(tab, generation) {
                let s2 = s.clone();
                super::post_ui(move || s2.emit(EngineEvent::CloseRequested { tab }));
            }
            Ok(())
        }));
        unsafe {
            let _ = core.add_WindowCloseRequested(&h, &mut token);
        }

        // Network: offline test hosts, Shields, agent lite mode.
        let needs_requests = shared.config.request_filter.is_some()
            || shared.config.serve_test_hosts
            || shared.state().tabs.get(&tab).is_some_and(|t| t.lite_mode);
        if needs_requests && !ui {
            let s = shared.clone();
            let env2 = env.clone();
            let h = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                let _timer = FilterTimer(std::time::Instant::now());
                let Some(args) = args else { return Ok(()) };
                let request = unsafe { args.Request()? };
                let url = string(|p| unsafe { request.Uri(p) });
                if !(url.starts_with("http://") || url.starts_with("https://"))
                    || super::ui_host::is_ui_url(&url)
                {
                    return Ok(());
                }
                if s.config.serve_test_hosts && test_hosts::is_test_url(&url) {
                    // Blocked test-host ads still go through the filter below.
                    let blocked = s.config.request_filter.as_ref().is_some_and(|f| {
                        let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
                        unsafe {
                            let _ = args.ResourceContext(&mut ctx);
                        }
                        let kind = kind_of(ctx);
                        let first = first_party(&s, tab, &url, kind);
                        f.check(&url, &first, kind) == FilterDecision::Block
                    });
                    if blocked {
                        count_block(&s, tab);
                        if let Some(r) = response(&env2, 403, "Blocked", b"", "") {
                            unsafe { args.SetResponse(&r)? };
                        }
                        return Ok(());
                    }
                    let t = test_hosts::respond(&url);
                    let mut headers =
                        format!("Content-Type: {}\r\nCache-Control: no-store", t.mime);
                    if let Some(d) = t.disposition {
                        headers.push_str(&format!("\r\nContent-Disposition: {d}"));
                    }
                    if let Some(r) = response(&env2, 200, "OK", &t.body, &headers) {
                        unsafe { args.SetResponse(&r)? };
                    }
                    return Ok(());
                }
                let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
                unsafe { args.ResourceContext(&mut ctx)? };
                let kind = kind_of(ctx);
                if kind == ResourceKind::Document {
                    // WebView2 sends a page's request without waiting for the
                    // answer of NavigationStarting: a load held back there is
                    // stopped here. Frames of dangerous sites too.
                    let held = STOPPED.with(|m| {
                        m.borrow()
                            .get(&(tab.0, generation))
                            .is_some_and(|(u, at)| *u == url && at.elapsed().as_secs() < 5)
                    });
                    let danger = || {
                        s.config
                            .nav_guard
                            .as_ref()
                            .is_some_and(|g| g(&url) == NavCheck::Hold("danger".into()))
                    };
                    super::trace(&format!("[nav] request held {held} {url}"));
                    if held || danger() {
                        if let Some(r) = response(&env2, 403, "Blocked", b"", "") {
                            unsafe { args.SetResponse(&r)? };
                        }
                        return Ok(());
                    }
                }
                let lite = s.state().tabs.get(&tab).is_some_and(|t| t.lite_mode)
                    && matches!(
                        kind,
                        ResourceKind::Image | ResourceKind::Media | ResourceKind::Font
                    );
                let block = lite
                    || (kind != ResourceKind::Document
                        && s.config.request_filter.as_ref().is_some_and(|f| {
                            let first = first_party(&s, tab, &url, kind);
                            f.check(&url, &first, kind) == FilterDecision::Block
                        }));
                if block {
                    if !lite {
                        count_block(&s, tab);
                    }
                    if let Some(r) = response(&env2, 403, "Blocked", b"", "") {
                        unsafe { args.SetResponse(&r)? };
                    }
                }
                Ok(())
            }));
            unsafe {
                let filter = HSTRING::from("*");
                let added = core.cast::<ICoreWebView2_22>().is_ok_and(|c| {
                    c.AddWebResourceRequestedFilterWithRequestSourceKinds(
                        &filter,
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                        COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
                    )
                    .is_ok()
                });
                if !added {
                    let _ = core.AddWebResourceRequestedFilter(
                        &filter,
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                    );
                }
                let _ = core.add_WebResourceRequested(&h, &mut token);
            }
        }

        // Favicon.
        if let Ok(c15) = core.cast::<ICoreWebView2_15>() {
            let s = shared.clone();
            let h = FaviconChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(core) = sender.and_then(|c| c.cast::<ICoreWebView2_15>().ok()) {
                    let url = string(|p| unsafe { core.FaviconUri(p) });
                    if !url.is_empty() && s.is_current(tab, generation) {
                        s.emit(EngineEvent::FaviconChanged {
                            tab,
                            url: url.clone(),
                        });
                        // The picture itself, as the engine already has it:
                        // the sidebar paints it at once, no second download.
                        favicon_image(&core, s.clone(), tab, generation, url);
                    }
                }
                Ok(())
            }));
            unsafe {
                let _ = c15.add_FaviconChanged(&h, &mut token);
            }
        }

        // Downloads: keep each one's operation so it can be cancelled
        // (Tauri's own handler picks the file name and reports progress).
        if let Ok(c4) = core.cast::<ICoreWebView2_4>() {
            let s = shared.clone();
            let h = DownloadStartingEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args
                    && let Ok(op) = unsafe { args.DownloadOperation() }
                {
                    let url = string(|p| unsafe { op.Uri(p) });
                    report_progress(&op, s.clone(), tab, url.clone());
                    DOWNLOADS.with(|d| {
                        let mut d = d.borrow_mut();
                        d.retain(|(_, o)| {
                            let mut st = COREWEBVIEW2_DOWNLOAD_STATE::default();
                            (unsafe { o.State(&mut st) }.is_ok()
                                && st == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS)
                                || is_paused(o)
                        });
                        d.push((url, op));
                    });
                }
                Ok(())
            }));
            unsafe {
                let _ = c4.add_DownloadStarting(&h, &mut token);
            }
        }

        // Downloads of program files (.exe, .msi…): Chromium holds them for
        // a "Keep / Delete" choice in its download bubble, which dsurf does
        // not show, so they ended up cancelled. The click that started the
        // download is the choice; SmartScreen still checks the file.
        // Program files go to dsurf first (it may ask the user to keep
        // them); the save waits on a deferral until it answers.
        if let Ok(c26) = core.cast::<ICoreWebView2_26>() {
            let s = shared.clone();
            let h = SaveFileSecurityCheckStartingEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let ext = string(|p| unsafe { args.FileExtension(p) });
                if !is_program_file(&ext) || !s.is_current(tab, generation) {
                    unsafe { args.SetSuppressDefaultPolicy(true)? };
                    return Ok(());
                }
                let Ok(deferral) = (unsafe { args.GetDeferral() }) else {
                    unsafe { args.SetSuppressDefaultPolicy(true)? };
                    return Ok(());
                };
                let id = SAVE_CHECKS.with(|c| {
                    let mut c = c.borrow_mut();
                    c.0 += 1;
                    let id = c.0;
                    c.1.push((id, args.clone(), deferral));
                    id
                });
                s.emit(EngineEvent::DownloadCheck {
                    tab,
                    id,
                    path: string(|p| unsafe { args.FilePath(p) }),
                    origin: string(|p| unsafe { args.DocumentOriginUri(p) }),
                });
                Ok(())
            }));
            unsafe {
                let _ = c26.add_SaveFileSecurityCheckStarting(&h, &mut token);
            }
        }

        // Sound from anywhere in the page (a call in a frame, Web Audio).
        if !ui && let Ok(c8) = core.cast::<ICoreWebView2_8>() {
            let (s, c) = (shared.clone(), c8.clone());
            let h = webview2_com::IsDocumentPlayingAudioChangedEventHandler::create(Box::new(
                move |_, _| {
                    let mut on = BOOL::default();
                    unsafe { c.IsDocumentPlayingAudio(&mut on)? };
                    if s.is_current(tab, generation)
                        && let Some(t) = s.state().tabs.get_mut(&tab)
                    {
                        t.audible = on.as_bool();
                    }
                    Ok(())
                },
            ));
            unsafe {
                let _ = c8.add_IsDocumentPlayingAudioChanged(&h, &mut token);
            }
        }

        // Renderer crash.
        let s = shared.clone();
        let h = ProcessFailedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            unsafe { args.ProcessFailedKind(&mut kind)? };
            super::trace(&format!("[crash] tab {} kind {}", tab.0, kind.0));
            if (kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
                || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE
                || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED)
                && s.is_current(tab, generation)
            {
                let reason = if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE
                {
                    "unresponsive"
                } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                    "browser"
                } else {
                    "exited"
                };
                s.emit(EngineEvent::TabCrashed {
                    tab,
                    reason: reason.into(),
                });
            }
            Ok(())
        }));
        unsafe {
            let _ = core.add_ProcessFailed(&h, &mut token);
        }

        // Right-click: dsurf's link, selection and page items.
        if !ui
            && let (Ok(c11), Ok(env9)) = (
                core.cast::<ICoreWebView2_11>(),
                env.cast::<ICoreWebView2Environment9>(),
            )
        {
            let s = shared.clone();
            let h = ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let target = unsafe { args.ContextMenuTarget()? };
                let flag = |f: &dyn Fn(*mut BOOL) -> windows_core::Result<()>| {
                    let mut b = BOOL::default();
                    f(&mut b).is_ok() && b.as_bool()
                };
                let has_link = flag(&|b| unsafe { target.HasLinkUri(b) });
                let has_sel = flag(&|b| unsafe { target.HasSelection(b) });
                let editable = flag(&|b| unsafe { target.IsEditable(b) });
                let link = string(|p| unsafe { target.LinkUri(p) });
                let page = string(|p| unsafe { target.PageUri(p) });
                let text = string(|p| unsafe { target.SelectionText(p) });
                let mut items: Vec<(String, &'static str, String)> = Vec::new();
                if has_link && link.starts_with("http") {
                    for (label, cmd) in LINK_MENU {
                        items.push((label.to_owned(), cmd, link.clone()));
                    }
                } else if has_sel && !editable && !text.trim().is_empty() {
                    let short: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
                    let short = if short.chars().count() > 28 {
                        format!("{}…", short.chars().take(28).collect::<String>())
                    } else {
                        short
                    };
                    items.push((
                        format!("Search for “{short}”"),
                        "search_selection",
                        page.clone(),
                    ));
                    items.push((
                        "Highlight / remove highlight".into(),
                        "highlight",
                        page.clone(),
                    ));
                    items.push((
                        "Copy link to highlight".into(),
                        "copy_highlight_link",
                        page.clone(),
                    ));
                } else if !editable
                    && page.starts_with("http")
                    && super::AI_MENU.load(std::sync::atomic::Ordering::Relaxed)
                {
                    for (label, cmd) in PAGE_MENU {
                        items.push((label.to_owned(), cmd, page.clone()));
                    }
                }
                if editable && !has_sel && page.starts_with("http") {
                    items.push(("Fill in my details".into(), "fill_details", page.clone()));
                }
                let list = unsafe { args.MenuItems()? };
                if items.is_empty() {
                    return own_menu(&s, tab, &args, &list);
                }
                let mut count = 0u32;
                unsafe { list.Count(&mut count)? };
                unsafe {
                    if let Ok(sep) = env9.CreateContextMenuItem(
                        &HSTRING::from(""),
                        None::<&windows::Win32::System::Com::IStream>,
                        COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR,
                    ) {
                        let _ = list.InsertValueAtIndex(count, &sep);
                        count += 1;
                    }
                }
                for (label, cmd, url) in items {
                    let item = unsafe {
                        env9.CreateContextMenuItem(
                            &HSTRING::from(label.as_str()),
                            None::<&windows::Win32::System::Com::IStream>,
                            COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
                        )?
                    };
                    let s2 = s.clone();
                    let text2 = text.clone();
                    let picked = CustomItemSelectedEventHandler::create(Box::new(move |_, _| {
                        if s2.is_current(tab, generation) && !url.is_empty() {
                            s2.emit(EngineEvent::PageMessage {
                                tab,
                                channel: "ctx".into(),
                                payload: json!({"cmd": cmd, "url": url, "text": text2}).to_string(),
                            });
                        }
                        Ok(())
                    }));
                    let mut t = 0i64;
                    unsafe {
                        let _ = item.add_CustomItemSelected(&picked, &mut t);
                        let _ = list.InsertValueAtIndex(count, &item);
                    }
                    count += 1;
                }
                own_menu(&s, tab, &args, &list)
            }));
            unsafe {
                let _ = c11.add_ContextMenuRequested(&h, &mut token);
            }
        }

        // Saved mute state (a recreated view keeps it).
        if shared.state().tabs.get(&tab).is_some_and(|t| t.muted)
            && let Ok(c8) = core.cast::<ICoreWebView2_8>()
        {
            unsafe {
                let _ = c8.SetIsMuted(true);
            }
        }
    });
}

fn count_block(shared: &Arc<Shared>, tab: TabId) {
    if let Some(t) = shared.state().tabs.get_mut(&tab) {
        t.blocked_requests += 1;
    }
}

fn first_party(shared: &Arc<Shared>, tab: TabId, url: &str, kind: ResourceKind) -> String {
    if kind == ResourceKind::Document {
        return url.to_owned();
    }
    shared
        .state()
        .tabs
        .get(&tab)
        .and_then(|t| t.history.get(t.index).map(|e| e.url.clone()))
        .unwrap_or_else(|| url.to_owned())
}

thread_local! {
    /// Loads cancelled in NavigationStarting, to start again: (tab,
    /// generation) → (cancelled navigation's id, URL).
    static RENAV: RefCell<std::collections::HashMap<(u64, u64), (u64, String)>> =
        RefCell::new(std::collections::HashMap::new());
}

/// Load `url` again in place of the navigation `args` just cancelled.
/// Navigating at once (or a fixed moment later) can be dropped together
/// with the cancelled load, which left a fresh tab blank (YouTube in a new
/// tab: its early script made dsurf cancel and reload). So the new load
/// starts when the cancelled one completes, or after 500 ms at the latest.
fn renavigate(
    core: &ICoreWebView2,
    args: &ICoreWebView2NavigationStartingEventArgs,
    tab: TabId,
    generation: u64,
    url: String,
) {
    let mut id = 0u64;
    let _ = unsafe { args.NavigationId(&mut id) };
    let key = (tab.0, generation);
    RENAV.with(|r| r.borrow_mut().insert(key, (id, url)));
    let core = core.clone();
    post_ui_local_delayed(500, move || renavigate_now(&core, key, None));
}

/// Start the load kept by `renavigate` (if `completed` is its cancelled
/// navigation, or on the fallback timer).
fn renavigate_now(core: &ICoreWebView2, key: (u64, u64), completed: Option<u64>) {
    let url = RENAV.with(|r| {
        let mut r = r.borrow_mut();
        match (r.get(&key), completed) {
            (Some((id, _)), Some(c)) if *id != c => None,
            (Some(_), _) => r.remove(&key).map(|(_, u)| u),
            (None, _) => None,
        }
    });
    if let Some(url) = url {
        super::trace(&format!("[nav] again {url}"));
        let core = core.clone();
        // Not from inside WebView2's own callback.
        post_ui_local(move || unsafe {
            let _ = core.Navigate(&HSTRING::from(url.as_str()));
        });
    }
}

/// A load that went to `https` first: the address asked for, and whether
/// the end of the cancelled `http` load was seen.
struct Secured {
    asked: String,
    to: String,
    started: bool,
}

thread_local! {
    static SECURED: RefCell<std::collections::HashMap<(u64, u64), Secured>> =
        RefCell::new(std::collections::HashMap::new());
}

thread_local! {
    /// Tab → (URL, when) of the load just held back: its request, already on
    /// the way, is answered by dsurf.
    static STOPPED: RefCell<std::collections::HashMap<(u64, u64), (String, Instant)>> =
        RefCell::new(std::collections::HashMap::new());
}

fn stop_request(tab: TabId, generation: u64, url: &str) {
    STOPPED.with(|m| {
        let mut m = m.borrow_mut();
        m.retain(|_, (_, at)| at.elapsed().as_secs() < 5);
        m.insert((tab.0, generation), (url.to_owned(), Instant::now()));
    });
}

/// How long a site gets to answer over `https`.
const SECURE_WAIT_MS: u64 = 8000;

/// Whether a load carries form data (it would be lost in a second try).
fn sends_data(args: &ICoreWebView2NavigationStartingEventArgs) -> bool {
    let mut has = BOOL::default();
    unsafe {
        args.RequestHeaders()
            .and_then(|h| h.Contains(windows_core::w!("Content-Type"), &mut has))
    }
    .is_ok()
        && has.as_bool()
}

fn guard_check(s: &Arc<Shared>, key: (u64, u64), url: &str, data: bool) -> NavCheck {
    let Some(guard) = &s.config.nav_guard else {
        return NavCheck::Go;
    };
    let pending = SECURED.with(|m| {
        let mut m = m.borrow_mut();
        match m.get_mut(&key) {
            Some(p) if p.to == url => {
                p.started = true;
                Some(true)
            }
            // The secure site sends us back to http.
            Some(p) if p.started && url.starts_with("http://") && same_host(&p.asked, url) => {
                Some(false)
            }
            // Within the secure site (a redirect), or somewhere else.
            Some(_) if url.starts_with("https://") => None,
            _ => {
                m.remove(&key);
                None
            }
        }
    });
    match (guard(url), pending) {
        (NavCheck::Secure(_), Some(false)) => {
            SECURED.with(|m| m.borrow_mut().remove(&key));
            NavCheck::Hold("http".into())
        }
        (NavCheck::Secure(_), _) if data => NavCheck::Go,
        (c, _) => c,
    }
}

fn same_host(a: &str, b: &str) -> bool {
    let host = |u: &str| tauri::Url::parse(u).ok()?.host_str().map(str::to_owned);
    host(a).is_some_and(|h| host(b).is_some_and(|o| o == h))
}

/// `asked` is about to load over https as `to`: give up on that when it
/// fails or takes too long.
fn secure_first(
    core: &ICoreWebView2,
    s: &Arc<Shared>,
    tab: TabId,
    generation: u64,
    asked: &str,
    to: &str,
) {
    let key = (tab.0, generation);
    SECURED.with(|m| {
        m.borrow_mut().insert(
            key,
            Secured {
                asked: asked.to_owned(),
                to: to.to_owned(),
                started: false,
            },
        )
    });
    let (core, s, to) = (core.clone(), s.clone(), to.to_owned());
    post_ui_local_delayed(SECURE_WAIT_MS, move || {
        let late = SECURED.with(|m| m.borrow().get(&key).is_some_and(|p| p.to == to));
        // Arrived, but still loading its pictures: fine.
        if !late || s.is_committed(tab, generation) {
            SECURED.with(|m| m.borrow_mut().remove(&key));
            return;
        }
        let _ = unsafe { core.Stop() };
        secure_failed(&core, &s, tab, generation);
    });
}

/// A load ended: did the secure try fail?
fn secure_done(
    core: &ICoreWebView2,
    s: &Arc<Shared>,
    tab: TabId,
    generation: u64,
    ok: bool,
    status: i32,
) {
    let key = (tab.0, generation);
    if !SECURED.with(|m| m.borrow().get(&key).is_some_and(|p| p.started)) {
        return;
    }
    // No encryption there (0), certificate problems, unreachable, timed out,
    // refused, reset. (Not: an HTTP error page, a name that does not exist,
    // a stop, or 9: the load became a download.)
    if !ok && matches!(status, 0..=8 | 10..=12 | 15 | 16) {
        secure_failed(core, s, tab, generation);
    } else {
        SECURED.with(|m| m.borrow_mut().remove(&key));
    }
}

fn secure_failed(core: &ICoreWebView2, s: &Arc<Shared>, tab: TabId, generation: u64) {
    if let Some(p) = SECURED.with(|m| m.borrow_mut().remove(&(tab.0, generation)))
        && s.is_current(tab, generation)
    {
        hold(core, s, tab, generation, p.asked, "http".into());
    }
}

/// Tell the shell a load was held back; the tab's history goes back to the
/// page it still shows.
fn hold(
    core: &ICoreWebView2,
    s: &Arc<Shared>,
    tab: TabId,
    generation: u64,
    url: String,
    reason: String,
) {
    let shown = string(|p| unsafe { core.Source(p) });
    s.held(tab, generation, &shown);
    let s = s.clone();
    // Not from inside WebView2's own callback.
    post_ui_local(move || {
        s.emit(EngineEvent::LoadingChanged {
            tab,
            loading: false,
        });
        s.emit(EngineEvent::NavigationHeld { tab, url, reason });
    });
}

thread_local! {
    /// Tab → (URL, when) of its last restart for a changed script.
    static RESTARTED: RefCell<std::collections::HashMap<u64, (String, std::time::Instant)>> =
        RefCell::new(std::collections::HashMap::new());
}

/// Whether `tab` was restarted for its script on `url` in the last few
/// seconds; if not, notes this restart.
fn renavigated_lately(tab: u64, url: &str) -> bool {
    RESTARTED.with(|r| {
        let mut r = r.borrow_mut();
        let now = std::time::Instant::now();
        r.retain(|_, (_, at)| now.duration_since(*at).as_secs() < 5);
        if r.get(&tab).is_some_and(|(u, _)| u == url) {
            super::trace(&format!("[nav] script changed again, loading anyway {url}"));
            return true;
        }
        r.insert(tab, (url.to_owned(), now));
        false
    })
}

/// The script's lines in a fixed order, to tell whether two scripts are
/// the same apart from order.
fn script_key(source: &str) -> String {
    let mut lines: Vec<&str> = source.lines().collect();
    lines.sort_unstable();
    lines.join("\n")
}

/// Replace the tab's early document script.
///
/// The script stays registered across navigations: removing and adding it
/// back is asynchronous, and a fast page could load in between.
///
/// Returns whether the script changed.
fn set_doc_script(core: &ICoreWebView2, shared: &Arc<Shared>, tab: TabId, source: &str) -> bool {
    let old = {
        let mut st = shared.state();
        let Some(t) = st.tabs.get_mut(&tab) else {
            return false;
        };
        // Shields builds the script from a set, so the same scriptlets can
        // come in another order each time: compare them in a fixed order,
        // or every load of such a site (YouTube) is cancelled to be
        // reloaded, again and again.
        let key = script_key(source);
        if t.doc_source == key {
            return false;
        }
        t.doc_source = key;
        t.doc_script.take()
    };
    if let Some(id) = old {
        let _ = unsafe { core.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(id.as_str())) };
    }
    if source.trim().is_empty() {
        return true;
    }
    let s = shared.clone();
    let handler =
        AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |hr, id| {
            if hr.is_ok()
                && let Some(t) = s.state().tabs.get_mut(&tab)
            {
                t.doc_script = Some(id);
            }
            Ok(())
        }));
    let _ = unsafe { core.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(source), &handler) };
    true
}

fn call(
    core: &ICoreWebView2,
    method: &str,
    params: &str,
    done: impl FnOnce(Result<Value, String>) + 'static,
) {
    let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |hr, json| {
        done(match hr {
            Ok(()) => serde_json::from_str(&json).map_err(|e| e.to_string()),
            Err(e) => Err(if json.is_empty() { e.message() } else { json }),
        });
        Ok(())
    }));
    unsafe {
        let _ = core.CallDevToolsProtocolMethod(
            &HSTRING::from(method),
            &HSTRING::from(params),
            &handler,
        );
    }
}

/// Call a DevTools protocol method on `view`'s page.
pub(crate) fn devtools(
    view: &tauri::Webview,
    method: &str,
    params: &str,
    done: impl FnOnce(Result<Value, String>) + Send + 'static,
) {
    let (method, params) = (method.to_owned(), params.to_owned());
    let _ = view.with_webview(move |pw| {
        let Ok(core) = (unsafe { pw.controller().CoreWebView2() }) else {
            done(Err("no web view".into()));
            return;
        };
        call(&core, &method, &params, done);
    });
}

/// Forward DevTools events of `tab` while it is switched on.
pub(crate) fn subscribe_devtools_events(view: &tauri::Webview, shared: Arc<Shared>, tab: TabId) {
    let _ = view.with_webview(move |pw| {
        let Ok(core) = (unsafe { pw.controller().CoreWebView2() }) else {
            return;
        };
        for name in FORWARDED_EVENTS {
            let Ok(receiver) =
                (unsafe { core.GetDevToolsProtocolEventReceiver(&HSTRING::from(name)) })
            else {
                continue;
            };
            let s = shared.clone();
            let h = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                if !s.state().devtools_event_tabs.contains(&tab) {
                    return Ok(());
                }
                let raw = string(|p| unsafe { args.ParameterObjectAsJson(p) });
                let params = serde_json::from_str(&raw).unwrap_or(Value::Null);
                s.emit(EngineEvent::DevToolsEvent {
                    tab,
                    method: name.to_owned(),
                    params,
                });
                Ok(())
            }));
            let mut token = 0i64;
            unsafe {
                let _ = receiver.add_DevToolsProtocolEventReceived(&h, &mut token);
            }
        }
    });
}

/// Register the early document script for a load of `url` the engine is
/// about to start, so it is in before the page's first script.
pub(crate) fn prime_doc_script(view: &tauri::Webview, shared: Arc<Shared>, tab: TabId, url: &str) {
    if super::ui_host::is_ui_url(url) {
        return;
    }
    let url = url.to_owned();
    let _ = view.with_webview(move |pw| {
        if let Ok(core) = unsafe { pw.controller().CoreWebView2() } {
            let _ = set_doc_script(&core, &shared, tab, &shared.doc_script_for(&url));
        }
    });
}

const PERMISSION_KINDS: &[(i32, &str)] = &[
    (1, "microphone"),
    (2, "camera"),
    (3, "location"),
    (4, "notifications"),
    (5, "motion sensors"),
    (6, "clipboard"),
    (7, "several downloads"),
    (8, "files"),
    (9, "autoplay"),
    (10, "local fonts"),
    (11, "MIDI devices"),
    (12, "window management"),
];

/// The permissions sites were given in `view`'s profile (Allow / Block),
/// as JSON `[{origin, kind, state}]`, sent as `SitePermissions`.
pub(crate) fn site_permissions(view: &tauri::Webview, shared: Arc<Shared>, tab: TabId) {
    let _ = view.with_webview(move |pw| unsafe {
        let Some(profile) = pw
            .controller()
            .CoreWebView2()
            .ok()
            .and_then(|c| c.cast::<ICoreWebView2_13>().ok())
            .and_then(|c| c.Profile().ok())
            .and_then(|p| p.cast::<ICoreWebView2Profile4>().ok())
        else {
            return;
        };
        let s = shared.clone();
        let h =
            GetNonDefaultPermissionSettingsCompletedHandler::create(Box::new(move |_, list| {
                let mut out = Vec::new();
                if let Some(list) = list {
                    let mut n = 0u32;
                    let _ = list.Count(&mut n);
                    for i in 0..n {
                        let Ok(p) = list.GetValueAtIndex(i) else {
                            continue;
                        };
                        let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                        let mut state = COREWEBVIEW2_PERMISSION_STATE::default();
                        let _ = p.PermissionKind(&mut kind);
                        let _ = p.PermissionState(&mut state);
                        let origin = string(|x| p.PermissionOrigin(x));
                        let kind = PERMISSION_KINDS
                            .iter()
                            .find(|(k, _)| *k == kind.0)
                            .map_or("other", |(_, n)| n);
                        let state = match state.0 {
                            1 => "allow",
                            2 => "block",
                            _ => continue,
                        };
                        out.push(json!({"origin": origin, "kind": kind, "state": state}));
                    }
                }
                s.emit(EngineEvent::SitePermissions {
                    tab,
                    list: Value::from(out).to_string(),
                });
                Ok(())
            }));
        let _ = profile.GetNonDefaultPermissionSettings(&h);
    });
}

/// Set what `origin` may do for permission `kind` (as `site_permissions`
/// names it): "allow", "block" or "ask"; then send the list again.
pub(crate) fn set_site_permission(
    view: &tauri::Webview,
    shared: Arc<Shared>,
    tab: TabId,
    origin: &str,
    kind: &str,
    state: &str,
) {
    let Some(kind) = PERMISSION_KINDS
        .iter()
        .find(|(_, n)| *n == kind)
        .map(|(k, _)| *k)
    else {
        return;
    };
    let state = match state {
        "allow" => 1,
        "block" => 2,
        _ => 0,
    };
    let origin = origin.to_owned();
    let v2 = view.clone();
    let _ = view.with_webview(move |pw| unsafe {
        let Some(profile) = pw
            .controller()
            .CoreWebView2()
            .ok()
            .and_then(|c| c.cast::<ICoreWebView2_13>().ok())
            .and_then(|c| c.Profile().ok())
            .and_then(|p| p.cast::<ICoreWebView2Profile4>().ok())
        else {
            return;
        };
        let h = SetPermissionStateCompletedHandler::create(Box::new(move |_| {
            // Outside this handler: a nested call does not complete.
            let (v2, shared) = (v2.clone(), shared.clone());
            super::post_ui_delayed(50, move || site_permissions(&v2, shared, tab));
            Ok(())
        }));
        let _ = profile.SetPermissionState(
            COREWEBVIEW2_PERMISSION_KIND(kind),
            &HSTRING::from(origin.as_str()),
            COREWEBVIEW2_PERMISSION_STATE(state),
            &h,
        );
    });
}

/// A hidden tab asks WebView2 to keep its memory low (caches trimmed; the
/// page keeps running, nothing is frozen); a shown one goes back to normal.
pub(crate) fn set_memory_low(view: &tauri::Webview, low: bool) {
    let _ = view.with_webview(move |pw| unsafe {
        if let Ok(core) = pw.controller().CoreWebView2()
            && let Ok(c19) = core.cast::<ICoreWebView2_19>()
        {
            let _ = c19.SetMemoryUsageTargetLevel(if low {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
            } else {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
            });
        }
    });
}

/// Give `view` the page's background colour as its own, so a frame drawn
/// before the page paints (showing the tab again) is that colour, not
/// white: no flash on dark sites.
pub(crate) fn match_background(view: &tauri::Webview) {
    const JS: &str = "(() => { for (const e of [document.body, document.documentElement]) { \
        if (!e) continue; const c = getComputedStyle(e).backgroundColor; \
        const m = c.match(/rgba?\\(([\\d.]+),\\s*([\\d.]+),\\s*([\\d.]+)(?:,\\s*([\\d.]+))?/); \
        if (m && (m[4] === undefined || +m[4] > 0.9)) return [+m[1], +m[2], +m[3]].join(','); } \
        return matchMedia('(prefers-color-scheme: dark)').matches && getComputedStyle(document.documentElement).colorScheme.includes('dark') ? '18,18,18' : '255,255,255'; })()";
    let v = view.clone();
    devtools(
        view,
        "Runtime.evaluate",
        &json!({"expression": JS, "returnByValue": true}).to_string(),
        move |r| {
            let Some(rgb) = r
                .ok()
                .and_then(|j| j["result"]["value"].as_str().map(str::to_owned))
            else {
                return;
            };
            let parts: Vec<u8> = rgb
                .split(',')
                .filter_map(|p| p.trim().parse().ok())
                .collect();
            let [r, g, b] = parts[..] else { return };
            super::trace(&format!("[switch] page colour {r},{g},{b}"));
            super::post_ui(move || {
                let _ = v.with_webview(move |pw| unsafe {
                    if let Ok(c2) = pw.controller().cast::<ICoreWebView2Controller2>() {
                        let _ = c2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                            A: 255,
                            R: r,
                            G: g,
                            B: b,
                        });
                    }
                });
            });
        },
    );
}

/// Pause a hidden tab the way Edge's sleeping tabs do: WebView2 suspends
/// its renderer (timers and scripts stop, most memory is freed) and it
/// wakes, without a reload, on [`resume`] or when shown. WebView2 refuses
/// pages that play sound or hold a camera or microphone.
pub(crate) fn suspend(view: &tauri::Webview) {
    let _ = view.with_webview(move |pw| unsafe {
        if let Ok(core) = pw.controller().CoreWebView2()
            && let Ok(c3) =
                core.cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3>()
        {
            let h = webview2_com::TrySuspendCompletedHandler::create(Box::new(|r, done| {
                super::trace(&format!("[life] suspend {} {}", r.is_ok(), done));
                if r.is_ok() && done {
                    super::SUSPENDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                Ok(())
            }));
            let _ = c3.TrySuspend(&h);
        }
    });
}

/// Delete the cookies of `view`'s profile except those of `keep` sites
/// (a host or any of its subdomains); `done` gets how many went.
pub(crate) fn clear_cookies(
    view: &tauri::Webview,
    keep: Vec<String>,
    done: impl FnOnce(usize) + Send + 'static,
) {
    delete_cookies(
        view,
        move |domain| !keep.iter().any(|k| on_site(domain, k)),
        done,
    );
}

/// `host` is `site` or one of its subdomains.
fn on_site(host: &str, site: &str) -> bool {
    host.strip_suffix(site)
        .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

/// Delete the cookies of `site` and its subdomains.
pub(crate) fn clear_site_cookies(
    view: &tauri::Webview,
    site: String,
    done: impl FnOnce(usize) + Send + 'static,
) {
    delete_cookies(view, move |domain| on_site(domain, &site), done);
}

/// Permissions of `site` back to "ask".
pub(crate) fn forget_site_permissions(
    view: &tauri::Webview,
    shared: Arc<Shared>,
    tab: TabId,
    site: String,
) {
    let v = view.clone();
    let _ = view.with_webview(move |pw| unsafe {
        let Some(profile) = pw
            .controller()
            .CoreWebView2()
            .ok()
            .and_then(|c| c.cast::<ICoreWebView2_13>().ok())
            .and_then(|c| c.Profile().ok())
            .and_then(|p| p.cast::<ICoreWebView2Profile4>().ok())
        else {
            return;
        };
        let h =
            GetNonDefaultPermissionSettingsCompletedHandler::create(Box::new(move |_, list| {
                let Some(list) = list else { return Ok(()) };
                let mut n = 0u32;
                let _ = list.Count(&mut n);
                for i in 0..n {
                    let Ok(p) = list.GetValueAtIndex(i) else {
                        continue;
                    };
                    let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                    let _ = p.PermissionKind(&mut kind);
                    let origin = string(|x| p.PermissionOrigin(x));
                    let ours = tauri::Url::parse(&origin)
                        .ok()
                        .and_then(|u| u.host_str().map(|h| on_site(h, &site)))
                        .unwrap_or(false);
                    let name = PERMISSION_KINDS.iter().find(|(k, _)| *k == kind.0);
                    if let Some((_, name)) = name.filter(|_| ours) {
                        let (v, shared) = (v.clone(), shared.clone());
                        // Outside this handler: a nested call does not complete.
                        super::post_ui_delayed(20, move || {
                            set_site_permission(&v, shared, tab, &origin, name, "ask");
                        });
                    }
                }
                Ok(())
            }));
        let _ = profile.GetNonDefaultPermissionSettings(&h);
    });
}

fn delete_cookies(
    view: &tauri::Webview,
    gone: impl Fn(&str) -> bool + Send + 'static,
    done: impl FnOnce(usize) + Send + 'static,
) {
    let _ = view.with_webview(move |pw| unsafe {
        let Some(manager) = pw
            .controller()
            .CoreWebView2()
            .ok()
            .and_then(|c| c.cast::<ICoreWebView2_2>().ok())
            .and_then(|c| c.CookieManager().ok())
        else {
            done(0);
            return;
        };
        let m2 = manager.clone();
        let h = webview2_com::GetCookiesCompletedHandler::create(Box::new(move |_, list| {
            let mut deleted = 0;
            if let Some(list) = list {
                let mut n = 0u32;
                let _ = list.Count(&mut n);
                for i in 0..n {
                    let Ok(c) = list.GetValueAtIndex(i) else {
                        continue;
                    };
                    let domain = string(|p| c.Domain(p))
                        .trim_start_matches('.')
                        .to_ascii_lowercase();
                    if gone(&domain) && m2.DeleteCookie(&c).is_ok() {
                        deleted += 1;
                    }
                }
                super::trace(&format!("[cookies] {n} found, {deleted} deleted"));
            }
            done(deleted);
            Ok(())
        }));
        // An empty URI lists every cookie of the profile.
        let _ = manager.GetCookies(windows_core::w!(""), &h);
    });
}

/// Wake a tab paused by [`suspend`] (nothing if it was not).
pub(crate) fn resume(view: &tauri::Webview) {
    let _ = view.with_webview(move |pw| unsafe {
        if let Ok(core) = pw.controller().CoreWebView2()
            && let Ok(c3) =
                core.cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3>()
        {
            let _ = c3.Resume();
        }
    });
}

pub(crate) fn set_muted(view: &tauri::Webview, muted: bool) {
    let _ = view.with_webview(move |pw| unsafe {
        if let Ok(core) = pw.controller().CoreWebView2()
            && let Ok(c8) = core.cast::<ICoreWebView2_8>()
        {
            let _ = c8.SetIsMuted(muted);
        }
    });
}

thread_local! {
    /// Running downloads' operations, by URL (UI thread).
    static DOWNLOADS: RefCell<Vec<(String, ICoreWebView2DownloadOperation)>> =
        const { RefCell::new(Vec::new()) };
}

type HeldMenu = (
    u64,
    ICoreWebView2ContextMenuRequestedEventArgs,
    ICoreWebView2Deferral,
);

thread_local! {
    /// Right-click menus drawn by dsurf, waiting for a pick.
    static MENUS: RefCell<(u64, Vec<HeldMenu>)> = const { RefCell::new((0, Vec::new())) };
}

/// The menu's items as JSON (labels without `&` mnemonics).
fn menu_json(list: &ICoreWebView2ContextMenuItemCollection) -> Vec<Value> {
    let mut n = 0u32;
    if unsafe { list.Count(&mut n) }.is_err() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for i in 0..n {
        let Ok(item) = (unsafe { list.GetValueAtIndex(i) }) else {
            continue;
        };
        let flag = |f: &dyn Fn(*mut BOOL) -> windows_core::Result<()>| {
            let mut b = BOOL::default();
            f(&mut b).is_ok() && b.as_bool()
        };
        let mut kind = COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND::default();
        let mut cmd = 0i32;
        unsafe {
            let _ = item.Kind(&mut kind);
            let _ = item.CommandId(&mut cmd);
        }
        let label = string(|p| unsafe { item.Label(p) })
            .replace("&&", "\u{1}")
            .replace('&', "")
            .replace('\u{1}', "&");
        let kind = match kind {
            COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR => "separator",
            COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU => "submenu",
            COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_CHECK_BOX => "check",
            COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_RADIO => "radio",
            _ => "command",
        };
        let children = if kind == "submenu" {
            unsafe { item.Children() }
                .map(|c| menu_json(&c))
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        out.push(json!({
            "label": label,
            "cmd": cmd,
            // Chromium's stable name ("reload", "back", "forward", ...).
            "name": string(|p| unsafe { item.Name(p) }),
            "kind": kind,
            "enabled": flag(&|b| unsafe { item.IsEnabled(b) }),
            "checked": flag(&|b| unsafe { item.IsChecked(b) }),
            "keys": string(|p| unsafe { item.ShortcutKeyDescription(p) }),
            "children": children,
        }));
    }
    out
}

/// With glass on, dsurf draws the right-click menu itself (the built-in
/// one cannot be glass): hold the request and hand the items over.
fn own_menu(
    s: &Arc<Shared>,
    tab: TabId,
    args: &ICoreWebView2ContextMenuRequestedEventArgs,
    list: &ICoreWebView2ContextMenuItemCollection,
) -> windows_core::Result<()> {
    if !s.glass.load(std::sync::atomic::Ordering::Relaxed) || !supports_acrylic() {
        return Ok(());
    }
    let items = menu_json(list);
    if items.is_empty() {
        return Ok(());
    }
    let deferral = unsafe { args.GetDeferral()? };
    unsafe { args.SetHandled(true)? };
    let id = MENUS.with(|m| {
        let mut m = m.borrow_mut();
        m.0 += 1;
        let id = m.0;
        m.1.push((id, args.clone(), deferral));
        id
    });
    let mut at = windows::Win32::Foundation::POINT::default();
    unsafe {
        let _ = args.Location(&mut at);
    }
    s.emit(EngineEvent::ContextMenu {
        tab,
        id,
        items: Value::from(items).to_string(),
        x: at.x,
        y: at.y,
    });
    Ok(())
}

/// The pick for a menu dsurf drew (`None`: closed without one).
pub(crate) fn answer_menu(id: u64, cmd: Option<i32>) {
    let found = MENUS.with(|m| {
        let mut m = m.borrow_mut();
        let i = m.1.iter().position(|(i, _, _)| *i == id)?;
        Some(m.1.remove(i))
    });
    if let Some((_, args, deferral)) = found {
        unsafe {
            if let Some(c) = cmd {
                let _ = args.SetSelectedCommandId(c);
            }
            let _ = deferral.Complete();
        }
    }
}

/// The mouse pointer, in screen pixels.
pub(crate) fn cursor_pos() -> (i32, i32) {
    let mut p = windows::Win32::Foundation::POINT::default();
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

type SaveCheck = (
    u64,
    ICoreWebView2SaveFileSecurityCheckStartingEventArgs,
    ICoreWebView2Deferral,
);

thread_local! {
    /// Program-file saves waiting for the browser's keep / delete answer.
    static SAVE_CHECKS: RefCell<(u64, Vec<SaveCheck>)> = const { RefCell::new((0, Vec::new())) };
}

/// File types that can run code when opened.
fn is_program_file(ext: &str) -> bool {
    const PROGRAMS: &[&str] = &[
        "exe",
        "msi",
        "msix",
        "msixbundle",
        "appx",
        "appxbundle",
        "bat",
        "cmd",
        "com",
        "scr",
        "ps1",
        "vbs",
        "vbe",
        "js",
        "jse",
        "wsf",
        "hta",
        "jar",
        "lnk",
        "reg",
        "cpl",
        "pif",
        "application",
        "msp",
        "dll",
    ];
    let e = ext.trim_start_matches('.').to_ascii_lowercase();
    PROGRAMS.contains(&e.as_str())
}

/// The browser's answer to a `DownloadCheck`: save the file, or not.
pub(crate) fn answer_save_check(id: u64, keep: bool) {
    let found = SAVE_CHECKS.with(|c| {
        let mut c = c.borrow_mut();
        let i = c.1.iter().position(|(i, _, _)| *i == id)?;
        Some(c.1.remove(i))
    });
    if let Some((_, args, deferral)) = found {
        unsafe {
            if keep {
                let _ = args.SetSuppressDefaultPolicy(true);
            } else {
                let _ = args.SetCancelSave(true);
            }
            let _ = deferral.Complete();
        }
    }
}

/// Cancel the running download of `url`.
/// True if it was paused: WebView2 then sends no "finished" for it, so the
/// caller has to.
pub(crate) fn cancel_download(url: &str) -> bool {
    let op = DOWNLOADS.with(|d| {
        let mut d = d.borrow_mut();
        d.iter().position(|(u, _)| u == url).map(|i| d.remove(i).1)
    });
    op.is_some_and(|op| {
        let paused = is_paused(&op);
        let _ = unsafe { op.Cancel() };
        paused
    })
}

/// WebView2 calls a paused download "interrupted, paused by the user".
/// Tell dsurf how much of a download has arrived, at most every
/// [`PROGRESS_EVERY`]. Tauri only reports the start and the end.
fn report_progress(
    op: &ICoreWebView2DownloadOperation,
    shared: Arc<Shared>,
    tab: TabId,
    url: String,
) {
    let last = Cell::new(None::<Instant>);
    let id = Cell::new(None::<u32>);
    let h = BytesReceivedChangedEventHandler::create(Box::new(move |op, _| {
        let Some(op) = op else { return Ok(()) };
        if last.get().is_some_and(|t| t.elapsed() < PROGRESS_EVERY) {
            return Ok(());
        }
        last.set(Some(Instant::now()));
        let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
        let (mut received, mut total) = (0, -1);
        unsafe {
            op.State(&mut state)?;
            op.BytesReceived(&mut received)?;
            op.TotalBytesToReceive(&mut total)?;
        }
        if state != COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
            return Ok(());
        }
        // The newest running download of this address is this one.
        let row = id.get().or_else(|| {
            let st = shared.state();
            st.downloads
                .iter()
                .filter(|(_, (_, u))| *u == url)
                .map(|(id, _)| *id)
                .max()
        });
        id.set(row);
        if let Some(id) = row.filter(|id| shared.state().downloads.contains_key(id)) {
            shared.emit(EngineEvent::DownloadUpdated {
                tab: Some(tab),
                id,
                url: url.clone(),
                path: String::new(),
                received,
                total: if total > 0 { total } else { -1 },
                state: "in_progress".into(),
            });
        }
        Ok(())
    }));
    let mut token = 0;
    unsafe {
        let _ = op.add_BytesReceivedChanged(&h, &mut token);
    }
}

fn is_paused(op: &ICoreWebView2DownloadOperation) -> bool {
    let mut why = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
    unsafe { op.InterruptReason(&mut why) }.is_ok()
        && why == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED
}

/// Is the download of `url` paused (not failed)?
pub(crate) fn download_paused(url: &str) -> bool {
    DOWNLOADS.with(|d| d.borrow().iter().any(|(u, op)| u == url && is_paused(op)))
}

/// Pause or resume a running download.
pub(crate) fn pause_download(url: &str, pause: bool) -> bool {
    let op = DOWNLOADS.with(|d| {
        d.borrow()
            .iter()
            .find(|(u, _)| u == url)
            .map(|(_, op)| op.clone())
    });
    op.is_some_and(|op| unsafe { if pause { op.Pause() } else { op.Resume() }.is_ok() })
}

/// Bring a child view to the front of its siblings.
pub(crate) fn raise(view: &tauri::Webview) {
    let _ = view.with_webview(|pw| unsafe {
        let mut hwnd = HWND::default();
        if pw.controller().ParentWindow(&mut hwnd).is_ok() && !hwnd.is_invalid() {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOP),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    });
}

/// `post_ui` for jobs holding COM objects (not `Send`): they stay on this
/// thread and run on a later turn of the loop.
fn post_ui_local(f: impl FnOnce() + 'static) {
    post_ui_local_delayed(0, f);
}

/// [`post_ui_local`] after `ms` milliseconds.
fn post_ui_local_delayed(ms: u64, f: impl FnOnce() + 'static) {
    thread_local! {
        static JOBS: RefCell<std::collections::HashMap<u64, Box<dyn FnOnce()>>> =
            RefCell::new(std::collections::HashMap::new());
        static NEXT: Cell<u64> = const { Cell::new(0) };
    }
    // Each job at its own time: a waiting one must not run with the next.
    let id = NEXT.with(|n| n.replace(n.get() + 1));
    JOBS.with(|j| j.borrow_mut().insert(id, Box::new(f)));
    super::post_ui_delayed(ms, move || {
        if let Some(job) = JOBS.with(|j| j.borrow_mut().remove(&id)) {
            job();
        }
    });
}

// ------------------------------------------------------------ extensions
// Chrome extensions in a page's WebView2 profile. Only the browser's own
// extension support is used (no API emulation): install an unpacked
// folder, list, switch on or off, remove. Results come back through the
// completion handlers on this UI thread.

/// A reply sent once: from the completion handler, or at once if WebView2
/// refused the call (then no handler will run).
type ReplyFn = Box<dyn FnOnce(Result<Value, String>)>;

#[derive(Clone)]
struct Reply(std::rc::Rc<RefCell<Option<ReplyFn>>>);

impl Reply {
    fn new(f: impl FnOnce(Result<Value, String>) + 'static) -> Self {
        Self(std::rc::Rc::new(RefCell::new(Some(Box::new(f)))))
    }
    fn send(&self, r: Result<Value, String>) {
        let f = self.0.borrow_mut().take();
        if let Some(f) = f {
            f(r);
        }
    }
    fn check(&self, r: windows_core::Result<()>) {
        if let Err(e) = r {
            self.send(Err(e.message()));
        }
    }
}

fn ext_info(item: &ICoreWebView2BrowserExtension) -> Value {
    let id = string(|p| unsafe { item.Id(p) });
    let name = string(|p| unsafe { item.Name(p) });
    let mut on = BOOL::default();
    let _ = unsafe { item.IsEnabled(&mut on) };
    json!({"id": id, "name": name, "enabled": on.as_bool()})
}

fn ext_list(
    profile: &ICoreWebView2Profile7,
    reply: &Reply,
    then: impl FnOnce(Vec<ICoreWebView2BrowserExtension>) + 'static,
) {
    let r = reply.clone();
    let handler = webview2_com::ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(
        move |hr, list| {
            let res: Result<Vec<_>, String> = (|| {
                hr.map_err(|e| e.message())?;
                let list = list.ok_or("no extension list")?;
                let mut n = 0u32;
                unsafe { list.Count(&mut n) }.map_err(|e| e.message())?;
                (0..n.min(256))
                    .map(|i| unsafe { list.GetValueAtIndex(i) }.map_err(|e| e.message()))
                    .collect()
            })();
            match res {
                Ok(v) => then(v),
                Err(e) => r.send(Err(e)),
            }
            Ok(())
        },
    ));
    reply.check(unsafe { profile.GetBrowserExtensions(&handler) });
}

/// Run an extension operation in `view`'s profile. `op`:
/// `{"op":"list"}`, `{"op":"add","path":dir}`, `{"op":"enable","id","on"}`,
/// `{"op":"remove","id"}`.
pub(crate) fn extensions(
    view: &tauri::Webview,
    op: Value,
    done: impl FnOnce(Result<Value, String>) + Send + 'static,
) {
    let _ = view.with_webview(move |pw| {
        let reply = Reply::new(done);
        let profile = unsafe { pw.controller().CoreWebView2() }
            .and_then(|c| c.cast::<ICoreWebView2_13>())
            .and_then(|c| unsafe { c.Profile() })
            .and_then(|p| p.cast::<ICoreWebView2Profile7>());
        let Ok(profile) = profile else {
            reply.send(Err(
                "This WebView2 runtime does not support extensions. Update Microsoft Edge WebView2.".into(),
            ));
            return;
        };
        // InPrivate profiles run no extensions (pages refuse them).
        let mut private = windows::core::BOOL::default();
        if unsafe { profile.IsInPrivateModeEnabled(&mut private) }.is_ok() && private.as_bool() {
            reply.send(Err("Extensions do not run in private browsing or in a profile that keeps nothing on disk.".into()));
            return;
        }
        let kind = op.get("op").and_then(Value::as_str).unwrap_or("").to_owned();
        let id = op.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
        match kind.as_str() {
            "list" => {
                let r = reply.clone();
                ext_list(&profile, &reply, move |v| {
                    r.send(Ok(Value::Array(v.iter().map(ext_info).collect())));
                });
            }
            "add" => {
                let path = op.get("path").and_then(Value::as_str).unwrap_or("").to_owned();
                let r = reply.clone();
                let handler = webview2_com::ProfileAddBrowserExtensionCompletedHandler::create(
                    Box::new(move |hr, item| {
                        r.send(match (hr, item) {
                            (Ok(()), Some(item)) => Ok(ext_info(&item)),
                            (Err(e), _) => Err(e.message()),
                            _ => Err("The extension was not added.".into()),
                        });
                        Ok(())
                    }),
                );
                reply.check(unsafe { profile.AddBrowserExtension(&HSTRING::from(path), &handler) });
            }
            "enable" | "remove" => {
                let on = op.get("on").and_then(Value::as_bool).unwrap_or(true);
                let r = reply.clone();
                ext_list(&profile, &reply, move |v| {
                    let Some(item) = v.into_iter().find(|i| string(|p| unsafe { i.Id(p) }) == id)
                    else {
                        r.send(Err("That extension is not installed.".into()));
                        return;
                    };
                    let r2 = r.clone();
                    if kind == "enable" {
                        let it = item.clone();
                        let h = webview2_com::BrowserExtensionEnableCompletedHandler::create(
                            Box::new(move |hr| {
                                r2.send(hr.map(|()| ext_info(&it)).map_err(|e| e.message()));
                                Ok(())
                            }),
                        );
                        r.check(unsafe { item.Enable(on, &h) });
                    } else {
                        let h = webview2_com::BrowserExtensionRemoveCompletedHandler::create(
                            Box::new(move |hr| {
                                r2.send(hr.map(|()| json!({"removed": true})).map_err(|e| e.message()));
                                Ok(())
                            }),
                        );
                        r.check(unsafe { item.Remove(&h) });
                    }
                });
            }
            _ => reply.send(Err(format!("unknown extension operation {kind:?}"))),
        }
    });
}

/// Mica needs Windows 11 (build 22000 or later).
pub(crate) fn supports_mica() -> bool {
    windows_build() >= 22000
}

/// See-through glass behind the window: Acrylic (the windows and desktop
/// behind, blurred) from Windows 11 22H2, Mica (the wallpaper's tint) on
/// earlier Windows 11. `dark` picks the tint. `false` = solid again.
pub(crate) fn set_glass(hwnd: HWND, on: bool, dark: bool) {
    use windows::Win32::Graphics::Dwm::{
        DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE,
        DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
    };
    let set = |attr, v: i32| unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            attr,
            std::ptr::from_ref(&v).cast(),
            std::mem::size_of::<i32>() as u32,
        );
    };
    set(DWMWA_USE_IMMERSIVE_DARK_MODE, i32::from(dark));
    set(
        DWMWA_SYSTEMBACKDROP_TYPE,
        if on {
            DWMSBT_TRANSIENTWINDOW.0
        } else {
            DWMSBT_NONE.0
        },
    );
}

/// Windows 11 rounded corners for a borderless window.
pub(crate) fn round_corners(hwnd: HWND) {
    use windows::Win32::Graphics::Dwm::{
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
    };
    let v = DWMWCP_ROUND.0;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::from_ref(&v).cast(),
            std::mem::size_of::<i32>() as u32,
        );
    }
}

/// Hide or show a window without hiding it (DWM cloak): it keeps its
/// place in the window manager, so showing it again is instant.
pub(crate) fn set_cloak(hwnd: HWND, on: bool) {
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};
    let v = BOOL::from(on);
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CLOAK,
            std::ptr::from_ref(&v).cast(),
            std::mem::size_of::<BOOL>() as u32,
        );
    }
}

/// `hwnd` is the window in front (has the keyboard).
pub(crate) fn is_foreground(hwnd: HWND) -> bool {
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() == hwnd }
}

/// A popup the shell is making a window for: WebView2 waits (deferral)
/// until the new page view is handed over.
struct PendingPopup {
    args: ICoreWebView2NewWindowRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
    env: ICoreWebView2Environment,
}

thread_local! {
    static POPUPS: RefCell<std::collections::HashMap<u64, PendingPopup>> =
        RefCell::new(std::collections::HashMap::new());
}

/// How long the shell has to hand over a popup view before WebView2's own
/// popup window is used instead.
const POPUP_WAIT_MS: u64 = 5000;

fn defer_popup(
    s: &Arc<Shared>,
    tab: TabId,
    sender: Option<&ICoreWebView2>,
    args: &ICoreWebView2NewWindowRequestedEventArgs,
    url: String,
) {
    let env = sender
        .and_then(|c| c.cast::<ICoreWebView2_2>().ok())
        .and_then(|c| unsafe { c.Environment() }.ok());
    let (Some(env), Ok(deferral)) = (env, unsafe { args.GetDeferral() }) else {
        // WebView2's own popup window.
        let _ = unsafe { args.SetHandled(false) };
        return;
    };
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let size = unsafe { args.WindowFeatures() }.ok().and_then(|f| {
        let mut has = BOOL::default();
        let (mut w, mut h) = (0u32, 0u32);
        unsafe {
            let _ = f.HasSize(&mut has);
            let _ = f.Width(&mut w);
            let _ = f.Height(&mut h);
        }
        (has.as_bool() && w > 0 && h > 0).then_some((w, h))
    });
    POPUPS.with(|p| {
        p.borrow_mut().insert(
            id,
            PendingPopup {
                args: args.clone(),
                deferral,
                env,
            },
        );
    });
    // After this handler returns: making a view inside it deadlocks.
    let s2 = s.clone();
    let url = if url.is_empty() {
        "about:blank".to_owned()
    } else {
        url
    };
    super::post_ui(move || {
        s2.emit(EngineEvent::PopupWindowRequested {
            tab,
            popup: id,
            url,
            size,
        });
    });
    post_ui_local_delayed(POPUP_WAIT_MS, move || cancel_popup(id));
}

/// The opener's environment, for the popup's view (it must share it).
pub(crate) fn popup_env(id: u64) -> Option<ICoreWebView2Environment> {
    POPUPS.with(|p| p.borrow().get(&id).map(|p| p.env.clone()))
}

/// Hand the popup's new view to the page that opened it. False if the
/// popup is gone (it waited too long and WebView2 showed its own).
pub(crate) fn finish_popup(id: u64, core: &ICoreWebView2) -> bool {
    let Some(p) = POPUPS.with(|p| p.borrow_mut().remove(&id)) else {
        return false;
    };
    let ok = unsafe { p.args.SetNewWindow(core) }.is_ok();
    unsafe {
        let _ = p.args.SetHandled(true);
        let _ = p.deferral.Complete();
    }
    super::trace(&format!("[popup] handed over {id} ok {ok}"));
    if ok {
        super::POPUPS_HANDED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    ok
}

/// Give `view` to the popup `id` once WebView2 has made it; if the popup
/// already went to WebView2's own window, load `url` as a page instead.
pub(crate) fn hand_popup(view: &tauri::Webview, id: u64, url: String) {
    super::trace(&format!("[popup] view made for {id}"));
    let r = view.with_webview(move |pw| {
        let Ok(core) = (unsafe { pw.controller().CoreWebView2() }) else {
            super::trace(&format!("[popup] no core for {id}"));
            return;
        };
        if !finish_popup(id, &core) {
            let _ = unsafe { core.Navigate(&HSTRING::from(url.as_str())) };
        }
    });
    if let Err(e) = r {
        super::trace(&format!("[popup] with_webview {id}: {e}"));
    }
}

/// No dsurf window came: WebView2's own popup window opens.
pub(crate) fn cancel_popup(id: u64) {
    if let Some(p) = POPUPS.with(|p| p.borrow_mut().remove(&id)) {
        super::trace(&format!("[popup] fallback {id}"));
        unsafe {
            let _ = p.args.SetHandled(false);
            let _ = p.deferral.Complete();
        }
    }
}

/// Whether `window.open` asked for a popup window rather than a tab: it
/// gave a size or position, or opened a blank window to fill in later
/// (OAuth, payment and "Sign in with…" flows do both).
fn wants_popup_window(args: &ICoreWebView2NewWindowRequestedEventArgs, url: &str) -> bool {
    if url.is_empty() || url == "about:blank" {
        return true;
    }
    let Ok(f) = (unsafe { args.WindowFeatures() }) else {
        return false;
    };
    let (mut size, mut pos) = (BOOL::default(), BOOL::default());
    unsafe {
        let _ = f.HasSize(&mut size);
        let _ = f.HasPosition(&mut pos);
    }
    size.as_bool() || pos.as_bool()
}

/// Draw `hwnd` as active although one of its own popups has the focus
/// (its glass would otherwise turn solid).
pub(crate) fn keep_active_look(hwnd: HWND) {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_NCACTIVATE};
    unsafe {
        let _ = SendMessageW(hwnd, WM_NCACTIVATE, Some(WPARAM(1)), Some(LPARAM(0)));
    }
}

/// Whether the system Acrylic backdrop exists (Windows 11 22H2, 22621+).
pub(crate) fn supports_acrylic() -> bool {
    windows_build() >= 22621
}

fn windows_build() -> u32 {
    #[repr(C)]
    struct OsVersionInfo {
        size: u32,
        major: u32,
        minor: u32,
        build: u32,
        platform: u32,
        csd: [u16; 128],
    }
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlGetVersion(info: *mut OsVersionInfo) -> i32;
    }
    let mut info = OsVersionInfo {
        size: std::mem::size_of::<OsVersionInfo>() as u32,
        major: 0,
        minor: 0,
        build: 0,
        platform: 0,
        csd: [0; 128],
    };
    // SAFETY: `info` is a valid, correctly sized OSVERSIONINFOW.
    let ok = unsafe { RtlGetVersion(&mut info) } == 0;
    if ok { info.build } else { 0 }
}

/// Adds the request filter's time to `FILTER_STATS` when dropped.
struct FilterTimer(std::time::Instant);

impl Drop for FilterTimer {
    fn drop(&mut self) {
        let us = u64::try_from(self.0.elapsed().as_micros()).unwrap_or(u64::MAX);
        if let Ok(mut s) = super::FILTER_STATS.lock() {
            s.0 += 1;
            s.1 += us;
            s.2 = s.2.max(us);
        }
    }
}

/// Milliseconds since the user last pressed a key or moved the mouse.
pub(crate) fn idle_ms() -> u32 {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    if unsafe { GetLastInputInfo(&mut info) }.as_bool() {
        unsafe { GetTickCount() }.wrapping_sub(info.dwTime)
    } else {
        u32::MAX
    }
}

/// Whether one of this process's windows is the foreground window.
pub(crate) fn dsurf_in_front() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut pid = 0u32;
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return false;
        }
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    pid == std::process::id()
}

// ------------------------------------------------------------ tab memory
// WebView2 lists its processes with the frames each one renders. A tab's
// main frame id finds its renderer; the renderer's private working set
// (what Task Manager shows as memory) is split between the tabs it renders.

struct MemJob {
    started: std::time::Instant,
    left: usize,
    frames: Vec<(TabId, u32)>,
    envs: Vec<ICoreWebView2Environment13>,
    shared: Arc<Shared>,
}

thread_local! {
    static MEM_JOB: RefCell<Option<MemJob>> = const { RefCell::new(None) };
}

pub(crate) fn tab_memory(views: Vec<(TabId, tauri::Webview)>, shared: Arc<Shared>) {
    if views.is_empty() {
        super::lock(&shared.tab_mem).clear();
        return;
    }
    let busy = MEM_JOB.with(|j| {
        j.borrow()
            .as_ref()
            .is_some_and(|j| j.started.elapsed().as_secs() < 30)
    });
    if busy {
        return;
    }
    MEM_JOB.with(|j| {
        *j.borrow_mut() = Some(MemJob {
            started: std::time::Instant::now(),
            left: views.len(),
            frames: Vec::new(),
            envs: Vec::new(),
            shared,
        });
    });
    for (tab, view) in views {
        let sent = view.with_webview(move |pw| {
            let got = unsafe {
                (|| {
                    let core = pw.controller().CoreWebView2()?;
                    let mut id = 0u32;
                    core.cast::<ICoreWebView2_20>()?.FrameId(&mut id)?;
                    let env = core
                        .cast::<ICoreWebView2_2>()?
                        .Environment()?
                        .cast::<ICoreWebView2Environment13>()?;
                    Ok::<_, windows_core::Error>((id, env))
                })()
            };
            mem_step(got.ok().map(|g| (tab, g)));
        });
        if sent.is_err() {
            mem_step(None);
        }
    }
}

fn mem_step(got: Option<(TabId, (u32, ICoreWebView2Environment13))>) {
    let ready = MEM_JOB.with(|j| {
        let mut j = j.borrow_mut();
        let job = j.as_mut()?;
        if let Some((tab, (id, env))) = got {
            job.frames.push((tab, id));
            if !job.envs.iter().any(|e| e.as_raw() == env.as_raw()) {
                job.envs.push(env);
            }
        }
        job.left = job.left.saturating_sub(1);
        if job.left == 0 { j.take() } else { None }
    });
    if let Some(job) = ready {
        mem_query(job);
    }
}

/// Frame id → renderer process id, from one environment's process list.
fn renderer_frames(list: &ICoreWebView2ProcessExtendedInfoCollection, out: &mut Vec<(u32, u32)>) {
    unsafe {
        let mut n = 0u32;
        if list.Count(&mut n).is_err() {
            return;
        }
        for i in 0..n {
            let Ok(info) = list.GetValueAtIndex(i) else {
                continue;
            };
            let Ok(p) = info.ProcessInfo() else { continue };
            let mut kind = COREWEBVIEW2_PROCESS_KIND::default();
            let mut pid = 0i32;
            if p.Kind(&mut kind).is_err()
                || kind != COREWEBVIEW2_PROCESS_KIND_RENDERER
                || p.ProcessId(&mut pid).is_err()
            {
                continue;
            }
            // Keep the collection alive while its iterator runs: on some
            // WebView2 runtimes (158 on Windows Server 2025) the iterator
            // does not hold it, and reading it after the collection was
            // released crashed dsurf.
            let Ok(frames) = info.AssociatedFrameInfos() else {
                continue;
            };
            let Ok(it) = frames.GetIterator() else {
                continue;
            };
            let mut has = BOOL::default();
            while it.HasCurrent(&mut has).is_ok() && has.as_bool() {
                if let Ok(f) = it
                    .GetCurrent()
                    .and_then(|f| f.cast::<ICoreWebView2FrameInfo2>())
                {
                    let mut id = 0u32;
                    if f.FrameId(&mut id).is_ok() {
                        out.push((id, pid as u32));
                    }
                }
                if it.MoveNext(&mut has).is_err() {
                    break;
                }
            }
            drop(it);
            drop(frames);
        }
    }
}

fn mem_query(job: MemJob) {
    let MemJob {
        frames,
        envs,
        shared,
        ..
    } = job;
    if envs.is_empty() {
        return;
    }
    type Acc = (usize, Vec<(u32, u32)>, Vec<(TabId, u32)>, Arc<Shared>);
    let acc: std::rc::Rc<RefCell<Acc>> =
        std::rc::Rc::new(RefCell::new((envs.len(), Vec::new(), frames, shared)));
    let finish_one = |acc: &std::rc::Rc<RefCell<Acc>>| {
        let mut a = acc.borrow_mut();
        a.0 -= 1;
        if a.0 > 0 {
            return;
        }
        let by_frame: std::collections::HashMap<u32, u32> = a.1.iter().copied().collect();
        let tabs: Vec<(TabId, u32)> =
            a.2.iter()
                .filter_map(|(t, f)| Some((*t, *by_frame.get(f)?)))
                .collect();
        let mut sharing: std::collections::HashMap<u32, u64> = std::collections::HashMap::new();
        for (_, pid) in &tabs {
            *sharing.entry(*pid).or_default() += 1;
        }
        let bytes: std::collections::HashMap<u32, u64> = sharing
            .keys()
            .filter_map(|pid| Some((*pid, private_bytes(*pid)?)))
            .collect();
        let mem = tabs
            .iter()
            .filter_map(|(t, pid)| Some((*t, bytes.get(pid)? / sharing[pid].max(1))))
            .collect();
        *super::lock(&a.3.tab_mem) = mem;
        *super::lock(&a.3.tab_pid) = tabs
            .iter()
            .map(|(t, pid)| (*t, (*pid, sharing[pid].max(1))))
            .collect();
    };
    for env in envs {
        let a = acc.clone();
        let handler = webview2_com::GetProcessExtendedInfosCompletedHandler::create(Box::new(
            move |_hr, list| {
                if let Some(list) = list {
                    renderer_frames(&list, &mut a.borrow_mut().1);
                }
                finish_one(&a);
                Ok(())
            },
        ));
        if unsafe { env.GetProcessExtendedInfos(&handler) }.is_err() {
            finish_one(&acc);
        }
    }
}

/// Processor time a process has used so far (100 ns).
pub(crate) fn cpu_time(pid: u32) -> Option<u64> {
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    let of = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut made, mut end, mut kernel, mut user) = Default::default();
        let ok = GetProcessTimes(h, &mut made, &mut end, &mut kernel, &mut user).is_ok();
        let _ = CloseHandle(h);
        ok.then(|| of(kernel) + of(user))
    }
}

/// A process's private working set (Task Manager's "Memory"), in bytes.
fn private_bytes(pid: u32) -> Option<u64> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
    };
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut c = PROCESS_MEMORY_COUNTERS_EX2 {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32,
            ..Default::default()
        };
        let ok = K32GetProcessMemoryInfo(h, (&raw mut c).cast::<PROCESS_MEMORY_COUNTERS>(), c.cb)
            .as_bool();
        let _ = CloseHandle(h);
        let v = if c.PrivateWorkingSetSize > 0 {
            c.PrivateWorkingSetSize
        } else {
            c.WorkingSetSize
        };
        ok.then_some(v as u64)
    }
}

// ------------------------------------------------------------ motion
// dsurf's own screens follow Windows' "Animation effects" unless the user
// chose otherwise: then they are told motion is (or is not) wanted.
// Websites always see Windows' setting.

fn apply_motion(core: &ICoreWebView2) {
    let params = match super::motion() {
        Some(true) => r#"{"features":[{"name":"prefers-reduced-motion","value":"no-preference"}]}"#,
        Some(false) => r#"{"features":[{"name":"prefers-reduced-motion","value":"reduce"}]}"#,
        None => r#"{"features":[]}"#,
    };
    call(core, "Emulation.setEmulatedMedia", params, |_| {});
}

/// A dsurf page loading ahead of its tab: the motion choice, as in a tab.
pub(crate) fn prepare_ui_view(view: &tauri::Webview) {
    note_ui_tab(view.label());
    let _ = view.with_webview(|pw| {
        if let Ok(core) = unsafe { pw.controller().CoreWebView2() } {
            apply_motion(&core);
        }
    });
}

/// Remember a UI tab's view, for [`motion_changed`].
pub(crate) fn note_ui_tab(label: &str) {
    UI_TABS.with(|t| t.borrow_mut().insert(label.to_owned()));
}

/// The motion choice changed: tell every open dsurf view.
pub(crate) fn motion_changed(app: &tauri::AppHandle) {
    use tauri::Manager;
    let labels: Vec<String> = UI_HOOKED
        .with(|h| h.borrow().iter().cloned().collect::<Vec<_>>())
        .into_iter()
        .chain(UI_TABS.with(|t| t.borrow().iter().cloned().collect::<Vec<_>>()))
        .collect();
    for l in labels {
        if let Some(v) = app.get_webview(&l) {
            let _ = v.with_webview(|pw| {
                if let Ok(core) = unsafe { pw.controller().CoreWebView2() } {
                    apply_motion(&core);
                }
            });
        }
    }
}

/// Read the page's icon (PNG) and report it as `FaviconImage`.
fn favicon_image(
    core: &ICoreWebView2_15,
    s: Arc<Shared>,
    tab: TabId,
    generation: u64,
    url: String,
) {
    let h = GetFaviconCompletedHandler::create(Box::new(move |hr, stream| {
        if hr.is_ok()
            && let Some(stream) = stream
            && s.is_current(tab, generation)
            && let Some(png) = read_stream(&stream, 64 * 1024)
            && !png.is_empty()
        {
            s.emit(EngineEvent::FaviconImage { tab, url, png });
        }
        Ok(())
    }));
    unsafe {
        let _ = core.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &h);
    }
}

/// A stream's bytes from the start, or None past `max`.
fn read_stream(stream: &windows::Win32::System::Com::IStream, max: usize) -> Option<Vec<u8>> {
    use windows::Win32::System::Com::STREAM_SEEK_SET;
    unsafe {
        let _ = stream.Seek(0, STREAM_SEEK_SET, None);
    }
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let mut n = 0u32;
        let hr = unsafe { stream.Read(buf.as_mut_ptr().cast(), buf.len() as u32, Some(&mut n)) };
        if hr.is_err() {
            return None;
        }
        if n == 0 {
            return Some(out);
        }
        out.extend_from_slice(&buf[..n as usize]);
        if out.len() > max {
            return None;
        }
    }
}
