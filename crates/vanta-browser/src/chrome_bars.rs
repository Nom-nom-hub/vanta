//! Chrome top-bar, tab-strip, toolbar, address-bar, and status-strip paint.
//!
//! Geometry comes from `chrome.rs`, tokens from `theme.rs`, and text/rounding
//! primitives from `chrome_paint.rs`. `compose.rs` calls these from the frame
//! composer.

use vanta_layout::Rect;
use vanta_renderer::DrawCommand;
use vanta_style::{Color, FontFamily};

use crate::chrome::{
    ChromeHit, ChromeLayout, STATUS_HEIGHT, TAB_STRIP_HEIGHT, TOOLBAR_HEIGHT, TOP_CHROME_HEIGHT,
};
use crate::chrome_paint::{
    TextStyle, fill_rounded, fit_text_styled, measure_text_styled, push_text_center, push_text_left,
};
use crate::compose::{FrameInput, inset_rect};
use crate::error::LoadError;
use crate::theme::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConnectionState {
    None,
    Secure,
    NotSecure,
    Invalid,
}

impl ConnectionState {
    fn from_input(address: &str, error: Option<&LoadError>) -> Self {
        let trimmed = address.trim();
        if trimmed.is_empty() {
            return if error.is_some() {
                Self::Invalid
            } else {
                Self::None
            };
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("https://") {
            Self::Secure
        } else if lower.starts_with("http://") {
            Self::NotSecure
        } else if error.is_some() {
            Self::Invalid
        } else {
            Self::None
        }
    }

    const fn label(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Secure => Some("SECURE"),
            Self::NotSecure => Some("NOT SECURE"),
            Self::Invalid => Some("INVALID ADDRESS"),
        }
    }

    const fn color(self) -> Color {
        match self {
            Self::None => COLOR_INK_SUBTLE,
            Self::Secure => COLOR_SUCCESS,
            Self::NotSecure => COLOR_WARNING,
            Self::Invalid => COLOR_DANGER,
        }
    }
}

pub(crate) fn draw_top_bar(
    commands: &mut Vec<DrawCommand>,
    layout: &ChromeLayout,
    input: &FrameInput<'_>,
) {
    let rail = layout.brand;
    commands.push(DrawCommand::FillRect {
        rect: rail,
        color: COLOR_BG,
    });
    commands.push(DrawCommand::FillRect {
        rect: Rect::new(
            layout.brand.right(),
            0.0,
            (layout.width - layout.brand.right()).max(0.0),
            TAB_STRIP_HEIGHT,
        ),
        color: COLOR_BG,
    });
    commands.push(DrawCommand::FillRect {
        rect: Rect::new(
            layout.brand.right(),
            TAB_STRIP_HEIGHT,
            (layout.width - layout.brand.right()).max(0.0),
            TOOLBAR_HEIGHT,
        ),
        color: COLOR_BG_ELEVATED,
    });
    commands.push(DrawCommand::FillRect {
        rect: Rect::new(layout.brand.right(), 0.0, 1.0, TOP_CHROME_HEIGHT),
        color: COLOR_LINE,
    });
    commands.push(DrawCommand::FillRect {
        rect: Rect::new(0.0, TOP_CHROME_HEIGHT - 1.0, layout.width, 1.0),
        color: COLOR_LINE,
    });

    draw_wordmark(commands, rail);
    draw_tabs(commands, layout, input);
    draw_toolbar(commands, layout, input);

    if input.loading {
        commands.push(DrawCommand::FillRect {
            rect: Rect::new(0.0, TOP_CHROME_HEIGHT - 2.0, layout.width, 2.0),
            color: COLOR_ACCENT,
        });
    }
}

fn draw_wordmark(commands: &mut Vec<DrawCommand>, rail: Rect) {
    let style = TextStyle::sans(TYPE_WORDMARK, WEIGHT_BOLD, COLOR_ACCENT);
    let v_width = measure_text_styled("V", style.size, style.family, style.weight);
    let text_x = rail.x + SPACE_4;
    let rect = Rect::new(
        text_x,
        rail.y,
        (rail.width - SPACE_4 * 2.0).max(0.0),
        rail.height,
    );
    let baseline = rect.y + rect.height * 0.5 + style.size * 0.34;
    commands.push(DrawCommand::TextRun {
        rect: Rect::new(text_x, rect.y, v_width.max(1.0), rect.height),
        baseline,
        text: "V".to_string(),
        font_size: style.size,
        color: COLOR_ACCENT,
        font_family: vec![FontFamily::Named(FONT_SANS.to_string())],
        font_weight: style.weight,
        font_italic: false,
    });
    let anta_width = measure_text_styled("ANTA", style.size, style.family, style.weight);
    if text_x + v_width + anta_width <= rail.right() + 0.5 {
        commands.push(DrawCommand::TextRun {
            rect: Rect::new(text_x + v_width, rail.y, anta_width.max(1.0), rail.height),
            baseline,
            text: "ANTA".to_string(),
            font_size: style.size,
            color: COLOR_INK,
            font_family: vec![FontFamily::Named(FONT_SANS.to_string())],
            font_weight: style.weight,
            font_italic: false,
        });
    }
}

fn draw_tabs(commands: &mut Vec<DrawCommand>, layout: &ChromeLayout, input: &FrameInput<'_>) {
    for (index, tab_rect) in layout.tabs.iter().enumerate() {
        let Some(label) = input.tabs.get(index) else {
            continue;
        };
        let hovered = input.hovered == Some(ChromeHit::Tab(index));
        let pressed = input.pressed == Some(ChromeHit::Tab(index));
        let fill = if label.active {
            COLOR_SURFACE
        } else if pressed {
            COLOR_SURFACE_ACTIVE
        } else if hovered {
            COLOR_SURFACE_HOVER
        } else {
            COLOR_BG
        };
        let border = if label.active {
            COLOR_LINE_STRONG
        } else if hovered {
            COLOR_LINE
        } else {
            COLOR_BG
        };
        let radius = RADIUS_MD;
        fill_rounded(commands, *tab_rect, radius, border);
        let inner = inset_rect(*tab_rect, 1.0);
        fill_rounded(commands, inner, (radius - 1.0).max(0.0), fill);
        if label.active {
            let bar_y = tab_rect.bottom() - 2.0;
            fill_rounded(
                commands,
                Rect::new(
                    tab_rect.x + SPACE_2,
                    bar_y,
                    (tab_rect.width - SPACE_4).max(0.0),
                    2.0,
                ),
                1.0,
                COLOR_ACCENT,
            );
        }
        let title_color = if label.active {
            COLOR_INK
        } else if hovered {
            COLOR_INK_MUTED
        } else {
            COLOR_INK_SUBTLE
        };
        let title_rect = Rect::new(
            tab_rect.x + SPACE_3,
            tab_rect.y,
            (tab_rect.width - SPACE_3 - 28.0).max(0.0),
            tab_rect.height,
        );
        push_text_left(
            commands,
            title_rect,
            label.title,
            TextStyle::sans(TYPE_TAB, WEIGHT_MEDIUM, title_color),
        );

        if let Some(close) = layout.tab_closes.get(index) {
            let close_hit = ChromeHit::CloseTab(index);
            let close_hover = input.hovered == Some(close_hit);
            let close_pressed = input.pressed == Some(close_hit);
            if close_hover || close_pressed {
                fill_rounded(
                    commands,
                    *close,
                    4.0,
                    if close_pressed {
                        COLOR_SURFACE_ACTIVE
                    } else {
                        COLOR_SURFACE_HOVER
                    },
                );
            }
            let close_color = if close_hover || close_pressed {
                COLOR_INK
            } else if label.active {
                COLOR_INK_MUTED
            } else {
                COLOR_INK_SUBTLE
            };
            push_text_center(
                commands,
                *close,
                "×",
                TextStyle::sans(TYPE_COPY, WEIGHT_MEDIUM, close_color),
            );
        }
    }

    let new_tab_hover = input.hovered == Some(ChromeHit::NewTab);
    let new_tab_pressed = input.pressed == Some(ChromeHit::NewTab);
    if new_tab_hover || new_tab_pressed {
        fill_rounded(
            commands,
            layout.new_tab,
            RADIUS_SM,
            if new_tab_pressed {
                COLOR_SURFACE_ACTIVE
            } else {
                COLOR_SURFACE_HOVER
            },
        );
    }
    push_text_center(
        commands,
        layout.new_tab,
        "+",
        TextStyle::sans(
            TYPE_WORDMARK,
            WEIGHT_MEDIUM,
            if new_tab_hover || new_tab_pressed {
                COLOR_INK
            } else {
                COLOR_INK_SUBTLE
            },
        ),
    );
}

fn draw_toolbar(commands: &mut Vec<DrawCommand>, layout: &ChromeLayout, input: &FrameInput<'_>) {
    draw_transport(
        commands,
        layout.back,
        ChromeHit::Back,
        input,
        input.can_back,
        "←",
        true,
    );
    draw_transport(
        commands,
        layout.forward,
        ChromeHit::Forward,
        input,
        input.can_forward,
        "→",
        false,
    );
    draw_reload_button(commands, layout.reload, input);
    draw_address_bar(commands, layout.address, input);
}

fn draw_transport(
    commands: &mut Vec<DrawCommand>,
    rect: Rect,
    hit: ChromeHit,
    input: &FrameInput<'_>,
    enabled: bool,
    glyph: &str,
    is_back: bool,
) {
    let hovered = enabled && input.hovered == Some(hit);
    let pressed = enabled && input.pressed == Some(hit);
    if hovered || pressed {
        fill_rounded(
            commands,
            rect,
            RADIUS_SM,
            if pressed {
                COLOR_SURFACE_ACTIVE
            } else {
                COLOR_SURFACE_HOVER
            },
        );
    }
    let color = if !enabled {
        COLOR_INK_DISABLED
    } else if hovered || pressed {
        COLOR_INK
    } else {
        COLOR_INK_MUTED
    };
    let _ = is_back;
    push_text_center(
        commands,
        rect,
        glyph,
        TextStyle::sans(TYPE_COPY, WEIGHT_MEDIUM, color),
    );
}

fn draw_reload_button(commands: &mut Vec<DrawCommand>, rect: Rect, input: &FrameInput<'_>) {
    let hit = ChromeHit::Reload;
    let hovered = input.hovered == Some(hit);
    let pressed = input.pressed == Some(hit);
    if hovered || pressed {
        fill_rounded(
            commands,
            rect,
            RADIUS_SM,
            if pressed {
                COLOR_SURFACE_ACTIVE
            } else {
                COLOR_SURFACE_HOVER
            },
        );
    }
    let color = if hovered || pressed {
        COLOR_INK
    } else {
        COLOR_INK_MUTED
    };
    draw_reload_icon(
        commands,
        rect.x + rect.width * 0.5,
        rect.y + rect.height * 0.5,
        color,
    );
}

fn draw_reload_icon(commands: &mut Vec<DrawCommand>, cx: f32, cy: f32, color: Color) {
    let radius = 5.2f32;
    let start = -55.0f32;
    let sweep = 270.0f32;
    let steps = 18;
    for index in 0..=steps {
        let angle = (start + sweep * index as f32 / steps as f32).to_radians();
        let x = cx + angle.cos() * radius - 0.9;
        let y = cy + angle.sin() * radius - 0.9;
        commands.push(DrawCommand::FillRect {
            rect: Rect::new(x, y, 1.8, 1.8),
            color,
        });
    }
    let ax = cx + start.to_radians().cos() * radius;
    let ay = cy + start.to_radians().sin() * radius;
    commands.push(DrawCommand::FillRect {
        rect: Rect::new(ax - 4.0, ay - 0.9, 4.4, 1.8),
        color,
    });
    commands.push(DrawCommand::FillRect {
        rect: Rect::new(ax - 1.0, ay - 3.0, 1.8, 4.2),
        color,
    });
}

fn draw_address_bar(commands: &mut Vec<DrawCommand>, address: Rect, input: &FrameInput<'_>) {
    let hovered = input.hovered == Some(ChromeHit::AddressBar);
    let focused = input.address_editing;
    if focused {
        let halo = Rect::new(
            address.x - 2.0,
            address.y - 2.0,
            address.width + 4.0,
            address.height + 4.0,
        );
        fill_rounded(commands, halo, RADIUS_LG + 2.0, COLOR_ACCENT_SOFT);
        fill_rounded(commands, address, RADIUS_LG, COLOR_FOCUS_RING);
        let inner = inset_rect(address, 2.0);
        fill_rounded(commands, inner, (RADIUS_LG - 2.0).max(0.0), COLOR_FIELD);
    } else {
        let border = if hovered {
            COLOR_INK_SUBTLE
        } else {
            COLOR_CONTROL_BORDER
        };
        fill_rounded(commands, address, RADIUS_LG, border);
        let inner = inset_rect(address, 1.0);
        let fill = if hovered {
            COLOR_BG_ELEVATED
        } else {
            COLOR_FIELD
        };
        fill_rounded(commands, inner, (RADIUS_LG - 1.0).max(0.0), fill);
    }

    let inner = inset_rect(address, if focused { 2.0 } else { 1.0 });
    let connection = ConnectionState::from_input(input.address, input.error);
    let mut text_x = inner.x + SPACE_3;
    if let Some(label) = connection.label() {
        let icon_rect = Rect::new(text_x, inner.y + (inner.height - 12.0) * 0.5, 12.0, 12.0);
        match connection {
            ConnectionState::Secure => draw_lock_icon(commands, icon_rect, connection.color()),
            _ => draw_warning_icon(commands, icon_rect, connection.color()),
        }
        text_x = icon_rect.right() + SPACE_1;
        let label_width = measure_text_styled(label, TYPE_LABEL, FONT_MONO, WEIGHT_MEDIUM)
            .min((inner.right() - text_x - SPACE_2).max(0.0));
        push_text_left(
            commands,
            Rect::new(text_x, inner.y, label_width, inner.height),
            label,
            TextStyle::mono(TYPE_LABEL, WEIGHT_MEDIUM, connection.color()),
        );
        text_x += label_width + SPACE_3;
    }
    let text_right = inner.right() - SPACE_3;
    let text_width = (text_right - text_x).max(0.0);
    let text_rect = Rect::new(text_x, inner.y, text_width, inner.height);
    let placeholder = input.address.is_empty();
    let (shown, shown_color) = if placeholder {
        ("Type an address", COLOR_INK_SUBTLE)
    } else {
        (input.address, COLOR_INK)
    };
    push_text_left(
        commands,
        text_rect,
        shown,
        TextStyle::mono(TYPE_BODY, WEIGHT_MEDIUM, shown_color),
    );
    if focused {
        let fitted = fit_text_styled(shown, text_width, TYPE_BODY, FONT_MONO, WEIGHT_MEDIUM);
        let width = measure_text_styled(&fitted, TYPE_BODY, FONT_MONO, WEIGHT_MEDIUM);
        let caret_x = (text_x + width + 1.0).min(text_right.max(inner.x + SPACE_2));
        commands.push(DrawCommand::FillRect {
            rect: Rect::new(
                caret_x,
                inner.y + SPACE_2,
                2.0,
                (inner.height - SPACE_4).max(0.0),
            ),
            color: COLOR_ACCENT,
        });
    }
}

fn draw_lock_icon(commands: &mut Vec<DrawCommand>, rect: Rect, color: Color) {
    let cx = rect.x + rect.width * 0.5;
    // Shackle: top bar and two legs.
    commands.push(DrawCommand::FillRect {
        rect: Rect::new(cx - 3.0, rect.y + 1.0, 6.0, 1.6),
        color,
    });
    commands.push(DrawCommand::FillRect {
        rect: Rect::new(cx - 3.6, rect.y + 1.8, 1.6, 4.2),
        color,
    });
    commands.push(DrawCommand::FillRect {
        rect: Rect::new(cx + 2.0, rect.y + 1.8, 1.6, 4.2),
        color,
    });
    // Lock body.
    fill_rounded(
        commands,
        Rect::new(
            rect.x + 1.0,
            rect.y + 5.4,
            rect.width - 2.0,
            rect.height - 5.4,
        ),
        2.0,
        color,
    );
}

fn draw_warning_icon(commands: &mut Vec<DrawCommand>, rect: Rect, color: Color) {
    fill_rounded(commands, rect, 3.0, color);
    push_text_center(
        commands,
        rect,
        "!",
        TextStyle::mono(TYPE_LABEL, WEIGHT_BOLD, COLOR_ACCENT_CONTRAST),
    );
}

pub(crate) fn draw_status(
    commands: &mut Vec<DrawCommand>,
    layout: &ChromeLayout,
    input: &FrameInput<'_>,
) {
    let status = layout.status;
    commands.push(DrawCommand::FillRect {
        rect: status,
        color: COLOR_BG,
    });
    commands.push(DrawCommand::FillRect {
        rect: Rect::new(status.x, status.y, status.width, 1.0),
        color: COLOR_LINE,
    });
    let dot_color = if input.status_error {
        COLOR_DANGER
    } else if input.loading {
        COLOR_ACCENT
    } else if input.error.is_some() {
        COLOR_DANGER
    } else if input.status == "Ready" {
        COLOR_SUCCESS
    } else {
        COLOR_INK_SUBTLE
    };
    let dot = Rect::new(
        status.x + SPACE_4,
        status.y + (STATUS_HEIGHT - 6.0) * 0.5,
        6.0,
        6.0,
    );
    fill_rounded(commands, dot, 3.0, dot_color);
    let text_rect = Rect::new(
        dot.right() + SPACE_2,
        status.y,
        (status.width - dot.right() - SPACE_2 - SPACE_4).max(0.0),
        STATUS_HEIGHT,
    );
    let text_color = if input.status_error {
        COLOR_DANGER
    } else {
        COLOR_INK_SUBTLE
    };
    push_text_left(
        commands,
        text_rect,
        input.status,
        TextStyle::mono(TYPE_STATUS, WEIGHT_MEDIUM, text_color),
    );
}
