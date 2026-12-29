use serde::{Deserialize, Serialize};

use crate::model::{NoteStyle, SCHEMA_VERSION, default_schema_version, default_true};

pub const MIN_NOTE_WIDTH: i32 = 200;
pub const MIN_NOTE_HEIGHT: i32 = 150;
pub const MAX_NOTE_WIDTH: i32 = 1200;
pub const MAX_NOTE_HEIGHT: i32 = 1000;
pub const DEFAULT_NOTE_WIDTH: i32 = 280;
pub const DEFAULT_NOTE_HEIGHT: i32 = 260;
pub const MIN_OPACITY: u8 = 60;

const fn default_width() -> i32 {
    DEFAULT_NOTE_WIDTH
}

const fn default_height() -> i32 {
    DEFAULT_NOTE_HEIGHT
}

/// Application-wide default preferences persisted to `settings.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default = "default_width")]
    pub default_width: i32,
    #[serde(default = "default_height")]
    pub default_height: i32,
    #[serde(default = "default_true")]
    pub default_always_on_top: bool,
    #[serde(default)]
    pub default_style: NoteStyle,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            default_width: DEFAULT_NOTE_WIDTH,
            default_height: DEFAULT_NOTE_HEIGHT,
            default_always_on_top: true,
            default_style: NoteStyle::default(),
        }
    }
}

impl AppSettings {
    /// Normalizes schema version, clamps dimensions and opacity, and restores blank style fields.
    pub fn validated(mut self) -> AppSettings {
        self.schema_version = SCHEMA_VERSION;
        self.default_width = self.default_width.clamp(MIN_NOTE_WIDTH, MAX_NOTE_WIDTH);
        self.default_height = self.default_height.clamp(MIN_NOTE_HEIGHT, MAX_NOTE_HEIGHT);
        self.default_style.opacity = self.default_style.opacity.clamp(MIN_OPACITY, u8::MAX);

        let defaults = NoteStyle::default();
        for (field, fallback) in [
            (&mut self.default_style.shape, defaults.shape),
            (&mut self.default_style.pin_style, defaults.pin_style),
            (&mut self.default_style.theme, defaults.theme),
        ] {
            if field.trim().is_empty() {
                *field = fallback;
            }
        }

        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_clamps_out_of_range_dimensions_and_defaults_missing_fields() {
        let json = r#"{ "schema_version": 1, "default_width": 50, "default_height": 9999 }"#;
        let parsed: AppSettings = serde_json::from_str(json).expect("parse AppSettings");
        let validated = parsed.validated();

        assert_eq!(validated.default_width, MIN_NOTE_WIDTH);
        assert_eq!(validated.default_height, MAX_NOTE_HEIGHT);
        assert!(validated.default_always_on_top);
        assert_eq!(validated.default_style.theme, "pastel_yellow");
        assert_eq!(validated.default_style.opacity, 255);
    }

    #[test]
    fn settings_clamps_low_opacity_and_blank_style_fields() {
        let json = r#"{
            "schema_version": 99,
            "default_style": {
                "shape": "",
                "pin_style": "   ",
                "theme": "",
                "opacity": 10
            }
        }"#;
        let parsed: AppSettings = serde_json::from_str(json).expect("parse AppSettings");
        let validated = parsed.validated();

        assert_eq!(validated.schema_version, SCHEMA_VERSION);
        assert_eq!(validated.default_style.opacity, MIN_OPACITY);
        assert_eq!(validated.default_style.shape, "classic_pin");
        assert_eq!(validated.default_style.pin_style, "push_pin");
        assert_eq!(validated.default_style.theme, "pastel_yellow");
    }
}
