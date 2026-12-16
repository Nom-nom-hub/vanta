//! Frame composition: trusted first-party chrome plus the page display list.

use vanta_layout::Rect;
use vanta_renderer::{DisplayList, DrawCommand};
use vanta_style::Color;

use crate::chrome::{
    ChromeLayout, NEW_TAB_WIDTH, STATUS_HEIGHT, TAB_STRIP_HEIGHT, TOOLBAR_HEIGHT, TOP_CHROME_HEIGHT,
};
use crate::error::LoadError;

const COLOR_WINDOW: Color = Color::rgba(32, 35, 40, 1.0);
const COLOR_TAB_STRIP: Color = Color::rgba(28, 31, 36, 1.0);
const COLOR_TAB_ACTIVE: Color = Color::rgba(62, 67, 77, 1.0);
const COLOR_TAB_INACTIVE: Color = Color::rgba(42, 46, 54, 1.0);
const COLOR_TOOLBAR: Color = Color::rgba(50, 54, 62, 1.0);
const COLOR_BUTTON: Color = Color::rgba(72, 78, 90, 1.0);
const COLOR_ADDRESS_BG: Color = Color::rgba(248, 249, 251, 1.0);
const COLOR_ADDRESS_EDIT_BG: Color = Color::rgba(255, 255, 255, 1.0);
const COLOR_ADDRESS_BORDER: Color = Color::rgba(120, 126, 138, 1.0);
const COLOR_ADDRESS_EDIT_BORDER: Color = Color::rgba(92, 157, 255, 1.0);
const COLOR_TEXT: Color = Color::rgba(235, 238, 244, 1.0);
const COLOR_TEXT_MUTED: Color = Color::rgba(170, 177, 190, 1.0);
const COLOR_TEXT_DARK: Color = Color::rgba(22, 26, 32, 1.0);
const COLOR_ACCENT: Color = Color::rgba(92, 157, 255, 1.0);
const COLOR_STATUS_BG: Color = Color::rgba(24, 27, 31, 1.0);
const COLOR_STATUS_TEXT: Color = Color::rgba(190, 196, 208, 1.0);
const COLOR_STATUS_ERROR: Color = Color::rgba(255, 176, 176, 1.0);
const COLOR_PAGE_BG: Color = Color::rgba(255, 255, 255, 1.0);
const COLOR_ERROR_HEADING: Color = Color::rgba(150, 32, 32, 1.0);
const COLOR_ERROR_TEXT: Color = Color::rgba(40, 44, 52, 1.0);
const COLOR_ERROR_MUTED: Color = Color::rgba(96, 102, 112, 1.0);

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
}

/// Composes a complete window display list.
#[must_use]
pub fn compose_frame(input: &FrameInput<'_>) -> DisplayList {
    let layout = input.layout;
    let mut commands = Vec::new();
    commands.push(DrawCommand::FillRect {
        rect: Rect::new(0.0, 0.0, layout.width, layout.height),
        color: COLOR_WINDOW,
    });

    draw_tab_strip(&mut commands, layout, input.tabs);
    draw_toolbar(
        &mut commands,
        layout,
        input.address,
        input.address_editing,
        input.loading,
    );
    draw_status(&mut commands, layout, input.status, input.status_error);

    let content = layout.content;
    commands.push(DrawCommand::PushClip { rect: content });
    commands.push(DrawCommand::FillRect {
        rect: content,
        color: COLOR_PAGE_BG,
    });
    if let Some(error) = input.error {
        draw_error_page(&mut commands, content, error);
    } else if let Some((page, scroll_y)) = input.page {
        draw_page(&mut commands, content, page, scroll_y);
    } else {
        draw_new_tab(&mut commands, content);
    }
    commands.push(DrawCommand::PopClip);

    DisplayList {
        viewport: vanta_layout::Size::new(layout.width, layout.height),
        background: COLOR_WINDOW,
        commands,
        diagnostics: Vec::new(),
    }
}

fn draw_tab_strip(commands: &mut Vec<DrawCommand>, layout: &ChromeLayout, tabs: &[TabLabel<'_>]) {
    commands.push(DrawCommand::FillRect {
        rect: Rect::new(0.0, 0.0, layout.width, TAB_STRIP_HEIGHT),
        color: COLOR_TAB_STRIP,
    });
    for (index, tab_rect) in layout.tabs.iter().enumerate() {
        let Some(label) = tabs.get(index) else {
            continue;
        };
        commands.push(DrawCommand::FillRect {
            rect: *tab_rect,
            color: if label.active {
                COLOR_TAB_ACTIVE
            } else {
                COLOR_TAB_INACTIVE
            },
        });
        if label.active {
            commands.push(DrawCommand::FillRect {
                rect: Rect::new(tab_rect.x, tab_rect.y, tab_rect.width, 2.0),
                color: COLOR_ACCENT,
            });
        }
        let title_color = if label.active {
            COLOR_TEXT
        } else {
            COLOR_TEXT_MUTED
        };
        let title_rect = Rect::new(
            tab_rect.x + 8.0,
            tab_rect.y,
            (tab_rect.width - 30.0).max(0.0),
            tab_rect.height,
        );
        push_text_in_rect(commands, title_rect, label.title, 12.0, title_color);
        if let Some(close) = layout.tab_closes.get(index) {
            push_text_in_rect(commands, *close, "x", 12.0, COLOR_TEXT_MUTED);
        }
    }
    commands.push(DrawCommand::FillRect {
        rect: layout.new_tab,
        color: COLOR_BUTTON,
    });
    push_text_in_rect(commands, layout.new_tab, "+", 15.0, COLOR_TEXT);
    let _ = NEW_TAB_WIDTH;
}

fn draw_toolbar(
    commands: &mut Vec<DrawCommand>,
    layout: &ChromeLayout,
    address_text: &str,
    address_editing: bool,
    loading: bool,
) {
    commands.push(DrawCommand::FillRect {
        rect: Rect::new(0.0, TAB_STRIP_HEIGHT, layout.width, TOOLBAR_HEIGHT),
        color: COLOR_TOOLBAR,
    });
    for (rect, glyph) in [
        (layout.back, "<"),
        (layout.forward, ">"),
        (layout.reload, "R"),
    ] {
        commands.push(DrawCommand::FillRect {
            rect,
            color: COLOR_BUTTON,
        });
        push_text_in_rect(commands, rect, glyph, 14.0, COLOR_TEXT);
    }
    let address = layout.address;
    let bg = if address_editing {
        COLOR_ADDRESS_EDIT_BG
    } else {
        COLOR_ADDRESS_BG
    };
    let border = if address_editing {
        COLOR_ADDRESS_EDIT_BORDER
    } else {
        COLOR_ADDRESS_BORDER
    };
    commands.push(DrawCommand::FillRect {
        rect: address,
        color: border,
    });
    let inner = Rect::new(
        address.x + 1.0,
        address.y + 1.0,
        (address.width - 2.0).max(0.0),
        (address.height - 2.0).max(0.0),
    );
    if inner.width > 0.0 && inner.height > 0.0 {
        commands.push(DrawCommand::FillRect {
            rect: inner,
            color: bg,
        });
    }
    let text_rect = Rect::new(
        inner.x + 7.0,
        inner.y,
        (inner.width - 14.0).max(0.0),
        inner.height,
    );
    push_text_in_rect(commands, text_rect, address_text, 13.0, COLOR_TEXT_DARK);
    if loading {
        commands.push(DrawCommand::FillRect {
            rect: Rect::new(0.0, TOP_CHROME_HEIGHT - 3.0, layout.width, 3.0),
            color: COLOR_ACCENT,
        });
    }
}

fn draw_status(
    commands: &mut Vec<DrawCommand>,
    layout: &ChromeLayout,
    status: &str,
    is_error: bool,
) {
    commands.push(DrawCommand::FillRect {
        rect: layout.status,
        color: COLOR_STATUS_BG,
    });
    let rect = Rect::new(
        layout.status.x + 6.0,
        layout.status.y,
        (layout.status.width - 12.0).max(0.0),
        STATUS_HEIGHT,
    );
    push_text_in_rect(
        commands,
        rect,
        status,
        11.0,
        if is_error {
            COLOR_STATUS_ERROR
        } else {
            COLOR_STATUS_TEXT
        },
    );
}

fn draw_new_tab(commands: &mut Vec<DrawCommand>, content: Rect) {
    let heading = Rect::new(
        content.x + 36.0,
        content.y + 36.0,
        (content.width - 72.0).max(0.0),
        26.0,
    );
    push_text_in_rect(commands, heading, "New Tab", 22.0, COLOR_TEXT_DARK);
    let hint = Rect::new(
        content.x + 36.0,
        content.y + 72.0,
        (content.width - 72.0).max(0.0),
        20.0,
    );
    push_text_in_rect(
        commands,
        hint,
        "Type an address in the bar above and press Enter.",
        13.0,
        COLOR_ERROR_MUTED,
    );
}

fn draw_error_page(commands: &mut Vec<DrawCommand>, content: Rect, error: &LoadError) {
    commands.push(DrawCommand::FillRect {
        rect: Rect::new(content.x + 28.0, content.y + 34.0, 4.0, 28.0),
        color: COLOR_ERROR_HEADING,
    });
    let heading_rect = Rect::new(
        content.x + 42.0,
        content.y + 32.0,
        (content.width - 80.0).max(0.0),
        32.0,
    );
    push_text_in_rect(
        commands,
        heading_rect,
        error.heading(),
        22.0,
        COLOR_ERROR_HEADING,
    );

    let mut y = content.y + 82.0;
    let max_width = (content.width - 84.0).max(40.0);
    let x = content.x + 42.0;
    if let Some(url) = error.url() {
        for line in wrap_text(url, max_width, 12.0) {
            let rect = Rect::new(x, y, max_width, 18.0);
            push_text_in_rect(commands, rect, &line, 12.0, COLOR_ERROR_MUTED);
            y += 17.0;
        }
        y += 12.0;
    }
    for line in wrap_text(&error.to_string(), max_width, 13.0) {
        let rect = Rect::new(x, y, max_width, 19.0);
        push_text_in_rect(commands, rect, &line, 13.0, COLOR_ERROR_TEXT);
        y += 19.0;
        if y > content.bottom() - 20.0 {
            break;
        }
    }
    let hint_rect = Rect::new(x, (content.bottom() - 34.0).max(content.y), max_width, 18.0);
    push_text_in_rect(
        commands,
        hint_rect,
        "Use Back or the address bar above to try another address.",
        12.0,
        COLOR_ERROR_MUTED,
    );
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

fn push_text_in_rect(
    commands: &mut Vec<DrawCommand>,
    rect: Rect,
    text: &str,
    font_size: f32,
    color: Color,
) {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    let fitted = fit_text(text, rect.width, font_size);
    if fitted.is_empty() {
        return;
    }
    let baseline = rect.y + rect.height * 0.5 + font_size * 0.32;
    commands.push(DrawCommand::TextRun {
        rect,
        baseline,
        text: fitted,
        font_size,
        color,
        font_family: Vec::new(),
        font_weight: 400.0,
        font_italic: false,
    });
}

/// Fits text to a width using the built-in font advance table.
#[must_use]
pub fn fit_text(text: &str, max_width: f32, font_size: f32) -> String {
    if max_width <= 0.0 || font_size <= 0.0 {
        return String::new();
    }
    let text: String = text
        .chars()
        .filter(|ch| *ch != '\n' && *ch != '\r')
        .collect();
    if measure_text(&text, font_size) <= max_width {
        return text;
    }
    let ellipsis = "..";
    let budget = (max_width - measure_text(ellipsis, font_size)).max(0.0);
    let mut out = String::new();
    let mut used = 0.0;
    for ch in text.chars() {
        let advance = vanta_renderer::BuiltInFont::char_advance(ch, font_size);
        if used + advance > budget {
            break;
        }
        out.push(ch);
        used += advance;
    }
    out.push_str(ellipsis);
    out
}

/// Measures text width in CSS pixels with the built-in font table.
#[must_use]
pub fn measure_text(text: &str, font_size: f32) -> f32 {
    text.chars()
        .map(|ch| vanta_renderer::BuiltInFont::char_advance(ch, font_size))
        .sum()
}

fn wrap_text(text: &str, max_width: f32, font_size: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut current = String::new();
        let mut current_width = 0.0;
        for word in paragraph.split_whitespace() {
            let word_width = measure_text(word, font_size);
            let space_width = measure_text(" ", font_size);
            if !current.is_empty() && current_width + space_width + word_width > max_width {
                lines.push(std::mem::take(&mut current));
                current_width = 0.0;
            }
            if !current.is_empty() {
                current.push(' ');
                current_width += space_width;
            }
            if word_width > max_width {
                for ch in word.chars() {
                    let advance = vanta_renderer::BuiltInFont::char_advance(ch, font_size);
                    if !current.is_empty() && current_width + advance > max_width {
                        lines.push(std::mem::take(&mut current));
                        current_width = 0.0;
                    }
                    current.push(ch);
                    current_width += advance;
                }
            } else {
                current.push_str(word);
                current_width += word_width;
            }
        }
        if !current.is_empty() || paragraph.is_empty() {
            lines.push(current);
        }
    }
    lines
}
