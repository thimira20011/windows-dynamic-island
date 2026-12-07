//! Visual renderer for the Dynamic Island compact pill and expanded media/status card.
//!
//! Uses vector primitives via `egui::Painter` for icons, equalizer bars, and progress meters so
//! rendering stays razor-sharp at any DPI without relying on platform symbol fonts.

use egui::{
    Align2, Color32, CornerRadius, FontId, Id, Painter, Rect, Sense, Stroke, StrokeKind, Ui, pos2,
    vec2,
};

use crate::media::{MediaCommand, MediaState, PlaybackStatus};
use crate::spring::IslandAnimation;
use crate::stats::SystemStats;

/// Actions emitted by interactive controls inside the Dynamic Island.
#[derive(Debug, Default)]
pub struct UiOutput {
    pub media_command: Option<MediaCommand>,
    pub consumed_click: bool,
    pub request_exit: bool,
}

/// Renders the animated Dynamic Island pill/card and returns any triggered user actions.
pub fn draw_island(
    ui: &mut Ui,
    anim: &IslandAnimation,
    media: &MediaState,
    stats: &SystemStats,
    time_sec: f64,
    pinned: bool,
) -> UiOutput {
    let mut output = UiOutput::default();
    let pill_rect = anim.pill_rect();
    let radius = anim.clamped_radius();
    let expand_t = anim.expand_progress.value.clamp(0.0, 1.0);

    let painter = ui.painter();

    // 1. Soft layered drop shadow underneath the pill (kept inside the transparent canvas).
    draw_soft_shadow(painter, pill_rect, radius);

    // 2. Obsidian capsule shell + subtle glass inner highlight border.
    let shell_fill = Color32::from_rgba_unmultiplied(11, 12, 16, 248);
    let border_alpha = (22.0 + 14.0 * expand_t) as u8;
    let shell_stroke = Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, border_alpha));

    painter.rect_filled(pill_rect, CornerRadius::same(radius.round() as u8), shell_fill);
    painter.rect_stroke(
        pill_rect,
        CornerRadius::same(radius.round() as u8),
        shell_stroke,
        StrokeKind::Inside,
    );

    // 3. Content clipped strictly to the live pill rectangle.
    let content_painter = painter.with_clip_rect(pill_rect.shrink(2.0));
    let show_media = media.should_display_media(anim.is_expanded());

    let compact_alpha = (1.0 - expand_t * 2.2).clamp(0.0, 1.0);
    let expanded_alpha = ((expand_t - 0.35) / 0.65).clamp(0.0, 1.0);

    if compact_alpha > 0.01 {
        if show_media {
            draw_compact_media(&content_painter, pill_rect, media, time_sec, compact_alpha);
        } else {
            draw_compact_idle(&content_painter, pill_rect, stats, compact_alpha);
        }
    }

    if expanded_alpha > 0.01 {
        if show_media {
            draw_expanded_media(
                ui,
                &content_painter,
                pill_rect,
                media,
                time_sec,
                pinned,
                expanded_alpha,
                &mut output,
            );
        } else {
            draw_expanded_idle(
                ui,
                &content_painter,
                pill_rect,
                media,
                stats,
                pinned,
                expanded_alpha,
                &mut output,
            );
        }

        // Subtle close button in the top-right corner when expanded (helpful since WS_EX_TOOLWINDOW
        // hides the widget from the Windows taskbar).
        draw_exit_button(ui, &content_painter, pill_rect, expanded_alpha, &mut output);
    }

    output
}

fn draw_soft_shadow(painter: &Painter, pill_rect: Rect, radius: f32) {
    let layers = [
        (vec2(0.0, 6.0), 4.0, 18_u8),
        (vec2(0.0, 4.0), 2.5, 28_u8),
        (vec2(0.0, 2.0), 1.0, 38_u8),
    ];
    for (offset, expand, alpha) in layers {
        let shadow_rect = pill_rect.translate(offset).expand(expand);
        let shadow_radius = (radius + expand).min(shadow_rect.height() * 0.5);
        painter.rect_filled(
            shadow_rect,
            CornerRadius::same(shadow_radius.round() as u8),
            Color32::from_rgba_unmultiplied(0, 0, 0, alpha),
        );
    }
}

fn draw_compact_media(
    painter: &Painter,
    rect: Rect,
    media: &MediaState,
    time_sec: f64,
    alpha: f32,
) {
    let eq_rect = Rect::from_center_size(
        pos2(rect.left() + 22.0, rect.center().y),
        vec2(16.0, 14.0),
    );
    let accent = if media.is_playing() {
        Color32::from_rgb(52, 211, 153)
    } else {
        Color32::from_rgb(251, 191, 36)
    };
    draw_equalizer(painter, eq_rect, media.is_playing(), time_sec, with_alpha(accent, alpha));

    let label = if !media.title.is_empty() {
        media.title.as_str()
    } else if !media.artist.is_empty() {
        media.artist.as_str()
    } else {
        "Playing"
    };

    let text_left = rect.left() + 38.0;
    let max_width = (rect.right() - 14.0 - text_left).max(20.0);
    let elided = elide_text(painter, label, FontId::proportional(12.5), max_width);

    painter.text(
        pos2(text_left, rect.center().y),
        Align2::LEFT_CENTER,
        elided,
        FontId::proportional(12.5),
        with_alpha(Color32::from_rgb(243, 244, 246), alpha),
    );
}

fn draw_compact_idle(painter: &Painter, rect: Rect, stats: &SystemStats, alpha: f32) {
    let dot_center = pos2(rect.left() + 18.0, rect.center().y);
    painter.circle_filled(
        dot_center,
        3.2,
        with_alpha(Color32::from_rgb(52, 211, 153), alpha),
    );

    painter.text(
        pos2(rect.left() + 28.0, rect.center().y),
        Align2::LEFT_CENTER,
        &stats.time_short,
        FontId::proportional(13.5),
        with_alpha(Color32::from_rgb(245, 247, 250), alpha),
    );

    let cpu_badge = format!("CPU {:>2.0}%", stats.cpu_percent);
    painter.text(
        pos2(rect.right() - 15.0, rect.center().y),
        Align2::RIGHT_CENTER,
        cpu_badge,
        FontId::monospace(11.0),
        with_alpha(Color32::from_rgb(161, 168, 181), alpha),
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_expanded_media(
    ui: &mut Ui,
    painter: &Painter,
    rect: Rect,
    media: &MediaState,
    time_sec: f64,
    pinned: bool,
    alpha: f32,
    output: &mut UiOutput,
) {
    let accent = if media.is_playing() {
        Color32::from_rgb(52, 211, 153)
    } else {
        Color32::from_rgb(251, 191, 36)
    };

    // Left: stylized audio visualizer tile
    let tile_size = 54.0;
    let tile_rect = Rect::from_min_size(
        pos2(rect.left() + 18.0, rect.center().y - tile_size * 0.5),
        vec2(tile_size, tile_size),
    );
    painter.rect_filled(
        tile_rect,
        CornerRadius::same(14),
        with_alpha(Color32::from_rgb(24, 28, 36), alpha),
    );
    painter.rect_stroke(
        tile_rect,
        CornerRadius::same(14),
        Stroke::new(1.0, with_alpha(accent, alpha * 0.35)),
        StrokeKind::Inside,
    );
    draw_equalizer(
        painter,
        tile_rect.shrink(14.0),
        media.is_playing(),
        time_sec,
        with_alpha(accent, alpha),
    );

    // Right: transport control cluster (Prev, Play/Pause, Next)
    let controls_right = rect.right() - 18.0;
    let btn_y = rect.center().y + 4.0;

    let next_rect = Rect::from_center_size(pos2(controls_right - 14.0, btn_y), vec2(28.0, 28.0));
    let play_rect = Rect::from_center_size(pos2(controls_right - 49.0, btn_y), vec2(34.0, 34.0));
    let prev_rect = Rect::from_center_size(pos2(controls_right - 84.0, btn_y), vec2(28.0, 28.0));

    if draw_control_button(
        ui,
        painter,
        prev_rect,
        Id::unique("island_btn_prev"),
        ControlIcon::Previous,
        false,
        media.can_previous,
        alpha,
    ) {
        output.media_command = Some(MediaCommand::Previous);
        output.consumed_click = true;
    }

    let play_icon = if media.is_playing() {
        ControlIcon::Pause
    } else {
        ControlIcon::Play
    };
    if draw_control_button(
        ui,
        painter,
        play_rect,
        Id::unique("island_btn_play_pause"),
        play_icon,
        true,
        media.can_play_pause,
        alpha,
    ) {
        output.media_command = Some(MediaCommand::TogglePlayPause);
        output.consumed_click = true;
    }

    if draw_control_button(
        ui,
        painter,
        next_rect,
        Id::unique("island_btn_next"),
        ControlIcon::Next,
        false,
        media.can_next,
        alpha,
    ) {
        output.media_command = Some(MediaCommand::Next);
        output.consumed_click = true;
    }

    // Center: Track title, artist, and status badge
    let text_left = tile_rect.right() + 13.0;
    let text_max_w = (prev_rect.left() - 10.0 - text_left).max(40.0);

    let title_str = if media.title.is_empty() {
        "Unknown Track"
    } else {
        media.title.as_str()
    };
    let artist_str = if !media.artist.is_empty() {
        media.artist.as_str()
    } else if !media.album.is_empty() {
        media.album.as_str()
    } else {
        "System Media"
    };

    let status_text = match (media.status, pinned) {
        (PlaybackStatus::Playing, true) => "NOW PLAYING · PINNED",
        (PlaybackStatus::Playing, false) => "NOW PLAYING",
        (PlaybackStatus::Paused, true) => "PAUSED · PINNED",
        (PlaybackStatus::Paused, false) => "PAUSED",
        _ => "MEDIA",
    };

    painter.text(
        pos2(text_left, rect.top() + 21.0),
        Align2::LEFT_CENTER,
        status_text,
        FontId::proportional(9.5),
        with_alpha(accent, alpha * 0.9),
    );

    let title_elided = elide_text(painter, title_str, FontId::proportional(14.5), text_max_w);
    painter.text(
        pos2(text_left, rect.center().y + 1.0),
        Align2::LEFT_CENTER,
        title_elided,
        FontId::proportional(14.5),
        with_alpha(Color32::from_rgb(248, 250, 252), alpha),
    );

    let artist_elided = elide_text(painter, artist_str, FontId::proportional(12.0), text_max_w);
    painter.text(
        pos2(text_left, rect.bottom() - 22.0),
        Align2::LEFT_CENTER,
        artist_elided,
        FontId::proportional(12.0),
        with_alpha(Color32::from_rgb(156, 163, 175), alpha),
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_expanded_idle(
    ui: &mut Ui,
    painter: &Painter,
    rect: Rect,
    media: &MediaState,
    stats: &SystemStats,
    pinned: bool,
    alpha: f32,
    output: &mut UiOutput,
) {
    let divider_x = rect.left() + 148.0;

    // Left column: live clock & date
    let clock_x = rect.left() + 22.0;
    painter.text(
        pos2(clock_x, rect.top() + 34.0),
        Align2::LEFT_CENTER,
        &stats.time_full,
        FontId::proportional(23.0),
        with_alpha(Color32::from_rgb(248, 250, 252), alpha),
    );

    let subtitle = if pinned {
        format!("{} · Pinned", stats.date_label)
    } else {
        stats.date_label.clone()
    };
    painter.text(
        pos2(clock_x, rect.top() + 60.0),
        Align2::LEFT_CENTER,
        subtitle,
        FontId::proportional(11.5),
        with_alpha(Color32::from_rgb(156, 163, 175), alpha),
    );

    // If a paused track exists in the background, offer a subtle 1-click resume pill.
    if media.status == PlaybackStatus::Paused && media.has_session_metadata() {
        let resume_rect = Rect::from_min_size(pos2(clock_x, rect.bottom() - 23.0), vec2(88.0, 16.0));
        let resp = ui.interact(resume_rect, Id::unique("island_resume_idle"), Sense::click());
        let bg_alpha = if resp.hovered() { 45 } else { 22 };
        painter.rect_filled(
            resume_rect,
            CornerRadius::same(8),
            with_alpha(Color32::from_rgba_unmultiplied(52, 211, 153, bg_alpha), alpha),
        );
        painter.text(
            resume_rect.center(),
            Align2::CENTER_CENTER,
            "Resume Media",
            FontId::proportional(10.0),
            with_alpha(Color32::from_rgb(52, 211, 153), alpha),
        );
        if resp.clicked() {
            output.media_command = Some(MediaCommand::TogglePlayPause);
            output.consumed_click = true;
        }
    }

    // Vertical hairline divider
    painter.line_segment(
        [
            pos2(divider_x, rect.top() + 18.0),
            pos2(divider_x, rect.bottom() - 18.0),
        ],
        Stroke::new(1.0, with_alpha(Color32::from_rgba_unmultiplied(255, 255, 255, 24), alpha)),
    );

    // Right column: CPU & RAM telemetry bars
    let metrics_left = divider_x + 16.0;
    let metrics_right = rect.right() - 28.0;
    let bar_w = (metrics_right - metrics_left).max(40.0);

    // CPU row
    let cpu_color = load_color(stats.cpu_percent, Color32::from_rgb(56, 189, 248));
    draw_metric_row(
        painter,
        metrics_left,
        rect.top() + 30.0,
        bar_w,
        "CPU",
        &format!("{:.0}%", stats.cpu_percent),
        stats.cpu_percent / 100.0,
        cpu_color,
        alpha,
    );

    // RAM row
    let ram_label = if stats.ram_total_gb > 0.0 {
        format!("{:.1}/{:.0} GB", stats.ram_used_gb, stats.ram_total_gb)
    } else {
        format!("{:.0}%", stats.ram_percent)
    };
    let ram_color = load_color(stats.ram_percent, Color32::from_rgb(167, 139, 250));
    draw_metric_row(
        painter,
        metrics_left,
        rect.top() + 63.0,
        bar_w,
        "RAM",
        &ram_label,
        stats.ram_percent / 100.0,
        ram_color,
        alpha,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_metric_row(
    painter: &Painter,
    left: f32,
    y: f32,
    width: f32,
    label: &str,
    value: &str,
    fraction: f32,
    accent: Color32,
    alpha: f32,
) {
    painter.text(
        pos2(left, y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(11.0),
        with_alpha(Color32::from_rgb(161, 168, 181), alpha),
    );

    painter.text(
        pos2(left + width, y),
        Align2::RIGHT_CENTER,
        value,
        FontId::monospace(11.0),
        with_alpha(Color32::from_rgb(241, 245, 249), alpha),
    );

    let bar_rect = Rect::from_min_size(pos2(left, y + 10.0), vec2(width, 6.0));
    painter.rect_filled(
        bar_rect,
        CornerRadius::same(3),
        with_alpha(Color32::from_rgba_unmultiplied(255, 255, 255, 22), alpha),
    );

    let fill_w = (width * fraction.clamp(0.0, 1.0)).max(if fraction > 0.01 { 6.0 } else { 0.0 });
    if fill_w > 0.0 {
        let fill_rect = Rect::from_min_size(bar_rect.min, vec2(fill_w, 6.0));
        painter.rect_filled(fill_rect, CornerRadius::same(3), with_alpha(accent, alpha));
    }
}

fn draw_exit_button(
    ui: &mut Ui,
    painter: &Painter,
    rect: Rect,
    alpha: f32,
    output: &mut UiOutput,
) {
    let btn_rect = Rect::from_center_size(pos2(rect.right() - 14.0, rect.top() + 14.0), vec2(16.0, 16.0));
    let resp = ui.interact(btn_rect, Id::unique("island_btn_exit"), Sense::click());

    let fg = if resp.hovered() {
        painter.circle_filled(
            btn_rect.center(),
            7.5,
            with_alpha(Color32::from_rgba_unmultiplied(239, 68, 68, 190), alpha),
        );
        with_alpha(Color32::WHITE, alpha)
    } else {
        with_alpha(Color32::from_rgba_unmultiplied(156, 163, 175, 110), alpha)
    };

    let c = btn_rect.center();
    let r = 3.0;
    painter.line_segment([pos2(c.x - r, c.y - r), pos2(c.x + r, c.y + r)], Stroke::new(1.3, fg));
    painter.line_segment([pos2(c.x + r, c.y - r), pos2(c.x - r, c.y + r)], Stroke::new(1.3, fg));

    if resp.clicked() {
        output.request_exit = true;
        output.consumed_click = true;
    }
}

#[derive(Clone, Copy)]
enum ControlIcon {
    Previous,
    Play,
    Pause,
    Next,
}

#[allow(clippy::too_many_arguments)]
fn draw_control_button(
    ui: &mut Ui,
    painter: &Painter,
    rect: Rect,
    id: Id,
    icon: ControlIcon,
    primary: bool,
    enabled: bool,
    alpha: f32,
) -> bool {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(rect, id, sense);

    let bg = if primary {
        if resp.hovered() && enabled {
            Color32::from_rgba_unmultiplied(255, 255, 255, 245)
        } else {
            Color32::from_rgba_unmultiplied(240, 242, 245, 225)
        }
    } else if resp.hovered() && enabled {
        Color32::from_rgba_unmultiplied(255, 255, 255, 36)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 14)
    };

    let fg = if primary {
        Color32::from_rgb(12, 14, 18)
    } else if enabled {
        Color32::from_rgb(241, 245, 249)
    } else {
        Color32::from_rgb(107, 114, 128)
    };

    let eff_alpha = if enabled { alpha } else { alpha * 0.45 };
    painter.circle_filled(rect.center(), rect.width() * 0.5, with_alpha(bg, eff_alpha));

    let c = rect.center();
    let fg = with_alpha(fg, eff_alpha);

    match icon {
        ControlIcon::Play => {
            let pts = vec![
                pos2(c.x - 4.0, c.y - 6.0),
                pos2(c.x + 6.5, c.y),
                pos2(c.x - 4.0, c.y + 6.0),
            ];
            painter.add(egui::Shape::convex_polygon(pts, fg, Stroke::NONE));
        }
        ControlIcon::Pause => {
            let left_bar = Rect::from_center_size(pos2(c.x - 3.3, c.y), vec2(3.2, 11.5));
            let right_bar = Rect::from_center_size(pos2(c.x + 3.3, c.y), vec2(3.2, 11.5));
            painter.rect_filled(left_bar, CornerRadius::same(1), fg);
            painter.rect_filled(right_bar, CornerRadius::same(1), fg);
        }
        ControlIcon::Next => {
            let tri = vec![
                pos2(c.x - 5.0, c.y - 4.8),
                pos2(c.x + 2.5, c.y),
                pos2(c.x - 5.0, c.y + 4.8),
            ];
            painter.add(egui::Shape::convex_polygon(tri, fg, Stroke::NONE));
            let bar = Rect::from_center_size(pos2(c.x + 4.4, c.y), vec2(2.0, 9.5));
            painter.rect_filled(bar, CornerRadius::same(1), fg);
        }
        ControlIcon::Previous => {
            let tri = vec![
                pos2(c.x + 5.0, c.y - 4.8),
                pos2(c.x - 2.5, c.y),
                pos2(c.x + 5.0, c.y + 4.8),
            ];
            painter.add(egui::Shape::convex_polygon(tri, fg, Stroke::NONE));
            let bar = Rect::from_center_size(pos2(c.x - 4.4, c.y), vec2(2.0, 9.5));
            painter.rect_filled(bar, CornerRadius::same(1), fg);
        }
    }

    enabled && resp.clicked()
}

fn draw_equalizer(
    painter: &Painter,
    rect: Rect,
    playing: bool,
    time_sec: f64,
    color: Color32,
) {
    const BARS: usize = 4;
    let gap = 2.5;
    let bar_w = ((rect.width() - gap * (BARS as f32 - 1.0)) / BARS as f32).max(2.0);
    let phases = [0.0_f64, 1.4, 2.7, 0.8];
    let speeds = [6.2_f64, 7.8, 5.4, 8.6];

    for i in 0..BARS {
        let level = if playing {
            let wave = ((time_sec * speeds[i] + phases[i]).sin() * 0.5 + 0.5) as f32;
            0.25 + 0.75 * wave
        } else {
            0.22 + (i % 2) as f32 * 0.12
        };

        let h = (rect.height() * level).max(3.0);
        let x = rect.left() + i as f32 * (bar_w + gap);
        let y = rect.bottom() - h;
        let bar_rect = Rect::from_min_size(pos2(x, y), vec2(bar_w, h));
        painter.rect_filled(
            bar_rect,
            CornerRadius::same((bar_w * 0.5).round() as u8),
            color,
        );
    }
}

fn load_color(percent: f32, normal: Color32) -> Color32 {
    if percent >= 85.0 {
        Color32::from_rgb(248, 113, 113)
    } else if percent >= 65.0 {
        Color32::from_rgb(251, 191, 36)
    } else {
        normal
    }
}

fn with_alpha(color: Color32, factor: f32) -> Color32 {
    let a = (color.a() as f32 * factor.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}

fn elide_text(painter: &Painter, text: &str, font: FontId, max_width: f32) -> String {
    let measure = |s: &str| {
        painter
            .layout_no_wrap(s.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x
    };

    if measure(text) <= max_width {
        return text.to_owned();
    }

    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let mut candidate: String = chars[..mid].iter().collect();
        candidate.push('…');
        if measure(&candidate) <= max_width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }

    let mut result: String = chars[..lo].iter().collect();
    result.push('…');
    result
}
