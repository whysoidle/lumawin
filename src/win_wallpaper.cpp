// Win32 desktop video hosts. The tray STA owns all slots and pumps MFPlay events.
// MFPlay balances MFStartup/MFShutdown internally.

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <objbase.h>
#include <mfapi.h>
#include <mfplay.h>
#include <evr.h>

#include <atomic>
#include <cwchar>
#include <map>
#include <new>
#include <string>

#include "win_native.h"

namespace {

std::wstring utf8_to_wide(const char* s) {
    const int n = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, s, -1, nullptr, 0);
    if (n <= 1) return {};
    std::wstring out(static_cast<size_t>(n), L'\0');
    if (!MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, s, -1, out.data(), n)) return {};
    out.pop_back();
    return out;
}

DWORD process_of(HWND hwnd) {
    DWORD pid = 0;
    if (hwnd) GetWindowThreadProcessId(hwnd, &pid);
    return pid;
}

struct Desktop {
    HWND icons = nullptr;
    HWND worker = nullptr;
    HWND parent = nullptr;
    bool raised() const { return parent != worker; }
};

// Explorer's desktop layout and 0x052C are undocumented. Only attach to a
// recognized layout in the shell process. Never cover the icons as a fallback.
Desktop locate_desktop(HWND progman, DWORD pid) {
    if (GetWindowLongPtrW(progman, GWL_EXSTYLE) & WS_EX_NOREDIRECTIONBITMAP) {
        HWND icons = FindWindowExW(progman, nullptr, L"SHELLDLL_DefView", nullptr);
        HWND worker = FindWindowExW(progman, icons, L"WorkerW", nullptr);
        if (process_of(icons) == pid && process_of(worker) == pid)
            return {icons, worker, progman};
        return {};
    }

    struct Search { DWORD pid; Desktop found; } search{pid, {}};
    EnumWindows([](HWND top, LPARAM data) -> BOOL {
        auto& ctx = *reinterpret_cast<Search*>(data);
        if (process_of(top) != ctx.pid) return TRUE;
        HWND icons = FindWindowExW(top, nullptr, L"SHELLDLL_DefView", nullptr);
        if (process_of(icons) != ctx.pid) return TRUE;
        HWND worker = FindWindowExW(nullptr, top, L"WorkerW", nullptr);
        if (process_of(worker) != ctx.pid) return TRUE;
        ctx.found = {icons, worker, worker};
        return FALSE;
    }, reinterpret_cast<LPARAM>(&search));
    return search.found;
}

Desktop find_desktop() {
    HWND progman = FindWindowW(L"Progman", nullptr);
    const DWORD pid = process_of(GetShellWindow());
    if (!pid || process_of(progman) != pid) return {};

    Desktop desktop = locate_desktop(progman, pid);
    if (desktop.parent) return desktop;

    // Bound the delay for all monitors combined while Explorer is restarting.
    static ULONGLONG next_request = 0;
    const auto now = GetTickCount64();
    if (now < next_request) return {};
    next_request = now + 3000;
    DWORD_PTR result = 0;
    SendMessageTimeoutW(progman, 0x052C, 0xD, 1, SMTO_ABORTIFHUNG | SMTO_BLOCK, 300, &result);
    return locate_desktop(progman, pid);
}

struct WallpaperSlot;

class WallpaperCallback final : public IMFPMediaPlayerCallback {
public:
    explicit WallpaperCallback(WallpaperSlot* slot) : ref_count_(1), slot_(slot) {}

    STDMETHODIMP QueryInterface(REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        if (riid == __uuidof(IUnknown) || riid == __uuidof(IMFPMediaPlayerCallback)) {
            *ppv = static_cast<IMFPMediaPlayerCallback*>(this);
            AddRef();
            return S_OK;
        }
        *ppv = nullptr;
        return E_NOINTERFACE;
    }

    STDMETHODIMP_(ULONG) AddRef() override {
        return static_cast<ULONG>(++ref_count_);
    }

    STDMETHODIMP_(ULONG) Release() override {
        ULONG r = static_cast<ULONG>(--ref_count_);
        if (r == 0) delete this;
        return r;
    }

    void STDMETHODCALLTYPE OnMediaPlayerEvent(MFP_EVENT_HEADER* header) override;

    void detach() { slot_ = nullptr; }

private:
    std::atomic<long> ref_count_;
    WallpaperSlot* slot_;
};

struct WallpaperSlot {
    HWND hwnd = nullptr;
    Desktop desktop;
    IMFPMediaPlayer* player = nullptr;
    WallpaperCallback* callback = nullptr;
    std::string path;
    POINT origin{};
    int32_t width = 0;
    int32_t height = 0;
    uint8_t fit_mode = 0;
    float speed = 1.0f;
    uint8_t mute = 1;
    float volume = 0.0f;
    uint8_t paused = 0;
    bool media_loaded = false;
    bool ended = false;
    ULONGLONG retry_after = 0;

    void close() {
        if (callback) callback->detach();
        if (hwnd) SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        if (player) {
            player->Shutdown();
            player->Release();
            player = nullptr;
        }
        if (callback) {
            callback->Release();
            callback = nullptr;
        }
        if (hwnd) {
            DestroyWindow(hwnd);
            hwnd = nullptr;
        }
        media_loaded = ended = false;
    }

    void fail(HRESULT hr) {
        wchar_t message[96]{};
        std::swprintf(message, 96, L"LumaWin wallpaper failed (0x%08lX)\n", static_cast<unsigned long>(hr));
        OutputDebugStringW(message);
        // Keep the static desktop visible. Shutdown happens outside the callback
        // on the next tray tick. Don't continuously reopen an unsupported file.
        retry_after = GetTickCount64() + 30000;
        if (hwnd) ShowWindow(hwnd, SW_HIDE);
    }

    void update_video() {
        MFVideoNormalizedRect crop{0, 0, 1, 1};
        SIZE native{}, aspect{};
        bool fill = false;
        if (fit_mode == 0 && SUCCEEDED(player->GetNativeVideoSize(&native, &aspect))) {
            if (aspect.cx <= 0 || aspect.cy <= 0) aspect = native;
            if (aspect.cx > 0 && aspect.cy > 0) {
                const double ratio = (double(width) * aspect.cy) / (double(height) * aspect.cx);
                if (ratio < 1) {
                    crop.left = static_cast<float>((1 - ratio) / 2);
                    crop.right = 1 - crop.left;
                } else {
                    crop.top = static_cast<float>((1 - 1 / ratio) / 2);
                    crop.bottom = 1 - crop.top;
                }
                fill = true;
            }
        }
        // Fill crops to the monitor aspect before scaling. Fit resets the crop.
        if (FAILED(player->SetVideoSourceRect(&crop))) fill = false;
        player->SetAspectRatioMode(fill ? MFVideoARMode_None : MFVideoARMode_PreservePicture);
        player->UpdateVideo();
    }

    void update_audio() {
        player->SetVolume(mute ? 0.0f : volume);
        player->SetMute(mute ? TRUE : FALSE);
    }

    void play() {
        if (paused) return;
        if (ended) {
            // Defer the seek if auto-pause coincided with the last frame.
            PROPVARIANT pos{};
            pos.vt = VT_I8;
            pos.hVal.QuadPart = 0;
            HRESULT hr = player->SetPosition(MFP_POSITIONTYPE_100NS, &pos);
            if (FAILED(hr)) return fail(hr);
            ended = false;
        }
        HRESULT hr = player->Play();
        if (FAILED(hr)) fail(hr);
    }
};

void STDMETHODCALLTYPE WallpaperCallback::OnMediaPlayerEvent(MFP_EVENT_HEADER* header) {
    if (!header || !slot_ || !slot_->player || !slot_->hwnd || slot_->retry_after) return;
    if (FAILED(header->hrEvent)) {
        // Unsupported playback rates do not invalidate otherwise usable video.
        if (header->eEventType != MFP_EVENT_TYPE_RATE_SET) slot_->fail(header->hrEvent);
        return;
    }
    switch (header->eEventType) {
        case MFP_EVENT_TYPE_MEDIAITEM_CREATED: {
            auto* item = reinterpret_cast<MFP_MEDIAITEM_CREATED_EVENT*>(header)->pMediaItem;
            BOOL video = FALSE, selected = FALSE;
            HRESULT hr = item ? item->HasVideo(&video, &selected) : E_POINTER;
            if (FAILED(hr) || !video || !selected) return slot_->fail(FAILED(hr) ? hr : E_FAIL);
            hr = slot_->player->SetMediaItem(item);
            if (FAILED(hr)) slot_->fail(hr);
            break;
        }
        case MFP_EVENT_TYPE_MEDIAITEM_SET:
            slot_->media_loaded = true;
            slot_->update_video();
            slot_->update_audio();
            if (slot_->speed != 1.0f) slot_->player->SetRate(slot_->speed);
            slot_->play();
            break;
        case MFP_EVENT_TYPE_PLAY:
            if (!IsWindowVisible(slot_->hwnd)) {
                if (!SetWindowPos(slot_->hwnd, slot_->desktop.raised() ? slot_->desktop.icons : HWND_TOP,
                                  0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW))
                    return slot_->fail(E_FAIL);
                slot_->update_video();
            }
            break;
        case MFP_EVENT_TYPE_PLAYBACK_ENDED:
            slot_->ended = true;
            slot_->play();
            break;
        case MFP_EVENT_TYPE_ERROR:
            slot_->fail(E_FAIL);
            break;
        default:
            break;
    }
}

std::map<std::string, WallpaperSlot> g_slots;

LRESULT CALLBACK wallpaper_wnd_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_NCDESTROY) {
        auto* slot = reinterpret_cast<WallpaperSlot*>(GetWindowLongPtrW(hwnd, GWLP_USERDATA));
        if (slot) slot->hwnd = nullptr;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
    }
    if (msg == WM_ERASEBKGND) {
        return 1;
    }
    if (msg == WM_PAINT) {
        PAINTSTRUCT ps{};
        HDC hdc = BeginPaint(hwnd, &ps);
        auto* slot = reinterpret_cast<WallpaperSlot*>(GetWindowLongPtrW(hwnd, GWLP_USERDATA));
        if (slot && slot->player) {
            slot->player->UpdateVideo();
        } else {
            HBRUSH br = CreateSolidBrush(RGB(12, 14, 18));
            FillRect(hdc, &ps.rcPaint, br);
            DeleteObject(br);
        }
        EndPaint(hwnd, &ps);
        return 0;
    }
    return DefWindowProcW(hwnd, msg, wp, lp);
}

bool ensure_wallpaper_window_class() {
    static bool registered = false;
    if (registered) return true;
    WNDCLASSEXW wc{};
    wc.cbSize = sizeof(wc);
    wc.style = CS_HREDRAW | CS_VREDRAW;
    wc.lpfnWndProc = wallpaper_wnd_proc;
    wc.hInstance = GetModuleHandleW(nullptr);
    wc.lpszClassName = L"LumaWinWallpaperHost";
    registered = RegisterClassExW(&wc) != 0;
    return registered;
}

bool attached(const WallpaperSlot& slot) {
    const auto& d = slot.desktop;
    return slot.hwnd && GetAncestor(slot.hwnd, GA_PARENT) == d.parent &&
           IsWindow(d.icons) && IsWindow(d.worker) &&
           (!d.raised() || (GetAncestor(d.icons, GA_PARENT) == d.parent &&
                            GetAncestor(d.worker, GA_PARENT) == d.parent));
}

void open_slot(WallpaperSlot& slot, POINT screen) {
    if (!ensure_wallpaper_window_class()) return;
    slot.desktop = find_desktop();
    if (!slot.desktop.parent || !ScreenToClient(slot.desktop.parent, &screen)) return;
    slot.origin = screen;
    // Raised desktop (Windows 11): insert a layered Progman child between
    // DefView and WorkerW. The classic desktop hosts video inside WorkerW.
    DWORD ex = WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
    if (slot.desktop.raised()) ex |= WS_EX_LAYERED;
    slot.hwnd = CreateWindowExW(ex, L"LumaWinWallpaperHost", L"", WS_CHILD | WS_CLIPSIBLINGS,
        screen.x, screen.y, slot.width, slot.height, slot.desktop.parent,
        nullptr, GetModuleHandleW(nullptr), nullptr);
    if (!slot.hwnd) return;
    SetWindowLongPtrW(slot.hwnd, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(&slot));
    if (slot.desktop.raised() && !SetLayeredWindowAttributes(slot.hwnd, 0, 255, LWA_ALPHA))
        return slot.fail(E_FAIL);

    const auto path = utf8_to_wide(slot.path.c_str());
    if (path.empty()) return slot.fail(E_INVALIDARG);
    slot.callback = new (std::nothrow) WallpaperCallback(&slot);
    if (!slot.callback) return slot.fail(E_OUTOFMEMORY);
    // With default flags MFPlay calls back on this thread. Explicit async open
    // ensures we own the player before CREATED and set the item exactly once.
    HRESULT hr = MFPCreateMediaPlayer(nullptr, FALSE, 0, slot.callback, slot.hwnd, &slot.player);
    if (FAILED(hr) || !slot.player) return slot.fail(FAILED(hr) ? hr : E_POINTER);
    hr = slot.player->CreateMediaItemFromURL(path.c_str(), FALSE, 0, nullptr);
    if (FAILED(hr)) slot.fail(hr);
}

} // namespace

extern "C" {

void lumawin_wallpaper_apply(
    const char* display_id,
    int32_t left,
    int32_t top,
    int32_t width,
    int32_t height,
    const char* video_path_utf8,
    uint8_t fit_mode,
    float speed,
    uint8_t mute,
    float volume,
    uint8_t paused
) {
    if (!display_id || !*display_id) return;
    if (!video_path_utf8 || !*video_path_utf8 || width <= 0 || height <= 0) {
        auto it = g_slots.find(display_id);
        if (it != g_slots.end()) {
            it->second.close();
            g_slots.erase(it);
        }
        // Removing the child reveals Explorer's wallpaper. SPI_SETDESKWALLPAPER
        // changes the user's desktop setting and can synchronously reenter Rust.
        return;
    }

    // Only the UI thread has a message loop. In particular a one-shot CLI
    // configuration change must not create desktop windows before COM starts.
    APTTYPE apartment;
    APTTYPEQUALIFIER qualifier;
    if (FAILED(CoGetApartmentType(&apartment, &qualifier)) ||
        (apartment != APTTYPE_STA && apartment != APTTYPE_MAINSTA)) return;

    auto& slot = g_slots[display_id];
    if (slot.path != video_path_utf8) {
        slot.close();
        slot.path = video_path_utf8;
        slot.retry_after = 0;
    } else if (slot.retry_after) {
        slot.close();
        if (GetTickCount64() < slot.retry_after) return;
        slot.retry_after = 0;
    }

    POINT screen{left, top};
    POINT origin = screen;
    if (!attached(slot) || !ScreenToClient(slot.desktop.parent, &origin)) {
        // A restart of Explorer can invalidate the cross-process parent even
        // when neither the media path nor the monitor geometry has changed.
        slot.close();
        slot.width = width;
        slot.height = height;
        slot.fit_mode = fit_mode;
        slot.speed = speed;
        slot.mute = mute;
        slot.volume = volume;
        slot.paused = paused;
        open_slot(slot, screen);
        return;
    }

    const bool moved = slot.origin.x != origin.x || slot.origin.y != origin.y ||
                       slot.width != width || slot.height != height;
    if (moved) {
        if (!SetWindowPos(slot.hwnd, nullptr, origin.x, origin.y, width, height,
                          SWP_NOZORDER | SWP_NOACTIVATE)) {
            slot.close();
            return;
        }
        slot.origin = origin;
        slot.width = width;
        slot.height = height;
    }

    const bool video_changed = moved || slot.fit_mode != fit_mode;
    const bool audio_changed = slot.mute != mute || slot.volume != volume;
    const bool rate_changed = slot.speed != speed;
    const bool pause_changed = slot.paused != paused;
    slot.fit_mode = fit_mode;
    slot.speed = speed;
    slot.mute = mute;
    slot.volume = volume;
    slot.paused = paused;
    if (!slot.media_loaded) return;

    if (video_changed) slot.update_video();
    if (audio_changed) slot.update_audio();
    if (rate_changed) slot.player->SetRate(speed);
    if (pause_changed) {
        if (!paused) slot.play();
        else if (!slot.ended) {
            HRESULT hr = slot.player->Pause();
            if (FAILED(hr)) slot.fail(hr);
        }
    }
}

void lumawin_wallpaper_shutdown_all(void) {
    for (auto& kv : g_slots) kv.second.close();
    g_slots.clear();
}

} // extern "C"
