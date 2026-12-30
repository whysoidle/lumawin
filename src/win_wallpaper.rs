//! 100% pure Rust Windows 11 Hardware Live Wallpaper Engine (`WorkerW` + Media Foundation `MFPlay`).
//!
//! Runs exclusively on the UI STA thread so all MFPlay events marshal safely with zero data races.
//! Supports both Windows 11 24H2+ raised desktop (`Progman` with `WS_EX_NOREDIRECTIONBITMAP`)
//! and classic `WorkerW` desktop layouts, never covering desktop icons as a fallback.

#![cfg(target_os = "windows")]

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::mem::{size_of, zeroed};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};

use windows::Win32::Foundation::{
    COLORREF, E_FAIL, E_POINTER, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, InvalidateRect, PAINTSTRUCT,
    ScreenToClient,
};
use windows::Win32::Media::MediaFoundation::{
    IMFPMediaPlayer, IMFPMediaPlayerCallback, IMFPMediaPlayerCallback_Impl, MFP_CREATION_OPTIONS,
    MFP_EVENT_HEADER, MFP_EVENT_TYPE_ERROR, MFP_EVENT_TYPE_MEDIAITEM_CREATED,
    MFP_EVENT_TYPE_MEDIAITEM_SET, MFP_EVENT_TYPE_PLAY, MFP_EVENT_TYPE_PLAYBACK_ENDED,
    MFP_EVENT_TYPE_POSITION_SET, MFP_EVENT_TYPE_RATE_SET, MFP_MEDIAITEM_CREATED_EVENT,
    MFP_MEDIAPLAYER_STATE_PLAYING, MFP_POSITIONTYPE_100NS, MFPCreateMediaPlayer,
    MFVideoARMode_None, MFVideoARMode_PreservePicture, MFVideoNormalizedRect,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{APTTYPE_MAINSTA, APTTYPE_STA, CoGetApartmentType};
use windows::Win32::System::Diagnostics::Debug::OutputDebugStringW;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, EnumWindows,
    FindWindowExW, FindWindowW, GA_PARENT, GWL_EXSTYLE, GWLP_USERDATA, GetAncestor, GetClientRect,
    GetShellWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, HWND_TOP,
    IsWindowVisible, LWA_ALPHA, RegisterClassExW, SMTO_ABORTIFHUNG, SMTO_BLOCK, SW_HIDE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SendMessageTimeoutW,
    SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_ERASEBKGND,
    WM_NCDESTROY, WM_PAINT, WM_SIZE, WNDCLASSEXW, WS_CHILD, WS_CLIPSIBLINGS, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
};
use windows_core::{BOOL, HRESULT, PCWSTR, implement, w};

use crate::config::WallpaperFit;
use crate::engine::{PhysicalDisplay, WallpaperSpec};
use crate::win_display::to_wide_null;

#[derive(Clone, Copy, Default)]
struct Desktop {
    pid: u32,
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
                pid,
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
            pid: ctx.pid,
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

// A callback can outlive the window, and a COM Release need not run on the STA.
// Keep only a generation number in COM and GWLP_USERDATA. The owning UI thread
// upgrades a weak reference for the duration of a message, never a raw Rc pointer.
thread_local! {
    static WP_CLASS_REGISTERED: Cell<bool> = const { Cell::new(false) };
    static HOSTS: RefCell<BTreeMap<isize, Weak<Slot>>> = const { RefCell::new(BTreeMap::new()) };
}

fn lookup(id: isize) -> Option<Rc<Slot>> {
    HOSTS
        .try_with(|hosts| hosts.borrow().get(&id)?.upgrade())
        .ok()
        .flatten()
}

#[derive(Clone, Copy)]
struct Settings {
    fit: WallpaperFit,
    speed: f32,
    mute: bool,
    volume: f32,
    paused: bool,
}

impl From<WallpaperSpec<'_>> for Settings {
    fn from(spec: WallpaperSpec<'_>) -> Self {
        Self {
            fit: spec.fit,
            speed: spec.speed,
            mute: spec.mute,
            volume: spec.volume,
            paused: spec.paused,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Playback {
    Loading,
    Ready,
    Playing,
    Ended,
    Seeking,
}

impl Playback {
    fn transition(self, paused: bool) -> Option<Self> {
        match (self, paused) {
            (Self::Ended, false) => Some(Self::Seeking),
            (Self::Ready, false) => Some(Self::Playing),
            (Self::Playing, true) => Some(Self::Ready),
            _ => None,
        }
    }
}

struct Slot {
    id: isize,
    hwnd: Cell<HWND>,
    desktop: Desktop,
    player: RefCell<Option<IMFPMediaPlayer>>,
    path: String,
    settings: Cell<Settings>,
    playback: Cell<Playback>,
    retry_after: Cell<u64>,
}

const FULL_FRAME: MFVideoNormalizedRect = MFVideoNormalizedRect {
    left: 0.0,
    top: 0.0,
    right: 1.0,
    bottom: 1.0,
};

fn center_crop(width: i32, height: i32, aspect: SIZE) -> Option<MFVideoNormalizedRect> {
    if width <= 0 || height <= 0 || aspect.cx <= 0 || aspect.cy <= 0 {
        return None;
    }
    let ratio = (width as f64 * aspect.cy as f64) / (height as f64 * aspect.cx as f64);
    let mut crop = FULL_FRAME;
    if ratio < 1.0 {
        crop.left = ((1.0 - ratio) / 2.0) as f32;
        crop.right = 1.0 - crop.left;
    } else {
        crop.top = ((1.0 - 1.0 / ratio) / 2.0) as f32;
        crop.bottom = 1.0 - crop.top;
    }
    (crop.left < crop.right && crop.top < crop.bottom).then_some(crop)
}

impl Slot {
    // All RefCell guards are released before calls that can pump messages.
    fn player(&self) -> Option<IMFPMediaPlayer> {
        if self.hwnd.get().0.is_null() || self.retry_after.get() != 0 {
            return None;
        }
        self.player.borrow().clone()
    }

    fn close(&self) {
        let _ = HOSTS.try_with(|hosts| hosts.borrow_mut().remove(&self.id));
        let hwnd = self.hwnd.take();
        let player = self.player.take();
        if let Some(player) = player {
            unsafe {
                let _ = player.Shutdown();
            }
        }
        // Shutdown can pump WM_NCDESTROY. Never touch a recycled HWND.
        if !hwnd.0.is_null()
            && unsafe {
                GetWindowThreadProcessId(hwnd, None) == GetCurrentThreadId()
                    && GetWindowLongPtrW(hwnd, GWLP_USERDATA) == self.id
            }
        {
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(hwnd);
            }
        }
    }

    fn fail(&self, hr: HRESULT) {
        let msg = to_wide_null(&format!(
            "LumaWin wallpaper failed (0x{:08X})\n",
            hr.0 as u32
        ));
        unsafe { OutputDebugStringW(PCWSTR(msg.as_ptr())) };
        self.retry_after.set(unsafe { GetTickCount64() } + 30_000);
        if !self.hwnd.get().0.is_null() {
            unsafe {
                let _ = ShowWindow(self.hwnd.get(), SW_HIDE);
            }
        }
    }

    fn update_video(&self) {
        let Some(player) = self.player() else { return };
        let hwnd = self.hwnd.get();
        let mut client = RECT::default();
        let mut native = SIZE::default();
        let mut aspect = SIZE::default();
        let crop = if self.settings.get().fit == WallpaperFit::Fill
            && unsafe { GetClientRect(hwnd, &mut client) }.is_ok()
            && unsafe { player.GetNativeVideoSize(Some(&mut native), Some(&mut aspect)) }.is_ok()
        {
            if aspect.cx <= 0 || aspect.cy <= 0 {
                aspect = native;
            }
            center_crop(client.right, client.bottom, aspect)
        } else {
            None
        };
        unsafe {
            // Restore both controls on Fit or partial failure, including when
            // the previous layout already applied a nontrivial crop.
            if !crop.is_some_and(|rect| {
                player.SetVideoSourceRect(&rect).is_ok()
                    && player
                        .SetAspectRatioMode(MFVideoARMode_None.0 as u32)
                        .is_ok()
            }) {
                let _ = player.SetVideoSourceRect(&FULL_FRAME);
                let _ = player.SetAspectRatioMode(MFVideoARMode_PreservePicture.0 as u32);
            }
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }

    fn update_audio(&self, player: &IMFPMediaPlayer) {
        let s = self.settings.get();
        unsafe {
            let _ = player.SetVolume(if s.mute { 0.0 } else { s.volume });
            let _ = player.SetMute(s.mute);
        }
    }

    fn sync_playback(&self) {
        let Some(player) = self.player() else { return };
        // Commit the transition before calling MFPlay, which can re-enter us.
        let Some(next) = self.playback.get().transition(self.settings.get().paused) else {
            return;
        };
        self.playback.set(next);
        let result = match next {
            Playback::Seeking => {
                let pos = PROPVARIANT::from(0i64); // MFP_POSITIONTYPE_100NS requires VT_I8.
                unsafe { player.SetPosition(&MFP_POSITIONTYPE_100NS, &pos) }
            }
            Playback::Playing => unsafe { player.Play() },
            Playback::Ready => unsafe { player.Pause() },
            Playback::Loading | Playback::Ended => return,
        };
        if let Err(err) = result {
            self.fail(err.code());
        }
    }

    fn attached(&self) -> bool {
        let hwnd = self.hwnd.get();
        let d = self.desktop;
        !hwnd.0.is_null()
            && unsafe {
                GetWindowLongPtrW(hwnd, GWLP_USERDATA) == self.id
                    && GetAncestor(hwnd, GA_PARENT) == d.parent
                    && process_of(GetShellWindow()) == d.pid
                    && process_of(d.icons) == d.pid
                    && process_of(d.worker) == d.pid
                    && if d.raised() {
                        GetAncestor(d.icons, GA_PARENT) == d.parent
                            && FindWindowExW(Some(d.parent), Some(d.icons), w!("WorkerW"), None)
                                .is_ok_and(|worker| worker == d.worker)
                    } else {
                        // Explorer can move DefView to a surviving WorkerW without
                        // changing its PID. Validate the original sibling order.
                        let icon_parent = GetAncestor(d.icons, GA_PARENT);
                        !icon_parent.0.is_null()
                            && icon_parent != d.parent
                            && FindWindowExW(None, Some(icon_parent), w!("WorkerW"), None)
                                .is_ok_and(|worker| worker == d.worker)
                    }
            }
    }

    fn show(&self) {
        let hwnd = self.hwnd.get();
        if !self.attached() {
            return;
        }
        let d = self.desktop;
        // On raised desktops Explorer may reorder its children during shell
        // changes. Restore the host strictly between DefView and WorkerW.
        if unsafe { IsWindowVisible(hwnd) }.as_bool()
            && (!d.raised()
                || unsafe {
                    FindWindowExW(Some(d.parent), Some(hwnd), w!("SHELLDLL_DefView"), None).is_err()
                        && FindWindowExW(Some(d.parent), Some(hwnd), w!("WorkerW"), None)
                            .is_ok_and(|worker| worker == d.worker)
                })
        {
            return;
        }
        let after = if self.desktop.raised() {
            self.desktop.icons
        } else {
            HWND_TOP
        };
        if let Err(err) = unsafe {
            SetWindowPos(
                hwnd,
                Some(after),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        } {
            self.fail(err.code());
            return;
        }
        self.update_video();
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.close();
    }
}

#[implement(IMFPMediaPlayerCallback)]
struct WallpaperCallback {
    id: isize,
}

impl IMFPMediaPlayerCallback_Impl for WallpaperCallback_Impl {
    fn OnMediaPlayerEvent(&self, header: *const MFP_EVENT_HEADER) {
        let Some(hdr) = (unsafe { header.as_ref() }) else {
            return;
        };
        let Some(slot) = lookup(self.id) else { return };
        let Some(player) = slot.player() else { return };
        if hdr.hrEvent.is_err() {
            if hdr.eEventType != MFP_EVENT_TYPE_RATE_SET {
                slot.fail(hdr.hrEvent);
            }
            return;
        }
        match hdr.eEventType {
            MFP_EVENT_TYPE_MEDIAITEM_CREATED => {
                let ev = unsafe { &*header.cast::<MFP_MEDIAITEM_CREATED_EVENT>() };
                let Some(item) = ev.pMediaItem.as_ref() else {
                    slot.fail(E_POINTER);
                    return;
                };
                let mut has_video = BOOL(0);
                let mut selected = BOOL(0);
                if let Err(err) =
                    unsafe { item.HasVideo(Some(&mut has_video), Some(&mut selected)) }
                {
                    slot.fail(err.code());
                } else if !has_video.as_bool() || !selected.as_bool() {
                    slot.fail(E_FAIL);
                } else if let Err(err) = unsafe { player.SetMediaItem(item) } {
                    slot.fail(err.code());
                }
            }
            MFP_EVENT_TYPE_MEDIAITEM_SET => {
                slot.update_video();
                slot.update_audio(&player);
                let speed = slot.settings.get().speed;
                if (speed - 1.0).abs() > 0.01 {
                    unsafe {
                        let _ = player.SetRate(speed);
                    }
                }
                slot.playback.set(Playback::Ready);
                slot.sync_playback();
            }
            MFP_EVENT_TYPE_PLAY => slot.show(),
            MFP_EVENT_TYPE_PLAYBACK_ENDED if slot.playback.get() != Playback::Seeking => {
                slot.playback.set(Playback::Ended);
                slot.sync_playback();
            }
            MFP_EVENT_TYPE_POSITION_SET if slot.playback.get() == Playback::Seeking => {
                // A running player can resume on its own after SetPosition.
                slot.playback
                    .set(if hdr.eState == MFP_MEDIAPLAYER_STATE_PLAYING {
                        Playback::Playing
                    } else {
                        Playback::Ready
                    });
                slot.sync_playback();
            }
            MFP_EVENT_TYPE_ERROR => slot.fail(E_FAIL),
            _ => {}
        }
    }
}

unsafe extern "system" fn wallpaper_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    let host = || {
        lookup(unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) })
            .filter(|slot| slot.hwnd.get() == hwnd)
    };
    match msg {
        WM_NCDESTROY => {
            if let Some(slot) = host() {
                slot.hwnd.set(HWND::default());
            }
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_SIZE => {
            if let Some(slot) = host() {
                slot.update_video();
            }
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            let updated = host()
                .and_then(|slot| slot.player())
                .is_some_and(|player| unsafe { player.UpdateVideo() }.is_ok());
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
        _ => {}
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

fn open_slot(display: &PhysicalDisplay, path: &str, spec: WallpaperSpec<'_>) -> Option<Rc<Slot>> {
    if !ensure_wallpaper_window_class() {
        return None;
    }
    let desktop = find_desktop();
    let mut origin = POINT {
        x: display.left,
        y: display.top,
    };
    if !desktop.is_valid() || !unsafe { ScreenToClient(desktop.parent, &mut origin) }.as_bool() {
        return None;
    }

    let mut ex = WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
    if desktop.raised() {
        ex |= WS_EX_LAYERED;
    }
    let hinst = unsafe { GetModuleHandleW(None) }.unwrap_or_default();
    let hwnd = unsafe {
        CreateWindowExW(
            ex,
            w!("LumaWinWallpaperHost"),
            w!(""),
            WS_CHILD | WS_CLIPSIBLINGS,
            origin.x,
            origin.y,
            display.width,
            display.height,
            Some(desktop.parent),
            None,
            Some(hinst.into()),
            None,
        )
    }
    .ok()?;

    static NEXT_ID: AtomicIsize = AtomicIsize::new(1);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, id);
        if GetWindowLongPtrW(hwnd, GWLP_USERDATA) != id {
            let _ = DestroyWindow(hwnd);
            return None;
        }
    }
    let slot = Rc::new(Slot {
        id,
        hwnd: Cell::new(hwnd),
        desktop,
        player: RefCell::default(),
        path: path.into(),
        settings: Cell::new(spec.into()),
        playback: Cell::new(Playback::Loading),
        retry_after: Cell::new(0),
    });
    HOSTS.with(|hosts| hosts.borrow_mut().insert(id, Rc::downgrade(&slot)));
    if desktop.raised()
        && let Err(err) = unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA) }
    {
        slot.fail(err.code());
        return Some(slot);
    }

    let cb: IMFPMediaPlayerCallback = WallpaperCallback { id }.into();
    let mut player_opt = None;
    if let Err(err) = unsafe {
        MFPCreateMediaPlayer(
            PCWSTR::null(),
            false,
            MFP_CREATION_OPTIONS(0),
            &cb,
            Some(hwnd),
            Some(&mut player_opt),
        )
    } {
        slot.fail(err.code());
    } else if let Some(player) = player_opt {
        slot.player.replace(Some(player.clone()));
        let wpath = to_wide_null(path);
        if let Err(err) =
            unsafe { player.CreateMediaItemFromURL(PCWSTR(wpath.as_ptr()), false, 0, None) }
        {
            slot.fail(err.code());
        }
    } else {
        slot.fail(E_POINTER);
    }
    Some(slot)
}

#[derive(Default)]
pub struct WallpaperManager {
    slots: BTreeMap<String, Rc<Slot>>,
}

impl WallpaperManager {
    pub fn apply(&mut self, display: &PhysicalDisplay, spec: WallpaperSpec<'_>) {
        if display.id.is_empty() {
            return;
        }
        let Some(path) = spec
            .path
            .filter(|p| !p.is_empty() && display.width > 0 && display.height > 0)
        else {
            if let Some(slot) = self.slots.remove(&display.id) {
                slot.close();
            }
            return;
        };

        // Only attach live wallpaper windows from the UI STA thread (never during one-shot CLI).
        let mut apt = unsafe { zeroed() };
        let mut qual = unsafe { zeroed() };
        if unsafe { CoGetApartmentType(&mut apt, &mut qual) }.is_err()
            || (apt != APTTYPE_STA && apt != APTTYPE_MAINSTA)
        {
            return;
        }

        if let Some(slot) = self.slots.get(&display.id)
            && slot.path == path
        {
            if slot.retry_after.get() != 0 {
                slot.close();
                if unsafe { GetTickCount64() } < slot.retry_after.get() {
                    return;
                }
            } else if slot.attached() {
                let hwnd = slot.hwnd.get();
                let mut bounds = RECT::default();
                let moved = unsafe { GetWindowRect(hwnd, &mut bounds) }.is_err()
                    || bounds.left != display.left
                    || bounds.top != display.top
                    || bounds.right - bounds.left != display.width
                    || bounds.bottom - bounds.top != display.height;
                let old = slot.settings.replace(spec.into());
                if moved {
                    let mut origin = POINT {
                        x: display.left,
                        y: display.top,
                    };
                    if !unsafe { ScreenToClient(slot.desktop.parent, &mut origin) }.as_bool()
                        || unsafe {
                            SetWindowPos(
                                hwnd,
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
                }
                if slot.playback.get() == Playback::Loading {
                    return;
                }
                if old.fit != spec.fit {
                    slot.update_video();
                }
                if let Some(player) = slot.player() {
                    if old.mute != spec.mute || old.volume != spec.volume {
                        slot.update_audio(&player);
                    }
                    if old.speed != spec.speed {
                        unsafe {
                            let _ = player.SetRate(spec.speed);
                        }
                    }
                }
                if slot.desktop.raised()
                    && slot.retry_after.get() == 0
                    && unsafe { IsWindowVisible(hwnd) }.as_bool()
                {
                    slot.show();
                }
                slot.sync_playback();
                return;
            }
        }
        if let Some(slot) = self.slots.remove(&display.id) {
            slot.close();
        }
        if let Some(slot) = open_slot(display, path, spec) {
            self.slots.insert(display.id.clone(), slot);
        }
    }

    pub fn shutdown_all(&mut self) {
        for slot in self.slots.values() {
            slot.close();
        }
        self.slots.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loop_waits_for_seek_and_honors_pause_before_and_during_it() {
        use Playback::*;
        assert_eq!(Loading.transition(false), None);
        assert_eq!(Ended.transition(true), None);
        assert_eq!(Ended.transition(false), Some(Seeking));
        assert_eq!(Seeking.transition(false), None);
        assert_eq!(Seeking.transition(true), None);
        // POSITION_SET can report either a stopped or already restarted player.
        assert_eq!(Ready.transition(true), None);
        assert_eq!(Ready.transition(false), Some(Playing));
        assert_eq!(Playing.transition(false), None);
        assert_eq!(Playing.transition(true), Some(Ready));
    }

    #[test]
    fn fill_crops_the_long_axis_and_centers_the_source() {
        let wide = SIZE { cx: 16, cy: 9 };
        let tall = SIZE { cx: 9, cy: 16 };
        let x = center_crop(1080, 1080, wide).unwrap();
        assert_eq!(
            (x.left, x.top, x.right, x.bottom),
            (0.21875, 0., 0.78125, 1.)
        );
        let y = center_crop(1080, 1080, tall).unwrap();
        assert_eq!(
            (y.left, y.top, y.right, y.bottom),
            (0., 0.21875, 1., 0.78125)
        );
        assert_eq!(center_crop(1920, 1080, wide), Some(FULL_FRAME));
        assert!(center_crop(0, 1080, wide).is_none());
        assert!(center_crop(1920, 1080, SIZE::default()).is_none());
    }
}
