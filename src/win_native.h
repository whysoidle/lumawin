#pragma once

#include <stdint.h>
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

#define LUMAWIN_MAX_MODES 64
#define LUMAWIN_MAX_DISPLAYS 16

typedef struct LumaModeC {
    uint32_t width;
    uint32_t height;
    uint32_t refresh_hz;
    uint32_t orientation; /* 0, 90, 180, 270 */
} LumaModeC;

typedef struct LumaPhysicalDisplayC {
    char id[128];
    char device_name[128];
    char friendly_name[128];
    uint8_t is_primary;
    uint8_t is_builtin;
    uint8_t ddc_available;
    uint8_t hdr_supported;
    uint8_t hdr_enabled;
    int32_t left;
    int32_t top;
    int32_t width;
    int32_t height;
    LumaModeC current_mode;
    uint32_t mode_count;
    LumaModeC modes[LUMAWIN_MAX_MODES];
    int16_t hw_brightness; /* -1 if unavailable, else 0..100 */
    int16_t hw_contrast;   /* -1 if unavailable, else 0..100 */
    int16_t hw_volume;     /* -1 if unavailable, else 0..100 */
    int16_t hw_input;      /* -1 if unavailable, else VCP 0x60 byte */
    int16_t hw_rgb_r;      /* -1 if unavailable, else 0..100 */
    int16_t hw_rgb_g;
    int16_t hw_rgb_b;
} LumaPhysicalDisplayC;

typedef struct LumaUiDisplayC {
    char id[128];
    char friendly_name[128];
    char mode_label[64];
    char wallpaper_path[512];
    uint8_t is_primary;
    uint8_t is_builtin;
    uint8_t ddc_available;
    uint8_t ddc_enabled;
    uint8_t hdr_supported;
    uint8_t hdr_enabled;
    uint8_t dim_on_lock;
    uint8_t wallpaper_fit;  /* 0 = Fill, 1 = Fit */
    uint8_t wallpaper_mute;
    float brightness;       /* -0.50 .. 1.0 */
    uint8_t ddc_contrast;   /* 0..100 */
    uint8_t ddc_volume;     /* 0..100 */
    uint8_t ddc_input;      /* VCP 0x60 */
    uint8_t ddc_rgb_r;      /* 0..100 */
    uint8_t ddc_rgb_g;      /* 0..100 */
    uint8_t ddc_rgb_b;      /* 0..100 */
    float lut_contrast;     /* -0.5 .. 0.5 */
    float lut_gain;         /* -0.5 .. 0.5 */
    float lut_gamma;        /* -0.5 .. 0.5 */
    float lut_warmth;       /* 0.0 .. 1.0 */
    float wallpaper_speed;  /* 0.5 .. 1.5 */
    float wallpaper_volume; /* 0.0 .. 1.0 */
    uint32_t current_width;
    uint32_t current_height;
    uint32_t current_hz;
    uint32_t current_orientation;
    uint32_t refresh_count;
    uint32_t refresh_rates[12];
} LumaUiDisplayC;

typedef struct LumaUiSnapshotC {
    uint32_t display_count;
    LumaUiDisplayC displays[LUMAWIN_MAX_DISPLAYS];
    uint8_t is_on_battery;
    uint8_t is_locked;
    uint8_t is_fullscreen;
    uint8_t theme_mode;          /* 0 = System, 1 = Light, 2 = Dark */
    uint8_t sync_brightness;
    uint8_t pause_on_fullscreen;
    uint8_t pause_on_battery;
    uint8_t pause_on_lock;
    uint8_t show_osd;
    uint8_t hotkeys_enabled;
    uint8_t launch_at_login;
    int8_t active_preset;        /* -1 = None, 0 = Day, 1 = Evening, 2 = Gaming */
    uint8_t is_russian;
} LumaUiSnapshotC;

typedef struct LumaOsdC {
    uint8_t visible;
    uint8_t kind;        /* 0=Brightness, 1=Volume, 2=Preset, 3=Info, 4=Warning */
    uint8_t has_progress;
    float progress;      /* 0.0 .. 1.0 */
    char title[128];
    char value_text[64];
} LumaOsdC;

#ifdef __cplusplus
static_assert(sizeof(LumaModeC) == 16 && alignof(LumaModeC) == 4);
static_assert(sizeof(LumaPhysicalDisplayC) == 1468 && alignof(LumaPhysicalDisplayC) == 4);
static_assert(offsetof(LumaPhysicalDisplayC, modes) == 428);
static_assert(offsetof(LumaPhysicalDisplayC, hw_brightness) == 1452);
static_assert(sizeof(LumaUiDisplayC) == 948 && alignof(LumaUiDisplayC) == 4);
static_assert(offsetof(LumaUiDisplayC, brightness) == 844);
static_assert(offsetof(LumaUiDisplayC, refresh_rates) == 900);
static_assert(sizeof(LumaUiSnapshotC) == 15188 && alignof(LumaUiSnapshotC) == 4);
static_assert(offsetof(LumaUiSnapshotC, is_on_battery) == 15172);
static_assert(sizeof(LumaOsdC) == 200 && alignof(LumaOsdC) == 4);
static_assert(offsetof(LumaOsdC, progress) == 4);
#endif

/* --- Win32 Display, DDC/CI, HDR, LUT, Power, Startup --- */
uint32_t lumawin_enumerate_displays(LumaPhysicalDisplayC* out_buf, uint32_t max_count);
uint8_t  lumawin_is_on_battery(void);
uint8_t  lumawin_is_fullscreen_on_monitor(const char* device_name);
uint8_t  lumawin_set_hw_brightness(const char* device_name, uint8_t is_builtin, uint8_t percent);
uint8_t  lumawin_set_ddc_vcp(const char* device_name, uint8_t vcp_code, uint16_t value);
uint8_t  lumawin_set_gamma_ramp(const char* device_name, const uint16_t* red256, const uint16_t* green256, const uint16_t* blue256);
uint8_t  lumawin_set_hdr(const char* device_name, uint8_t enabled);
uint8_t  lumawin_set_display_mode(const char* device_name, uint32_t width, uint32_t height, uint32_t refresh_hz, uint32_t orientation);
uint8_t  lumawin_set_primary_display(const char* device_name);
uint8_t  lumawin_get_launch_at_login(void);
uint8_t  lumawin_set_launch_at_login(uint8_t enabled);
uint8_t  lumawin_get_monitor_under_cursor(char* out_device, uint32_t cap);
void     lumawin_open_config_folder(const char* folder_utf8);

/* --- Win32 Hardware Live Wallpaper Engine (WorkerW + Media Foundation MFPlay) --- */
void lumawin_wallpaper_apply(
    const char* display_id,
    int32_t left,
    int32_t top,
    int32_t width,
    int32_t height,
    const char* video_path_utf8, /* NULL or empty clears wallpaper */
    uint8_t fit_mode,            /* 0 = Fill, 1 = Fit */
    float speed,
    uint8_t mute,
    float volume,
    uint8_t paused
);
void lumawin_wallpaper_shutdown_all(void);

/* --- Win32 Fluent 2 & Airy Glass System Tray UI + OSD HUD --- */
int lumawin_run_ui(void);

/* --- Callbacks exported by Rust (src/bridge.rs) into C++ UI --- */
void lumawin_rust_take_error(char* out_error, uint32_t cap);
void lumawin_rust_get_snapshot(LumaUiSnapshotC* out_snap);
void lumawin_rust_take_osd(LumaOsdC* out_osd);
void lumawin_rust_set_brightness(const char* id, float value, uint8_t emit_osd);
void lumawin_rust_step_brightness(const char* id, float delta);
void lumawin_rust_set_sync_brightness(uint8_t enabled);
void lumawin_rust_set_hdr(const char* id, uint8_t enabled);
void lumawin_rust_apply_preset(uint8_t preset_idx);
void lumawin_rust_set_ddc_contrast(const char* id, uint8_t value);
void lumawin_rust_set_ddc_volume(const char* id, uint8_t value, uint8_t emit_osd);
void lumawin_rust_set_ddc_input(const char* id, uint8_t vcp_input);
void lumawin_rust_set_ddc_rgb(const char* id, uint8_t r, uint8_t g, uint8_t b);
void lumawin_rust_standby(const char* id);
void lumawin_rust_set_lut(const char* id, float contrast, float gain, float gamma, float warmth);
void lumawin_rust_reset_lut(const char* id);
void lumawin_rust_set_refresh_rate(const char* id, uint32_t hz);
void lumawin_rust_set_rotation(const char* id, uint32_t deg);
void lumawin_rust_make_primary(const char* id);
void lumawin_rust_set_dim_on_lock(const char* id, uint8_t enabled);
void lumawin_rust_set_wallpaper(const char* id, const char* path_utf8);
void lumawin_rust_set_wallpaper_opts(const char* id, uint8_t fit, float speed, uint8_t mute, float volume);
void lumawin_rust_set_auto_pause(uint8_t on_fs, uint8_t on_bat, uint8_t on_lock);
void lumawin_rust_set_show_osd(uint8_t enabled);
void lumawin_rust_set_theme(uint8_t mode);
void lumawin_rust_set_launch_at_login(uint8_t enabled);
void lumawin_rust_refresh_displays(void);
void lumawin_rust_tick(void);
void lumawin_rust_on_lock(uint8_t locked);
void lumawin_rust_open_config(void);
void lumawin_rust_shutdown(void);

#ifdef __cplusplus
}
#endif
