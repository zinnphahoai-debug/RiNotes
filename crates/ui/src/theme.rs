use rinotes_core::settings::NoteBorderStyle;
use rinotes_platform::raii::{OwnedHBrush, OwnedHFont, OwnedHPen};
use windows::Win32::Foundation::{COLORREF, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW,
    CreatePen, CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DT_END_ELLIPSIS,
    DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DrawTextW, Ellipse, FF_SWISS, FW_BOLD, FW_NORMAL,
    FillRect, GetStockObject, HDC, HGDIOBJ, LineTo, MoveToEx, NULL_BRUSH, NULL_PEN,
    OUT_DEFAULT_PRECIS, PS_INSIDEFRAME, PS_SOLID, Polygon, RoundRect, SRCCOPY, SelectObject,
    SetBkMode, SetTextColor, StretchDIBits, TRANSPARENT,
};
use windows::core::PCWSTR;

use crate::to_wide_null;

pub(crate) const LOGO_64_BGRA: &[u8] = include_bytes!("../assets/rinotes_logo_64.bgra");
const _: () = assert!(LOGO_64_BGRA.len() == 64 * 64 * 4);

pub const COLORKEY_TRANSPARENT: COLORREF = COLORREF(0x00FF00FF);
pub const COLOR_PAPER_YELLOW: COLORREF = COLORREF(0x00CCF6FF); // #FFF6CC
pub const COLOR_PAPER_FOLD: COLORREF = COLORREF(0x009AD8E8); // #E8D89A
pub const COLOR_OUTLINE: COLORREF = COLORREF(0x003A3A3A); // #3A3A3A
pub const COLOR_PIN_HEAD: COLORREF = COLORREF(0x004BB8F2); // #F2B84B
pub const COLOR_PIN_HIGHLIGHT: COLORREF = COLORREF(0x008AE0FF); // #FFE08A
pub const COLOR_TEXT: COLORREF = COLORREF(0x002B2B2B); // #2B2B2B
pub const COLOR_HOVER_BG: COLORREF = COLORREF(0x00B8E8F5); // #F5E8B8

pub const THEME_IDS: [&str; 5] = [
    "pastel_yellow",
    "pastel_blue",
    "pastel_mint",
    "pastel_pink",
    "pastel_white",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaperPalette {
    pub paper_rgb: (u8, u8, u8),
    pub fold_rgb: (u8, u8, u8),
    pub hover_rgb: (u8, u8, u8),
    pub border_rgb: (u8, u8, u8),
    pub outline_rgb: (u8, u8, u8),
    pub pill_bg_rgb: (u8, u8, u8),
    pub pin_head_rgb: (u8, u8, u8),
    pub pin_highlight_rgb: (u8, u8, u8),
}

impl PaperPalette {
    pub const fn paper_colorref(&self) -> COLORREF {
        rgb_colorref(self.paper_rgb.0, self.paper_rgb.1, self.paper_rgb.2)
    }

    pub const fn fold_colorref(&self) -> COLORREF {
        rgb_colorref(self.fold_rgb.0, self.fold_rgb.1, self.fold_rgb.2)
    }

    pub const fn hover_colorref(&self) -> COLORREF {
        rgb_colorref(self.hover_rgb.0, self.hover_rgb.1, self.hover_rgb.2)
    }

    pub const fn border_colorref(&self) -> COLORREF {
        rgb_colorref(self.border_rgb.0, self.border_rgb.1, self.border_rgb.2)
    }

    pub const fn outline_colorref(&self) -> COLORREF {
        rgb_colorref(self.outline_rgb.0, self.outline_rgb.1, self.outline_rgb.2)
    }

    pub const fn pill_bg_colorref(&self) -> COLORREF {
        rgb_colorref(self.pill_bg_rgb.0, self.pill_bg_rgb.1, self.pill_bg_rgb.2)
    }

    pub const fn border_colorref_for(&self, style: NoteBorderStyle) -> COLORREF {
        match style {
            NoteBorderStyle::SoftMac => self.outline_colorref(),
            NoteBorderStyle::Classic => COLOR_OUTLINE,
        }
    }

    pub const fn border_thickness_for(style: NoteBorderStyle, dpi: u32) -> i32 {
        let base = match style {
            NoteBorderStyle::SoftMac => 1,
            NoteBorderStyle::Classic => 2,
        };
        let scaled = scale_dip(base, dpi);
        if scaled < 1 { 1 } else { scaled }
    }

    pub const fn pin_head_colorref(&self) -> COLORREF {
        rgb_colorref(
            self.pin_head_rgb.0,
            self.pin_head_rgb.1,
            self.pin_head_rgb.2,
        )
    }

    pub const fn pin_highlight_colorref(&self) -> COLORREF {
        rgb_colorref(
            self.pin_highlight_rgb.0,
            self.pin_highlight_rgb.1,
            self.pin_highlight_rgb.2,
        )
    }

    pub fn from_theme(theme: &str) -> Self {
        match theme {
            "pastel_blue" => Self {
                paper_rgb: (0xD2, 0xE3, 0xFC),
                fold_rgb: (0xAE, 0xCB, 0xFA),
                hover_rgb: (0xBD, 0xD7, 0xFA),
                border_rgb: (0xB3, 0xCE, 0xF7),
                outline_rgb: (0x7D, 0xA8, 0xE6),
                pill_bg_rgb: (0xE5, 0xEF, 0xFE),
                pin_head_rgb: (0x5C, 0x9C, 0xE6),
                pin_highlight_rgb: (0x99, 0xC2, 0xF5),
            },
            "pastel_mint" => Self {
                paper_rgb: (0xCC, 0xF5, 0xE8),
                fold_rgb: (0x9E, 0xE3, 0xCE),
                hover_rgb: (0xB5, 0xEC, 0xD9),
                border_rgb: (0xA6, 0xE3, 0xCF),
                outline_rgb: (0x6B, 0xC7, 0xAA),
                pill_bg_rgb: (0xE0, 0xFA, 0xF2),
                pin_head_rgb: (0x3B, 0xB2, 0x8A),
                pin_highlight_rgb: (0x7A, 0xDB, 0xB9),
            },
            "pastel_pink" => Self {
                paper_rgb: (0xFC, 0xE4, 0xEC),
                fold_rgb: (0xF4, 0xB8, 0xCB),
                hover_rgb: (0xF8, 0xD0, 0xDD),
                border_rgb: (0xF2, 0xC0, 0xD0),
                outline_rgb: (0xDC, 0x98, 0xB0),
                pill_bg_rgb: (0xFE, 0xF0, 0xF5),
                pin_head_rgb: (0xEC, 0x70, 0x9B),
                pin_highlight_rgb: (0xF7, 0xA6, 0xC1),
            },
            "pastel_white" => Self {
                paper_rgb: (0xFF, 0xFF, 0xFF),
                fold_rgb: (0xE5, 0xE7, 0xEB),
                hover_rgb: (0xF1, 0xF3, 0xF4),
                border_rgb: (0xDF, 0xE1, 0xE5),
                outline_rgb: (0xC5, 0xCA, 0xD2),
                pill_bg_rgb: (0xF4, 0xF5, 0xF7),
                pin_head_rgb: (0xF2, 0xB8, 0x4B),
                pin_highlight_rgb: (0xFF, 0xE0, 0x8A),
            },
            _ => Self {
                paper_rgb: (0xFF, 0xF6, 0xCC),
                fold_rgb: (0xE8, 0xD8, 0x9A),
                hover_rgb: (0xF5, 0xE8, 0xB8),
                border_rgb: (0xE5, 0xD8, 0x9B),
                outline_rgb: (0xD4, 0xBC, 0x6B),
                pill_bg_rgb: (0xFF, 0xFA, 0xE2),
                pin_head_rgb: (0xF2, 0xB8, 0x4B),
                pin_highlight_rgb: (0xFF, 0xE0, 0x8A),
            },
        }
    }
}

pub fn next_theme(current: &str) -> &'static str {
    match THEME_IDS.iter().position(|t| *t == current) {
        Some(pos) => THEME_IDS[(pos + 1) % THEME_IDS.len()],
        None => THEME_IDS[0],
    }
}

/// Blends the 64×64 premultiplied BGRA Concept 04 logo onto an opaque `bg_rgb` background,
/// returning a top-down 32-bpp BGRA `Vec<u32>` suitable for `StretchDIBits` with zero halo.
#[cfg(test)]
pub(crate) fn blend_logo_on_rgb(bg_rgb: (u8, u8, u8)) -> Vec<u32> {
    let mut out = Vec::with_capacity(64 * 64);
    for px in LOGO_64_BGRA.as_chunks::<4>().0 {
        let b = px[0] as u32;
        let g = px[1] as u32;
        let r = px[2] as u32;
        let a = px[3] as u32;
        let inv_a = 255 - a;
        let out_b = (b + (bg_rgb.2 as u32 * inv_a + 127) / 255).min(255);
        let out_g = (g + (bg_rgb.1 as u32 * inv_a + 127) / 255).min(255);
        let out_r = (r + (bg_rgb.0 as u32 * inv_a + 127) / 255).min(255);
        out.push(out_b | (out_g << 8) | (out_r << 16));
    }
    out
}

/// Scales a device-independent pixel value to physical pixels at `dpi` (rounded to nearest).
pub const fn scale_dip(dip: i32, dpi: u32) -> i32 {
    ((dip as i64 * dpi as i64 + 48) / 96) as i32
}

/// Converts 8-bit RGB components to a Win32 `COLORREF` (`0x00BBGGRR`).
pub const fn rgb_colorref(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

/// Integer rectangle with half-open `[left, right) x [top, bottom)` containment semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RectI {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RectI {
    pub const fn width(&self) -> i32 {
        if self.right > self.left {
            self.right - self.left
        } else {
            0
        }
    }

    pub const fn height(&self) -> i32 {
        if self.bottom > self.top {
            self.bottom - self.top
        } else {
            0
        }
    }

    pub const fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    const fn to_rect(self) -> RECT {
        RECT {
            left: self.left,
            top: self.top,
            right: self.right,
            bottom: self.bottom,
        }
    }
}

/// Logical interaction zone returned by [`hit_test_note`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitZone {
    None,
    Interior,
    Drag,
    ColorButton,
    OpacityButton,
    RollUpButton,
    HideButton,
    ResizeLeft,
    ResizeRight,
    ResizeTop,
    ResizeBottom,
    ResizeTopLeft,
    ResizeTopRight,
    ResizeBottomLeft,
    ResizeBottomRight,
}

/// Scaled physical-pixel geometry for a floating pinned note window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteLayoutMetrics {
    pub dpi: u32,
    pub client_width: i32,
    pub client_height: i32,
    pub border_thickness: i32,
    pub resize_grip: i32,
    pub corner_radius: i32,
    pub pin_rect: RectI,
    pub card_rect: RectI,
    pub drag_strip_rect: RectI,
    pub hover_pill_rect: RectI,
    pub color_btn_rect: RectI,
    pub opacity_btn_rect: RectI,
    pub roll_up_btn_rect: RectI,
    pub hide_btn_rect: RectI,
    pub editor_rect: RectI,
    pub fold_size: i32,
}

/// Computes DPI-scaled card, push-pin, hover action pill, drag strip, fold, and editor regions.
pub fn compute_note_layout(
    client_width: i32,
    client_height: i32,
    dpi: u32,
    rolled_up: bool,
) -> NoteLayoutMetrics {
    let safe_dpi = if dpi == 0 { 96 } else { dpi };
    let width = client_width.max(0);
    let height = client_height.max(0);

    let border_thickness = scale_dip(2, safe_dpi).max(1);
    let resize_grip = scale_dip(6, safe_dpi).max(2);
    let corner_radius = scale_dip(12, safe_dpi);

    let card_top = scale_dip(10, safe_dpi);
    let card_inset_x = scale_dip(2, safe_dpi);
    let card_inset_bottom = scale_dip(2, safe_dpi);
    let card_right = (width - card_inset_x).max(card_inset_x);
    let card_bottom = (height - card_inset_bottom).max(card_top);
    let card_rect = RectI {
        left: card_inset_x,
        top: card_top,
        right: card_right,
        bottom: card_bottom,
    };

    let pin_w = scale_dip(16, safe_dpi);
    let pin_h = scale_dip(16, safe_dpi);
    let pin_left = (width - pin_w) / 2;
    let pin_rect = RectI {
        left: pin_left,
        top: 0,
        right: pin_left + pin_w,
        bottom: pin_h.min(height),
    };

    let btn_size = scale_dip(18, safe_dpi);
    let btn_gap = scale_dip(2, safe_dpi);
    let btn_margin_right = border_thickness + scale_dip(5, safe_dpi);
    let btn_top = if rolled_up {
        card_rect.top + (card_rect.height() - btn_size).max(0) / 2
    } else {
        card_rect.top + border_thickness + scale_dip(5, safe_dpi)
    };
    let btn_bottom = (btn_top + btn_size).min(card_rect.bottom);

    let hide_right = (card_rect.right - btn_margin_right).max(card_rect.left);
    let hide_btn_rect = RectI {
        left: (hide_right - btn_size).max(card_rect.left),
        top: btn_top.min(card_rect.bottom),
        right: hide_right,
        bottom: btn_bottom.max(btn_top.min(card_rect.bottom)),
    };

    let roll_right = (hide_btn_rect.left - btn_gap).max(card_rect.left);
    let roll_up_btn_rect = RectI {
        left: (roll_right - btn_size).max(card_rect.left),
        top: hide_btn_rect.top,
        right: roll_right,
        bottom: hide_btn_rect.bottom,
    };

    let opacity_right = (roll_up_btn_rect.left - btn_gap).max(card_rect.left);
    let opacity_btn_rect = RectI {
        left: (opacity_right - btn_size).max(card_rect.left),
        top: hide_btn_rect.top,
        right: opacity_right,
        bottom: hide_btn_rect.bottom,
    };

    let color_right = (opacity_btn_rect.left - btn_gap).max(card_rect.left);
    let color_btn_rect = RectI {
        left: (color_right - btn_size).max(card_rect.left),
        top: hide_btn_rect.top,
        right: color_right,
        bottom: hide_btn_rect.bottom,
    };

    let pill_pad_x = scale_dip(3, safe_dpi);
    let pill_pad_y = scale_dip(2, safe_dpi);
    let hover_pill_rect = RectI {
        left: (color_btn_rect.left - pill_pad_x).max(card_rect.left),
        top: (color_btn_rect.top - pill_pad_y).max(card_rect.top),
        right: (hide_btn_rect.right + pill_pad_x).min(card_rect.right),
        bottom: (hide_btn_rect.bottom + pill_pad_y).min(card_rect.bottom),
    };

    let drag_bottom = if rolled_up {
        card_rect.bottom
    } else {
        (card_rect.top + border_thickness + scale_dip(26, safe_dpi)).min(card_rect.bottom)
    };
    let drag_strip_rect = RectI {
        left: card_rect.left,
        top: card_rect.top,
        right: card_rect.right,
        bottom: drag_bottom,
    };

    let (fold_size, editor_rect) = if rolled_up {
        (
            0,
            RectI {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
        )
    } else {
        let fold = scale_dip(18, safe_dpi);
        let pad_x = border_thickness + scale_dip(10, safe_dpi);
        let pad_bottom = border_thickness + fold + scale_dip(2, safe_dpi);
        let ed_left = (card_rect.left + pad_x).min(card_rect.right);
        let ed_top = (drag_strip_rect.bottom + scale_dip(2, safe_dpi)).min(card_rect.bottom);
        let ed_right = (card_rect.right - pad_x).max(ed_left);
        let ed_bottom = (card_rect.bottom - pad_bottom).max(ed_top);
        (
            fold,
            RectI {
                left: ed_left,
                top: ed_top,
                right: ed_right,
                bottom: ed_bottom,
            },
        )
    };

    NoteLayoutMetrics {
        dpi: safe_dpi,
        client_width: width,
        client_height: height,
        border_thickness,
        resize_grip,
        corner_radius,
        pin_rect,
        card_rect,
        drag_strip_rect,
        hover_pill_rect,
        color_btn_rect,
        opacity_btn_rect,
        roll_up_btn_rect,
        hide_btn_rect,
        editor_rect,
        fold_size,
    }
}

/// Resolves the interaction zone for a client-space point `(x, y)`.
pub fn hit_test_note(layout: &NoteLayoutMetrics, x: i32, y: i32, rolled_up: bool) -> HitZone {
    if layout.hide_btn_rect.contains(x, y) {
        return HitZone::HideButton;
    }
    if layout.roll_up_btn_rect.contains(x, y) {
        return HitZone::RollUpButton;
    }
    if layout.opacity_btn_rect.contains(x, y) {
        return HitZone::OpacityButton;
    }
    if layout.color_btn_rect.contains(x, y) {
        return HitZone::ColorButton;
    }
    if layout.pin_rect.contains(x, y) {
        return HitZone::Drag;
    }
    if !layout.card_rect.contains(x, y) {
        return HitZone::None;
    }

    let near_left = x < layout.card_rect.left + layout.resize_grip;
    let near_right = x >= layout.card_rect.right - layout.resize_grip;
    let near_top = y < layout.card_rect.top + layout.resize_grip;
    let near_bottom = y >= layout.card_rect.bottom - layout.resize_grip;

    if rolled_up {
        if near_left {
            return HitZone::ResizeLeft;
        }
        if near_right {
            return HitZone::ResizeRight;
        }
    } else {
        match (near_left, near_right, near_top, near_bottom) {
            (true, _, true, _) => return HitZone::ResizeTopLeft,
            (_, true, true, _) => return HitZone::ResizeTopRight,
            (true, _, _, true) => return HitZone::ResizeBottomLeft,
            (_, true, _, true) => return HitZone::ResizeBottomRight,
            (true, _, _, _) => return HitZone::ResizeLeft,
            (_, true, _, _) => return HitZone::ResizeRight,
            (_, _, true, _) => return HitZone::ResizeTop,
            (_, _, _, true) => return HitZone::ResizeBottom,
            _ => {}
        }
    }

    if layout.drag_strip_rect.contains(x, y) {
        return HitZone::Drag;
    }

    HitZone::Interior
}

/// Returns true when hovering `(x, y)` should reveal the top-right hover action pill toolbar.
pub fn is_hover_reveal_zone(zone: HitZone) -> bool {
    matches!(
        zone,
        HitZone::Drag
            | HitZone::ColorButton
            | HitZone::OpacityButton
            | HitZone::RollUpButton
            | HitZone::HideButton
    )
}

/// Creates a DPI-scaled `Segoe UI` GDI font wrapped in [`OwnedHFont`].
pub fn create_ui_font(dpi: u32, point_size: i32, bold: bool) -> OwnedHFont {
    let safe_dpi = if dpi == 0 { 96 } else { dpi };
    let height = -((point_size as i64 * safe_dpi as i64 + 36) / 72) as i32;
    let weight = if bold { FW_BOLD.0 } else { FW_NORMAL.0 } as i32;
    let face = to_wide_null("Segoe UI");

    // SAFETY: `face` is a NUL-terminated UTF-16 string alive for the duration of `CreateFontW`.
    // Ownership of the returned `HFONT` is transferred immediately into `OwnedHFont`.
    let hfont = unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
            PCWSTR(face.as_ptr()),
        )
    };
    OwnedHFont(hfont)
}

/// Restores a previously selected GDI object when dropped so newly created objects are never
/// deleted while still selected into an `HDC`.
pub(crate) struct SelectedGdiObject {
    hdc: HDC,
    previous: HGDIOBJ,
}

impl SelectedGdiObject {
    pub(crate) fn select(hdc: HDC, object: HGDIOBJ) -> Self {
        // SAFETY: Caller ensures `hdc` is a valid device context and `object` is a valid GDI
        // object that outlives this guard.
        let previous = unsafe { SelectObject(hdc, object) };
        Self { hdc, previous }
    }
}

impl Drop for SelectedGdiObject {
    fn drop(&mut self) {
        if !self.previous.0.is_null() {
            // SAFETY: `self.hdc` is still valid while this guard drops, and `self.previous` was
            // returned by `SelectObject` on this same `hdc`.
            unsafe {
                let _ = SelectObject(self.hdc, self.previous);
            }
        }
    }
}

/// Paints the pastel pinned sticky note card, optional folded corner, push-pin, compact title,
/// and hover-only action pill toolbar using non-alpha GDI primitives for halo-free color keying.
#[allow(clippy::too_many_arguments)]
pub fn paint_pinned_note(
    hdc: HDC,
    layout: &NoteLayoutMetrics,
    title: &str,
    rolled_up: bool,
    show_hover_buttons: bool,
    hovered_zone: HitZone,
    palette: &PaperPalette,
    border_style: NoteBorderStyle,
) {
    if layout.client_width <= 0 || layout.client_height <= 0 {
        return;
    }

    let border_color = palette.border_colorref_for(border_style);
    let border_w = PaperPalette::border_thickness_for(border_style, layout.dpi);

    // SAFETY: `CreateSolidBrush` takes a plain `COLORREF` value; ownership transfers to RAII.
    let colorkey_brush = OwnedHBrush(unsafe { CreateSolidBrush(COLORKEY_TRANSPARENT) });
    let client_rc = RECT {
        left: 0,
        top: 0,
        right: layout.client_width,
        bottom: layout.client_height,
    };
    // SAFETY: `hdc` is a valid drawing DC, `client_rc` is valid on the stack, and
    // `colorkey_brush.0` is a valid brush alive for this call.
    unsafe {
        let _ = FillRect(hdc, &client_rc, colorkey_brush.0);
    }

    // SAFETY: Solid brush/pen constructors accept value parameters; ownership transfers to RAII.
    let paper_brush = OwnedHBrush(unsafe { CreateSolidBrush(palette.paper_colorref()) });
    // SAFETY: See above.
    let outline_pen = OwnedHPen(unsafe { CreatePen(PS_INSIDEFRAME, border_w, border_color) });
    // SAFETY: `GetStockObject(NULL_PEN)` returns a permanent stock object (must not be deleted).
    let null_pen = unsafe { GetStockObject(NULL_PEN) };

    // Card body.
    {
        let _brush_guard = SelectedGdiObject::select(hdc, paper_brush.0.into());
        let _pen_guard = SelectedGdiObject::select(hdc, outline_pen.0.into());
        let diameter = layout.corner_radius * 2;
        // SAFETY: `hdc` is valid with `paper_brush` and `outline_pen` selected.
        unsafe {
            let _ = RoundRect(
                hdc,
                layout.card_rect.left,
                layout.card_rect.top,
                layout.card_rect.right,
                layout.card_rect.bottom,
                diameter,
                diameter,
            );
        }
    }

    // Folded bottom-right paper corner (expanded state only).
    if !rolled_up && layout.fold_size > 0 {
        paint_folded_corner(
            hdc,
            layout,
            &colorkey_brush,
            null_pen,
            palette,
            border_color,
            border_w,
        );
    }

    // Rolled-up compact single-line title.
    if rolled_up {
        paint_rolled_up_title(hdc, layout, title);
    }

    // Hover-only top-right capsule pill toolbar (or subtle 3-dot affordance hint while resting).
    if show_hover_buttons {
        paint_hover_buttons(hdc, layout, hovered_zone, null_pen, palette, border_color);
    } else if !rolled_up {
        paint_subtle_toolbar_hint(hdc, layout, null_pen, palette);
    }

    // Protruding push-pin drawn last so it overlaps the top card border cleanly.
    paint_push_pin(hdc, layout, null_pen, palette, border_color, border_w);
}

#[derive(Hash, PartialEq, Eq)]
struct BubbleCacheKey {
    width: i32,
    height: i32,
    dpi: u32,
    paper_rgb: (u8, u8, u8),
    hover_rgb: (u8, u8, u8),
    outline_rgb: (u8, u8, u8),
    pin_head_rgb: (u8, u8, u8),
    classic: bool,
    hovered: bool,
}

thread_local! {
    static BUBBLE_PIXEL_CACHE: std::cell::RefCell<std::collections::HashMap<BubbleCacheKey, Vec<u8>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// Paints a sleek, minimalist floating circular pastel bubble displaying a crisp anti-aliased
/// sticky-note glyph (matching the macOS-inspired Live Preview bubble). Results are cached per
/// `(size, dpi, palette, hovered)` to avoid recomputing 4x4 supersampling on every repaint.
#[allow(clippy::too_many_arguments)]
pub fn paint_bubble_note(
    hdc: HDC,
    width: i32,
    height: i32,
    dpi: u32,
    palette: &PaperPalette,
    border_style: NoteBorderStyle,
    hovered: bool,
) {
    if width <= 0 || height <= 0 {
        return;
    }

    let safe_dpi = if dpi == 0 { 96 } else { dpi };
    let key = BubbleCacheKey {
        width,
        height,
        dpi: safe_dpi,
        paper_rgb: palette.paper_rgb,
        hover_rgb: palette.hover_rgb,
        outline_rgb: palette.outline_rgb,
        pin_head_rgb: palette.pin_head_rgb,
        classic: border_style == NoteBorderStyle::Classic,
        hovered,
    };

    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let blit_cached = |pixels: &[u8]| {
        // SAFETY: `hdc` is valid and `pixels` holds exactly `width * height * 4` bytes matching `bmi`.
        unsafe {
            let _ = StretchDIBits(
                hdc,
                0,
                0,
                width,
                height,
                0,
                0,
                width,
                height,
                Some(pixels.as_ptr().cast()),
                &bmi,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    };

    let hit = BUBBLE_PIXEL_CACHE.with(|cache| {
        if let Some(pixels) = cache.borrow().get(&key) {
            blit_cached(pixels);
            true
        } else {
            false
        }
    });
    if hit {
        return;
    }

    let key_r = (COLORKEY_TRANSPARENT.0 & 0xFF) as u8;
    let key_g = ((COLORKEY_TRANSPARENT.0 >> 8) & 0xFF) as u8;
    let key_b = ((COLORKEY_TRANSPARENT.0 >> 16) & 0xFF) as u8;

    let bg_rgb = if hovered {
        palette.hover_rgb
    } else {
        palette.paper_rgb
    };
    let accent_rgb = palette.pin_head_rgb;
    let outline_rgb = if hovered {
        blend_rgb(palette.pin_head_rgb, palette.outline_rgb, 0.45)
    } else if border_style == NoteBorderStyle::Classic {
        (0x48, 0x48, 0x48)
    } else {
        palette.outline_rgb
    };
    let line_rgb = (0x5E, 0x56, 0x4A);
    let highlight_rgb = (255u8, 255u8, 255u8);

    let w_usize = width as usize;
    let h_usize = height as usize;
    let mut pixels = vec![0u8; w_usize * h_usize * 4];

    let min_dim = width.min(height) as f32;
    let cx = width as f32 * 0.5;
    let cy = height as f32 * 0.5;
    let outer_r = (min_dim * 0.5 - 1.5).max(4.0);
    let border_thickness = (if hovered { 1.6 } else { 1.25 }) * (safe_dpi as f32 / 96.0).max(1.0);
    let inner_r = (outer_r - border_thickness).max(1.0);
    let spec_r = (inner_r - 1.4 * (safe_dpi as f32 / 96.0).max(1.0)).max(1.0);

    // Centered minimalist rounded sticky-note card glyph geometry.
    let card_size = outer_r * 0.96;
    let card_half = card_size * 0.5;
    let card_radius = (card_size * 0.22).max(2.0);
    let card_border = (1.1 * (safe_dpi as f32 / 96.0).max(1.0)).max(1.0);
    let hdr_pad = card_size * 0.11;
    let hdr_left = -card_half + hdr_pad;
    let hdr_right = card_half - hdr_pad;
    let hdr_top = -card_half + hdr_pad;
    let hdr_bottom = hdr_top + (card_size * 0.23).max(2.5);
    let hdr_radius = (hdr_bottom - hdr_top) * 0.36;

    let line_h = (card_size * 0.085).max(1.2);
    let line_r = line_h * 0.5;
    let l1_cy = card_half * 0.12;
    let l2_cy = card_half * 0.48;
    let l1_left = -card_half + card_size * 0.18;
    let l1_right = card_half - card_size * 0.18;
    let l2_left = l1_left;
    let l2_right = card_half - card_size * 0.34;

    const SAMPLES: usize = 4;
    let sample_offsets = [0.125f32, 0.375, 0.625, 0.875];
    let inv_total = 1.0 / (SAMPLES * SAMPLES) as f32;

    for y in 0..height {
        for x in 0..width {
            let idx = (y as usize * w_usize + x as usize) * 4;
            let px_c = x as f32 + 0.5;
            let py_c = y as f32 + 0.5;
            let dx_c = px_c - cx;
            let dy_c = py_c - cy;
            let dist_c = (dx_c * dx_c + dy_c * dy_c).sqrt();

            // Binary outer mask prevents magenta fringe with LWA_COLORKEY.
            if dist_c > outer_r {
                pixels[idx] = key_b;
                pixels[idx + 1] = key_g;
                pixels[idx + 2] = key_r;
                pixels[idx + 3] = 255;
                continue;
            }

            let mut acc_r = 0.0f32;
            let mut acc_g = 0.0f32;
            let mut acc_b = 0.0f32;

            for oy in &sample_offsets {
                for ox in &sample_offsets {
                    let sx = x as f32 + *ox - cx;
                    let sy = y as f32 + *oy - cy;
                    let d = (sx * sx + sy * sy).sqrt();

                    // Base pastel fill with subtle vertical top-light sheen.
                    let sheen_t = ((sy / outer_r) * -0.5 + 0.5).clamp(0.0, 1.0);
                    let mut col = blend_rgb(bg_rgb, highlight_rgb, sheen_t * if hovered { 0.22 } else { 0.14 });

                    // Soft thin outer ring.
                    if d >= inner_r {
                        col = outline_rgb;
                    } else if d >= spec_r - 0.8 && d <= spec_r {
                        // Delicate inner specular glass ring.
                        col = blend_rgb(col, highlight_rgb, 0.52);
                    }

                    // Minimalist sticky-note card shadow inside the bubble.
                    let sd_shadow = sdf_rounded_box(sx, sy - 1.2, card_half, card_half, card_radius);
                    if sd_shadow <= 0.0 {
                        col = blend_rgb(col, (0, 0, 0), 0.10);
                    }

                    // Rounded white card body with soft accent border.
                    let sd_card = sdf_rounded_box(sx, sy, card_half, card_half, card_radius);
                    if sd_card <= 0.0 {
                        col = if sd_card >= -card_border {
                            blend_rgb(accent_rgb, outline_rgb, 0.25)
                        } else {
                            blend_rgb(highlight_rgb, bg_rgb, 0.16)
                        };

                        // Accent top header bar inside the card.
                        let hdr_cx = (hdr_left + hdr_right) * 0.5;
                        let hdr_cy = (hdr_top + hdr_bottom) * 0.5;
                        let sd_hdr = sdf_rounded_box(
                            sx - hdr_cx,
                            sy - hdr_cy,
                            (hdr_right - hdr_left) * 0.5,
                            (hdr_bottom - hdr_top) * 0.5,
                            hdr_radius,
                        );
                        if sd_hdr <= 0.0 {
                            col = accent_rgb;
                        }

                        // Line 1.
                        let sd_l1 = sdf_rounded_box(
                            sx - (l1_left + l1_right) * 0.5,
                            sy - l1_cy,
                            (l1_right - l1_left) * 0.5,
                            line_h * 0.5,
                            line_r,
                        );
                        if sd_l1 <= 0.0 {
                            col = blend_rgb(col, line_rgb, 0.52);
                        }

                        // Line 2.
                        let sd_l2 = sdf_rounded_box(
                            sx - (l2_left + l2_right) * 0.5,
                            sy - l2_cy,
                            (l2_right - l2_left) * 0.5,
                            line_h * 0.5,
                            line_r,
                        );
                        if sd_l2 <= 0.0 {
                            col = blend_rgb(col, line_rgb, 0.42);
                        }
                    }

                    acc_r += col.0 as f32;
                    acc_g += col.1 as f32;
                    acc_b += col.2 as f32;
                }
            }

            pixels[idx] = (acc_b * inv_total).round().clamp(0.0, 255.0) as u8;
            pixels[idx + 1] = (acc_g * inv_total).round().clamp(0.0, 255.0) as u8;
            pixels[idx + 2] = (acc_r * inv_total).round().clamp(0.0, 255.0) as u8;
            pixels[idx + 3] = 255;
        }
    }

    blit_cached(&pixels);
    BUBBLE_PIXEL_CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        if map.len() > 32 {
            map.clear();
        }
        map.insert(key, pixels);
    });
}

fn paint_subtle_toolbar_hint(
    hdc: HDC,
    layout: &NoteLayoutMetrics,
    null_pen: HGDIOBJ,
    palette: &PaperPalette,
) {
    let pill = layout.hover_pill_rect;
    if pill.width() <= 16 || pill.height() <= 8 {
        return;
    }
    let hint_rgb = blend_rgb(palette.paper_rgb, palette.outline_rgb, 0.42);
    let hint_col = rgb_colorref(hint_rgb.0, hint_rgb.1, hint_rgb.2);
    // SAFETY: Creating solid brush for subtle 3-dot affordance hint; owned by RAII guard.
    let dot_brush = OwnedHBrush(unsafe { CreateSolidBrush(hint_col) });
    let r = scale_dip(2, layout.dpi).max(1);
    let step = scale_dip(6, layout.dpi).max(4);
    let cy = (pill.top + pill.bottom) / 2;
    let right_cx = pill.right - scale_dip(7, layout.dpi);

    let _bg = SelectedGdiObject::select(hdc, dot_brush.0.into());
    let _pg = SelectedGdiObject::select(hdc, null_pen);
    for i in 0..3 {
        let cx = right_cx - i * step;
        if cx - r < layout.pin_rect.right + 4 {
            break;
        }
        // SAFETY: `hdc` is valid with `dot_brush` and `null_pen` selected.
        unsafe {
            let _ = Ellipse(hdc, cx - r, cy - r, cx + r + 1, cy + r + 1);
        }
    }
}

fn sdf_rounded_box(px: f32, py: f32, half_w: f32, half_h: f32, radius: f32) -> f32 {
    let r = radius.min(half_w).min(half_h).max(0.0);
    let qx = px.abs() - (half_w - r);
    let qy = py.abs() - (half_h - r);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

fn blend_rgb(base: (u8, u8, u8), overlay: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let clamped = t.clamp(0.0, 1.0);
    let inv = 1.0 - clamped;
    (
        (base.0 as f32 * inv + overlay.0 as f32 * clamped).round() as u8,
        (base.1 as f32 * inv + overlay.1 as f32 * clamped).round() as u8,
        (base.2 as f32 * inv + overlay.2 as f32 * clamped).round() as u8,
    )
}

fn paint_folded_corner(
    hdc: HDC,
    layout: &NoteLayoutMetrics,
    colorkey_brush: &OwnedHBrush,
    null_pen: HGDIOBJ,
    palette: &PaperPalette,
    border_color: COLORREF,
    border_w: i32,
) {
    let half = border_w / 2;
    let r = layout.card_rect.right - half;
    let b = layout.card_rect.bottom - half;
    let f = layout
        .fold_size
        .min(layout.card_rect.width() / 3)
        .min(layout.card_rect.height() / 3);
    if f <= 2 {
        return;
    }

    let x0 = r - f;
    let y0 = b - f;

    let cutout = [
        POINT {
            x: x0,
            y: layout.card_rect.bottom + 1,
        },
        POINT {
            x: layout.card_rect.right + 1,
            y: y0,
        },
        POINT {
            x: layout.card_rect.right + 1,
            y: layout.card_rect.bottom + 1,
        },
    ];
    {
        let _brush_guard = SelectedGdiObject::select(hdc, colorkey_brush.0.into());
        let _pen_guard = SelectedGdiObject::select(hdc, null_pen);
        // SAFETY: `hdc` is valid and `cutout` is a 3-point stack slice.
        unsafe {
            let _ = Polygon(hdc, &cutout);
        }
    }

    // SAFETY: Creating solid brush/pen for the folded triangle; owned by RAII guards.
    let fold_brush = OwnedHBrush(unsafe { CreateSolidBrush(palette.fold_colorref()) });
    // SAFETY: See above.
    let fold_pen = OwnedHPen(unsafe { CreatePen(PS_SOLID, border_w, border_color) });
    let flap = [
        POINT { x: x0, y: b },
        POINT { x: x0, y: y0 },
        POINT { x: r, y: y0 },
    ];
    {
        let _brush_guard = SelectedGdiObject::select(hdc, fold_brush.0.into());
        let _pen_guard = SelectedGdiObject::select(hdc, fold_pen.0.into());
        // SAFETY: `hdc` is valid and `flap` is a 3-point stack slice.
        unsafe {
            let _ = Polygon(hdc, &flap);
        }
    }
}

fn paint_rolled_up_title(hdc: HDC, layout: &NoteLayoutMetrics, title: &str) {
    let font = create_ui_font(layout.dpi, 9, false);
    let _font_guard = SelectedGdiObject::select(hdc, font.0.into());

    let text_left = layout.card_rect.left + layout.border_thickness + scale_dip(10, layout.dpi);
    let text_right = (layout.color_btn_rect.left - scale_dip(6, layout.dpi)).max(text_left);
    let text_top = (layout.pin_rect.bottom - scale_dip(2, layout.dpi)).max(layout.card_rect.top);
    let text_bottom = (layout.card_rect.bottom - layout.border_thickness).max(text_top);
    let mut text_rc = RectI {
        left: text_left,
        top: text_top,
        right: text_right,
        bottom: text_bottom,
    }
    .to_rect();

    let mut wide: Vec<u16> = title.encode_utf16().collect();
    if wide.is_empty() {
        return;
    }

    // SAFETY: `hdc` is valid with `font` selected; `wide` and `text_rc` are valid mutable buffers.
    unsafe {
        let _ = SetBkMode(hdc, TRANSPARENT);
        let _ = SetTextColor(hdc, COLOR_TEXT);
        let _ = DrawTextW(
            hdc,
            &mut wide,
            &mut text_rc,
            DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }
}

fn paint_hover_buttons(
    hdc: HDC,
    layout: &NoteLayoutMetrics,
    hovered_zone: HitZone,
    null_pen: HGDIOBJ,
    palette: &PaperPalette,
    border_color: COLORREF,
) {
    let stroke = scale_dip(1, layout.dpi).max(1);
    // SAFETY: Creating capsule backdrop brush, hover brush, dot brush, and glyph pen wrapped in RAII.
    let pill_brush = OwnedHBrush(unsafe { CreateSolidBrush(palette.pill_bg_colorref()) });
    // SAFETY: See above.
    let pill_pen = OwnedHPen(unsafe { CreatePen(PS_INSIDEFRAME, stroke, border_color) });
    // SAFETY: See above.
    let hover_brush = OwnedHBrush(unsafe { CreateSolidBrush(palette.hover_colorref()) });
    // SAFETY: See above.
    let dot_brush = OwnedHBrush(unsafe { CreateSolidBrush(COLOR_OUTLINE) });
    // SAFETY: See above.
    let swatch_brush = OwnedHBrush(unsafe { CreateSolidBrush(palette.pin_head_colorref()) });
    // SAFETY: See above.
    let glyph_pen = OwnedHPen(unsafe { CreatePen(PS_SOLID, stroke, COLOR_OUTLINE) });
    // SAFETY: `GetStockObject(NULL_BRUSH)` returns a permanent stock object (must not be deleted).
    let null_brush = unsafe { GetStockObject(NULL_BRUSH) };

    let pill = layout.hover_pill_rect;
    if pill.width() > 8 && pill.height() > 8 {
        let r = pill.height();
        let _bg = SelectedGdiObject::select(hdc, pill_brush.0.into());
        let _pg = SelectedGdiObject::select(hdc, pill_pen.0.into());
        // SAFETY: `hdc` is valid with `pill_brush` and `pill_pen` selected.
        unsafe {
            let _ = RoundRect(hdc, pill.left, pill.top, pill.right, pill.bottom, r, r);
        }
    }

    let item_radius = scale_dip(6, layout.dpi);

    for (rect, zone) in [
        (layout.color_btn_rect, HitZone::ColorButton),
        (layout.opacity_btn_rect, HitZone::OpacityButton),
        (layout.roll_up_btn_rect, HitZone::RollUpButton),
        (layout.hide_btn_rect, HitZone::HideButton),
    ] {
        if rect.width() <= 4 || rect.height() <= 4 {
            continue;
        }
        if hovered_zone == zone {
            let _brush_guard = SelectedGdiObject::select(hdc, hover_brush.0.into());
            let _pen_guard = SelectedGdiObject::select(hdc, null_pen);
            // SAFETY: `hdc` is valid with `hover_brush` and `null_pen` selected.
            unsafe {
                let _ = RoundRect(
                    hdc,
                    rect.left,
                    rect.top,
                    rect.right,
                    rect.bottom,
                    item_radius,
                    item_radius,
                );
            }
        }

        let cx = (rect.left + rect.right) / 2;
        let cy = (rect.top + rect.bottom) / 2;
        let half = (rect.width().min(rect.height()) / 5).max(2);

        if zone == HitZone::ColorButton {
            let r = (rect.width().min(rect.height()) / 3).max(3);
            let _brush_guard = SelectedGdiObject::select(hdc, swatch_brush.0.into());
            let _pen_guard = SelectedGdiObject::select(hdc, glyph_pen.0.into());
            // SAFETY: `hdc` is valid with `swatch_brush` and `glyph_pen` selected.
            unsafe {
                let _ = Ellipse(hdc, cx - r, cy - r, cx + r + 1, cy + r + 1);
            }
        } else if zone == HitZone::OpacityButton {
            let bar_w = scale_dip(6, layout.dpi).max(4);
            let bar_h = scale_dip(11, layout.dpi).max(7);
            let left = cx - bar_w / 2;
            let top = cy - bar_h / 2;
            let right = left + bar_w;
            let bottom = top + bar_h;
            let bar_r = bar_w;
            {
                let _brush_guard = SelectedGdiObject::select(hdc, null_brush);
                let _pen_guard = SelectedGdiObject::select(hdc, glyph_pen.0.into());
                // SAFETY: `hdc` is valid with `null_brush` and `glyph_pen` selected.
                unsafe {
                    let _ = RoundRect(hdc, left, top, right, bottom, bar_r, bar_r);
                }
            }
            let fill_top = top + (bar_h * 45) / 100;
            let fill_rc = RECT {
                left: left + stroke,
                top: fill_top,
                right: (right - stroke).max(left + stroke + 1),
                bottom: (bottom - stroke).max(fill_top + 1),
            };
            {
                let _brush_guard = SelectedGdiObject::select(hdc, dot_brush.0.into());
                let _pen_guard = SelectedGdiObject::select(hdc, null_pen);
                // SAFETY: `hdc` is valid with `dot_brush` and `null_pen` selected.
                unsafe {
                    let _ = RoundRect(
                        hdc,
                        fill_rc.left,
                        fill_rc.top,
                        fill_rc.right,
                        fill_rc.bottom,
                        bar_r,
                        bar_r,
                    );
                }
            }
        } else if zone == HitZone::RollUpButton {
            let r = half.max(3);
            {
                let _brush_guard = SelectedGdiObject::select(hdc, null_brush);
                let _pen_guard = SelectedGdiObject::select(hdc, glyph_pen.0.into());
                // SAFETY: `hdc` is valid with `null_brush` and `glyph_pen` selected.
                unsafe {
                    let _ = Ellipse(hdc, cx - r, cy - r, cx + r + 1, cy + r + 1);
                }
            }
            let dot_r = (r / 2).max(1);
            {
                let _brush_guard = SelectedGdiObject::select(hdc, dot_brush.0.into());
                let _pen_guard = SelectedGdiObject::select(hdc, null_pen);
                // SAFETY: `hdc` is valid with `dot_brush` and `null_pen` selected.
                unsafe {
                    let _ = Ellipse(hdc, cx - dot_r, cy - dot_r, cx + dot_r + 1, cy + dot_r + 1);
                }
            }
        } else {
            let _pen_guard = SelectedGdiObject::select(hdc, glyph_pen.0.into());
            draw_line(hdc, cx - half, cy - half, cx + half + 1, cy + half + 1);
            draw_line(hdc, cx + half, cy - half, cx - half - 1, cy + half + 1);
        }
    }
}

fn paint_push_pin(
    hdc: HDC,
    layout: &NoteLayoutMetrics,
    null_pen: HGDIOBJ,
    palette: &PaperPalette,
    border_color: COLORREF,
    border_w: i32,
) {
    let cx = (layout.pin_rect.left + layout.pin_rect.right) / 2;
    let head_r = scale_dip(6, layout.dpi).max(4);
    let head_top = layout.pin_rect.top;
    let head_bottom = (head_top + head_r * 2).min(layout.pin_rect.bottom);
    let stem_bottom = (layout.pin_rect.bottom - scale_dip(1, layout.dpi)).max(head_bottom);

    let stem_width = scale_dip(2, layout.dpi).max(1);
    // SAFETY: Creating push-pin brushes and pens wrapped immediately in RAII types.
    let outline_pen = OwnedHPen(unsafe { CreatePen(PS_INSIDEFRAME, border_w, border_color) });
    // SAFETY: See above.
    let stem_pen = OwnedHPen(unsafe { CreatePen(PS_SOLID, stem_width, border_color) });
    // SAFETY: See above.
    let pin_brush = OwnedHBrush(unsafe { CreateSolidBrush(palette.pin_head_colorref()) });
    // SAFETY: See above.
    let highlight_brush =
        OwnedHBrush(unsafe { CreateSolidBrush(palette.pin_highlight_colorref()) });
    // SAFETY: See above.
    let pinhole_brush = OwnedHBrush(unsafe { CreateSolidBrush(border_color) });

    {
        let _pen_guard = SelectedGdiObject::select(hdc, stem_pen.0.into());
        draw_line(hdc, cx, (head_bottom - 1).max(head_top), cx, stem_bottom);
    }
    {
        let dot_r = scale_dip(2, layout.dpi).max(1);
        let _brush_guard = SelectedGdiObject::select(hdc, pinhole_brush.0.into());
        let _pen_guard = SelectedGdiObject::select(hdc, null_pen);
        // SAFETY: `hdc` is valid with `pinhole_brush` and `null_pen` selected.
        unsafe {
            let _ = Ellipse(
                hdc,
                cx - dot_r,
                stem_bottom - dot_r,
                cx + dot_r + 1,
                stem_bottom + dot_r,
            );
        }
    }

    {
        let _brush_guard = SelectedGdiObject::select(hdc, pin_brush.0.into());
        let _pen_guard = SelectedGdiObject::select(hdc, outline_pen.0.into());
        // SAFETY: `hdc` is valid with `pin_brush` and `outline_pen` selected.
        unsafe {
            let _ = Ellipse(hdc, cx - head_r, head_top, cx + head_r + 1, head_bottom + 1);
        }
    }

    {
        let hl_r = (head_r / 3).max(2);
        let hl_cx = cx - head_r / 3;
        let hl_cy = head_top + head_r * 2 / 3;
        let _brush_guard = SelectedGdiObject::select(hdc, highlight_brush.0.into());
        let _pen_guard = SelectedGdiObject::select(hdc, null_pen);
        // SAFETY: `hdc` is valid with `highlight_brush` and `null_pen` selected.
        unsafe {
            let _ = Ellipse(hdc, hl_cx - hl_r, hl_cy - hl_r, hl_cx + hl_r, hl_cy + hl_r);
        }
    }
}

fn draw_line(hdc: HDC, x1: i32, y1: i32, x2: i32, y2: i32) {
    // SAFETY: Caller ensures `hdc` is a valid device context with the desired pen selected.
    unsafe {
        let _ = MoveToEx(hdc, x1, y1, None);
        let _ = LineTo(hdc, x2, y2);
    }
}

#[cfg(test)]
mod tests {
    use rinotes_core::geometry::ROLLED_UP_HEIGHT_DIP;

    use super::*;

    #[test]
    fn layout_scales_cleanly_at_96_and_144_dpi() {
        let l96 = compute_note_layout(280, 260, 96, false);
        let l144 = compute_note_layout(420, 390, 144, false);

        assert_eq!(COLOR_PAPER_YELLOW, rgb_colorref(0xFF, 0xF6, 0xCC));
        assert_eq!(COLOR_PAPER_FOLD, rgb_colorref(0xE8, 0xD8, 0x9A));
        assert_eq!(COLOR_OUTLINE, rgb_colorref(0x3A, 0x3A, 0x3A));
        assert_eq!(COLOR_PIN_HEAD, rgb_colorref(0xF2, 0xB8, 0x4B));
        assert_eq!(COLOR_PIN_HIGHLIGHT, rgb_colorref(0xFF, 0xE0, 0x8A));
        assert_eq!(COLOR_TEXT, rgb_colorref(0x2B, 0x2B, 0x2B));
        assert_eq!(COLOR_HOVER_BG, rgb_colorref(0xF5, 0xE8, 0xB8));

        for layout in [&l96, &l144] {
            assert!(
                layout.pin_rect.top < layout.card_rect.top,
                "push-pin must protrude above card edge: {layout:?}"
            );
            assert!(layout.editor_rect.left > layout.card_rect.left);
            assert!(layout.editor_rect.top > layout.card_rect.top);
            assert!(layout.editor_rect.right < layout.card_rect.right);
            assert!(layout.editor_rect.bottom < layout.card_rect.bottom);
            assert!(layout.editor_rect.width() > 0);
            assert!(layout.editor_rect.height() > 0);
            assert!(layout.fold_size > 0);
        }

        let assert_approx_1_5x = |v96: i32, v144: i32, label: &str| {
            let expected = (v96 as f64) * 1.5;
            assert!(
                ((v144 as f64) - expected).abs() <= 1.5,
                "{label}: expected ~{expected}, got {v144} (base {v96})"
            );
        };

        assert_approx_1_5x(l96.border_thickness, l144.border_thickness, "border_thickness");
        assert_approx_1_5x(l96.resize_grip, l144.resize_grip, "resize_grip");
        assert_approx_1_5x(l96.corner_radius, l144.corner_radius, "corner_radius");
        assert_approx_1_5x(l96.fold_size, l144.fold_size, "fold_size");
        assert_approx_1_5x(l96.card_rect.top, l144.card_rect.top, "card_rect.top");
        assert_approx_1_5x(l96.pin_rect.width(), l144.pin_rect.width(), "pin_rect.width");
        assert_approx_1_5x(
            l96.pin_rect.height(),
            l144.pin_rect.height(),
            "pin_rect.height",
        );
        assert_approx_1_5x(
            l96.editor_rect.width(),
            l144.editor_rect.width(),
            "editor_rect.width",
        );
        assert_approx_1_5x(
            l96.editor_rect.height(),
            l144.editor_rect.height(),
            "editor_rect.height",
        );
    }

    #[test]
    fn rolled_up_layout_hides_editor_and_suppresses_vertical_resize() {
        let height = scale_dip(ROLLED_UP_HEIGHT_DIP, 96);
        let layout = compute_note_layout(280, height, 96, true);

        assert!(layout.editor_rect.width() == 0 || layout.editor_rect.height() == 0);
        assert_eq!(layout.fold_size, 0);
        assert!(layout.pin_rect.top < layout.card_rect.top);

        let mid_x = (layout.card_rect.left + layout.card_rect.right) / 2;
        let top_edge_away_from_pin = layout.card_rect.left + layout.resize_grip + 10;
        let bottom_y = layout.card_rect.bottom - 1;
        let top_y = layout.card_rect.top;

        for (x, y) in [
            (top_edge_away_from_pin, top_y),
            (mid_x, bottom_y),
            (layout.card_rect.left, top_y),
            (layout.card_rect.right - 1, top_y),
            (layout.card_rect.left, bottom_y),
            (layout.card_rect.right - 1, bottom_y),
        ] {
            let zone = hit_test_note(&layout, x, y, true);
            assert!(
                !matches!(
                    zone,
                    HitZone::ResizeTop
                        | HitZone::ResizeBottom
                        | HitZone::ResizeTopLeft
                        | HitZone::ResizeTopRight
                        | HitZone::ResizeBottomLeft
                        | HitZone::ResizeBottomRight
                ),
                "unexpected vertical resize zone {zone:?} at ({x}, {y})"
            );
        }

        let mid_y = (layout.card_rect.top + layout.card_rect.bottom) / 2;
        assert_eq!(
            hit_test_note(&layout, layout.card_rect.left, mid_y, true),
            HitZone::ResizeLeft
        );
        assert_eq!(
            hit_test_note(&layout, layout.card_rect.right - 1, mid_y, true),
            HitZone::ResizeRight
        );
    }

    #[test]
    fn hit_test_returns_expected_zones_for_pin_buttons_edges_and_outside() {
        let layout = compute_note_layout(280, 260, 96, false);

        // Pin -> Drag (even where pin protrudes above card_rect).
        let pin_cx = (layout.pin_rect.left + layout.pin_rect.right) / 2;
        assert_eq!(
            hit_test_note(&layout, pin_cx, layout.pin_rect.top, false),
            HitZone::Drag
        );

        // Hover action pill buttons (4 buttons).
        assert_eq!(
            hit_test_note(
                &layout,
                layout.hide_btn_rect.left + 1,
                layout.hide_btn_rect.top + 1,
                false
            ),
            HitZone::HideButton
        );
        assert_eq!(
            hit_test_note(
                &layout,
                layout.roll_up_btn_rect.left + 1,
                layout.roll_up_btn_rect.top + 1,
                false
            ),
            HitZone::RollUpButton
        );
        assert_eq!(
            hit_test_note(
                &layout,
                layout.opacity_btn_rect.left + 1,
                layout.opacity_btn_rect.top + 1,
                false
            ),
            HitZone::OpacityButton
        );
        assert_eq!(
            hit_test_note(
                &layout,
                layout.color_btn_rect.left + 1,
                layout.color_btn_rect.top + 1,
                false
            ),
            HitZone::ColorButton
        );
        assert!(is_hover_reveal_zone(HitZone::OpacityButton));
        assert!(is_hover_reveal_zone(HitZone::ColorButton));
        assert!(layout.color_btn_rect.left >= layout.pin_rect.right);
        assert!(layout.hover_pill_rect.left <= layout.color_btn_rect.left);
        assert!(layout.hover_pill_rect.right >= layout.hide_btn_rect.right);

        // Ensure 4 buttons do not overlap push-pin even at MIN_NOTE_WIDTH=200 at 96 & 144 DPI.
        let min96 = compute_note_layout(200, 150, 96, false);
        assert!(min96.color_btn_rect.left >= min96.pin_rect.right);
        let min144 = compute_note_layout(300, 225, 144, false);
        assert!(min144.color_btn_rect.left >= min144.pin_rect.right);

        // Transparent corners beside pin -> None.
        assert_eq!(hit_test_note(&layout, 0, 0, false), HitZone::None);
        assert_eq!(
            hit_test_note(&layout, layout.client_width - 1, 0, false),
            HitZone::None
        );

        // Drag strip (inside card, below top resize grip, away from buttons).
        let drag_x = layout.card_rect.left + layout.resize_grip + 10;
        let drag_y = layout.card_rect.top + layout.resize_grip + 4;
        assert_eq!(hit_test_note(&layout, drag_x, drag_y, false), HitZone::Drag);

        // Interior.
        let int_x = (layout.editor_rect.left + layout.editor_rect.right) / 2;
        let int_y = (layout.editor_rect.top + layout.editor_rect.bottom) / 2;
        assert_eq!(hit_test_note(&layout, int_x, int_y, false), HitZone::Interior);

        // All 8 resize edges & corners.
        let l = layout.card_rect.left;
        let r = layout.card_rect.right - 1;
        let t = layout.card_rect.top;
        let b = layout.card_rect.bottom - 1;
        let mid_x = (l + r) / 2;
        let mid_y = (t + b) / 2;

        assert_eq!(hit_test_note(&layout, l, t, false), HitZone::ResizeTopLeft);
        assert_eq!(hit_test_note(&layout, r, t, false), HitZone::ResizeTopRight);
        assert_eq!(hit_test_note(&layout, l, b, false), HitZone::ResizeBottomLeft);
        assert_eq!(
            hit_test_note(&layout, r, b, false),
            HitZone::ResizeBottomRight
        );
        assert_eq!(hit_test_note(&layout, l, mid_y, false), HitZone::ResizeLeft);
        assert_eq!(
            hit_test_note(&layout, r, mid_y, false),
            HitZone::ResizeRight
        );
        assert_eq!(
            hit_test_note(&layout, l + layout.resize_grip + 10, t, false),
            HitZone::ResizeTop
        );
        assert_eq!(hit_test_note(&layout, mid_x, b, false), HitZone::ResizeBottom);
    }

    #[test]
    fn paper_palette_resolves_all_five_themes_and_falls_back_to_yellow() {
        let yellow = PaperPalette::from_theme("pastel_yellow");
        assert_eq!(yellow.paper_colorref(), rgb_colorref(0xFF, 0xF6, 0xCC));
        assert_eq!(yellow.fold_colorref(), rgb_colorref(0xE8, 0xD8, 0x9A));
        assert_eq!(yellow.hover_colorref(), rgb_colorref(0xF5, 0xE8, 0xB8));
        assert_eq!(yellow.border_colorref(), rgb_colorref(0xE5, 0xD8, 0x9B));
        assert_eq!(yellow.pin_head_colorref(), rgb_colorref(0xF2, 0xB8, 0x4B));
        assert_eq!(
            yellow.pin_highlight_colorref(),
            rgb_colorref(0xFF, 0xE0, 0x8A)
        );

        let blue = PaperPalette::from_theme("pastel_blue");
        assert_eq!(blue.paper_colorref(), rgb_colorref(0xD2, 0xE3, 0xFC));
        assert_eq!(blue.fold_colorref(), rgb_colorref(0xAE, 0xCB, 0xFA));
        assert_eq!(blue.hover_colorref(), rgb_colorref(0xBD, 0xD7, 0xFA));
        assert_eq!(blue.border_colorref(), rgb_colorref(0xB3, 0xCE, 0xF7));
        assert_eq!(blue.pin_head_colorref(), rgb_colorref(0x5C, 0x9C, 0xE6));
        assert_eq!(
            blue.pin_highlight_colorref(),
            rgb_colorref(0x99, 0xC2, 0xF5)
        );

        let mint = PaperPalette::from_theme("pastel_mint");
        assert_eq!(mint.paper_colorref(), rgb_colorref(0xCC, 0xF5, 0xE8));
        assert_eq!(mint.fold_colorref(), rgb_colorref(0x9E, 0xE3, 0xCE));
        assert_eq!(mint.hover_colorref(), rgb_colorref(0xB5, 0xEC, 0xD9));
        assert_eq!(mint.border_colorref(), rgb_colorref(0xA6, 0xE3, 0xCF));
        assert_eq!(mint.pin_head_colorref(), rgb_colorref(0x3B, 0xB2, 0x8A));
        assert_eq!(
            mint.pin_highlight_colorref(),
            rgb_colorref(0x7A, 0xDB, 0xB9)
        );

        let pink = PaperPalette::from_theme("pastel_pink");
        assert_eq!(pink.paper_colorref(), rgb_colorref(0xFC, 0xE4, 0xEC));
        assert_eq!(pink.fold_colorref(), rgb_colorref(0xF4, 0xB8, 0xCB));
        assert_eq!(pink.hover_colorref(), rgb_colorref(0xF8, 0xD0, 0xDD));
        assert_eq!(pink.border_colorref(), rgb_colorref(0xF2, 0xC0, 0xD0));
        assert_eq!(pink.pin_head_colorref(), rgb_colorref(0xEC, 0x70, 0x9B));
        assert_eq!(
            pink.pin_highlight_colorref(),
            rgb_colorref(0xF7, 0xA6, 0xC1)
        );

        let white = PaperPalette::from_theme("pastel_white");
        assert_eq!(white.paper_colorref(), rgb_colorref(0xFF, 0xFF, 0xFF));
        assert_eq!(white.fold_colorref(), rgb_colorref(0xE5, 0xE7, 0xEB));
        assert_eq!(white.hover_colorref(), rgb_colorref(0xF1, 0xF3, 0xF4));
        assert_eq!(white.border_colorref(), rgb_colorref(0xDF, 0xE1, 0xE5));
        assert_eq!(white.pin_head_colorref(), rgb_colorref(0xF2, 0xB8, 0x4B));
        assert_eq!(
            white.pin_highlight_colorref(),
            rgb_colorref(0xFF, 0xE0, 0x8A)
        );

        assert_eq!(PaperPalette::from_theme("unknown_theme"), yellow);
        assert_eq!(
            yellow.border_colorref_for(NoteBorderStyle::SoftMac),
            yellow.outline_colorref()
        );
        assert_eq!(
            yellow.border_colorref_for(NoteBorderStyle::Classic),
            COLOR_OUTLINE
        );
        assert_eq!(
            PaperPalette::border_thickness_for(NoteBorderStyle::SoftMac, 96),
            1
        );
        assert_eq!(
            PaperPalette::border_thickness_for(NoteBorderStyle::Classic, 96),
            2
        );
    }

    #[test]
    fn next_theme_cycles_through_all_five_themes() {
        assert_eq!(next_theme("pastel_yellow"), "pastel_blue");
        assert_eq!(next_theme("pastel_blue"), "pastel_mint");
        assert_eq!(next_theme("pastel_mint"), "pastel_pink");
        assert_eq!(next_theme("pastel_pink"), "pastel_white");
        assert_eq!(next_theme("pastel_white"), "pastel_yellow");
        assert_eq!(next_theme("unknown"), "pastel_yellow");
    }

    #[test]
    fn blend_logo_on_rgb_blends_transparent_corner_and_preserves_center() {
        let bg = (0xFF, 0xF6, 0xCC);
        let blended = blend_logo_on_rgb(bg);
        assert_eq!(blended.len(), 64 * 64);

        let expected_bg = (bg.2 as u32) | ((bg.1 as u32) << 8) | ((bg.0 as u32) << 16);
        assert_eq!(blended[0], expected_bg);

        let center_idx = 32 * 64 + 32;
        let src_b = LOGO_64_BGRA[center_idx * 4];
        let src_g = LOGO_64_BGRA[center_idx * 4 + 1];
        let src_r = LOGO_64_BGRA[center_idx * 4 + 2];
        let src_a = LOGO_64_BGRA[center_idx * 4 + 3];
        assert!(src_a > 0, "center pixel of Concept 04 logo must be visible");
        let center_px = blended[center_idx];
        assert_ne!(center_px, expected_bg);
        if src_a == 255 {
            let expected_center = (src_b as u32) | ((src_g as u32) << 8) | ((src_r as u32) << 16);
            assert_eq!(center_px, expected_center);
        }
    }
}
