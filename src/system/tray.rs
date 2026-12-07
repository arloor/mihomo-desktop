use crate::system::proxy::SystemProxyTakeoverState;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};

#[derive(Debug, Clone)]
pub enum TrayCommand {
    ShowWindow,
    ToggleWindow,
    EnableSystemProxy,
    DisableSystemProxy,
    ReapplySystemProxy,
    ToggleTun,
    SetMode(String),
    RestartService,
    Quit,
}

#[derive(Debug, Clone)]
pub struct TrayState {
    pub visible: bool,
    pub proxy_state: SystemProxyTakeoverState,
    pub proxy_reason: Option<String>,
    pub proxy_server: String,
    pub tun_enabled: bool,
    pub mode: String,
    pub service_running: bool,
    pub main_hwnd: isize,
}

const TRAY_TUN: StatusIcon = StatusIcon {
    png: include_bytes!("../../assets/tray-tun.png"),
    resource: 5,
};
const TRAY_EFFECTIVE: StatusIcon = StatusIcon {
    png: include_bytes!("../../assets/tray-effective.png"),
    resource: 3,
};
const TRAY_WARNING: StatusIcon = StatusIcon {
    png: include_bytes!("../../assets/tray-warning.png"),
    resource: 4,
};
const TRAY_UNMANAGED: StatusIcon = StatusIcon {
    png: include_bytes!("../../assets/tray-unmanaged.png"),
    resource: 2,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct StatusIcon {
    png: &'static [u8],
    resource: u16,
}

fn status_icon(
    proxy_state: SystemProxyTakeoverState,
    tun_enabled: bool,
    service_running: bool,
) -> StatusIcon {
    if tun_enabled && service_running {
        return TRAY_TUN;
    }
    match proxy_state {
        SystemProxyTakeoverState::ManagedEffective => TRAY_EFFECTIVE,
        SystemProxyTakeoverState::ManagedIneffective => TRAY_WARNING,
        SystemProxyTakeoverState::Unmanaged => TRAY_UNMANAGED,
    }
}

impl Default for TrayState {
    fn default() -> Self {
        Self {
            visible: false,
            proxy_state: SystemProxyTakeoverState::Unmanaged,
            proxy_reason: None,
            proxy_server: "127.0.0.1:7890".to_string(),
            tun_enabled: false,
            mode: "rule".to_string(),
            service_running: false,
            main_hwnd: 0,
        }
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::OnceLock;
    use std::sync::atomic::AtomicBool;
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, POINT,
        WPARAM,
    };
    use windows_sys::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject, HBITMAP};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::{
        CreateMutexW, GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId,
        SetProcessWorkingSetSize,
    };
    use windows_sys::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
        Shell_NotifyIconW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
        DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, EnumWindows, FindWindowW,
        GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetCursorPos, GetMessageW, GetSystemMetrics,
        GetWindow, GetWindowLongW, GetWindowTextW, GetWindowThreadProcessId, HICON, ICON_BIG,
        ICON_SMALL, InsertMenuItemW, IsIconic, IsWindow, IsWindowVisible, LR_DEFAULTCOLOR,
        MENUITEMINFOW, MF_CHECKED, MF_SEPARATOR, MF_STRING, MFS_CHECKED, MIIM_CHECKMARKS, MIIM_ID,
        MIIM_STATE, MIIM_STRING, MSG, PostMessageW, PostThreadMessageW, RegisterClassW,
        RegisterWindowMessageW, SM_CXICON, SM_CXMENUCHECK, SM_CXSMICON, SM_CYICON, SM_CYMENUCHECK,
        SM_CYSMICON, SW_HIDE, SW_RESTORE, SW_SHOW, SendMessageW, SetForegroundWindow,
        SetMenuDefaultItem, ShowWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY,
        TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WM_APP, WM_CLOSE,
        WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WM_SETICON, WNDCLASSW,
        WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };

    const TRAY_CLASS_NAME: &str = "MihomoDesktopTrayWindow";
    const SINGLE_INSTANCE_MUTEX: &str = "Local\\MihomoDesktopSingleInstanceMutex";
    const TRAY_ICON_ID: u32 = 1001;

    const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
    const WM_TRAY_SYNC: u32 = WM_APP + 2;
    const WM_TRAY_WAKE_MAIN: u32 = WM_APP + 3;
    const WM_TRAY_SHUTDOWN: u32 = WM_APP + 4;

    const ID_SHOW_WINDOW: usize = 2001;
    const ID_PROXY_ENABLE: usize = 2002;
    const ID_PROXY_DISABLE: usize = 2003;
    const ID_PROXY_REAPPLY: usize = 2004;
    const ID_TOGGLE_TUN: usize = 2005;
    const ID_MODE_RULE: usize = 2006;
    const ID_MODE_GLOBAL: usize = 2007;
    const ID_MODE_DIRECT: usize = 2008;
    const ID_RESTART_SERVICE: usize = 2009;
    const ID_QUIT: usize = 2010;

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    pub struct SingleInstanceGuard(HANDLE);

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            unsafe {
                if !self.0.is_null() {
                    CloseHandle(self.0);
                }
            }
        }
    }

    /// Acquire a per-session single-instance mutex.
    /// If another GUI instance is already running, wakes its window and returns `None`.
    pub fn acquire_single_instance() -> Option<SingleInstanceGuard> {
        unsafe {
            let name = to_wide(SINGLE_INSTANCE_MUTEX);
            let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            if handle.is_null() {
                return Some(SingleInstanceGuard(std::ptr::null_mut()));
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(handle);
                // Try to wake the existing instance's tray controller
                let cls = to_wide(TRAY_CLASS_NAME);
                let tray_hwnd = FindWindowW(cls.as_ptr(), std::ptr::null());
                if !tray_hwnd.is_null() {
                    PostMessageW(tray_hwnd, WM_TRAY_WAKE_MAIN, 0, 0);
                } else {
                    // Fallback: wake visible window titled "Mihomo Desktop"
                    let title = to_wide("Mihomo Desktop");
                    let main_hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
                    if !main_hwnd.is_null() {
                        show_and_focus_main_window(main_hwnd as isize);
                    }
                }
                return None;
            }
            Some(SingleInstanceGuard(handle))
        }
    }

    /// Locate our process's primary GPUI top-level HWND (excluding hidden helper/tray windows).
    pub fn find_current_process_main_hwnd() -> Option<isize> {
        struct SearchCtx {
            pid: u32,
            exact: isize,
            fallback: isize,
        }

        unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> i32 {
            let ctx = unsafe { &mut *(lparam as *mut SearchCtx) };
            let mut win_pid = 0u32;
            unsafe { GetWindowThreadProcessId(hwnd, &mut win_pid) };
            if win_pid != ctx.pid {
                return 1;
            }
            // Skip owned helper windows
            if unsafe { !GetWindow(hwnd, GW_OWNER).is_null() } {
                return 1;
            }
            // Skip tool/message helper windows (e.g. GPUI's hidden platform window)
            let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 };
            if (ex_style & WS_EX_TOOLWINDOW) != 0 {
                return 1;
            }
            // Skip our own tray message window
            let mut cls_buf = [0u16; 128];
            let cls_len =
                unsafe { GetClassNameW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32) };
            if cls_len > 0 {
                let cls = String::from_utf16_lossy(&cls_buf[..cls_len as usize]);
                if cls == TRAY_CLASS_NAME {
                    return 1;
                }
            }
            let mut title_buf = [0u16; 128];
            let title_len =
                unsafe { GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32) };
            if title_len > 0 {
                let title = String::from_utf16_lossy(&title_buf[..title_len as usize]);
                if title == "Mihomo Desktop" {
                    ctx.exact = hwnd as isize;
                    return 0; // exact match found
                }
            }
            if ctx.fallback == 0 && (ex_style & WS_EX_APPWINDOW) != 0 {
                ctx.fallback = hwnd as isize;
            }
            1
        }

        let mut ctx = SearchCtx {
            pid: unsafe { GetCurrentProcessId() },
            exact: 0,
            fallback: 0,
        };
        unsafe {
            EnumWindows(Some(enum_proc), &mut ctx as *mut _ as LPARAM);
        }
        let found = if ctx.exact != 0 {
            ctx.exact
        } else {
            ctx.fallback
        };
        (found != 0).then_some(found)
    }

    pub fn main_window_is_shown(hwnd: isize) -> bool {
        let h = hwnd as HWND;
        unsafe { IsWindowVisible(h) != 0 && IsIconic(h) == 0 }
    }

    pub fn hide_main_window(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        unsafe {
            let h = hwnd as HWND;
            if IsWindow(h) != 0 {
                ShowWindow(h, SW_HIDE);
            }
        }
    }

    /// Ask Windows to gently trim cold pages from our process working set when hiding to tray.
    pub fn trim_working_set() {
        unsafe {
            SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
        }
    }

    pub fn show_and_focus_main_window(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        unsafe {
            let h = hwnd as HWND;
            if IsWindow(h) != 0 {
                ShowWindow(h, SW_SHOW);
                if IsIconic(h) != 0 {
                    ShowWindow(h, SW_RESTORE);
                }
                SetForegroundWindow(h);
            }
        }
    }

    fn window_icon_key(s: &TrayState) -> (isize, StatusIcon) {
        (
            s.main_hwnd,
            status_icon(s.proxy_state, s.tun_enabled, s.service_running),
        )
    }

    fn set_taskbar_icon(hwnd: isize, resource: u16) -> anyhow::Result<()> {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::Storage::EnhancedStorage::{
            PKEY_AppUserModel_ID, PKEY_AppUserModel_RelaunchCommand,
            PKEY_AppUserModel_RelaunchDisplayNameResource, PKEY_AppUserModel_RelaunchIconResource,
        };
        use windows::Win32::UI::Shell::PropertiesSystem::{
            IPropertyStore, SHGetPropertyStoreForWindow,
        };
        let exe = std::env::current_exe()?;
        let exe = exe.display();
        unsafe {
            let props: IPropertyStore = SHGetPropertyStoreForWindow(HWND(hwnd as _))?;
            for (key, value) in [
                (PKEY_AppUserModel_RelaunchCommand, format!(r#""{exe}""#)),
                (
                    PKEY_AppUserModel_RelaunchDisplayNameResource,
                    format!("@{exe},-16"),
                ),
                (
                    PKEY_AppUserModel_RelaunchIconResource,
                    format!("{exe},-{resource}"),
                ),
                (PKEY_AppUserModel_ID, "Arloor.MihomoDesktop".into()),
            ] {
                props.SetValue(&key, &value.as_str().into())?;
            }
            props.Commit()?;
        }
        Ok(())
    }

    fn apply_window_icon((hwnd, icon): (isize, StatusIcon)) {
        if hwnd == 0 || unsafe { IsWindow(hwnd as HWND) } == 0 {
            return;
        }
        let png = icon.png;
        if let Err(err) = set_taskbar_icon(hwnd, icon.resource) {
            tracing::warn!("Updating taskbar icon: {err}");
        }
        // WM_SETICON borrows the handle. Reuse process-lifetime icons across window
        // recreation and status changes, keyed by artwork and native pixel size.
        static ICONS: OnceLock<Mutex<std::collections::HashMap<(usize, i32, i32), isize>>> =
            OnceLock::new();
        for (kind, cx, cy) in [
            (ICON_BIG, SM_CXICON, SM_CYICON),
            (ICON_SMALL, SM_CXSMICON, SM_CYSMICON),
        ] {
            let width = unsafe { GetSystemMetrics(cx) };
            let height = unsafe { GetSystemMetrics(cy) };
            let key = (png.as_ptr() as usize, width, height);
            let mut icons = ICONS.get_or_init(Default::default).lock().unwrap();
            let handle = match icons.get(&key) {
                Some(&handle) => handle,
                None => {
                    let handle = create_status_icon(png, width, height) as isize;
                    if handle == 0 {
                        continue;
                    }
                    icons.insert(key, handle);
                    handle
                }
            };
            drop(icons);
            unsafe { SendMessageW(hwnd as HWND, WM_SETICON, kind as WPARAM, handle) };
        }
    }

    struct TrayRuntime {
        state: Arc<Mutex<TrayState>>,
        cmd_tx: mpsc::Sender<TrayCommand>,
        taskbar_created_msg: u32,
        stopping: AtomicBool,
        icon_added: Mutex<bool>,
        current_icon: Mutex<isize>,
    }

    static TRAY_RUNTIME: OnceLock<Arc<TrayRuntime>> = OnceLock::new();

    #[derive(Clone)]
    pub struct TrayController {
        state: Arc<Mutex<TrayState>>,
        tray_hwnd: Arc<AtomicIsize>,
    }

    impl TrayController {
        pub fn start(initial: TrayState, cmd_tx: mpsc::Sender<TrayCommand>) -> Self {
            apply_window_icon(window_icon_key(&initial));
            let state = Arc::new(Mutex::new(initial));
            let tray_hwnd = Arc::new(AtomicIsize::new(0));
            let taskbar_created_msg = unsafe {
                let msg_name = to_wide("TaskbarCreated");
                RegisterWindowMessageW(msg_name.as_ptr())
            };

            let runtime = Arc::new(TrayRuntime {
                state: Arc::clone(&state),
                cmd_tx,
                taskbar_created_msg,
                stopping: AtomicBool::new(false),
                icon_added: Mutex::new(false),
                current_icon: Mutex::new(0),
            });
            let _ = TRAY_RUNTIME.set(Arc::clone(&runtime));

            let hwnd_slot = Arc::clone(&tray_hwnd);
            let thread = std::thread::Builder::new()
                .name("mihomo-tray".to_string())
                .spawn(move || unsafe {
                    let hinstance = GetModuleHandleW(std::ptr::null());
                    let cls_name = to_wide(TRAY_CLASS_NAME);
                    let wc = WNDCLASSW {
                        style: 0,
                        lpfnWndProc: Some(tray_wnd_proc),
                        cbClsExtra: 0,
                        cbWndExtra: 0,
                        hInstance: hinstance,
                        hIcon: std::ptr::null_mut(),
                        hCursor: std::ptr::null_mut(),
                        hbrBackground: std::ptr::null_mut(),
                        lpszMenuName: std::ptr::null(),
                        lpszClassName: cls_name.as_ptr(),
                    };
                    RegisterClassW(&wc);

                    while !runtime.stopping.load(Ordering::SeqCst) {
                        let hwnd = CreateWindowExW(
                            WS_EX_TOOLWINDOW,
                            cls_name.as_ptr(),
                            cls_name.as_ptr(),
                            0,
                            0,
                            0,
                            0,
                            0,
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                            hinstance,
                            std::ptr::null(),
                        );
                        if hwnd.is_null() {
                            tracing::warn!(
                                "Creating notification window: {}",
                                std::io::Error::last_os_error()
                            );
                            std::thread::sleep(std::time::Duration::from_secs(1));
                            continue;
                        }
                        hwnd_slot.store(hwnd as isize, Ordering::SeqCst);

                        if runtime.stopping.load(Ordering::SeqCst) {
                            DestroyWindow(hwnd);
                            break;
                        }
                        // Apply initial state immediately
                        PostMessageW(hwnd, WM_TRAY_SYNC, 0, 0);

                        let mut msg: MSG = std::mem::zeroed();
                        while IsWindow(hwnd) != 0
                            && GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0
                        {
                            TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                        }
                        hwnd_slot.store(0, Ordering::SeqCst);
                        if IsWindow(hwnd) != 0 {
                            DestroyWindow(hwnd);
                        }
                    }
                });

            if let Err(err) = thread {
                tracing::error!("Starting notification thread: {err}");
            }
            Self { state, tray_hwnd }
        }

        pub fn update(&self, edit: impl FnOnce(&mut TrayState)) {
            let (previous, current) = {
                let mut state = self.state.lock().unwrap();
                let previous = window_icon_key(&state);
                edit(&mut state);
                (previous, window_icon_key(&state))
            };
            if previous.0 != current.0 || previous.1.resource != current.1.resource {
                apply_window_icon(current);
            }
            let h = self.tray_hwnd.load(Ordering::SeqCst);
            if h != 0 {
                unsafe {
                    PostMessageW(h as HWND, WM_TRAY_SYNC, 0, 0);
                }
            }
        }

        pub fn shutdown(&self) {
            if let Some(rt) = TRAY_RUNTIME.get() {
                rt.stopping.store(true, Ordering::SeqCst);
            }
            {
                let mut g = self.state.lock().unwrap();
                g.visible = false;
            }
            let h = self.tray_hwnd.load(Ordering::SeqCst);
            if h != 0 {
                unsafe {
                    PostMessageW(h as HWND, WM_TRAY_SHUTDOWN, 0, 0);
                }
            }
        }
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let Some(rt) = TRAY_RUNTIME.get() else {
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        };

        if msg == rt.taskbar_created_msg && rt.taskbar_created_msg != 0 {
            // Explorer restarted; mark icon as not added and re-sync
            *rt.icon_added.lock().unwrap() = false;
            sync_tray_icon(hwnd, rt);
            return 0;
        }

        match msg {
            // Only our explicit shutdown may destroy the notification callback window.
            WM_CLOSE => 0,
            WM_TRAY_SYNC => {
                sync_tray_icon(hwnd, rt);
                0
            }
            WM_TRAY_WAKE_MAIN => {
                let main_hwnd = rt.state.lock().unwrap().main_hwnd;
                show_and_focus_main_window(main_hwnd);
                let _ = rt.cmd_tx.send(TrayCommand::ShowWindow);
                0
            }
            WM_TRAY_SHUTDOWN => {
                unsafe { DestroyWindow(hwnd) };
                0
            }
            WM_DESTROY => {
                remove_tray_icon(hwnd, rt);
                unsafe { PostThreadMessageW(GetCurrentThreadId(), WM_NULL, 0, 0) };
                0
            }
            WM_TRAY_CALLBACK => {
                let event = (lparam as u32) & 0xFFFF;
                match event {
                    WM_LBUTTONUP => {
                        let _ = rt.cmd_tx.send(TrayCommand::ToggleWindow);
                    }
                    WM_RBUTTONUP | WM_CONTEXTMENU => {
                        show_context_menu(hwnd, rt);
                    }
                    _ => {}
                }
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    fn sync_tray_icon(hwnd: HWND, rt: &TrayRuntime) {
        let snapshot = rt.state.lock().unwrap().clone();
        if !snapshot.visible {
            remove_tray_icon(hwnd, rt);
            return;
        }

        let new_icon = create_status_icon(
            window_icon_key(&snapshot).1.png,
            unsafe { GetSystemMetrics(SM_CXSMICON) },
            unsafe { GetSystemMetrics(SM_CYSMICON) },
        );
        if new_icon.is_null() {
            return;
        }
        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_ICON_ID;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY_CALLBACK;
        nid.hIcon = new_icon;

        let tip = build_tooltip(&snapshot);
        let tip_w: Vec<u16> = OsStr::new(&tip).encode_wide().collect();
        let copy_len = tip_w.len().min(nid.szTip.len() - 1);
        nid.szTip[..copy_len].copy_from_slice(&tip_w[..copy_len]);
        nid.szTip[copy_len] = 0;

        let mut added = rt.icon_added.lock().unwrap();
        let ok = unsafe {
            (*added && Shell_NotifyIconW(NIM_MODIFY, &nid) != 0)
                || Shell_NotifyIconW(NIM_ADD, &nid) != 0
                || Shell_NotifyIconW(NIM_MODIFY, &nid) != 0
        };
        *added = ok;
        if !ok {
            unsafe { DestroyIcon(new_icon) };
            return;
        }

        let mut prev_icon = rt.current_icon.lock().unwrap();
        if *prev_icon != 0 {
            unsafe {
                DestroyIcon(*prev_icon as HICON);
            }
        }
        *prev_icon = new_icon as isize;
    }

    fn remove_tray_icon(hwnd: HWND, rt: &TrayRuntime) {
        let mut added = rt.icon_added.lock().unwrap();
        if *added {
            let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = hwnd;
            nid.uID = TRAY_ICON_ID;
            unsafe {
                Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            *added = false;
        }
        let mut prev_icon = rt.current_icon.lock().unwrap();
        if *prev_icon != 0 {
            unsafe {
                DestroyIcon(*prev_icon as HICON);
            }
            *prev_icon = 0;
        }
    }

    fn build_tooltip(s: &TrayState) -> String {
        let tun_str = if s.tun_enabled { "开" } else { "关" };
        let svc_str = if s.service_running {
            "运行中"
        } else {
            "已停止"
        };
        let proxy_line = match (&s.proxy_state, &s.proxy_reason) {
            (SystemProxyTakeoverState::ManagedIneffective, Some(reason)) => {
                format!("{} ({reason})", s.proxy_state.label())
            }
            _ => s.proxy_state.label().to_string(),
        };
        format!(
            "Mihomo Desktop\n系统代理: {}\nTUN: {} | 服务: {}",
            proxy_line, tun_str, svc_str
        )
    }

    fn show_context_menu(hwnd: HWND, rt: &TrayRuntime) {
        let s = rt.state.lock().unwrap().clone();
        unsafe {
            let hmenu = CreatePopupMenu();
            if hmenu.is_null() {
                return;
            }

            let add_item = |flags: u32, id: usize, text: &str| {
                let w = to_wide(text);
                AppendMenuW(hmenu, flags, id, w.as_ptr());
            };

            add_item(MF_STRING, ID_SHOW_WINDOW, "打开 Mihomo Desktop");
            SetMenuDefaultItem(hmenu, ID_SHOW_WINDOW as u32, 0);
            AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());

            // Single Surge-style 3-state System Proxy row:
            // - Unmanaged:          (blank) 设置为系统代理
            // - ManagedEffective:     ✓     设置为系统代理
            // - ManagedIneffective:   -     设置为系统代理
            let mut dash_bmp: HBITMAP = std::ptr::null_mut();
            match s.proxy_state {
                SystemProxyTakeoverState::Unmanaged => {
                    add_item(MF_STRING, ID_PROXY_ENABLE, "设置为系统代理");
                }
                SystemProxyTakeoverState::ManagedEffective => {
                    add_item(MF_STRING | MF_CHECKED, ID_PROXY_DISABLE, "设置为系统代理");
                }
                SystemProxyTakeoverState::ManagedIneffective => {
                    dash_bmp = create_mixed_dash_bitmap();
                    let mut label_w = to_wide("设置为系统代理");
                    let mut mii: MENUITEMINFOW = std::mem::zeroed();
                    mii.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
                    mii.fMask = MIIM_ID | MIIM_STATE | MIIM_STRING | MIIM_CHECKMARKS;
                    mii.wID = ID_PROXY_REAPPLY as u32;
                    mii.fState = MFS_CHECKED;
                    mii.hbmpChecked = dash_bmp;
                    mii.hbmpUnchecked = std::ptr::null_mut();
                    mii.dwTypeData = label_w.as_mut_ptr();
                    InsertMenuItemW(hmenu, u32::MAX, 1, &mii);
                }
            }

            let tun_flags = MF_STRING | if s.tun_enabled { MF_CHECKED } else { 0 };
            add_item(tun_flags, ID_TOGGLE_TUN, "TUN 虚拟网卡模式");

            AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());

            let mode_lower = s.mode.to_ascii_lowercase();
            add_item(
                MF_STRING | if mode_lower == "rule" { MF_CHECKED } else { 0 },
                ID_MODE_RULE,
                "代理模式：规则 (Rule)",
            );
            add_item(
                MF_STRING
                    | if mode_lower == "global" {
                        MF_CHECKED
                    } else {
                        0
                    },
                ID_MODE_GLOBAL,
                "代理模式：全局 (Global)",
            );
            add_item(
                MF_STRING
                    | if mode_lower == "direct" {
                        MF_CHECKED
                    } else {
                        0
                    },
                ID_MODE_DIRECT,
                "代理模式：直连 (Direct)",
            );

            AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());
            add_item(MF_STRING, ID_RESTART_SERVICE, "重启 Mihomo 服务");
            add_item(MF_STRING, ID_QUIT, "退出 Mihomo Desktop");

            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            SetForegroundWindow(hwnd);
            let cmd = TrackPopupMenu(
                hmenu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY | TPM_LEFTALIGN | TPM_BOTTOMALIGN,
                pt.x,
                pt.y,
                0,
                hwnd,
                std::ptr::null(),
            ) as usize;
            PostMessageW(hwnd, WM_NULL, 0, 0);
            DestroyMenu(hmenu);
            if !dash_bmp.is_null() {
                DeleteObject(dash_bmp as _);
            }

            match cmd {
                ID_SHOW_WINDOW => {
                    show_and_focus_main_window(s.main_hwnd);
                    let _ = rt.cmd_tx.send(TrayCommand::ShowWindow);
                }
                ID_PROXY_ENABLE => {
                    let _ = rt.cmd_tx.send(TrayCommand::EnableSystemProxy);
                }
                ID_PROXY_DISABLE => {
                    let _ = rt.cmd_tx.send(TrayCommand::DisableSystemProxy);
                }
                ID_PROXY_REAPPLY => {
                    let _ = rt.cmd_tx.send(TrayCommand::ReapplySystemProxy);
                }
                ID_TOGGLE_TUN => {
                    let _ = rt.cmd_tx.send(TrayCommand::ToggleTun);
                }
                ID_MODE_RULE => {
                    let _ = rt.cmd_tx.send(TrayCommand::SetMode("rule".to_string()));
                }
                ID_MODE_GLOBAL => {
                    let _ = rt.cmd_tx.send(TrayCommand::SetMode("global".to_string()));
                }
                ID_MODE_DIRECT => {
                    let _ = rt.cmd_tx.send(TrayCommand::SetMode("direct".to_string()));
                }
                ID_RESTART_SERVICE => {
                    let _ = rt.cmd_tx.send(TrayCommand::RestartService);
                }
                ID_QUIT => {
                    let _ = rt.cmd_tx.send(TrayCommand::Quit);
                }
                _ => {}
            }
        }
    }

    /// Create a crisp monochrome '-' (indeterminate/mixed) bitmap sized to Windows' menu checkmark
    /// metrics (`SM_CXMENUCHECK x SM_CYMENUCHECK`). In Win32 monochrome checkmarks, bit `1` is
    /// transparent background and bit `0` is rendered in the active menu text color.
    fn create_mixed_dash_bitmap() -> HBITMAP {
        unsafe {
            let w = GetSystemMetrics(SM_CXMENUCHECK).clamp(11, 32);
            let h = GetSystemMetrics(SM_CYMENUCHECK).clamp(11, 32);
            // Each scanline of a 1-bpp bitmap must be WORD (16-bit) aligned.
            let stride_bytes = (((w as usize) + 15) / 16) * 2;
            let mut bits = vec![0xFFu8; stride_bytes * (h as usize)];

            let x0 = (w / 4).max(2);
            let x1 = (w - x0 - 1).max(x0 + 3);
            let mid = h / 2;
            let thickness = if h >= 18 { 2 } else { 1 };
            let y0 = mid - thickness / 2;
            let y1 = y0 + thickness; // inclusive -> 2px or 3px crisp dash

            for y in y0..=y1.min(h - 1) {
                for x in x0..=x1.min(w - 1) {
                    let byte_idx = (y as usize) * stride_bytes + (x as usize) / 8;
                    let bit_mask = 0x80u8 >> ((x as usize) % 8);
                    bits[byte_idx] &= !bit_mask; // 0 = foreground dash pixel
                }
            }

            CreateBitmap(w, h, 1, 1, bits.as_ptr() as *const _)
        }
    }

    fn create_status_icon(png: &[u8], width: i32, height: i32) -> HICON {
        unsafe {
            CreateIconFromResourceEx(
                png.as_ptr(),
                png.len() as u32,
                1,
                0x0003_0000,
                width,
                height,
                LR_DEFAULTCOLOR,
            )
        }
    }
}

#[cfg(not(windows))]
mod win {
    use super::*;
    pub struct SingleInstanceGuard;
    pub fn acquire_single_instance() -> Option<SingleInstanceGuard> {
        Some(SingleInstanceGuard)
    }
    pub fn find_current_process_main_hwnd() -> Option<isize> {
        None
    }
    pub fn main_window_is_shown(_: isize) -> bool {
        false
    }
    pub fn hide_main_window(_: isize) {}
    pub fn trim_working_set() {}
    pub fn show_and_focus_main_window(_: isize) {}

    #[derive(Clone)]
    pub struct TrayController;
    impl TrayController {
        pub fn start(_: TrayState, _: mpsc::Sender<TrayCommand>) -> Self {
            Self
        }
        pub fn update(&self, _: impl FnOnce(&mut TrayState)) {}
        pub fn shutdown(&self) {}
    }
}

pub use win::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_icon_color_reflects_tun_and_proxy_states() {
        // TUN enabled + service running -> Purple (#A855F7) regardless of system proxy state
        assert_eq!(
            status_icon(SystemProxyTakeoverState::Unmanaged, true, true),
            TRAY_TUN
        );
        assert_eq!(
            status_icon(SystemProxyTakeoverState::ManagedEffective, true, true),
            TRAY_TUN
        );
        assert_eq!(
            status_icon(SystemProxyTakeoverState::ManagedIneffective, true, true),
            TRAY_TUN
        );

        // TUN enabled but service stopped -> falls back to system proxy color
        assert_eq!(
            status_icon(SystemProxyTakeoverState::Unmanaged, true, false),
            TRAY_UNMANAGED
        );
        assert_eq!(
            status_icon(SystemProxyTakeoverState::ManagedIneffective, true, false),
            TRAY_WARNING
        );

        // TUN disabled -> uses system proxy takeover colors
        assert_eq!(
            status_icon(SystemProxyTakeoverState::ManagedEffective, false, true),
            TRAY_EFFECTIVE
        );
        assert_eq!(
            status_icon(SystemProxyTakeoverState::ManagedIneffective, false, true),
            TRAY_WARNING
        );
        assert_eq!(
            status_icon(SystemProxyTakeoverState::Unmanaged, false, true),
            TRAY_UNMANAGED
        );
    }
}
