//! 100% pure Rust Windows 11 Hardware Live Wallpaper Engine (`WorkerW` + Media Foundation `MFPlay`).
//!
//! Runs exclusively on the UI STA thread so all MFPlay events marshal safely with zero data races.
//! Supports both Windows 11 24H2+ raised desktop (`Progman` with `WS_EX_NOREDIRECTIONBITMAP`)
//! and classic `WorkerW` desktop layouts, never covering desktop icons as a fallback.

#![cfg(target_os = "windows")]

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::mem::{size_of, zeroed};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, PAINTSTRUCT, ScreenToClient,
};
use windows::Win32::Media::MediaFoundation::{
    IMFPMediaPlayer, IMFPMediaPlayerCallback, IMFPMediaPlayerCallback_Impl, MFP_CREATION_OPTIONS,
    MFP_EVENT_HEADER, MFP_EVENT_TYPE_ERROR, MFP_EVENT_TYPE_MEDIAITEM_CREATED,
    MFP_EVENT_TYPE_MEDIAITEM_SET, MFP_EVENT_TYPE_PLAY, MFP_EVENT_TYPE_PLAYBACK_ENDED,
    MFP_EVENT_TYPE_RATE_SET, MFP_MEDIAITEM_CREATED_EVENT, MFP_POSITIONTYPE_100NS,
    MFPCreateMediaPlayer, MFVideoARMode_None, MFVideoARMode_PreservePicture, MFVideoNormalizedRect,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{APTTYPE_MAINSTA, APTTYPE_STA, CoGetApartmentType};
use windows::Win32::System::Diagnostics::Debug::OutputDebugStringW;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, EnumWindows,
    FindWindowExW, FindWindowW, GA_PARENT, GWL_EXSTYLE, GWLP_USERDATA, GetAncestor, GetShellWindow,
    GetWindowLongPtrW, GetWindowThreadProcessId, HWND_TOP, IsWindow, IsWindowVisible, LWA_ALPHA,
    RegisterClassExW, SMTO_ABORTIFHUNG, SMTO_BLOCK, SW_HIDE, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SendMessageTimeoutW, SetLayeredWindowAttributes,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_ERASEBKGND, WM_NCDESTROY, WM_PAINT,
    WNDCLASSEXW, WS_CHILD, WS_CLIPSIBLINGS, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
};
use windows_core::{BOOL, HRESULT, PCWSTR, implement, w};

use crate::config::WallpaperFit;
use crate::engine::{PhysicalDisplay, WallpaperSpec};
use crate::win_display::to_wide_null;

#[derive(Clone, Copy, Default)]
struct Desktop {
    icons: HWND,
    worker: HWND,
    parent: HWND,
}

impl Desktop {
    fn is_valid(self) -> bool {
        !self.parent.0.is_null()
    }

    fn raised(self) -> bool {
        self.parent != self.worker
    }
}

fn process_of(hwnd: HWND) -> u32 {
    if hwnd.0.is_null() {
        return 0;
    }
    let mut pid = 0u32;
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    pid
}

fn locate_desktop(progman: HWND, pid: u32) -> Desktop {
    let ex_style = unsafe { GetWindowLongPtrW(progman, GWL_EXSTYLE) } as u32;
    if (ex_style & WS_EX_NOREDIRECTIONBITMAP.0) != 0 {
        let icons = unsafe { FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), None) }
            .unwrap_or_default();
        let worker = unsafe { FindWindowExW(Some(progman), Some(icons), w!("WorkerW"), None) }
            .unwrap_or_default();
        if process_of(icons) == pid && process_of(worker) == pid {
            return Desktop {
                icons,
                worker,
                parent: progman,
            };
        }
        return Desktop::default();
    }

    struct Search {
        pid: u32,
        found: Desktop,
    }

    unsafe extern "system" fn enum_proc(top: HWND, lparam: LPARAM) -> BOOL {
        let ctx = unsafe { &mut *(lparam.0 as *mut Search) };
        if process_of(top) != ctx.pid {
            return BOOL(1);
        }
        let icons = unsafe { FindWindowExW(Some(top), None, w!("SHELLDLL_DefView"), None) }
            .unwrap_or_default();
        if process_of(icons) != ctx.pid {
            return BOOL(1);
        }
        let worker =
            unsafe { FindWindowExW(None, Some(top), w!("WorkerW"), None) }.unwrap_or_default();
        if process_of(worker) != ctx.pid {
            return BOOL(1);
        }
        ctx.found = Desktop {
            icons,
            worker,
            parent: worker,
        };
        BOOL(0)
    }

    let mut search = Search {
        pid,
        found: Desktop::default(),
    };
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut search as *mut Search as isize));
    }
    search.found
}

fn find_desktop() -> Desktop {
    let progman = unsafe { FindWindowW(w!("Progman"), None) }.unwrap_or_default();
    let pid = process_of(unsafe { GetShellWindow() });
    if pid == 0 || process_of(progman) != pid {
        return Desktop::default();
    }

    let desktop = locate_desktop(progman, pid);
    if desktop.is_valid() {
        return desktop;
    }

    static NEXT_REQUEST: AtomicU64 = AtomicU64::new(0);
    let now = unsafe { GetTickCount64() };
    let prev = NEXT_REQUEST.load(Ordering::Relaxed);
    if now < prev {
        return Desktop::default();
    }
    NEXT_REQUEST.store(now + 3000, Ordering::Relaxed);

    let mut result = 0usize;
    unsafe {
        let _ = SendMessageTimeoutW(
            progman,
            0x052C,
            WPARAM(0xD),
            LPARAM(1),
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            300,
            Some(&mut result),
        );
    }
    locate_desktop(progman, pid)
}

struct SlotInner {
    hwnd: HWND,
    desktop: Desktop,
    player: Option<IMFPMediaPlayer>,
    path: String,
    origin: POINT,
    width: i32,
    height: i32,
    fit: WallpaperFit,
    speed: f32,
    mute: bool,
    volume: f32,
    paused: bool,
    media_loaded: bool,
    ended: bool,
    retry_after: u64,
    detached: bool,
}

impl Default for SlotInner {
    fn default() -> Self {
        Self {
            hwnd: HWND::default(),
            desktop: Desktop::default(),
            player: None,
            path: String::new(),
            origin: POINT::default(),
            width: 0,
            height: 0,
            fit: WallpaperFit::Fill,
            speed: 1.0,
            mute: true,
            volume: 0.0,
            paused: false,
            media_loaded: false,
            ended: false,
            retry_after: 0,
            detached: false,
        }
    }
}

impl SlotInner {
    fn close(&mut self) {
        self.detached = true;
        if !self.hwnd.0.is_null() {
            unsafe {
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            }
        }
        if let Some(player) = self.player.take() {
            unsafe {
                let _ = player.Shutdown();
            }
        }
        if !self.hwnd.0.is_null() {
            let h = self.hwnd;
            self.hwnd = HWND::default();
            unsafe {
                let _ = DestroyWindow(h);
            }
        }
        self.media_loaded = false;
        self.ended = false;
    }

    fn fail(&mut self, hr: HRESULT) {
        let msg = to_wide_null(&format!(
            "LumaWin wallpaper failed (0x{:08X})\n",
            hr.0 as u32
        ));
        unsafe { OutputDebugStringW(PCWSTR(msg.as_ptr())) };
        self.retry_after = unsafe { GetTickCount64() } + 30_000;
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    fn update_video(&self) {
        let Some(player) = &self.player else {
            return;
        };
        let mut crop = MFVideoNormalizedRect {
            left: 0.0,
            top: 0.0,
            right: 1.0,
            bottom: 1.0,
        };
        let mut fill = false;
        if self.fit == WallpaperFit::Fill && self.width > 0 && self.height > 0 {
            let mut native = SIZE::default();
            let mut aspect = SIZE::default();
            if unsafe { player.GetNativeVideoSize(Some(&mut native), Some(&mut aspect)) }.is_ok() {
                if aspect.cx <= 0 || aspect.cy <= 0 {
                    aspect = native;
                }
                if aspect.cx > 0 && aspect.cy > 0 {
                    let ratio = (self.width as f64 * aspect.cy as f64)
                        / (self.height as f64 * aspect.cx as f64);
                    if ratio < 1.0 {
                        crop.left = ((1.0 - ratio) / 2.0) as f32;
                        crop.right = 1.0 - crop.left;
                    } else {
                        crop.top = ((1.0 - 1.0 / ratio) / 2.0) as f32;
                        crop.bottom = 1.0 - crop.top;
                    }
                    fill = true;
                }
            }
        }
        unsafe {
            if player.SetVideoSourceRect(&crop).is_err() {
                fill = false;
            }
            let ar_mode = if fill {
                MFVideoARMode_None.0
            } else {
                MFVideoARMode_PreservePicture.0
            };
            let _ = player.SetAspectRatioMode(ar_mode as u32);
            let _ = player.UpdateVideo();
        }
    }

    fn update_audio(&self) {
        let Some(player) = &self.player else {
            return;
        };
        unsafe {
            let _ = player.SetVolume(if self.mute { 0.0 } else { self.volume });
            let _ = player.SetMute(self.mute);
        }
    }

    fn play(&mut self) {
        if self.paused {
            return;
        }
        let Some(player) = self.player.clone() else {
            return;
        };
        if self.ended {
            let pos = PROPVARIANT::from(0i64);
            if let Err(err) = unsafe { player.SetPosition(&MFP_POSITIONTYPE_100NS, &pos) } {
                self.fail(err.code());
                return;
            }
            self.ended = false;
        }
        if let Err(err) = unsafe { player.Play() } {
            self.fail(err.code());
        }
    }

    fn attached(&self) -> bool {
        let d = self.desktop;
        if self.hwnd.0.is_null() || !d.is_valid() {
            return false;
        }
        unsafe {
            GetAncestor(self.hwnd, GA_PARENT) == d.parent
                && IsWindow(Some(d.icons)).as_bool()
                && IsWindow(Some(d.worker)).as_bool()
                && (!d.raised()
                    || (GetAncestor(d.icons, GA_PARENT) == d.parent
                        && GetAncestor(d.worker, GA_PARENT) == d.parent))
        }
    }
}

#[implement(IMFPMediaPlayerCallback)]
struct WallpaperCallback {
    slot: Rc<RefCell<SlotInner>>,
}

impl IMFPMediaPlayerCallback_Impl for WallpaperCallback_Impl {
    fn OnMediaPlayerEvent(&self, header: *const MFP_EVENT_HEADER) {
        if header.is_null() {
            return;
        }
        let hdr = unsafe { &*header };
        let Ok(mut slot) = self.slot.try_borrow_mut() else {
            return;
        };
        if slot.detached || slot.player.is_none() || slot.hwnd.0.is_null() || slot.retry_after != 0
        {
            return;
        }

        if hdr.hrEvent.is_err() {
            if hdr.eEventType != MFP_EVENT_TYPE_RATE_SET {
                slot.fail(hdr.hrEvent);
            }
            return;
        }

        match hdr.eEventType {
            MFP_EVENT_TYPE_MEDIAITEM_CREATED => {
                let ev = unsafe { &*(header as *const MFP_MEDIAITEM_CREATED_EVENT) };
                let Some(item) = ev.pMediaItem.as_ref() else {
                    slot.fail(HRESULT(-2147467261i32)); // E_POINTER
                    return;
                };
                let mut has_video = BOOL(0);
                let mut selected = BOOL(0);
                if let Err(err) =
                    unsafe { item.HasVideo(Some(&mut has_video), Some(&mut selected)) }
                {
                    slot.fail(err.code());
                    return;
                }
                if !has_video.as_bool() || !selected.as_bool() {
                    slot.fail(HRESULT(-2147467259i32)); // E_FAIL
                    return;
                }
                if let Some(player) = slot.player.clone()
                    && let Err(err) = unsafe { player.SetMediaItem(item) }
                {
                    slot.fail(err.code());
                }
            }
            MFP_EVENT_TYPE_MEDIAITEM_SET => {
                slot.media_loaded = true;
                slot.update_video();
                slot.update_audio();
                if (slot.speed - 1.0).abs() > 0.01
                    && let Some(player) = &slot.player
                {
                    unsafe {
                        let _ = player.SetRate(slot.speed);
                    }
                }
                slot.play();
            }
            MFP_EVENT_TYPE_PLAY => {
                if !unsafe { IsWindowVisible(slot.hwnd) }.as_bool() {
                    let insert_after = if slot.desktop.raised() {
                        slot.desktop.icons
                    } else {
                        HWND_TOP
                    };
                    let ok = unsafe {
                        SetWindowPos(
                            slot.hwnd,
                            Some(insert_after),
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        )
                    }
                    .is_ok();
                    if !ok {
                        slot.fail(HRESULT(-2147467259i32));
                        return;
                    }
                    slot.update_video();
                }
            }
            MFP_EVENT_TYPE_PLAYBACK_ENDED => {
                slot.ended = true;
                slot.play();
            }
            MFP_EVENT_TYPE_ERROR => {
                slot.fail(HRESULT(-2147467259i32));
            }
            _ => {}
        }
    }
}

thread_local! {
    static WP_CLASS_REGISTERED: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "system" fn wallpaper_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const RefCell<SlotInner>;
        if !ptr.is_null()
            && let Ok(mut slot) = unsafe { &*ptr }.try_borrow_mut()
        {
            slot.hwnd = HWND::default();
        }
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        }
    }
    if msg == WM_ERASEBKGND {
        return LRESULT(1);
    }
    if msg == WM_PAINT {
        let mut ps = PAINTSTRUCT::default();
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const RefCell<SlotInner>;
        let updated = if !ptr.is_null()
            && let Ok(slot) = unsafe { &*ptr }.try_borrow()
            && let Some(player) = &slot.player
        {
            unsafe {
                let _ = player.UpdateVideo();
            }
            true
        } else {
            false
        };
        if !updated {
            let br = unsafe { CreateSolidBrush(COLORREF(0x0012_0E0C)) };
            unsafe {
                FillRect(hdc, &ps.rcPaint, br);
                let _ = DeleteObject(br.into());
            }
        }
        unsafe {
            let _ = EndPaint(hwnd, &ps);
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

fn ensure_wallpaper_window_class() -> bool {
    WP_CLASS_REGISTERED.with(|reg| {
        if reg.get() {
            return true;
        }
        let hinst = unsafe { GetModuleHandleW(None) }.unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wallpaper_wnd_proc),
            hInstance: hinst.into(),
            lpszClassName: w!("LumaWinWallpaperHost"),
            ..Default::default()
        };
        let ok = unsafe { RegisterClassExW(&wc) } != 0;
        reg.set(ok);
        ok
    })
}

fn open_slot(slot_rc: &Rc<RefCell<SlotInner>>, mut screen: POINT) {
    if !ensure_wallpaper_window_class() {
        return;
    }
    let desktop = find_desktop();
    if !desktop.is_valid() || !unsafe { ScreenToClient(desktop.parent, &mut screen) }.as_bool() {
        return;
    }

    let (width, height, path) = {
        let mut s = slot_rc.borrow_mut();
        s.detached = false;
        s.desktop = desktop;
        s.origin = screen;
        (s.width, s.height, s.path.clone())
    };

    let mut ex = WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
    if desktop.raised() {
        ex |= WS_EX_LAYERED;
    }
    let hinst = unsafe { GetModuleHandleW(None) }.unwrap_or_default();
    let Ok(hwnd) = (unsafe {
        CreateWindowExW(
            ex,
            w!("LumaWinWallpaperHost"),
            w!(""),
            WS_CHILD | WS_CLIPSIBLINGS,
            screen.x,
            screen.y,
            width,
            height,
            Some(desktop.parent),
            None,
            Some(hinst.into()),
            None,
        )
    }) else {
        return;
    };

    {
        let mut s = slot_rc.borrow_mut();
        s.hwnd = hwnd;
        let raw_ptr = Rc::as_ptr(slot_rc) as isize;
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw_ptr);
        }
        if desktop.raised()
            && unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA) }.is_err()
        {
            s.fail(HRESULT(-2147467259i32));
            return;
        }
    }

    if path.is_empty() {
        slot_rc.borrow_mut().fail(HRESULT(-2147024809i32)); // E_INVALIDARG
        return;
    }

    let cb: IMFPMediaPlayerCallback = WallpaperCallback {
        slot: Rc::clone(slot_rc),
    }
    .into();
    let mut player_opt: Option<IMFPMediaPlayer> = None;
    let create_res = unsafe {
        MFPCreateMediaPlayer(
            PCWSTR::null(),
            false,
            MFP_CREATION_OPTIONS(0), // Marshal callbacks to UI STA thread
            &cb,
            Some(hwnd),
            Some(&mut player_opt),
        )
    };
    let Ok(()) = create_res else {
        slot_rc.borrow_mut().fail(create_res.unwrap_err().code());
        return;
    };
    let Some(player) = player_opt else {
        slot_rc.borrow_mut().fail(HRESULT(-2147467261i32));
        return;
    };
    slot_rc.borrow_mut().player = Some(player.clone());

    let wpath = to_wide_null(&path);
    if let Err(err) =
        unsafe { player.CreateMediaItemFromURL(PCWSTR(wpath.as_ptr()), false, 0, None) }
    {
        slot_rc.borrow_mut().fail(err.code());
    }
}

#[derive(Default)]
pub struct WallpaperManager {
    slots: BTreeMap<String, Rc<RefCell<SlotInner>>>,
}

impl WallpaperManager {
    pub fn apply(&mut self, display: &PhysicalDisplay, spec: WallpaperSpec<'_>) {
        if display.id.is_empty() {
            return;
        }
        let Some(video_path) = spec.path.filter(|p| !p.is_empty()) else {
            if let Some(slot_rc) = self.slots.remove(&display.id) {
                slot_rc.borrow_mut().close();
            }
            return;
        };
        if display.width <= 0 || display.height <= 0 {
            if let Some(slot_rc) = self.slots.remove(&display.id) {
                slot_rc.borrow_mut().close();
            }
            return;
        }

        // Only attach live wallpaper windows from the UI STA thread (never during one-shot CLI).
        let mut apt = unsafe { zeroed() };
        let mut qual = unsafe { zeroed() };
        if unsafe { CoGetApartmentType(&mut apt, &mut qual) }.is_err()
            || (apt != APTTYPE_STA && apt != APTTYPE_MAINSTA)
        {
            return;
        }

        let slot_rc = self
            .slots
            .entry(display.id.clone())
            .or_insert_with(|| Rc::new(RefCell::new(SlotInner::default())))
            .clone();

        {
            let mut slot = slot_rc.borrow_mut();
            if slot.path != video_path {
                slot.close();
                slot.path = video_path.to_string();
                slot.retry_after = 0;
            } else if slot.retry_after != 0 {
                slot.close();
                if unsafe { GetTickCount64() } < slot.retry_after {
                    return;
                }
                slot.retry_after = 0;
            }
        }

        let screen = POINT {
            x: display.left,
            y: display.top,
        };
        let mut origin = screen;
        let need_open = {
            let slot = slot_rc.borrow();
            !slot.attached()
                || !unsafe { ScreenToClient(slot.desktop.parent, &mut origin) }.as_bool()
        };

        if need_open {
            {
                let mut slot = slot_rc.borrow_mut();
                slot.close();
                slot.width = display.width;
                slot.height = display.height;
                slot.fit = spec.fit;
                slot.speed = spec.speed;
                slot.mute = spec.mute;
                slot.volume = spec.volume;
                slot.paused = spec.paused;
            }
            open_slot(&slot_rc, screen);
            return;
        }

        let mut slot = slot_rc.borrow_mut();
        let moved = slot.origin.x != origin.x
            || slot.origin.y != origin.y
            || slot.width != display.width
            || slot.height != display.height;
        if moved {
            if unsafe {
                SetWindowPos(
                    slot.hwnd,
                    None,
                    origin.x,
                    origin.y,
                    display.width,
                    display.height,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )
            }
            .is_err()
            {
                slot.close();
                return;
            }
            slot.origin = origin;
            slot.width = display.width;
            slot.height = display.height;
        }

        let video_changed = moved || slot.fit != spec.fit;
        let audio_changed = slot.mute != spec.mute || (slot.volume - spec.volume).abs() > 0.005;
        let rate_changed = (slot.speed - spec.speed).abs() > 0.01;
        let pause_changed = slot.paused != spec.paused;

        slot.fit = spec.fit;
        slot.speed = spec.speed;
        slot.mute = spec.mute;
        slot.volume = spec.volume;
        slot.paused = spec.paused;

        if !slot.media_loaded {
            return;
        }
        if video_changed {
            slot.update_video();
        }
        if audio_changed {
            slot.update_audio();
        }
        if rate_changed && let Some(player) = &slot.player {
            unsafe {
                let _ = player.SetRate(spec.speed);
            }
        }
        if pause_changed {
            if !spec.paused {
                slot.play();
            } else if !slot.ended
                && let Some(player) = slot.player.clone()
                && let Err(err) = unsafe { player.Pause() }
            {
                slot.fail(err.code());
            }
        }
    }

    pub fn shutdown_all(&mut self) {
        for slot_rc in self.slots.values() {
            slot_rc.borrow_mut().close();
        }
        self.slots.clear();
    }
}
