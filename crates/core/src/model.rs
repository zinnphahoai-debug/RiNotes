use serde::{Deserialize, Serialize};

/// Current persistence schema version for notes and settings files.
pub const SCHEMA_VERSION: u32 = 1;

/// Unique identifier for a sticky note.
pub type NoteId = String;

/// Screen-space bounding rectangle of a sticky note window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

pub(crate) const fn default_schema_version() -> u32 {
    SCHEMA_VERSION
}

pub(crate) const fn default_true() -> bool {
    true
}

fn default_shape() -> String {
    "classic_pin".to_string()
}

fn default_pin_style() -> String {
    "push_pin".to_string()
}

fn default_theme() -> String {
    "pastel_yellow".to_string()
}

const fn default_opacity() -> u8 {
    255
}

/// Visual styling options for a sticky note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteStyle {
    #[serde(default = "default_shape")]
    pub shape: String,
    #[serde(default = "default_pin_style")]
    pub pin_style: String,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_opacity")]
    pub opacity: u8,
}

impl Default for NoteStyle {
    fn default() -> Self {
        Self {
            shape: default_shape(),
            pin_style: default_pin_style(),
            theme: default_theme(),
            opacity: default_opacity(),
        }
    }
}

/// Content mode of a sticky note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteKind {
    #[default]
    PlainText,
    Checklist,
}

/// Single task entry within a checklist-mode note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChecklistItem {
    pub text: String,
    #[serde(default)]
    pub done: bool,
}

/// Display visibility state of a sticky note window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Visibility {
    #[default]
    Expanded,
    RolledUp,
    Bubble,
    Hidden,
}

/// Persistent representation of a single sticky note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub id: NoteId,
    #[serde(default)]
    pub content: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub rect: NoteRect,
    #[serde(default)]
    pub visibility: Visibility,
    #[serde(default)]
    pub was_rolled_up: bool,
    #[serde(default)]
    pub was_bubble: bool,
    #[serde(default)]
    pub auto_bubbled: bool,
    #[serde(default = "default_true")]
    pub always_on_top: bool,
    #[serde(default)]
    pub style: NoteStyle,
    #[serde(default)]
    pub kind: NoteKind,
    #[serde(default)]
    pub checklist: Vec<ChecklistItem>,
}

/// Root JSON envelope persisted to `notes.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotesFile {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub notes: Vec<Note>,
}

impl Default for NotesFile {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            notes: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_file_roundtrip_and_forward_compatible_defaults() {
        let json = r#"{
            "notes": [
                {
                    "id": "note-1",
                    "content": "hello",
                    "created_at": 1700000000,
                    "updated_at": 1700000001,
                    "rect": { "x": 100, "y": 200, "width": 280, "height": 260 }
                }
            ]
        }"#;

        let parsed: NotesFile = serde_json::from_str(json).expect("parse minimal NotesFile");
        assert_eq!(parsed.schema_version, SCHEMA_VERSION);
        assert_eq!(parsed.notes.len(), 1);

        let note = &parsed.notes[0];
        assert_eq!(note.id, "note-1");
        assert_eq!(note.content, "hello");
        assert_eq!(note.visibility, Visibility::Expanded);
        assert!(note.always_on_top);
        assert!(!note.was_rolled_up);
        assert!(!note.was_bubble);
        assert!(!note.auto_bubbled);
        assert_eq!(note.style.shape, "classic_pin");
        assert_eq!(note.style.pin_style, "push_pin");
        assert_eq!(note.style.theme, "pastel_yellow");
        assert_eq!(note.style.opacity, 255);
        assert_eq!(note.kind, NoteKind::PlainText);
        assert!(note.checklist.is_empty());

        let serialized = serde_json::to_string(&parsed).expect("serialize NotesFile");
        let reparsed: NotesFile = serde_json::from_str(&serialized).expect("reparse NotesFile");
        assert_eq!(parsed, reparsed);
    }

    #[test]
    fn notes_file_full_schema_roundtrip() {
        let file = NotesFile {
            schema_version: SCHEMA_VERSION,
            notes: vec![
                Note {
                    id: "note-chk".to_string(),
                    content: String::new(),
                    created_at: 10,
                    updated_at: 20,
                    rect: NoteRect {
                        x: 10,
                        y: 20,
                        width: 300,
                        height: 320,
                    },
                    visibility: Visibility::RolledUp,
                    was_rolled_up: true,
                    was_bubble: false,
                    auto_bubbled: false,
                    always_on_top: false,
                    style: NoteStyle {
                        shape: "rounded".to_string(),
                        pin_style: "magnet".to_string(),
                        theme: "mint_green".to_string(),
                        opacity: 200,
                    },
                    kind: NoteKind::Checklist,
                    checklist: vec![
                        ChecklistItem {
                            text: "First".to_string(),
                            done: true,
                        },
                        ChecklistItem {
                            text: "Second".to_string(),
                            done: false,
                        },
                    ],
                },
                Note {
                    id: "note-hidden".to_string(),
                    content: "secret".to_string(),
                    created_at: 30,
                    updated_at: 40,
                    rect: NoteRect {
                        x: 0,
                        y: 0,
                        width: 220,
                        height: 180,
                    },
                    visibility: Visibility::Hidden,
                    was_rolled_up: false,
                    was_bubble: true,
                    auto_bubbled: true,
                    always_on_top: true,
                    style: NoteStyle::default(),
                    kind: NoteKind::PlainText,
                    checklist: Vec::new(),
                },
            ],
        };

        let serialized = serde_json::to_string_pretty(&file).expect("serialize full NotesFile");
        let reparsed: NotesFile =
            serde_json::from_str(&serialized).expect("reparse full NotesFile");
        assert_eq!(file, reparsed);
    }
}
