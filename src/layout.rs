//! Responsive Windows 11 layout geometry, tray flyout placement, monitor-safe window
//! restoration, `TextScaleFactor` typography metrics, and middle path truncation.
//!
//! Implements Sections 3, 6 & 9 of `/Users/whyso/.config/design-system/windows-fluent2.md`.

#![cfg_attr(not(windows), allow(dead_code))]

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RectI {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RectI {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    #[inline]
    pub const fn width(self) -> i32 {
        self.right.saturating_sub(self.left)
    }

    #[inline]
    pub const fn height(self) -> i32 {
        self.bottom.saturating_sub(self.top)
    }

    #[inline]
    pub const fn center(self) -> (i32, i32) {
        (self.left + self.width() / 2, self.top + self.height() / 2)
    }

    #[inline]
    pub fn intersection_area(self, other: Self) -> i64 {
        let l = self.left.max(other.left);
        let t = self.top.max(other.top);
        let r = self.right.min(other.right);
        let b = self.bottom.min(other.bottom);
        if r > l && b > t {
            i64::from(r - l) * i64::from(b - t)
        } else {
            0
        }
    }
}

/// Convert DIP to physical pixels (`px = DIP * DPI / 96`).
#[inline]
pub fn dip_to_px(dip: f32, dpi: u32) -> i32 {
    (dip * dpi.max(96) as f32 / 96.0).round() as i32
}

/// Windows 11 responsive width breakpoints (Section 3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Breakpoint {
    /// `<= 640 DIP`: single column, 16 DIP margins.
    Narrow,
    /// `641..=1007 DIP`: side-by-side list+details when minimum widths fit.
    Medium,
    /// `>= 1008 DIP`: full expanded two-column layout with 24 DIP margins.
    Wide,
}

/// Computed layout metrics for the Main Window (`Дисплеи` List-Details & `Настройки`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MainLayout {
    pub breakpoint: Breakpoint,
    pub pad: f32,
    pub gap: f32,
    pub header_h: f32,
    pub two_column: bool,
    pub list_w: f32,
    pub details_x: f32,
    pub details_w: f32,
    pub content_top: f32,
    pub content_h: f32,
}

impl MainLayout {
    pub const MIN_WINDOW_W_DIP: f32 = 330.0;
    pub const MIN_WINDOW_H_DIP: f32 = 420.0;
    pub const DEFAULT_WINDOW_W_DIP: f32 = 960.0;
    pub const DEFAULT_WINDOW_H_DIP: f32 = 680.0;
    pub const MIN_DETAILS_W_DIP: f32 = 360.0;

    pub fn compute(client_w: f32, client_h: f32, text_scale: f32) -> Self {
        let w = client_w.max(1.0);
        let h = client_h.max(1.0);
        let ts = text_scale.clamp(1.0, 2.25);
        let wi = w.floor() as i32;
        let breakpoint = if wi <= 640 {
            Breakpoint::Narrow
        } else if wi <= 1007 {
            Breakpoint::Medium
        } else {
            Breakpoint::Wide
        };

        let gap = 16.0;
        let (pad, preferred_list) = match breakpoint {
            Breakpoint::Narrow => (16.0, 0.0),
            Breakpoint::Medium => {
                // Use 24 DIP margins when wide enough for 280 list + 16 gap + 360 details (= 704);
                // use 16 DIP margins & 240 list on 641..703 so details still get >= 360 DIP.
                if w >= 704.0 {
                    (24.0, 280.0)
                } else {
                    (16.0, 240.0)
                }
            }
            Breakpoint::Wide => (24.0, 280.0),
        };

        let avail = (w - pad * 2.0).max(1.0);
        let two_column = breakpoint != Breakpoint::Narrow
            && avail >= preferred_list + gap + Self::MIN_DETAILS_W_DIP;

        let (list_w, details_x, details_w) = if two_column {
            let dw = avail - preferred_list - gap;
            (preferred_list, pad + preferred_list + gap, dw)
        } else {
            (avail, pad, avail)
        };

        let header_h = (52.0 * (1.0 + (ts - 1.0) * 0.45)).round();
        let content_top = pad * 0.75 + header_h + 12.0;
        let content_h = (h - content_top - pad * 0.75).max(1.0);

        Self {
            breakpoint,
            pad,
            gap,
            header_h,
            two_column,
            list_w,
            details_x,
            details_w,
            content_top,
            content_h,
        }
    }
}

/// Official Windows 11 typography scale (Section 6.2), scaled cleanly by `TextScaleFactor`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TypeScale {
    pub factor: f32,
    pub caption_sz: f32,
    pub caption_lh: f32,
    pub body_sz: f32,
    pub body_lh: f32,
    pub body_large_sz: f32,
    pub body_large_lh: f32,
    pub subtitle_sz: f32,
    pub subtitle_lh: f32,
    pub title_sz: f32,
    pub title_lh: f32,
}

impl TypeScale {
    pub fn for_factor(text_scale: f32) -> Self {
        let f = text_scale.clamp(1.0, 2.25);
        Self {
            factor: f,
            caption_sz: (12.0 * f).min(24.0),
            caption_lh: (16.0 * f).min(33.0),
            body_sz: (14.0 * f).min(28.0),
            body_lh: (20.0 * f).min(40.0),
            body_large_sz: (18.0 * f).min(32.0),
            body_large_lh: (24.0 * f).min(40.0),
            subtitle_sz: (20.0 * f).min(36.0),
            subtitle_lh: (28.0 * f).min(50.0),
            title_sz: (28.0 * f).min(44.0),
            title_lh: (38.0 * f).min(61.0),
        }
    }
}

/// A uniform button grid. Reserve the full label width before choosing a column count.
#[derive(Clone, Copy, Debug)]
pub struct ButtonGrid {
    pub cols: usize,
    pub cell_w: f32,
    pub cell_h: f32,
    pub height: f32,
}

impl ButtonGrid {
    pub fn fit(width: f32, count: usize, min_w: f32, cell_h: f32) -> Self {
        let cols = (((width + 8.0) / (min_w + 8.0)).floor() as usize).clamp(1, count.max(1));
        let rows = count.div_ceil(cols);
        Self {
            cols,
            cell_w: (width + 8.0) / cols as f32 - 8.0,
            cell_h,
            height: (rows as f32 * (cell_h + 8.0) - 8.0).max(0.0),
        }
    }

    pub fn offset(self, index: usize) -> (f32, f32) {
        (
            (index % self.cols) as f32 * (self.cell_w + 8.0),
            (index / self.cols) as f32 * (self.cell_h + 8.0),
        )
    }
}

/// Keep the value column stable throughout a drag, including negative brightness and 100 %.
impl TypeScale {
    pub fn percent_width(self) -> f32 {
        (3.3 * self.body_sz).ceil()
    }

    pub fn brightness_width(self) -> f32 {
        (3.3 * self.title_sz).ceil()
    }

    pub fn stack_presets(self, width: f32) -> bool {
        width < 3.0 * (44.0 + 4.0 * self.body_sz) + 16.0
    }
}

/// Keep the value and progress rail visible when a long title forces a second row.
#[derive(Debug, Clone, Copy)]
pub struct OsdLayout {
    pub width: f32,
    pub title_h: f32,
    pub title_right: f32,
    pub value_left: f32,
    pub value_top: f32,
    pub text_h: f32,
}

impl OsdLayout {
    pub fn fit(
        available: f32,
        ts: TypeScale,
        title_w: f32,
        value_w: f32,
        wrapped_title: impl FnOnce(f32) -> f32,
    ) -> Self {
        let value_w = value_w.max(ts.percent_width());
        let needed = 40.0 + title_w + 8.0 + value_w + 14.0;
        let width = needed.clamp(272.0, 420.0).min(available);
        if width < needed {
            let title_h = wrapped_title(width - 54.0);
            Self {
                width,
                title_h,
                title_right: width - 14.0,
                value_left: 14.0,
                value_top: title_h + 4.0,
                text_h: title_h + 4.0 + ts.body_lh,
            }
        } else {
            let title_h = ts.body_lh.max(30.0);
            Self {
                width,
                title_h,
                title_right: width - 22.0 - value_w,
                value_left: width - 14.0 - value_w,
                value_top: 0.0,
                text_h: title_h,
            }
        }
    }

    pub fn height(self) -> f32 {
        (self.text_h + 26.0).max(56.0)
    }
}

/// Direction from which the tray flyout emerges relative to the taskbar / tray icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlideEdge {
    Bottom,
    Top,
    Left,
    Right,
}

/// Placement result for the compact System Tray Flyout (Sections 3.3 & 9.2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlyoutPlacement {
    pub rect_px: RectI,
    pub width_dip: f32,
    pub height_dip: f32,
    pub scale: f32,
    pub edge: SlideEdge,
}

/// Compute System Tray Flyout bounds in physical screen pixels from:
/// - `work`: monitor work area (`MONITORINFO.rcWork`)
/// - `monitor`: full monitor bounds (`MONITORINFO.rcMonitor`, used to detect taskbar edge)
/// - `icon_rect`: real tray icon rectangle from `Shell_NotifyIconGetRect` when available
/// - `fallback_pt`: click point / cursor position when the icon is in the overflow flyout
/// - `desired_h_dip`: content height needed in DIP
/// - `dpi`: target monitor DPI
pub fn place_tray_flyout(
    work: RectI,
    monitor: RectI,
    icon_rect: Option<RectI>,
    fallback_pt: (i32, i32),
    desired_h_dip: f32,
    dpi: u32,
) -> FlyoutPlacement {
    let scale = dpi.max(96) as f32 / 96.0;
    let margin_px = (12.0 * scale).round() as i32;
    let max_w_px = (work.width() - 2 * margin_px).max(1);
    let max_h_px = (work.height() - 2 * margin_px).max(1);

    // Section 3.3: width = min(396, work_width_dip - 24).
    let work_w_dip = work.width().max(1) as f32 / scale;
    let work_h_dip = work.height().max(1) as f32 / scale;
    let width_dip = 396.0_f32.min((work_w_dip - 24.0).max(240.0));
    let height_dip = desired_h_dip.clamp(220.0, (work_h_dip - 24.0).max(220.0));

    let pw = ((width_dip * scale).round() as i32).clamp(1, max_w_px);
    let ph = ((height_dip * scale).round() as i32).clamp(1, max_h_px);

    let (ax, ay) = icon_rect.map_or(fallback_pt, RectI::center);

    // Auto-hide may reserve no strip. Prefer reserved edges when present,
    // resolving multiple app bars by distance to the actual tray anchor.
    let edges = [
        (
            SlideEdge::Bottom,
            monitor.bottom - work.bottom,
            ay.abs_diff(monitor.bottom),
        ),
        (
            SlideEdge::Top,
            work.top - monitor.top,
            ay.abs_diff(monitor.top),
        ),
        (
            SlideEdge::Left,
            work.left - monitor.left,
            ax.abs_diff(monitor.left),
        ),
        (
            SlideEdge::Right,
            monitor.right - work.right,
            ax.abs_diff(monitor.right),
        ),
    ];
    let reserved = edges.iter().any(|e| e.1 >= 16);
    let edge = edges
        .iter()
        .filter(|e| !reserved || e.1 >= 16)
        .min_by_key(|e| e.2)
        .map_or(SlideEdge::Bottom, |e| e.0);

    let min_x = work.left + margin_px;
    let max_x = (work.right - margin_px - pw).max(min_x);
    let min_y = work.top + margin_px;
    let max_y = (work.bottom - margin_px - ph).max(min_y);

    let (x, y) = match edge {
        SlideEdge::Bottom => {
            let x = ax.saturating_sub(pw / 2).clamp(min_x, max_x);
            let y = max_y;
            (x, y)
        }
        SlideEdge::Top => {
            let x = ax.saturating_sub(pw / 2).clamp(min_x, max_x);
            let y = min_y;
            (x, y)
        }
        SlideEdge::Left => {
            let x = min_x;
            let y = ay.saturating_sub(ph / 2).clamp(min_y, max_y);
            (x, y)
        }
        SlideEdge::Right => {
            let x = max_x;
            let y = ay.saturating_sub(ph / 2).clamp(min_y, max_y);
            (x, y)
        }
    };

    FlyoutPlacement {
        rect_px: RectI::new(x, y, x + pw, y + ph),
        width_dip: pw as f32 / scale,
        height_dip: ph as f32 / scale,
        scale,
        edge,
    }
}

/// Restore saved Main Window bounds safely onto the connected monitor work areas (Section 9.1).
/// Guarantees the titlebar and window remain visible even if a secondary monitor was disconnected.
pub fn restore_window_bounds(
    saved: Option<[i32; 4]>,
    work_areas: &[RectI],
    default_w_px: i32,
    default_h_px: i32,
    min_w_px: i32,
    min_h_px: i32,
) -> RectI {
    let fallback_work = work_areas
        .first()
        .copied()
        .unwrap_or(RectI::new(0, 0, 1920, 1040));

    let Some([sx, sy, sw, sh]) = saved else {
        let w = default_w_px.clamp(
            min_w_px.min(fallback_work.width()),
            fallback_work.width().max(1),
        );
        let h = default_h_px.clamp(
            min_h_px.min(fallback_work.height()),
            fallback_work.height().max(1),
        );
        let x = fallback_work.left + (fallback_work.width() - w) / 2;
        let y = fallback_work.top + (fallback_work.height() - h) / 2;
        return RectI::new(x, y, x + w, y + h);
    };

    let desired = RectI::new(
        sx,
        sy,
        sx.saturating_add(sw.max(1)),
        sy.saturating_add(sh.max(1)),
    );
    let target = work_areas
        .iter()
        .copied()
        .max_by_key(|&wa| desired.intersection_area(wa))
        .filter(|&wa| desired.intersection_area(wa) > 0)
        .unwrap_or(fallback_work);

    let max_w = target.width().max(1);
    let max_h = target.height().max(1);
    let w = sw.clamp(min_w_px.min(max_w), max_w);
    let h = sh.clamp(min_h_px.min(max_h), max_h);
    let x = sx.clamp(target.left, (target.right - w).max(target.left));
    let y = sy.clamp(target.top, (target.bottom - h).max(target.top));
    RectI::new(x, y, x + w, y + h)
}

/// Truncate a file path in the middle while preserving root/drive and recognizable filename (Section 6.2).
pub fn truncate_middle_path(path: &str, max_chars: usize) -> String {
    let chars: Vec<char> = path.chars().collect();
    if chars.len() <= max_chars || max_chars < 6 {
        return path.to_string();
    }
    let sep_idx = chars.iter().rposition(|&c| c == '\\' || c == '/');
    let budget = max_chars - 1; // Reserve 1 char for '…'
    if let Some(idx) = sep_idx {
        let tail_len = chars.len() - idx;
        if tail_len + 3 <= budget {
            let head_len = budget - tail_len;
            let head: String = chars[..head_len].iter().collect();
            let tail: String = chars[idx..].iter().collect();
            return format!("{head}…{tail}");
        }
    }
    let head_len = budget / 3;
    let tail_len = budget - head_len;
    let head: String = chars[..head_len].iter().collect();
    let tail: String = chars[chars.len() - tail_len..].iter().collect();
    format!("{head}…{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn responsive_breakpoints_and_minimum_column_widths() {
        let n330 = MainLayout::compute(330.0, 500.0, 1.0);
        assert_eq!(n330.breakpoint, Breakpoint::Narrow);
        assert!(!n330.two_column);
        assert_eq!(n330.pad, 16.0);

        let n640 = MainLayout::compute(640.0, 600.0, 1.0);
        assert_eq!(n640.breakpoint, Breakpoint::Narrow);
        assert!(!n640.two_column);

        // 641 DIP: 641 - 32 (pad) - 240 (list) - 16 (gap) = 353 < 360 -> stays single column!
        let m641 = MainLayout::compute(641.0, 600.0, 1.0);
        assert_eq!(m641.breakpoint, Breakpoint::Medium);
        assert!(!m641.two_column);

        // 650 DIP: 650 - 32 - 240 - 16 = 362 >= 360 -> two columns side-by-side!
        let m650 = MainLayout::compute(650.0, 600.0, 1.0);
        assert!(m650.two_column);
        assert!(m650.details_w >= 360.0);

        // 960 DIP (Section 3.1 example): pad=24, list=280, gap=16, details=616!
        let m960 = MainLayout::compute(960.0, 680.0, 1.0);
        assert_eq!(m960.breakpoint, Breakpoint::Medium);
        assert!(m960.two_column);
        assert_eq!(m960.pad, 24.0);
        assert_eq!(m960.list_w, 280.0);
        assert_eq!(m960.details_w, 616.0);

        let w1008 = MainLayout::compute(1008.0, 720.0, 1.0);
        assert_eq!(w1008.breakpoint, Breakpoint::Wide);
        assert!(w1008.two_column);
        assert_eq!(w1008.details_w, 664.0);
    }

    #[test]
    fn tray_flyout_respects_icon_rect_edges_and_negative_monitors() {
        // Bottom taskbar at 150% DPI (144 DPI) on primary 2560x1440 monitor
        let mon = RectI::new(0, 0, 2560, 1440);
        let work = RectI::new(0, 0, 2560, 1368);
        let icon = RectI::new(2300, 1380, 2336, 1420);
        let p = place_tray_flyout(work, mon, Some(icon), (0, 0), 340.0, 144);
        assert_eq!(p.edge, SlideEdge::Bottom);
        assert_eq!(p.rect_px.width(), dip_to_px(396.0, 144));
        assert!(p.rect_px.right <= work.right - dip_to_px(12.0, 144));
        assert_eq!(p.rect_px.bottom, work.bottom - dip_to_px(12.0, 144));

        // Secondary monitor with negative X coordinates and top taskbar
        let neg_mon = RectI::new(-1920, 0, 0, 1080);
        let neg_work = RectI::new(-1920, 48, 0, 1080);
        let p_neg = place_tray_flyout(neg_work, neg_mon, None, (-120, 24), 320.0, 96);
        assert_eq!(p_neg.edge, SlideEdge::Top);
        assert!(p_neg.rect_px.left >= neg_work.left + 12);
        assert!(p_neg.rect_px.right <= neg_work.right - 12);
        assert_eq!(p_neg.rect_px.top, neg_work.top + 12);

        // Narrow work area clamps width to work_w - 24
        let tiny_mon = RectI::new(0, 0, 360, 640);
        let tiny_work = RectI::new(0, 0, 360, 592);
        let p_tiny = place_tray_flyout(tiny_work, tiny_mon, None, (300, 600), 700.0, 96);
        assert_eq!(p_tiny.rect_px.width(), 336);
        assert_eq!(p_tiny.rect_px.height(), 568);
    }

    #[test]
    fn restores_window_onto_primary_after_second_monitor_disconnects() {
        let primary = RectI::new(0, 0, 1920, 1032);
        // Previously lived on disconnected monitor at x = -1600
        let restored =
            restore_window_bounds(Some([-1600, 100, 960, 680]), &[primary], 960, 680, 330, 420);
        assert!(restored.left >= primary.left);
        assert!(restored.right <= primary.right);
        assert!(restored.top >= primary.top);
        assert!(restored.bottom <= primary.bottom);
        assert_eq!(restored.width(), 960);
        assert_eq!(restored.height(), 680);
    }

    #[test]
    fn middle_path_truncation_preserves_filename_and_root() {
        let path = r"C:\Users\Максим\Videos\Wallpapers\4K\cyber_rain_loop.mp4";
        let short = truncate_middle_path(path, 34);
        assert!(
            short.chars().count() <= 34,
            "len={}: {short}",
            short.chars().count()
        );
        assert!(short.starts_with(r"C:\Users"));
        assert!(short.ends_with(r"\cyber_rain_loop.mp4"));
        assert!(short.contains('…'));
        assert_eq!(truncate_middle_path("short.mp4", 34), "short.mp4");
    }

    #[test]
    fn large_text_grids_reflow_inside_every_details_column() {
        for width in [330., 640., 641., 648., 704., 960., 1007., 1008.] {
            for factor in [1., 1.25, 1.5, 2., 2.25] {
                let ts = TypeScale::for_factor(factor);
                let layout = MainLayout::compute(width, 420., factor);
                let inner = layout.details_w - 32.;
                assert!(inner >= ts.brightness_width() + 80.);
                assert!(layout.list_w >= ts.percent_width() + 120.);
                for (n, min) in [
                    (4, 2.5 * ts.caption_sz + 16.),
                    (5, 3.8 * ts.caption_sz + 16.),
                    (3, 5.7 * ts.caption_sz + 16.),
                ] {
                    let grid = ButtonGrid::fit(inner, n, min, ts.caption_lh + 16.);
                    assert!(grid.cell_w >= min);
                    for i in 0..n {
                        let (x, y) = grid.offset(i);
                        assert!(x + grid.cell_w <= inner + 0.01);
                        assert!(y + grid.cell_h <= grid.height + 0.01);
                    }
                }
            }
        }
        let ts = TypeScale::for_factor(2.25);
        assert!(ts.stack_presets(396. - 32.));
        assert!(TypeScale::for_factor(1.).stack_presets(330. - 24. - 32.));
        assert!(!TypeScale::for_factor(1.).stack_presets(396. - 32.));
    }

    #[test]
    fn osd_reserves_a_stable_numeric_column_and_wraps_long_preset_names() {
        let ts = TypeScale::for_factor(2.25);
        let short = OsdLayout::fit(396., ts, 152., 40., |_| unreachable!());
        let full = OsdLayout::fit(396., ts, 152., 86., |_| unreachable!());
        assert_eq!(short.width, full.width);
        assert!(short.title_right + 8.0 <= full.value_left);
        let preset = OsdLayout::fit(306., ts, 252., 206., |width| {
            assert_eq!(width, 252.);
            80.
        });
        assert_eq!(preset.width, 306.);
        assert!(preset.value_top >= preset.title_h + 4.);
        assert!(preset.width - preset.value_left - 14. >= 206.);
        assert!(preset.height() >= 6. + preset.value_top + ts.body_lh + 20.);
        let baseline = OsdLayout::fit(
            330.,
            TypeScale::for_factor(1.),
            72.,
            32.,
            |_| unreachable!(),
        );
        assert_eq!((baseline.width, baseline.height()), (272., 56.));
    }

    #[test]
    fn dip_to_px_matches_windows_formula() {
        assert_eq!(dip_to_px(32.0, 96), 32);
        assert_eq!(dip_to_px(32.0, 120), 40);
        assert_eq!(dip_to_px(32.0, 144), 48);
        assert_eq!(dip_to_px(32.0, 192), 64);
    }
}

#[cfg(test)]
mod placement_regressions {
    use super::*;
    #[test]
    fn auto_hide_and_app_bars_retain_the_correct_edge_when_picker_opens() {
        let mon = RectI::new(-1920, -1080, 0, 0);
        for (pt, edge) in [
            ((-1919, -500), SlideEdge::Left),
            ((-1, -500), SlideEdge::Right),
            ((-160, -1079), SlideEdge::Top),
            ((-160, -1), SlideEdge::Bottom),
        ] {
            for dpi in [96, 120, 144, 192] {
                for work in [mon, RectI::new(-1872, -1032, -48, -48)] {
                    for h in [320., 720.] {
                        let p = place_tray_flyout(work, mon, None, pt, h, dpi);
                        assert_eq!(p.edge, edge);
                        let r = p.rect_px;
                        assert!(
                            r.left >= work.left
                                && r.top >= work.top
                                && r.right <= work.right
                                && r.bottom <= work.bottom
                        );
                        let gap = match edge {
                            SlideEdge::Bottom => work.bottom - r.bottom,
                            SlideEdge::Top => r.top - work.top,
                            SlideEdge::Left => r.left - work.left,
                            SlideEdge::Right => work.right - r.right,
                        };
                        assert_eq!(gap, dip_to_px(12., dpi));
                    }
                }
            }
        }
    }
    #[test]
    fn restore_clamps_size_even_when_origin_already_fits() {
        let work = RectI::new(-680, 0, 0, 460);
        assert_eq!(
            restore_window_bounds(
                Some([-680, 0, i32::MAX, i32::MAX]),
                &[work],
                960,
                680,
                700,
                860
            ),
            work
        );
    }
}
