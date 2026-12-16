//! Chrome design tokens.
//!
//! Every colour, spacing step, radius, and type size used by the browser
//! chrome comes from this module. The palette follows the VANTA public site:
//! one dark neutral ramp, one orange accent, and status colours reserved for
//! connection and error feedback. Contrast assertions live in the unit tests.

use vanta_style::Color;

/// Window and content background (`#08090b`).
pub const COLOR_BG: Color = Color::rgba(8, 9, 11, 1.0);
/// Slightly raised chrome band (`#0e1013`).
pub const COLOR_BG_ELEVATED: Color = Color::rgba(14, 16, 19, 1.0);
/// Active tab and card surface (`#13161a`).
pub const COLOR_SURFACE: Color = Color::rgba(19, 22, 26, 1.0);
/// Hover surface (`#1a1e24`).
pub const COLOR_SURFACE_HOVER: Color = Color::rgba(26, 30, 36, 1.0);
/// Pressed/selected surface (`#222831`).
pub const COLOR_SURFACE_ACTIVE: Color = Color::rgba(34, 40, 49, 1.0);
/// Address field background (`#0a0c0e`).
pub const COLOR_FIELD: Color = Color::rgba(10, 12, 14, 1.0);
/// Subtle separator (`#1e2126`).
pub const COLOR_LINE: Color = Color::rgba(30, 33, 38, 1.0);
/// Stronger separator (`#2a2e35`).
pub const COLOR_LINE_STRONG: Color = Color::rgba(42, 46, 53, 1.0);
/// Control border with at least 3:1 contrast against the dark chrome (`#5a606c`).
pub const COLOR_CONTROL_BORDER: Color = Color::rgba(90, 96, 108, 1.0);
/// Primary text (`#f4f2ec`), 17.8:1 on `COLOR_BG`.
pub const COLOR_INK: Color = Color::rgba(244, 242, 236, 1.0);
/// Secondary body text (`#b9b7af`), 9.9:1 on `COLOR_BG`.
pub const COLOR_INK_MUTED: Color = Color::rgba(185, 183, 175, 1.0);
/// Labels and hints (`#8f8e86`), 6.1:1 on `COLOR_BG`.
pub const COLOR_INK_SUBTLE: Color = Color::rgba(143, 142, 134, 1.0);
/// Disabled control text (`#5f5e58`); disabled controls are exempt from 4.5:1.
pub const COLOR_INK_DISABLED: Color = Color::rgba(95, 94, 88, 1.0);
/// Single accent orange (`#ff5a1f`).
pub const COLOR_ACCENT: Color = Color::rgba(255, 90, 31, 1.0);
/// Accent hover (`#ff7442`).
pub const COLOR_ACCENT_HOVER: Color = Color::rgba(255, 116, 66, 1.0);
/// Accent pressed (`#e84b12`).
pub const COLOR_ACCENT_PRESSED: Color = Color::rgba(232, 75, 18, 1.0);
/// Translucent accent wash for rings and highlights.
pub const COLOR_ACCENT_SOFT: Color = Color::rgba(255, 90, 31, 0.22);
/// Text on accent fills (`#170800`), 6.3:1 on `COLOR_ACCENT`.
pub const COLOR_ACCENT_CONTRAST: Color = Color::rgba(23, 8, 0, 1.0);
/// Focus ring colour (same single accent).
pub const COLOR_FOCUS_RING: Color = COLOR_ACCENT;
/// Secure connection status (`#7ee08a`).
pub const COLOR_SUCCESS: Color = Color::rgba(126, 224, 138, 1.0);
/// Warning and not-secure status (`#f2b84b`).
pub const COLOR_WARNING: Color = Color::rgba(242, 184, 75, 1.0);
/// Error status (`#ff8a7a`).
pub const COLOR_DANGER: Color = Color::rgba(255, 138, 122, 1.0);
/// Informational status (`#7ddcff`).
pub const COLOR_INFO: Color = Color::rgba(125, 220, 255, 1.0);
/// Page viewport fallback background.
pub const COLOR_PAGE_BG: Color = Color::rgba(255, 255, 255, 1.0);

/// Page and UI sans family embedded in the binary.
pub const FONT_SANS: &str = "Space Grotesk";
/// Label and URL monospace family embedded in the binary.
pub const FONT_MONO: &str = "JetBrains Mono";
/// Font weight used for UI labels and controls.
pub const WEIGHT_MEDIUM: f32 = 500.0;
/// Font weight used for wordmark and headings.
pub const WEIGHT_BOLD: f32 = 700.0;
/// Font weight used for error/new-tab body copy.
pub const WEIGHT_REGULAR: f32 = 400.0;

/// Small uppercase labels.
pub const TYPE_LABEL: f32 = 10.0;
/// Bottom status strip text.
pub const TYPE_STATUS: f32 = 11.0;
/// Tab titles.
pub const TYPE_TAB: f32 = 12.0;
/// Address bar and compact controls.
pub const TYPE_BODY: f32 = 13.0;
/// Error and new-tab body copy.
pub const TYPE_COPY: f32 = 14.0;
/// Wordmark.
pub const TYPE_WORDMARK: f32 = 18.0;
/// New-tab heading.
pub const TYPE_TITLE: f32 = 24.0;
/// Error page heading.
pub const TYPE_HEADING: f32 = 28.0;

/// 4px inline gap.
pub const SPACE_1: f32 = 4.0;
/// 8px layout step.
pub const SPACE_2: f32 = 8.0;
/// 12px layout step.
pub const SPACE_3: f32 = 12.0;
/// 16px layout step.
pub const SPACE_4: f32 = 16.0;
/// 24px layout step.
pub const SPACE_5: f32 = 24.0;
/// 32px layout step.
pub const SPACE_6: f32 = 32.0;
/// 40px layout step.
pub const SPACE_7: f32 = 40.0;
/// 48px layout step.
pub const SPACE_8: f32 = 48.0;
/// 64px layout step.
pub const SPACE_10: f32 = 64.0;

/// Small control radius.
pub const RADIUS_SM: f32 = 6.0;
/// Button and tab radius.
pub const RADIUS_MD: f32 = 8.0;
/// Address bar and card radius.
pub const RADIUS_LG: f32 = 12.0;

/// Quiet motion duration for hover/focus transitions.
pub const MOTION_FAST_MS: u16 = 120;
/// Quiet motion duration for tab and panel transitions.
pub const MOTION_BASE_MS: u16 = 160;
/// Single easing curve used by chrome motion.
pub const MOTION_EASING: &str = "cubic-bezier(0.2, 0.7, 0.2, 1)";

/// WCAG relative-luminance contrast ratio between two opaque colours.
#[must_use]
pub fn contrast_ratio(foreground: Color, background: Color) -> f32 {
    fn channel(value: f32) -> f32 {
        if value <= 0.039_28 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    }
    fn luminance(color: Color) -> f32 {
        let red = f32::from(color.red) / 255.0;
        let green = f32::from(color.green) / 255.0;
        let blue = f32::from(color.blue) / 255.0;
        0.2126 * channel(red) + 0.7152 * channel(green) + 0.0722 * channel(blue)
    }
    let a = luminance(foreground);
    let b = luminance(background);
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_meet_contrast_targets_for_body_text_and_controls() {
        for (name, fg, bg, target) in [
            ("ink on bg", COLOR_INK, COLOR_BG, 4.5),
            ("ink on surface", COLOR_INK, COLOR_SURFACE, 4.5),
            ("muted on bg", COLOR_INK_MUTED, COLOR_BG, 4.5),
            ("subtle on bg", COLOR_INK_SUBTLE, COLOR_BG, 4.5),
            ("subtle on surface", COLOR_INK_SUBTLE, COLOR_SURFACE, 4.5),
            ("accent on bg", COLOR_ACCENT, COLOR_BG, 3.0),
            ("accent on field", COLOR_ACCENT, COLOR_FIELD, 3.0),
            ("control border on bg", COLOR_CONTROL_BORDER, COLOR_BG, 3.0),
            (
                "control border on field",
                COLOR_CONTROL_BORDER,
                COLOR_FIELD,
                3.0,
            ),
            (
                "accent contrast text on accent",
                COLOR_ACCENT_CONTRAST,
                COLOR_ACCENT,
                4.5,
            ),
            ("success on bg", COLOR_SUCCESS, COLOR_BG, 4.5),
            ("warning on bg", COLOR_WARNING, COLOR_BG, 4.5),
            ("danger on bg", COLOR_DANGER, COLOR_BG, 4.5),
        ] {
            let ratio = contrast_ratio(fg, bg);
            assert!(
                ratio >= target,
                "{name}: contrast {ratio:.2} is below {target:.1}"
            );
        }
    }
}
