use crate::model::{Note, NoteKind, NoteRect, NotesFile, SCHEMA_VERSION, Visibility};
use crate::settings::AppSettings;

pub const DEFAULT_TITLE: &str = "Ghi chú chưa đặt tên";
pub const DEFAULT_TITLE_MAX_CHARS: usize = 32;

/// Derives a single-line display title from note content, truncating strictly by Unicode scalar values.
pub fn derive_title(content: &str, max_chars: usize) -> String {
    let Some(first_line) = content
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
    else {
        return DEFAULT_TITLE.to_string();
    };

    if max_chars == 0 {
        return String::new();
    }

    let mut chars = first_line.chars();
    let mut title: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        title.push('…');
    }
    title
}

/// Pure in-memory collection of sticky notes with CRUD, search, and visibility transitions.
#[derive(Debug, Clone, Default)]
pub struct NoteCollection {
    notes: Vec<Note>,
}

impl NoteCollection {
    pub fn from_file(file: NotesFile) -> Self {
        Self { notes: file.notes }
    }

    pub fn to_file(&self) -> NotesFile {
        NotesFile {
            schema_version: SCHEMA_VERSION,
            notes: self.notes.clone(),
        }
    }

    pub fn create_note(
        &mut self,
        id: String,
        rect: NoteRect,
        now: i64,
        settings: &AppSettings,
    ) -> &Note {
        self.notes.push(Note {
            id,
            content: String::new(),
            created_at: now,
            updated_at: now,
            rect,
            visibility: Visibility::Expanded,
            was_rolled_up: false,
            was_bubble: false,
            auto_bubbled: false,
            always_on_top: settings.default_always_on_top,
            style: settings.default_style.clone(),
            kind: NoteKind::PlainText,
            checklist: Vec::new(),
        });
        self.notes.last().expect("note was just pushed")
    }

    pub fn update_content(&mut self, id: &str, content: String, now: i64) -> bool {
        let Some(note) = self.notes.iter_mut().find(|n| n.id == id) else {
            return false;
        };
        if note.content == content {
            return false;
        }
        note.content = content;
        note.updated_at = now;
        true
    }

    pub fn update_theme(&mut self, id: &str, theme: String, now: i64) -> bool {
        let Some(note) = self.notes.iter_mut().find(|n| n.id == id) else {
            return false;
        };
        if note.style.theme == theme {
            return false;
        }
        note.style.theme = theme;
        note.updated_at = now;
        true
    }

    /// Updates a note's `always_on_top` flag. Returns `false` if missing or unchanged.
    pub fn set_always_on_top(&mut self, id: &str, on_top: bool) -> bool {
        let Some(note) = self.notes.iter_mut().find(|n| n.id == id) else {
            return false;
        };
        if note.always_on_top == on_top {
            return false;
        }
        note.always_on_top = on_top;
        true
    }

    /// Applies `always_on_top` to every note whose value differs, returning the updated note IDs.
    pub fn apply_always_on_top_to_all(&mut self, on_top: bool) -> Vec<String> {
        let mut updated_ids = Vec::new();
        for note in &mut self.notes {
            if note.always_on_top != on_top {
                note.always_on_top = on_top;
                updated_ids.push(note.id.clone());
            }
        }
        updated_ids
    }

    /// Updates a note's opacity (clamped to `MIN_OPACITY..=255`). Returns `false` if missing or unchanged.
    pub fn update_opacity(&mut self, id: &str, opacity: u8, now: i64) -> bool {
        let Some(note) = self.notes.iter_mut().find(|n| n.id == id) else {
            return false;
        };
        let clamped = opacity.clamp(crate::settings::MIN_OPACITY, u8::MAX);
        if note.style.opacity == clamped {
            return false;
        }
        note.style.opacity = clamped;
        note.updated_at = now;
        true
    }

    /// Applies `opacity` (clamped to `MIN_OPACITY..=255`) to every note whose opacity differs,
    /// returning the IDs of all updated notes.
    pub fn apply_opacity_to_all(&mut self, opacity: u8, now: i64) -> Vec<String> {
        let clamped = opacity.clamp(crate::settings::MIN_OPACITY, u8::MAX);
        let mut updated_ids = Vec::new();
        for note in &mut self.notes {
            if note.style.opacity != clamped {
                note.style.opacity = clamped;
                note.updated_at = now;
                updated_ids.push(note.id.clone());
            }
        }
        updated_ids
    }

    /// Updates note geometry. While a note is `Bubble`, only `x` and `y` are updated so the
    /// saved expanded `width` and `height` are preserved. While `RolledUp`, only `x`, `y`, and
    /// `width` are updated so the saved expanded `height` is preserved.
    pub fn update_rect(&mut self, id: &str, rect: NoteRect) -> bool {
        let Some(note) = self.notes.iter_mut().find(|n| n.id == id) else {
            return false;
        };
        note.rect.x = rect.x;
        note.rect.y = rect.y;
        match note.visibility {
            Visibility::Bubble => {}
            Visibility::RolledUp => {
                note.rect.width = rect.width;
            }
            Visibility::Expanded | Visibility::Hidden => {
                note.rect.width = rect.width;
                note.rect.height = rect.height;
            }
        }
        true
    }

    pub fn collapse_to_bubble(&mut self, id: &str) -> bool {
        self.collapse_to_bubble_with_mode(id, false)
    }

    /// Collapses a visible note to `Bubble`, recording whether the transition was triggered by
    /// automatic idle hiding so it persists across restarts.
    pub fn collapse_to_bubble_with_mode(&mut self, id: &str, is_auto: bool) -> bool {
        let Some(note) = self.notes.iter_mut().find(|n| n.id == id) else {
            return false;
        };
        match note.visibility {
            Visibility::Expanded | Visibility::RolledUp => {
                note.visibility = Visibility::Bubble;
                note.was_rolled_up = false;
                note.was_bubble = false;
                note.auto_bubbled = is_auto;
                true
            }
            Visibility::Bubble | Visibility::Hidden => false,
        }
    }

    pub fn expand_from_bubble(&mut self, id: &str) -> bool {
        let Some(note) = self.notes.iter_mut().find(|n| n.id == id) else {
            return false;
        };
        if note.visibility != Visibility::Bubble {
            return false;
        }
        note.visibility = Visibility::Expanded;
        note.was_rolled_up = false;
        note.was_bubble = false;
        note.auto_bubbled = false;
        true
    }

    pub fn toggle_roll_up(&mut self, id: &str) -> Option<Visibility> {
        let note = self.notes.iter_mut().find(|n| n.id == id)?;
        match note.visibility {
            Visibility::Expanded => {
                note.visibility = Visibility::RolledUp;
                note.was_rolled_up = true;
                note.was_bubble = false;
                note.auto_bubbled = false;
                Some(Visibility::RolledUp)
            }
            Visibility::RolledUp | Visibility::Bubble => {
                note.visibility = Visibility::Expanded;
                note.was_rolled_up = false;
                note.was_bubble = false;
                note.auto_bubbled = false;
                Some(Visibility::Expanded)
            }
            Visibility::Hidden => None,
        }
    }

    pub fn hide_note(&mut self, id: &str) -> bool {
        let Some(note) = self.notes.iter_mut().find(|n| n.id == id) else {
            return false;
        };
        if note.visibility == Visibility::Hidden {
            return false;
        }
        note.was_rolled_up = note.visibility == Visibility::RolledUp;
        note.was_bubble = note.visibility == Visibility::Bubble;
        note.auto_bubbled = false;
        note.visibility = Visibility::Hidden;
        true
    }

    pub fn show_note_from_manager(&mut self, id: &str) -> Option<Visibility> {
        let note = self.notes.iter_mut().find(|n| n.id == id)?;
        note.visibility = Visibility::Expanded;
        note.was_rolled_up = false;
        note.was_bubble = false;
        note.auto_bubbled = false;
        Some(Visibility::Expanded)
    }

    pub fn hide_all(&mut self) -> Vec<String> {
        let mut transitioned = Vec::new();
        for note in &mut self.notes {
            if note.visibility != Visibility::Hidden {
                note.was_rolled_up = note.visibility == Visibility::RolledUp;
                note.was_bubble = note.visibility == Visibility::Bubble;
                note.auto_bubbled = false;
                note.visibility = Visibility::Hidden;
                transitioned.push(note.id.clone());
            }
        }
        transitioned
    }

    pub fn show_all(&mut self) -> Vec<String> {
        let mut transitioned = Vec::new();
        for note in &mut self.notes {
            if note.visibility == Visibility::Hidden {
                note.visibility = if note.was_bubble {
                    Visibility::Bubble
                } else if note.was_rolled_up {
                    Visibility::RolledUp
                } else {
                    Visibility::Expanded
                };
                note.was_bubble = false;
                note.auto_bubbled = false;
                transitioned.push(note.id.clone());
            }
        }
        transitioned
    }

    pub fn delete_note(&mut self, id: &str) -> bool {
        let Some(idx) = self.notes.iter().position(|n| n.id == id) else {
            return false;
        };
        self.notes.remove(idx);
        true
    }

    /// Searches notes case-insensitively across derived title and body, returning matches sorted
    /// by most recently updated first (`updated_at` descending, then `created_at` descending).
    pub fn search(&self, query: &str) -> Vec<&Note> {
        let normalized = query.trim().to_lowercase();
        let mut matches: Vec<&Note> = if normalized.is_empty() {
            self.notes.iter().collect()
        } else {
            self.notes
                .iter()
                .filter(|note| {
                    derive_title(&note.content, usize::MAX)
                        .to_lowercase()
                        .contains(&normalized)
                        || note.content.to_lowercase().contains(&normalized)
                })
                .collect()
        };
        matches.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| b.created_at.cmp(&a.created_at))
                .then_with(|| a.id.cmp(&b.id))
        });
        matches
    }

    pub fn get(&self, id: &str) -> Option<&Note> {
        self.notes.iter().find(|n| n.id == id)
    }

    pub fn all(&self) -> &[Note] {
        &self.notes
    }
}

/// Prefix for an unchecked checklist item inside plain-text notes.
pub const CHECKBOX_UNCHECKED: &str = "☐ ";
/// Prefix for a checked checklist item inside plain-text notes.
pub const CHECKBOX_CHECKED: &str = "☑ ";

/// Toggles a single line between unchecked (`☐ `), checked (`☑ `), and plain text (adds `☐ `).
/// Preserves leading indentation and works with Vietnamese UTF-8 text without corrupting IME.
pub fn toggle_checklist_line(line: &str) -> String {
    let trimmed_start = line.trim_start_matches([' ', '\t']);
    let indent_len = line.len() - trimmed_start.len();
    let indent = &line[..indent_len];

    if let Some(rest) = trimmed_start.strip_prefix("☐ ") {
        format!("{indent}{CHECKBOX_CHECKED}{rest}")
    } else if let Some(rest) = trimmed_start.strip_prefix("☑ ") {
        format!("{indent}{CHECKBOX_UNCHECKED}{rest}")
    } else if let Some(rest) = trimmed_start.strip_prefix('☐') {
        format!("{indent}{CHECKBOX_CHECKED}{}", rest.trim_start())
    } else if let Some(rest) = trimmed_start.strip_prefix('☑') {
        format!("{indent}{CHECKBOX_UNCHECKED}{}", rest.trim_start())
    } else {
        format!("{indent}{CHECKBOX_UNCHECKED}{trimmed_start}")
    }
}

/// Returns the `(start_u16, end_u16)` UTF-16 range of the logical paragraph (delimited by `\n`)
/// containing `caret_u16`, immune to RichEdit visual word-wrapping.
pub fn logical_line_utf16_range(text_lf: &str, caret_u16: usize) -> (usize, usize) {
    let utf16: Vec<u16> = text_lf.encode_utf16().collect();
    let clamped = caret_u16.min(utf16.len());
    let lf = b'\n' as u16;

    let start = utf16[..clamped]
        .iter()
        .rposition(|&u| u == lf)
        .map_or(0, |idx| idx + 1);
    let end = utf16[clamped..]
        .iter()
        .position(|&u| u == lf)
        .map_or(utf16.len(), |rel| clamped + rel);
    (start, end)
}

/// Computes the replacement `(start_u16, end_u16, replacement_text, next_caret_u16)` needed to
/// toggle checklist state on the logical paragraph containing `caret_u16`.
pub fn toggle_checklist_in_text(text_lf: &str, caret_u16: usize) -> (usize, usize, String, usize) {
    let (start_u, end_u) = logical_line_utf16_range(text_lf, caret_u16);
    let utf16: Vec<u16> = text_lf.encode_utf16().collect();
    let line_text = String::from_utf16_lossy(&utf16[start_u..end_u]);
    let toggled = toggle_checklist_line(&line_text);

    let old_len = end_u - start_u;
    let new_len = toggled.encode_utf16().count();
    let rel_caret = caret_u16.clamp(start_u, end_u) - start_u;
    let delta = new_len as isize - old_len as isize;
    let adjusted_rel = (rel_caret as isize + delta).clamp(0, new_len as isize) as usize;
    let next_caret = start_u + adjusted_rel;
    (start_u, end_u, toggled, next_caret)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{NoteKind, SCHEMA_VERSION, Visibility};

    fn sample_rect(x: i32, y: i32, width: i32, height: i32) -> NoteRect {
        NoteRect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn derive_title_handles_vietnamese_utf8_truncation_and_blank_notes() {
        assert_eq!(derive_title("", 15), DEFAULT_TITLE);
        assert_eq!(derive_title("   \n\t  ", 15), DEFAULT_TITLE);

        let content = "\n\n  Ghi chú tiếng Việt rất dài có nhiều dấu ăâđêôơư  \nDòng 2";
        let truncated = derive_title(content, 15);
        assert_eq!(truncated, "Ghi chú tiếng V…");
        assert_eq!(truncated.chars().count(), 16);

        let exact = "Đọc sách tối na";
        assert_eq!(exact.chars().count(), 15);
        assert_eq!(derive_title(exact, 15), exact);

        assert_eq!(derive_title("Xin chào", 0), "");
    }

    #[test]
    fn hide_all_then_show_all_preserves_rolled_up_state_and_expanded_height() {
        let settings = AppSettings::default();
        let mut store = NoteCollection::default();

        store.create_note("A".into(), sample_rect(10, 10, 280, 260), 100, &settings);
        store.create_note("B".into(), sample_rect(40, 40, 300, 320), 100, &settings);
        store.create_note("C".into(), sample_rect(70, 70, 280, 200), 100, &settings);

        assert_eq!(store.toggle_roll_up("B"), Some(Visibility::RolledUp));
        assert!(store.hide_note("C"));

        let hidden_ids = store.hide_all();
        assert_eq!(hidden_ids, vec!["A".to_string(), "B".to_string()]);
        assert_eq!(store.get("A").unwrap().visibility, Visibility::Hidden);
        assert_eq!(store.get("B").unwrap().visibility, Visibility::Hidden);
        assert_eq!(store.get("C").unwrap().visibility, Visibility::Hidden);
        assert!(store.get("B").unwrap().was_rolled_up);
        assert_eq!(store.get("B").unwrap().rect.height, 320);

        let shown_ids = store.show_all();
        assert_eq!(
            shown_ids,
            vec!["A".to_string(), "B".to_string(), "C".to_string()]
        );
        assert_eq!(store.get("A").unwrap().visibility, Visibility::Expanded);
        assert_eq!(store.get("B").unwrap().visibility, Visibility::RolledUp);
        assert_eq!(store.get("B").unwrap().rect.height, 320);
        assert_eq!(store.get("C").unwrap().visibility, Visibility::Expanded);
    }

    #[test]
    fn update_rect_while_rolled_up_preserves_expanded_height() {
        let settings = AppSettings::default();
        let mut store = NoteCollection::default();

        store.create_note("note-1".into(), sample_rect(10, 20, 280, 340), 100, &settings);
        assert_eq!(store.toggle_roll_up("note-1"), Some(Visibility::RolledUp));

        assert!(store.update_rect("note-1", sample_rect(100, 120, 360, 46)));
        let note = store.get("note-1").unwrap();
        assert_eq!(note.rect, sample_rect(100, 120, 360, 340));

        assert_eq!(store.toggle_roll_up("note-1"), Some(Visibility::Expanded));
        assert!(store.update_rect("note-1", sample_rect(100, 120, 360, 290)));
        assert_eq!(store.get("note-1").unwrap().rect, sample_rect(100, 120, 360, 290));

        assert!(!store.update_rect("missing", sample_rect(0, 0, 200, 200)));
    }

    #[test]
    fn show_note_from_manager_expands_rolled_up_and_hidden_notes() {
        let settings = AppSettings::default();
        let mut store = NoteCollection::default();

        store.create_note("rolled".into(), sample_rect(0, 0, 280, 260), 10, &settings);
        store.create_note("hidden".into(), sample_rect(0, 0, 280, 260), 10, &settings);

        assert_eq!(store.toggle_roll_up("rolled"), Some(Visibility::RolledUp));
        assert!(store.hide_note("hidden"));

        assert_eq!(
            store.show_note_from_manager("rolled"),
            Some(Visibility::Expanded)
        );
        let rolled = store.get("rolled").unwrap();
        assert_eq!(rolled.visibility, Visibility::Expanded);
        assert!(!rolled.was_rolled_up);

        assert_eq!(
            store.show_note_from_manager("hidden"),
            Some(Visibility::Expanded)
        );
        let hidden = store.get("hidden").unwrap();
        assert_eq!(hidden.visibility, Visibility::Expanded);
        assert!(!hidden.was_rolled_up);

        assert_eq!(store.show_note_from_manager("missing"), None);
    }

    #[test]
    fn toggle_roll_up_ignores_hidden_note() {
        let settings = AppSettings::default();
        let mut store = NoteCollection::default();

        store.create_note("n1".into(), sample_rect(0, 0, 280, 260), 10, &settings);
        assert!(store.hide_note("n1"));
        assert!(!store.hide_note("n1"));

        assert_eq!(store.toggle_roll_up("n1"), None);
        assert_eq!(store.get("n1").unwrap().visibility, Visibility::Hidden);
        assert_eq!(store.toggle_roll_up("missing"), None);
    }

    #[test]
    fn search_matches_vietnamese_case_insensitively() {
        let settings = AppSettings::default();
        let mut store = NoteCollection::default();

        store.create_note("1".into(), sample_rect(0, 0, 280, 260), 1, &settings);
        store.create_note("2".into(), sample_rect(0, 0, 280, 260), 1, &settings);
        store.create_note("3".into(), sample_rect(0, 0, 280, 260), 1, &settings);

        store.update_content("1", "Gọi điện cho Minh\nSáng mai lúc 9h".into(), 2);
        store.update_content("2", "Mua cà phê sữa đá".into(), 2);
        store.update_content("3", "   \n  ".into(), 2);

        let all = store.search("   ");
        assert_eq!(all.len(), 3);

        let matched = store.search("ĐIỆN");
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].id, "1");

        let body_match = store.search("SÁNG MAI");
        assert_eq!(body_match.len(), 1);
        assert_eq!(body_match[0].id, "1");

        let untitled = store.search("chưa đặt tên");
        assert_eq!(untitled.len(), 1);
        assert_eq!(untitled[0].id, "3");
    }

    #[test]
    fn create_update_delete_note_lifecycle() {
        let settings = AppSettings {
            default_always_on_top: false,
            default_style: crate::model::NoteStyle {
                theme: "mint_green".to_string(),
                ..Default::default()
            },
            ..Default::default()
        };

        let mut store = NoteCollection::default();
        let created = store.create_note("id-1".into(), sample_rect(12, 34, 280, 260), 1000, &settings);
        assert_eq!(created.id, "id-1");
        assert_eq!(created.created_at, 1000);
        assert_eq!(created.updated_at, 1000);
        assert_eq!(created.visibility, Visibility::Expanded);
        assert!(!created.was_rolled_up);
        assert!(!created.was_bubble);
        assert!(!created.auto_bubbled);
        assert!(!created.always_on_top);
        assert_eq!(created.style.theme, "mint_green");
        assert_eq!(created.kind, NoteKind::PlainText);
        assert!(created.content.is_empty());
        assert!(created.checklist.is_empty());

        assert!(store.update_content("id-1", "First draft".into(), 1050));
        assert_eq!(store.get("id-1").unwrap().updated_at, 1050);

        assert!(!store.update_content("id-1", "First draft".into(), 1100));
        assert_eq!(store.get("id-1").unwrap().updated_at, 1050);

        assert!(!store.update_content("missing", "x".into(), 1200));

        let file = store.to_file();
        assert_eq!(file.schema_version, SCHEMA_VERSION);
        assert_eq!(file.notes.len(), 1);
        let restored = NoteCollection::from_file(file);
        assert_eq!(restored.all().len(), 1);
        assert_eq!(restored.get("id-1").unwrap().content, "First draft");

        assert!(store.delete_note("id-1"));
        assert!(!store.delete_note("id-1"));
        assert!(store.all().is_empty());
    }

    #[test]
    fn update_theme_changes_theme_and_skips_unchanged_or_missing() {
        let settings = AppSettings::default();
        let mut store = NoteCollection::default();
        store.create_note("n1".into(), sample_rect(0, 0, 280, 260), 100, &settings);

        assert!(store.update_theme("n1", "pastel_blue".into(), 200));
        let note = store.get("n1").unwrap();
        assert_eq!(note.style.theme, "pastel_blue");
        assert_eq!(note.updated_at, 200);

        assert!(!store.update_theme("n1", "pastel_blue".into(), 300));
        assert_eq!(store.get("n1").unwrap().updated_at, 200);

        assert!(!store.update_theme("missing", "pastel_pink".into(), 400));
    }

    #[test]
    fn collapse_to_bubble_and_expand_preserve_expanded_dimensions() {
        let settings = AppSettings::default();
        let mut store = NoteCollection::default();

        store.create_note("exp".into(), sample_rect(10, 20, 300, 260), 10, &settings);
        store.create_note("rol".into(), sample_rect(30, 40, 320, 280), 10, &settings);
        store.create_note("hid".into(), sample_rect(50, 60, 280, 240), 10, &settings);
        assert_eq!(store.toggle_roll_up("rol"), Some(Visibility::RolledUp));
        assert!(store.hide_note("hid"));

        assert!(store.collapse_to_bubble("exp"));
        assert!(!store.collapse_to_bubble("exp"));
        assert_eq!(store.get("exp").unwrap().visibility, Visibility::Bubble);
        assert!(!store.get("exp").unwrap().was_rolled_up);
        assert!(!store.get("exp").unwrap().auto_bubbled);
        assert_eq!(store.get("exp").unwrap().rect, sample_rect(10, 20, 300, 260));

        assert!(store.collapse_to_bubble_with_mode("rol", true));
        assert_eq!(store.get("rol").unwrap().visibility, Visibility::Bubble);
        assert!(!store.get("rol").unwrap().was_rolled_up);
        assert!(store.get("rol").unwrap().auto_bubbled);
        assert_eq!(store.get("rol").unwrap().rect, sample_rect(30, 40, 320, 280));

        assert!(!store.collapse_to_bubble("hid"));
        assert!(!store.collapse_to_bubble("missing"));

        assert!(store.expand_from_bubble("exp"));
        assert!(!store.expand_from_bubble("exp"));
        assert_eq!(store.get("exp").unwrap().visibility, Visibility::Expanded);
        assert_eq!(store.get("exp").unwrap().rect, sample_rect(10, 20, 300, 260));
        assert!(!store.expand_from_bubble("hid"));
        assert!(!store.expand_from_bubble("missing"));

        assert_eq!(store.toggle_roll_up("rol"), Some(Visibility::Expanded));
        assert_eq!(store.get("rol").unwrap().visibility, Visibility::Expanded);
        assert!(!store.get("rol").unwrap().was_rolled_up);
        assert!(!store.get("rol").unwrap().auto_bubbled);
        assert_eq!(store.get("rol").unwrap().rect, sample_rect(30, 40, 320, 280));
    }

    #[test]
    fn hide_all_then_show_all_preserves_bubble_state() {
        let settings = AppSettings::default();
        let mut store = NoteCollection::default();
        store.create_note("b".into(), sample_rect(10, 10, 280, 260), 1, &settings);
        store.create_note("e".into(), sample_rect(30, 30, 280, 260), 1, &settings);
        assert!(store.collapse_to_bubble_with_mode("b", true));

        let hidden = store.hide_all();
        assert_eq!(hidden, vec!["b".to_string(), "e".to_string()]);
        assert!(store.get("b").unwrap().was_bubble);
        assert!(!store.get("b").unwrap().auto_bubbled);

        let shown = store.show_all();
        assert_eq!(shown, vec!["b".to_string(), "e".to_string()]);
        assert_eq!(store.get("b").unwrap().visibility, Visibility::Bubble);
        assert!(!store.get("b").unwrap().was_bubble);
        assert_eq!(store.get("e").unwrap().visibility, Visibility::Expanded);
    }

    #[test]
    fn search_orders_most_recently_updated_first() {
        let settings = AppSettings::default();
        let mut store = NoteCollection::default();
        store.create_note("old".into(), sample_rect(0, 0, 280, 260), 10, &settings);
        store.create_note("mid".into(), sample_rect(0, 0, 280, 260), 20, &settings);
        store.create_note("new".into(), sample_rect(0, 0, 280, 260), 30, &settings);
        store.update_content("old", "Vừa sửa".into(), 100);

        let ids: Vec<&str> = store.search("").iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, vec!["old", "new", "mid"]);
    }

    #[test]
    fn always_on_top_single_and_batch_helpers() {
        let settings = AppSettings::default();
        let mut store = NoteCollection::default();
        store.create_note("a".into(), sample_rect(0, 0, 280, 260), 1, &settings);
        store.create_note("b".into(), sample_rect(0, 0, 280, 260), 1, &settings);
        assert!(store.set_always_on_top("a", false));
        assert!(!store.set_always_on_top("a", false));
        assert!(!store.set_always_on_top("missing", false));

        let changed = store.apply_always_on_top_to_all(false);
        assert_eq!(changed, vec!["b".to_string()]);
        assert!(!store.get("a").unwrap().always_on_top);
        assert!(!store.get("b").unwrap().always_on_top);
        assert!(store.apply_always_on_top_to_all(false).is_empty());
    }

    #[test]
    fn update_rect_while_bubble_preserves_width_and_height() {
        let settings = AppSettings::default();
        let mut store = NoteCollection::default();

        store.create_note("b1".into(), sample_rect(10, 20, 310, 290), 100, &settings);
        assert!(store.collapse_to_bubble("b1"));

        assert!(store.update_rect("b1", sample_rect(250, 380, 48, 48)));
        assert_eq!(
            store.get("b1").unwrap().rect,
            sample_rect(250, 380, 310, 290)
        );
    }

    #[test]
    fn update_opacity_clamps_and_skips_unchanged_or_missing() {
        let settings = AppSettings::default();
        let mut store = NoteCollection::default();
        store.create_note("n1".into(), sample_rect(0, 0, 280, 260), 100, &settings);

        assert!(!store.update_opacity("missing", 180, 150));
        assert!(!store.update_opacity("n1", 255, 150));
        assert!(store.update_opacity("n1", 180, 200));
        assert_eq!(store.get("n1").unwrap().style.opacity, 180);
        assert_eq!(store.get("n1").unwrap().updated_at, 200);

        assert!(store.update_opacity("n1", 10, 250));
        assert_eq!(
            store.get("n1").unwrap().style.opacity,
            crate::settings::MIN_OPACITY
        );
        assert_eq!(store.get("n1").unwrap().updated_at, 250);
        assert!(!store.update_opacity("n1", 5, 300));
    }

    #[test]
    fn apply_opacity_to_all_updates_only_changed_notes_and_clamps() {
        let settings = AppSettings::default();
        let mut store = NoteCollection::default();
        store.create_note("a".into(), sample_rect(0, 0, 280, 260), 100, &settings);
        store.create_note("b".into(), sample_rect(0, 0, 280, 260), 100, &settings);
        store.update_opacity("b", 180, 120);

        let changed = store.apply_opacity_to_all(180, 200);
        assert_eq!(changed, vec!["a".to_string()]);
        assert_eq!(store.get("a").unwrap().style.opacity, 180);
        assert_eq!(store.get("a").unwrap().updated_at, 200);
        assert_eq!(store.get("b").unwrap().updated_at, 120);

        let clamped = store.apply_opacity_to_all(10, 300);
        assert_eq!(clamped, vec!["a".to_string(), "b".to_string()]);
        assert_eq!(
            store.get("a").unwrap().style.opacity,
            crate::settings::MIN_OPACITY
        );
        assert_eq!(
            store.get("b").unwrap().style.opacity,
            crate::settings::MIN_OPACITY
        );
        assert!(store.apply_opacity_to_all(5, 400).is_empty());
    }

    #[test]
    fn toggle_checklist_line_handles_vietnamese_and_indentation() {
        assert_eq!(toggle_checklist_line("Mua cà phê"), "☐ Mua cà phê");
        assert_eq!(toggle_checklist_line("☐ Mua cà phê"), "☑ Mua cà phê");
        assert_eq!(toggle_checklist_line("☑ Mua cà phê"), "☐ Mua cà phê");
        assert_eq!(toggle_checklist_line("  Gọi mẹ"), "  ☐ Gọi mẹ");
        assert_eq!(toggle_checklist_line("  ☐ Gọi mẹ"), "  ☑ Gọi mẹ");
        assert_eq!(toggle_checklist_line("☐Việc gấp"), "☑ Việc gấp");
    }

    #[test]
    fn logical_line_checklist_ignores_word_wrap_and_handles_emoji_utf16() {
        let text = "Dòng 1\nĐây là câu tiếng Việt rất dài 😀 cần đánh dấu đầu dòng\nDòng 3";
        let caret_in_middle = text.find("đánh").unwrap();
        let caret_u16 = text[..caret_in_middle].encode_utf16().count();

        let (start, end, replacement, next_caret) = toggle_checklist_in_text(text, caret_u16);
        let utf16: Vec<u16> = text.encode_utf16().collect();
        assert_eq!(
            String::from_utf16_lossy(&utf16[start..end]),
            "Đây là câu tiếng Việt rất dài 😀 cần đánh dấu đầu dòng"
        );
        assert_eq!(
            replacement,
            "☐ Đây là câu tiếng Việt rất dài 😀 cần đánh dấu đầu dòng"
        );
        assert_eq!(next_caret, caret_u16 + 2);

        // Second toggle turns ☐ into ☑ keeping caret unchanged.
        let mut updated_utf16 = Vec::new();
        updated_utf16.extend_from_slice(&utf16[..start]);
        updated_utf16.extend(replacement.encode_utf16());
        updated_utf16.extend_from_slice(&utf16[end..]);
        let updated_text = String::from_utf16_lossy(&updated_utf16);
        let (_, _, repl2, next_caret2) = toggle_checklist_in_text(&updated_text, next_caret);
        assert!(repl2.starts_with("☑ "));
        assert_eq!(next_caret2, next_caret);

        // Empty line inside text
        assert_eq!(logical_line_utf16_range("a\n\nb", 2), (2, 2));
        assert_eq!(logical_line_utf16_range("", 5), (0, 0));
    }
}
