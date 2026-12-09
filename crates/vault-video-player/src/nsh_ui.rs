use std::cell::Cell;
use std::f32::consts::TAU;
use std::rc::Rc;
use std::time::{Duration, Instant};

use nsh_core::canvas::{CanvasTextAlign, CanvasTextBaseline, LineCap, LineJoin};
use nsh_core::prelude::*;
use serde_json::{Value, json};

use crate::panel::{
    PANEL_HEIGHT, SPEED_MENU_BOTTOM, SPEED_MENU_HEIGHT, SPEED_MENU_RIGHT, SPEED_MENU_WIDTH,
};
use crate::speed::{SPEED_MAX, SPEED_MIN, SPEED_PRESETS, format_speed};

const PANEL_BORDER: u32 = 0x00_2f_29_26;
const ICON_COLOR: u32 = 0x00_fa_f8_f7;
const MUTED_COLOR: u32 = 0x00_98_91_91;
const HOVER_BG: u32 = 0x00_25_1c_1c;
const PRESSED_BG: u32 = 0x00_36_34_34;
const MENU_BG: u32 = 0x00_16_11_10;
/// ADR-0034：左右两组等宽，播放键才能落在整条控制条的水平几何中点。
const GROUP_WIDTH: f32 = 126.0;

/// ADR-0024：从 set_colors 事件的 [r, g, b] 数组组装 0xRRGGBB（组包校验复用 player::rgb_pack）；非法输入返回 None。
fn color_from_array(value: &Value) -> Option<u32> {
    let channels: Vec<u32> = value
        .as_array()?
        .iter()
        .map(|part| part.as_u64().and_then(|v| u32::try_from(v).ok()))
        .collect::<Option<Vec<_>>>()?;
    let [r, g, b] = channels.as_slice() else {
        return None;
    };
    crate::player::rgb_pack(*r, *g, *b)
}

#[component]
pub fn VideoControls() -> impl IntoElement {
    let position = signal(0_u64);
    let duration = signal(0_u64);
    let playing = signal(false);
    let volume = signal(100_u32);
    let muted = signal(false);
    let subtitle = signal(false);
    let seeking = signal(false);
    let seeking_label = signal("…".to_string());
    let generation = signal(0_u64);
    let revision = signal(0_u64);
    let preview = signal(0.0_f32);
    let volume_ratio = signal(1.0_f32);
    let speed = signal(1.0_f64);
    let menu_open = signal(false);
    let dragging = signal(false);
    let volume_dragging = signal(false);
    let slider_width = signal(1.0_f32);
    // ADR-0024：播放器配色由 host 侧（player.rs）按当前皮肤推送（[r,g,b] 数组），未推送前保持默认配色。
    let panel_bg = signal(crate::player::DEFAULT_UI_COLORS.panel_bg);
    let accent = signal(crate::player::DEFAULT_UI_COLORS.accent);
    let track_bg = signal(crate::player::DEFAULT_UI_COLORS.track_bg);
    let last_command = Rc::new(Cell::new(0_u64));
    let last_seek = Rc::new(Cell::new(None::<Instant>));

    host_post("ui_ready", json!({}));

    // ADR-0024：接收皮肤配色（panel_bg / accent / track_bg，[r, g, b] 数组），替换硬编码常量。
    on_host_event("set_colors", move |data| {
        if let Some(color) = data.get("panel_bg").and_then(color_from_array) {
            panel_bg.set(color);
        }
        if let Some(color) = data.get("accent").and_then(color_from_array) {
            accent.set(color);
        }
        if let Some(color) = data.get("track_bg").and_then(color_from_array) {
            track_bg.set(color);
        }
    });

    on_host_event("snapshot", move |data| {
        let Some(snapshot_generation) = data.get("session_generation").and_then(Value::as_u64)
        else {
            return;
        };
        let Some(snapshot_revision) = data.get("revision").and_then(Value::as_u64) else {
            return;
        };
        if snapshot_generation == 0 {
            return;
        }
        let current_generation = generation.get_untracked();
        if current_generation != 0 && snapshot_generation < current_generation {
            return;
        }
        if snapshot_generation > current_generation {
            generation.set(snapshot_generation);
            revision.set(0);
        }
        if snapshot_revision <= revision.get_untracked() {
            return;
        }
        revision.set(snapshot_revision);

        let next_duration = data.get("duration_ms").and_then(Value::as_u64).unwrap_or(0);
        let next_position = data.get("position_ms").and_then(Value::as_u64).unwrap_or(0);
        duration.set(next_duration);
        playing.set(
            data.get("is_playing")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        );
        muted.set(data.get("muted").and_then(Value::as_bool).unwrap_or(false));
        subtitle.set(
            data.get("subtitle_visible")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        );
        seeking.set(
            data.get("seeking")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        );
        seeking_label.set(
            data.get("seeking_label")
                .and_then(Value::as_str)
                .unwrap_or("…")
                .to_string(),
        );
        speed.set(
            data.get("speed")
                .and_then(Value::as_f64)
                .unwrap_or(1.0)
                .clamp(SPEED_MIN, SPEED_MAX),
        );
        menu_open.set(
            data.get("speed_menu_open")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        );
        let next_volume = data
            .get("volume")
            .and_then(Value::as_u64)
            .unwrap_or(100)
            .min(100) as u32;
        volume.set(next_volume);
        volume_ratio.set(next_volume as f32 / 100.0);
        if !dragging.get_untracked() {
            position.set(next_position);
            preview.set(if next_duration > 0 {
                (next_position as f32 / next_duration as f32).clamp(0.0, 1.0)
            } else {
                0.0
            });
        }
    });

    let send_seek = {
        let last_command = last_command.clone();
        Rc::new(move |ratio: f32, exact: bool, dragging: bool| {
            let total = duration.get_untracked();
            if total == 0 {
                return;
            }
            let position_ms = (ratio.clamp(0.0, 1.0) as f64 * total as f64).round() as u64;
            let command_id = last_command.get().wrapping_add(1);
            last_command.set(command_id);
            host_post(
                "command",
                json!({
                    "command": "seek",
                    "position_ms": position_ms,
                    "exact": exact,
                    "dragging": dragging,
                    "command_id": command_id,
                    "session_generation": generation.get_untracked(),
                }),
            );
        })
    };

    let send_volume = {
        Rc::new(move |ratio: f32| {
            host_post(
                "command",
                json!({
                    "command": "set_volume",
                    "volume": (ratio.clamp(0.0, 1.0) * 100.0).round() as u32,
                    "session_generation": generation.get_untracked(),
                }),
            );
        })
    };

    let send_seek_relative = Rc::new(move |seconds: f64| {
        host_post(
            "command",
            json!({
                "command": "seek_relative",
                "seconds": seconds,
                "session_generation": generation.get_untracked(),
            }),
        );
    });

    let progress_slider = {
        let send_seek = send_seek.clone();
        let last_seek = last_seek.clone();
        view()
            .flex_1()
            .h(px(20.0))
            .on_layout(move |frame: &Bounds<Points>| slider_width.set(frame.size.width.0.max(1.0)))
            .claim_touches(TouchClaim::on_start())
            .keep_touches(true)
            .on_responder_grant({
                let send_seek = send_seek.clone();
                let last_seek = last_seek.clone();
                move |event: &ResponderEvent| {
                    let width = slider_width.get_untracked().max(1.0);
                    let ratio = (event.location.x.0 / width).clamp(0.0, 1.0);
                    dragging.set(true);
                    preview.set(ratio);
                    send_seek(ratio, false, true);
                    last_seek.set(Some(Instant::now()));
                }
            })
            .on_responder_move({
                let send_seek = send_seek.clone();
                let last_seek = last_seek.clone();
                move |event: &ResponderEvent| {
                    if !dragging.get_untracked() {
                        return;
                    }
                    let width = slider_width.get_untracked().max(1.0);
                    let ratio = (event.location.x.0 / width).clamp(0.0, 1.0);
                    preview.set(ratio);
                    let now = Instant::now();
                    if last_seek
                        .get()
                        .is_none_or(|last| now.duration_since(last) >= Duration::from_millis(200))
                    {
                        last_seek.set(Some(now));
                        send_seek(ratio, false, true);
                    }
                }
            })
            .on_responder_release({
                let send_seek = send_seek.clone();
                move |event: &ResponderEvent| {
                    let width = slider_width.get_untracked().max(1.0);
                    let ratio = (event.location.x.0 / width).clamp(0.0, 1.0);
                    preview.set(ratio);
                    dragging.set(false);
                    send_seek(ratio, true, false);
                }
            })
            .on_responder_terminate({
                let send_seek = send_seek.clone();
                move |_event: &ResponderEvent| {
                    if dragging.get_untracked() {
                        dragging.set(false);
                        send_seek(preview.get_untracked(), true, false);
                    }
                }
            })
            .child(
                canvas(move || {
                    let width = slider_width.get().max(1.0);
                    let ratio = preview.get().clamp(0.0, 1.0);
                    let center_y = 10.0;
                    let thumb_x = (ratio * width).clamp(4.0, (width - 4.0).max(4.0));
                    Painter::new()
                        .fill_color(rgb(track_bg.get()))
                        .fill_rect(0.0, center_y - 1.5, width, 3.0)
                        .fill_color(rgb(ICON_COLOR))
                        .fill_rect(0.0, center_y - 1.5, ratio * width, 3.0)
                        .fill_color(rgb(if dragging.get() {
                            accent.get()
                        } else {
                            ICON_COLOR
                        }))
                        .begin_path()
                        .arc(thumb_x, center_y, 4.0, 0.0, TAU)
                        .fill()
                })
                .w_full()
                .h(px(20.0)),
            )
    };

    let volume_slider = {
        let send_volume = send_volume.clone();
        view()
            .w(px(58.0))
            .h(px(24.0))
            .claim_touches(TouchClaim::on_start())
            .keep_touches(true)
            .on_responder_grant({
                let send_volume = send_volume.clone();
                move |event: &ResponderEvent| {
                    let ratio = (event.location.x.0 / 58.0).clamp(0.0, 1.0);
                    volume_dragging.set(true);
                    volume_ratio.set(ratio);
                    send_volume(ratio);
                }
            })
            .on_responder_move({
                let send_volume = send_volume.clone();
                move |event: &ResponderEvent| {
                    if volume_dragging.get_untracked() {
                        let ratio = (event.location.x.0 / 58.0).clamp(0.0, 1.0);
                        volume_ratio.set(ratio);
                        send_volume(ratio);
                    }
                }
            })
            .on_responder_release(move |_event: &ResponderEvent| {
                volume_dragging.set(false);
            })
            .on_responder_terminate(move |_event: &ResponderEvent| {
                volume_dragging.set(false);
            })
            .child(
                canvas(move || {
                    let ratio = volume_ratio.get().clamp(0.0, 1.0);
                    let width = 58.0;
                    Painter::new()
                        .fill_color(rgb(track_bg.get()))
                        .fill_rect(0.0, 10.5, width, 3.0)
                        .fill_color(rgb(ICON_COLOR))
                        .fill_rect(0.0, 10.5, ratio * width, 3.0)
                        .fill_color(rgb(ICON_COLOR))
                        .begin_path()
                        .arc((ratio * width).clamp(4.0, 54.0), 12.0, 4.0, 0.0, TAU)
                        .fill()
                })
                .w(px(58.0))
                .h(px(24.0)),
            )
    };

    let play = icon_button(
        dynamic(move || {
            if playing.get() {
                icon_pause()
            } else {
                icon_play()
            }
        }),
        move || {
            host_post(
                "command",
                json!({
                    "command": "toggle_play",
                    "session_generation": generation.get_untracked(),
                }),
            );
        },
    );
    let seek_back = icon_button(icon_seek(false), {
        let send_seek_relative = send_seek_relative.clone();
        move || send_seek_relative(-10.0)
    });
    let seek_forward = icon_button(icon_seek(true), {
        let send_seek_relative = send_seek_relative.clone();
        move || send_seek_relative(10.0)
    });
    let mute = icon_button(dynamic(move || icon_volume(muted.get())), move || {
        host_post(
            "command",
            json!({
                "command": "toggle_mute",
                "session_generation": generation.get_untracked(),
            }),
        );
    });
    let captions = icon_button(dynamic(move || icon_captions(subtitle.get())), move || {
        let visible = !subtitle.get_untracked();
        host_post(
            "command",
            json!({
                "command": "set_subtitle",
                "visible": visible,
                "session_generation": generation.get_untracked(),
            }),
        );
    });
    let fullscreen = icon_button(icon_fullscreen(), move || {
        host_post(
            "command",
            json!({
                "command": "toggle_fullscreen",
                "session_generation": generation.get_untracked(),
            }),
        );
    });
    let speed_button = control_button(
        46.0,
        text(move || format_speed(speed.get()))
            .text_xs()
            .text_color(rgb(ICON_COLOR)),
        move || {
            host_post(
                "command",
                json!({
                    "command": "speed_menu",
                    "open": !menu_open.get_untracked(),
                    "session_generation": generation.get_untracked(),
                }),
            );
        },
    );

    let elapsed = text(move || {
        if seeking.get() {
            return seeking_label.get();
        }
        let total = duration.get();
        let current = if total == 0 {
            0
        } else {
            (preview.get().clamp(0.0, 1.0) * total as f32) as u64
        };
        format_time(current)
    })
    .w(px(42.0))
    .text_xs()
    .text_color(rgb(MUTED_COLOR));

    let total = text(move || format_time(duration.get()))
        .w(px(42.0))
        .text_xs()
        .text_color(rgb(MUTED_COLOR));

    view()
        .size_full()
        .flex_col()
        .justify_end()
        .child(
            view()
                .h(px(PANEL_HEIGHT as f32))
                .w_full()
                .flex_col()
                .px(px(12.0))
                .pt(px(8.0))
                .pb(px(12.0))
                .gap(px(4.0))
                .justify_end()
                .rounded(px(14.0))
                .border_1()
                .border_color(rgb(PANEL_BORDER))
                .bg(rgb(panel_bg.get()))
                .overflow_hidden()
                .child(
                    view()
                        .absolute()
                        .inset(px(0.0))
                        .child(when(menu_open, move || {
                            view().size_full().on_press(move || {
                                host_post(
                                    "command",
                                    json!({
                                        "command": "speed_menu",
                                        "open": false,
                                        "session_generation": generation.get_untracked(),
                                    }),
                                );
                            })
                        })),
                )
                .child(
                    view()
                        .h(px(20.0))
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(elapsed)
                        .child(progress_slider)
                        .child(total),
                )
                .child(
                    view()
                        .h(px(36.0))
                        .flex_row()
                        .items_center()
                        // ADR-0034：左右两组等宽（126pt），中间组只含快退/播放/快进，
                        // 播放键因此落在整条控制条的水平几何中点。
                        .child(
                            view()
                                .w(px(GROUP_WIDTH))
                                .flex_row()
                                .items_center()
                                .gap(px(4.0))
                                .child(mute)
                                .child(volume_slider),
                        )
                        .child(
                            view()
                                // ADR-0034：中组只含快退/播放/快进，用 flex_1 居中；
                                // 两侧组等宽（126pt）保证整组几何中心与控制条中心重合，
                                // 播放键因此落在整条控制条的水平几何中点。
                                .flex_1()
                                .flex_row()
                                .items_center()
                                .justify_center()
                                .gap(px(4.0))
                                .child(seek_back)
                                .child(play)
                                .child(seek_forward),
                        )
                        .child(
                            view()
                                .w(px(GROUP_WIDTH))
                                .flex_row()
                                .items_center()
                                .justify_end()
                                .gap(px(4.0))
                                .child(speed_button)
                                .child(captions)
                                .child(fullscreen),
                        ),
                ),
        )
        .child(
            view()
                .absolute()
                .right(px(SPEED_MENU_RIGHT as f32))
                .bottom(px(SPEED_MENU_BOTTOM as f32))
                .w(px(SPEED_MENU_WIDTH as f32))
                .h(px(SPEED_MENU_HEIGHT as f32))
                .child(when(menu_open, move || {
                    speed_menu_panel(speed, generation, accent)
                })),
        )
}

fn format_time(ms: u64) -> String {
    let seconds = ms / 1000;
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

fn icon_button(icon: impl IntoElement, action: impl Fn() + 'static) -> impl IntoElement {
    control_button(36.0, icon, action)
}

fn control_button(
    width: f32,
    content: impl IntoElement,
    action: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .h(px(36.0))
        .w(px(width))
        .items_center()
        .justify_center()
        .rounded(px(8.0))
        .hover(|style| style.bg(rgb(HOVER_BG)))
        .active(|style| style.bg(rgb(PRESSED_BG)))
        .on_press(action)
        .child(content)
}

fn icon_play() -> CanvasView {
    canvas(
        Painter::new()
            .fill_color(rgb(ICON_COLOR))
            .begin_path()
            .move_to(6.0, 4.0)
            .line_to(17.0, 10.0)
            .line_to(6.0, 16.0)
            .close_path()
            .fill(),
    )
    .size(px(20.0))
}

fn icon_pause() -> CanvasView {
    canvas(
        Painter::new()
            .fill_color(rgb(ICON_COLOR))
            .fill_rect(6.0, 4.0, 3.5, 12.0)
            .fill_rect(12.0, 4.0, 3.5, 12.0),
    )
    .size(px(20.0))
}

fn icon_volume(muted: bool) -> CanvasView {
    let color = if muted { MUTED_COLOR } else { ICON_COLOR };
    let painter = Painter::new()
        .fill_color(rgb(color))
        .begin_path()
        .move_to(2.0, 7.0)
        .line_to(6.0, 7.0)
        .line_to(10.0, 3.0)
        .line_to(10.0, 17.0)
        .line_to(6.0, 13.0)
        .line_to(2.0, 13.0)
        .close_path()
        .fill();
    let painter = if muted {
        painter
            .stroke_color(rgb(color))
            .line_width(1.8)
            .line_cap(LineCap::Round)
            .begin_path()
            .move_to(13.0, 7.0)
            .line_to(18.0, 13.0)
            .stroke()
            .begin_path()
            .move_to(18.0, 7.0)
            .line_to(13.0, 13.0)
            .stroke()
    } else {
        painter
            .stroke_color(rgb(color))
            .line_width(1.8)
            .line_cap(LineCap::Round)
            .begin_path()
            .arc(10.0, 10.0, 4.5, -0.8, 0.8)
            .stroke()
            .begin_path()
            .arc(10.0, 10.0, 7.0, -0.75, 0.75)
            .stroke()
    };
    canvas(painter).size(px(20.0))
}

fn icon_captions(enabled: bool) -> CanvasView {
    let color = if enabled { ICON_COLOR } else { MUTED_COLOR };
    canvas(
        Painter::new()
            .stroke_color(rgb(color))
            .line_width(1.5)
            .line_join(LineJoin::Round)
            .stroke_rect(bounds(point(px(2.0), px(5.0)), size(px(16.0), px(10.0))))
            .fill_color(rgb(color))
            .font("600 8px system-ui")
            .text_align(CanvasTextAlign::Center)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_text("CC", 10.0, 10.0),
    )
    .size(px(20.0))
}

fn icon_fullscreen() -> CanvasView {
    let mut painter = Painter::new()
        .stroke_color(rgb(ICON_COLOR))
        .line_width(1.8)
        .line_cap(LineCap::Round)
        .line_join(LineJoin::Round);
    for (x1, y1, x2, y2) in [
        (3.0, 8.0, 3.0, 3.0),
        (3.0, 3.0, 8.0, 3.0),
        (12.0, 3.0, 17.0, 3.0),
        (17.0, 3.0, 17.0, 8.0),
        (17.0, 12.0, 17.0, 17.0),
        (17.0, 17.0, 12.0, 17.0),
        (8.0, 17.0, 3.0, 17.0),
        (3.0, 17.0, 3.0, 12.0),
    ] {
        painter = painter
            .begin_path()
            .move_to(x1, y1)
            .line_to(x2, y2)
            .stroke();
    }
    canvas(painter).size(px(20.0))
}

fn icon_seek(forward: bool) -> CanvasView {
    // ADR-0034：快退/快进共用同一套圆弧几何（缺口居顶、关于竖轴对称），
    // 只有箭头按方向水平镜像（x → 20 - x）。数字「10」始终在圆心，左右两枚严格对称。
    const RADIUS: f32 = 6.3;
    const CX: f32 = 10.0;
    const CY: f32 = 10.0;
    // 圆弧从右上（-1.29）顺时针经右/下/左，止于左上（4.43），缺口在正上方。
    const ARC_START: f32 = -1.29;
    const ARC_END: f32 = 4.43;
    let mirror = |x: f32| if forward { x } else { 20.0 - x };
    // 箭头贴合圆弧终点，沿顺时针切线方向指向前进侧。
    let ex = CX + RADIUS * ARC_END.cos();
    let ey = CY + RADIUS * ARC_END.sin();
    let tx = -ARC_END.sin();
    let ty = ARC_END.cos();
    let nx = ARC_END.cos();
    let ny = ARC_END.sin();
    let head = [
        (ex + tx * 2.6, ey + ty * 2.6),
        (ex + nx * 1.9, ey + ny * 1.9),
        (ex - nx * 1.9, ey - ny * 1.9),
    ];
    let painter = Painter::new()
        .stroke_color(rgb(ICON_COLOR))
        .line_width(1.7)
        .line_cap(LineCap::Round)
        .begin_path()
        .arc(CX, CY, RADIUS, ARC_START, ARC_END)
        .stroke()
        .fill_color(rgb(ICON_COLOR))
        .begin_path()
        .move_to(mirror(head[0].0), head[0].1)
        .line_to(mirror(head[1].0), head[1].1)
        .line_to(mirror(head[2].0), head[2].1)
        .close_path()
        .fill()
        .font("600 7px system-ui")
        .text_align(CanvasTextAlign::Center)
        .text_baseline(CanvasTextBaseline::Middle)
        .fill_text("10", CX, CY + 0.3);
    canvas(painter).size(px(20.0))
}

fn speed_menu_panel(
    speed: Signal<f64>,
    generation: Signal<u64>,
    accent: Signal<u32>,
) -> impl IntoElement {
    view()
        .size_full()
        .flex_col()
        .p(px(6.0))
        .gap(px(1.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(rgb(PANEL_BORDER))
        .bg(rgb(MENU_BG))
        .children(
            SPEED_PRESETS
                .into_iter()
                .map(|preset| speed_row(preset, speed, generation, accent)),
        )
}

fn speed_row(
    preset: f64,
    speed: Signal<f64>,
    generation: Signal<u64>,
    accent: Signal<u32>,
) -> impl IntoElement {
    let label = format_speed(preset);
    view()
        .h(px(30.0))
        .w_full()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .px(px(10.0))
        .rounded(px(6.0))
        .hover(|style| style.bg(rgb(HOVER_BG)))
        .active(|style| style.bg(rgb(PRESSED_BG)))
        .on_press(move || {
            host_post(
                "command",
                json!({
                    "command": "set_speed",
                    "value": preset,
                    "session_generation": generation.get_untracked(),
                }),
            );
        })
        .child(
            canvas(move || {
                if (speed.get() - preset).abs() < 0.001 {
                    Painter::new()
                        .fill_color(rgb(accent.get()))
                        .begin_path()
                        .arc(4.0, 4.0, 3.0, 0.0, TAU)
                        .fill()
                } else {
                    Painter::new()
                }
            })
            .size(px(8.0)),
        )
        .child(
            text(move || label.clone())
                .text_xs()
                .text_color(rgb(ICON_COLOR)),
        )
}
