//! Embedded OFL fonts bundled with VANTA.
//!
//! The font bytes are compiled into the binary with `include_bytes!`; they are
//! never read from disk at runtime. The matching licence texts live beside the
//! font files under `assets/fonts/` and are part of the repository.

use std::sync::{Arc, OnceLock};

use crate::{FontError, FontFace};

/// CSS family name of the bundled default sans-serif face.
pub const DEFAULT_SANS_FAMILY: &str = "Space Grotesk";
/// CSS family name of the bundled default monospace face.
pub const DEFAULT_MONO_FAMILY: &str = "JetBrains Mono";

/// All embedded faces, in registry order.
pub const BUNDLED_FONTS: [BundledFace; 5] = BundledFace::ALL;

/// One embedded font face.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BundledFace {
    /// Space Grotesk Regular (400).
    SpaceGroteskRegular,
    /// Space Grotesk Medium (500).
    SpaceGroteskMedium,
    /// Space Grotesk Bold (700).
    SpaceGroteskBold,
    /// JetBrains Mono Regular (400).
    JetBrainsMonoRegular,
    /// JetBrains Mono Medium (500).
    JetBrainsMonoMedium,
}

impl BundledFace {
    /// All embedded faces in registry order.
    pub const ALL: [Self; 5] = [
        Self::SpaceGroteskRegular,
        Self::SpaceGroteskMedium,
        Self::SpaceGroteskBold,
        Self::JetBrainsMonoRegular,
        Self::JetBrainsMonoMedium,
    ];

    /// CSS family name of this face.
    #[must_use]
    pub const fn family(self) -> &'static str {
        match self {
            Self::SpaceGroteskRegular | Self::SpaceGroteskMedium | Self::SpaceGroteskBold => {
                DEFAULT_SANS_FAMILY
            }
            Self::JetBrainsMonoRegular | Self::JetBrainsMonoMedium => DEFAULT_MONO_FAMILY,
        }
    }

    /// CSS font weight of this face.
    #[must_use]
    pub const fn weight(self) -> f32 {
        match self {
            Self::SpaceGroteskRegular | Self::JetBrainsMonoRegular => 400.0,
            Self::SpaceGroteskMedium | Self::JetBrainsMonoMedium => 500.0,
            Self::SpaceGroteskBold => 700.0,
        }
    }

    /// True for monospace faces.
    #[must_use]
    pub const fn is_monospace(self) -> bool {
        matches!(self, Self::JetBrainsMonoRegular | Self::JetBrainsMonoMedium)
    }

    /// Embedded font bytes.
    #[must_use]
    pub const fn bytes(self) -> &'static [u8] {
        match self {
            Self::SpaceGroteskRegular => {
                include_bytes!("../../../assets/fonts/space-grotesk/SpaceGrotesk-Regular.ttf")
            }
            Self::SpaceGroteskMedium => {
                include_bytes!("../../../assets/fonts/space-grotesk/SpaceGrotesk-Medium.ttf")
            }
            Self::SpaceGroteskBold => {
                include_bytes!("../../../assets/fonts/space-grotesk/SpaceGrotesk-Bold.ttf")
            }
            Self::JetBrainsMonoRegular => {
                include_bytes!("../../../assets/fonts/jetbrains-mono/JetBrainsMono-Regular.ttf")
            }
            Self::JetBrainsMonoMedium => {
                include_bytes!("../../../assets/fonts/jetbrains-mono/JetBrainsMono-Medium.ttf")
            }
        }
    }

    /// Returns the parsed face, cached for the life of the process.
    ///
    /// # Errors
    /// Returns a typed parsing error if the embedded bytes are invalid. The
    /// error is cached and cloned on later calls.
    pub fn load(self) -> Result<Arc<FontFace>, FontError> {
        let cell = match self {
            Self::SpaceGroteskRegular => &SANS_REGULAR,
            Self::SpaceGroteskMedium => &SANS_MEDIUM,
            Self::SpaceGroteskBold => &SANS_BOLD,
            Self::JetBrainsMonoRegular => &MONO_REGULAR,
            Self::JetBrainsMonoMedium => &MONO_MEDIUM,
        };
        cell.get_or_init(|| FontFace::parse_default(self.bytes()).map(Arc::new))
            .as_ref()
            .map(Arc::clone)
            .map_err(Clone::clone)
    }
}

static SANS_REGULAR: OnceLock<Result<Arc<FontFace>, FontError>> = OnceLock::new();
static SANS_MEDIUM: OnceLock<Result<Arc<FontFace>, FontError>> = OnceLock::new();
static SANS_BOLD: OnceLock<Result<Arc<FontFace>, FontError>> = OnceLock::new();
static MONO_REGULAR: OnceLock<Result<Arc<FontFace>, FontError>> = OnceLock::new();
static MONO_MEDIUM: OnceLock<Result<Arc<FontFace>, FontError>> = OnceLock::new();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_embed_parseable_ofl_fonts_with_latin_glyphs() {
        for face in BundledFace::ALL {
            assert!(!face.bytes().is_empty(), "{face:?} is empty");
            let parsed = face
                .load()
                .unwrap_or_else(|error| panic!("{face:?}: {error}"));
            assert!(parsed.units_per_em() >= 16, "{face:?} units_per_em");
            assert!(parsed.ascender() > 0.5, "{face:?} ascender");
            assert!(parsed.descender() < 0.0, "{face:?} descender");
            for ch in ['A', 'g', '0', ' ', '.', '/', ':'] {
                assert!(parsed.has_glyph(ch), "{face:?} missing glyph {ch:?}");
            }
            let glyph = parsed
                .glyph_index('A')
                .unwrap_or_else(|| panic!("{face:?} missing A"));
            let raster = parsed
                .rasterize_glyph(glyph, 16.0)
                .unwrap_or_else(|| panic!("{face:?} could not rasterize A"));
            assert!(raster.advance > 0.0, "{face:?} advance");
            assert!(
                raster.coverage.iter().any(|coverage| *coverage > 0),
                "{face:?} blank A"
            );
        }
    }

    #[test]
    fn should_keep_ofl_licence_files_with_bundled_fonts() {
        let space = include_str!("../../../assets/fonts/space-grotesk/OFL.txt");
        let mono = include_str!("../../../assets/fonts/jetbrains-mono/OFL.txt");
        assert!(space.contains("SIL Open Font License"));
        assert!(mono.contains("SIL Open Font License"));
        assert!(space.contains("Space Grotesk"));
        assert!(mono.contains("JetBrains Mono"));
    }
}
