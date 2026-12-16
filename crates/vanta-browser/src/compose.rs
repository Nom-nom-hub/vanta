//! Frame composition: trusted first-party chrome plus the page display list.
//!
//! Every colour, size, spacing step, and radius comes from `theme.rs`. Chrome
//! text is emitted as ordinary [`DrawCommand::TextRun`] runs using the bundled
//! Space Grotesk and JetBrains Mono faces; the bitmap font remains only as the
//! renderer's last-resort fallback.

use vanta_layout::Rect;
use vanta_renderer::{DisplayList, DrawCommand};

use crate::chrome::{ChromeHit, ChromeLayout, error_page_layout};
use crate::chrome_bars::{draw_status, draw_top_bar};
use crate::chrome_paint::{
    TextStyle, fill_rounded, fit_text_styled, push_line, push_text_center, push_text_left,
    wrap_text_styled,
};
use crate::error::LoadError;
use crate::theme::*;

/// Label data for one tab in the strip.
#[derive(Debug, Clone, Copy)]
pub struct TabLabel<'a> {
    /// Display title (already resolved from page title or URL).
    pub title: &'a str,
    /// True for the active tab.
    pub active: bool,
}

/// Inputs needed to compose one full-window frame.
pub struct FrameInput<'a> {
    /// Chrome geometry for the current window size and tab count.
    pub layout: &'a ChromeLayout,
    /// Tab labels in strip order.
    pub tabs: &'a [TabLabel<'a>],
    /// Address bar text (draft while editing, current address otherwise).
    pub address: &'a str,
    /// True while the address bar has keyboard focus.
    pub address_editing: bool,
    /// True while the active tab is loading.
    pub loading: bool,
    /// Active page display list and vertical scroll offset.
    pub page: Option<(&'a DisplayList, f32)>,
    /// Trusted error page for the active tab.
    pub error: Option<&'a LoadError>,
    /// Status strip text.
    pub status: &'a str,
    /// True when the status text describes a storage problem.
    pub status_error: bool,
    /// Control under the pointer, when it is a chrome control.
    pub hovered: Option<ChromeHit>,
    /// Chrome control currently pressed by the pointer.
    pub pressed: Option<ChromeHit>,
    /// True when the active tab can go back.
    pub can_back: bool,
    /// True when the active tab can go forward.
    pub can_forward: bool,
}

/// Composes a complete window display list.
#[must_use]
pub fn compose_frame(input: &FrameInput<'_>) -> DisplayList {
    let layout = input.layout;
    let mut commands = Vec::new();
    commands.push(DrawCommand::FillRect {
        rect: Rect::new(0.0, 0.0, layout.width, layout.height),
        color: COLOR_BG,
    });

    draw_top_bar(&mut commands, layout, input);
    draw_status(&mut commands, layout, input);

    let content = layout.content;
    commands.push(DrawCommand::PushClip { rect: content });
    commands.push(DrawCommand::FillRect {
        rect: content,
        color: COLOR_PAGE_BG,
    });
    if let Some(error) = input.error {
        draw_error_page(&mut commands, content, error, input);
    } else if let Some((page, scroll_y)) = input.page {
        draw_page(&mut commands, content, page, scroll_y);
    } else {
        draw_new_tab(&mut commands, content);
    }
    commands.push(DrawCommand::PopClip);

    DisplayList {
        viewport: vanta_layout::Size::new(layout.width, layout.height),
        background: COLOR_BG,
        commands,
        diagnostics: Vec::new(),
    }
}

fn draw_new_tab(commands: &mut Vec<DrawCommand>, content: Rect) {
    commands.push(DrawCommand::FillRect {
        rect: content,
        color: COLOR_BG,
    });
    let container = centered_container(content);
    let top = content.y + ((content.height - 260.0) * 0.3).clamp(SPACE_6, 120.0);
    let label = Rect::new(container.x, top, container.width, SPACE_4);
    let heading = Rect::new(container.x, top + SPACE_5, container.width, SPACE_7);
    let hint = Rect::new(container.x, top + SPACE_7 + SPACE_5, container.width, 44.0);
    push_text_left(
        commands,
        label,
        "NEW TAB",
        TextStyle::mono(TYPE_LABEL, WEIGHT_MEDIUM, COLOR_ACCENT),
    );
    push_text_left(
        commands,
        heading,
        "New Tab",
        TextStyle::sans(TYPE_TITLE, WEIGHT_BOLD, COLOR_INK),
    );
    for (index, line) in wrap_text_styled(
        "Type an address in the bar above and press Enter.",
        hint.width,
        TYPE_COPY,
        FONT_SANS,
        WEIGHT_REGULAR,
    )
    .into_iter()
    .take(2)
    .enumerate()
    {
        push_line(
            commands,
            hint.x,
            hint.y + index as f32 * 21.0,
            hint.width,
            21.0,
            &line,
            TextStyle::sans(TYPE_COPY, WEIGHT_REGULAR, COLOR_INK_MUTED),
        );
    }
}

fn draw_error_page(
    commands: &mut Vec<DrawCommand>,
    content: Rect,
    error: &LoadError,
    input: &FrameInput<'_>,
) {
    commands.push(DrawCommand::FillRect {
        rect: content,
        color: COLOR_BG,
    });
    let page = error_page_layout(content);
    push_text_left(
        commands,
        page.label,
        error.category(),
        TextStyle::mono(TYPE_LABEL, WEIGHT_MEDIUM, COLOR_ACCENT),
    );
    draw_wrapped(
        commands,
        page.heading,
        error.heading(),
        2,
        34.0,
        TextStyle::sans(TYPE_HEADING, WEIGHT_BOLD, COLOR_INK),
    );
    if let Some(url) = error.url() {
        let lines = wrap_text_styled(url, page.url.width, TYPE_LABEL, FONT_MONO, WEIGHT_REGULAR);
        for (index, line) in lines.into_iter().take(2).enumerate() {
            push_line(
                commands,
                page.url.x,
                page.url.y + index as f32 * 15.0,
                page.url.width,
                15.0,
                &line,
                TextStyle::mono(TYPE_LABEL, WEIGHT_REGULAR, COLOR_INK_SUBTLE),
            );
        }
    }
    push_text_left(
        commands,
        page.happened_label,
        "WHAT HAPPENED",
        TextStyle::mono(TYPE_LABEL, WEIGHT_REGULAR, COLOR_INK_SUBTLE),
    );
    draw_wrapped(
        commands,
        page.detail,
        &error.to_string(),
        4,
        16.0,
        TextStyle::sans(TYPE_COPY, WEIGHT_REGULAR, COLOR_INK_MUTED),
    );
    push_text_left(
        commands,
        page.guidance_label,
        "WHAT TO DO",
        TextStyle::mono(TYPE_LABEL, WEIGHT_REGULAR, COLOR_INK_SUBTLE),
    );
    draw_wrapped(
        commands,
        page.guidance,
        error.guidance(),
        2,
        19.0,
        TextStyle::sans(TYPE_COPY, WEIGHT_REGULAR, COLOR_INK),
    );

    let retry_hover = input.hovered == Some(ChromeHit::Retry);
    let retry_pressed = input.pressed == Some(ChromeHit::Retry);
    let fill = if retry_pressed {
        COLOR_ACCENT_PRESSED
    } else if retry_hover {
        COLOR_ACCENT_HOVER
    } else {
        COLOR_ACCENT
    };
    if retry_hover && !retry_pressed {
        fill_rounded(
            commands,
            Rect::new(
                page.retry.x - 2.0,
                page.retry.y - 2.0,
                page.retry.width + 4.0,
                page.retry.height + 4.0,
            ),
            RADIUS_MD + 2.0,
            COLOR_ACCENT_SOFT,
        );
    }
    fill_rounded(commands, page.retry, RADIUS_MD, fill);
    push_text_center(
        commands,
        page.retry,
        "Retry",
        TextStyle::sans(TYPE_BODY, WEIGHT_BOLD, COLOR_ACCENT_CONTRAST),
    );
    push_text_left(
        commands,
        page.hint,
        "or press F5",
        TextStyle::mono(TYPE_LABEL, WEIGHT_REGULAR, COLOR_INK_SUBTLE),
    );
}

fn draw_wrapped(
    commands: &mut Vec<DrawCommand>,
    rect: Rect,
    text: &str,
    max_lines: usize,
    line_height: f32,
    style: TextStyle,
) {
    let lines = wrap_text_styled(text, rect.width, style.size, style.family, style.weight);
    let line_count = lines.len().min(max_lines);
    for (index, line) in lines.into_iter().take(max_lines).enumerate() {
        let text = if index + 1 == line_count && index + 1 == max_lines {
            fit_text_styled(&line, rect.width, style.size, style.family, style.weight)
        } else {
            line
        };
        push_line(
            commands,
            rect.x,
            rect.y + index as f32 * line_height,
            rect.width,
            line_height,
            &text,
            TextStyle {
                family: style.family,
                size: style.size,
                weight: style.weight,
                color: style.color,
            },
        );
    }
}

fn draw_page(commands: &mut Vec<DrawCommand>, content: Rect, page: &DisplayList, scroll_y: f32) {
    commands.push(DrawCommand::FillRect {
        rect: content,
        color: page.background,
    });
    let dx = content.x;
    let dy = content.y - scroll_y;
    for command in &page.commands {
        match command {
            DrawCommand::FillRect { rect, color } => commands.push(DrawCommand::FillRect {
                rect: translate(*rect, dx, dy),
                color: *color,
            }),
            DrawCommand::Border {
                rect,
                edges,
                colors,
            } => commands.push(DrawCommand::Border {
                rect: translate(*rect, dx, dy),
                edges: *edges,
                colors: *colors,
            }),
            DrawCommand::TextRun {
                rect,
                baseline,
                text,
                font_size,
                color,
                font_family,
                font_weight,
                font_italic,
            } => commands.push(DrawCommand::TextRun {
                rect: translate(*rect, dx, dy),
                baseline: baseline + dy,
                text: text.clone(),
                font_size: *font_size,
                color: *color,
                font_family: font_family.clone(),
                font_weight: *font_weight,
                font_italic: *font_italic,
            }),
            DrawCommand::Gradient { rect, kind, stops } => commands.push(DrawCommand::Gradient {
                rect: translate(*rect, dx, dy),
                kind: *kind,
                stops: stops.clone(),
            }),
            DrawCommand::Image { rect, image } => commands.push(DrawCommand::Image {
                rect: translate(*rect, dx, dy),
                image: *image,
            }),
            DrawCommand::PushClip { rect } => commands.push(DrawCommand::PushClip {
                rect: translate(*rect, dx, dy),
            }),
            DrawCommand::PopClip => commands.push(DrawCommand::PopClip),
        }
    }
}

fn translate(rect: Rect, dx: f32, dy: f32) -> Rect {
    Rect::new(rect.x + dx, rect.y + dy, rect.width, rect.height)
}

pub(crate) fn inset_rect(rect: Rect, inset: f32) -> Rect {
    Rect::new(
        rect.x + inset,
        rect.y + inset,
        (rect.width - inset * 2.0).max(0.0),
        (rect.height - inset * 2.0).max(0.0),
    )
}

fn centered_container(content: Rect) -> Rect {
    let pad = if content.width >= 720.0 {
        SPACE_8
    } else {
        SPACE_5
    };
    let width = (content.width - pad * 2.0).clamp(200.0, 560.0);
    let x = content.x + ((content.width - width) * 0.5).max(pad);
    Rect::new(x, content.y, width, content.height)
}
