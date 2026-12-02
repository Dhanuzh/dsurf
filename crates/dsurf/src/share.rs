//! "Share page": the operating system's share sheet (Windows), else
//! the caller falls back to copying the link.

/// Show the share sheet for `url` over the window `hwnd`.
#[cfg(windows)]
pub fn share(hwnd: cef::sys::cef_window_handle_t, title: &str, url: &str) -> Result<(), String> {
    use windows::ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager};
    use windows::Foundation::{TypedEventHandler, Uri};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::IDataTransferManagerInterop;
    use windows::core::HSTRING;

    thread_local! {
        /// The handler registered for the previous share, removed before
        /// the next one so handlers never pile up.
        static LAST: std::cell::RefCell<Option<(DataTransferManager, i64)>> =
            const { std::cell::RefCell::new(None) };
    }

    let hwnd = HWND(hwnd.0.cast());
    let interop: IDataTransferManagerInterop =
        windows::core::factory::<DataTransferManager, IDataTransferManagerInterop>()
            .map_err(|e| e.to_string())?;
    // SAFETY: `hwnd` is a live top-level window of this process.
    let manager: DataTransferManager =
        unsafe { interop.GetForWindow(hwnd) }.map_err(|e| e.to_string())?;
    LAST.with(|l| {
        if let Some((m, token)) = l.borrow_mut().take() {
            let _ = m.RemoveDataRequested(token);
        }
    });
    let title = HSTRING::from(if title.is_empty() { url } else { title });
    let text = HSTRING::from(url);
    let link = Uri::CreateUri(&text).map_err(|e| e.to_string())?;
    let handler = TypedEventHandler::<DataTransferManager, DataRequestedEventArgs>::new(
        move |_, args| {
            if let Some(args) = args.as_ref() {
                let data = args.Request()?.Data()?;
                data.Properties()?.SetTitle(&title)?;
                data.SetWebLink(&link)?;
                data.SetText(&text)?;
            }
            Ok(())
        },
    );
    let token = manager
        .DataRequested(&handler)
        .map_err(|e| e.to_string())?;
    LAST.with(|l| *l.borrow_mut() = Some((manager, token)));
    // SAFETY: as above.
    unsafe { interop.ShowShareUIForWindow(hwnd) }.map_err(|e| e.to_string())
}

/// No share sheet on this platform.
#[cfg(not(windows))]
pub fn share(_hwnd: cef::sys::cef_window_handle_t, _title: &str, _url: &str) -> Result<(), String> {
    Err("no share sheet on this platform".into())
}
