#![allow(dead_code)] // Temporary until Task C wires mgr_win.rs.

use rinotes_core::model::Visibility;
use rinotes_core::settings::AppSettings;
use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW,
    D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_LINE_JOIN_ROUND,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_QUADRATIC_BEZIER_SEGMENT, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE, D2D1CreateFactory,
    ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_ITALIC,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_METRICS, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP, DWriteCreateFactory, IDWriteFactory,
    IDWriteInlineObject, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::{HRESULT, Result, w};

use crate::mgr_layout::{
    CARD_RADIUS_DIP, CardItemLayout, LayoutMode, ManagerHit, NotesViewLayout, RectF,
    SettingsViewLayout, filter_chip_label,
};
use crate::theme::PaperPalette;

const D2DERR_RECREATE_TARGET: HRESULT = HRESULT(0x8899_000Cu32 as i32);

const BG_CANVAS: D2D1_COLOR_F = rgb(0xF8, 0xF9, 0xFA);
const BG_SURFACE: D2D1_COLOR_F = rgb(0xFF, 0xFF, 0xFF);
const BG_SEARCH: D2D1_COLOR_F = rgb(0xF1, 0xF3, 0xF4);
const BG_HOVER_NEUTRAL: D2D1_COLOR_F = rgb(0xEB, 0xEE, 0xF0);
const BG_PRESS_NEUTRAL: D2D1_COLOR_F = rgb(0xE0, 0xE3, 0xE7);
const BORDER_HAIRLINE: D2D1_COLOR_F = rgb(0xE5, 0xE7, 0xEB);
const BORDER_SUBTLE: D2D1_COLOR_F = rgb(0xDA, 0xDC, 0xE0);

const ACCENT_AMBER: D2D1_COLOR_F = rgb(0xFB, 0xBC, 0x04);
const ACCENT_AMBER_HOVER: D2D1_COLOR_F = rgb(0xF2, 0xB2, 0x00);
const ACCENT_AMBER_PRESS: D2D1_COLOR_F = rgb(0xE3, 0xA6, 0x00);
const ACCENT_AMBER_SOFT: D2D1_COLOR_F = rgb(0xFE, 0xF3, 0xC7);

const TEXT_PRIMARY: D2D1_COLOR_F = rgb(0x20, 0x21, 0x24);
const TEXT_BODY: D2D1_COLOR_F = rgb(0x4A, 0x4D, 0x51);
const TEXT_SECONDARY: D2D1_COLOR_F = rgb(0x5F, 0x63, 0x68);
const TEXT_MUTED: D2D1_COLOR_F = rgb(0x80, 0x86, 0x8B);

const SUCCESS_BG: D2D1_COLOR_F = rgb(0xE6, 0xF4, 0xEA);
const SUCCESS_FG: D2D1_COLOR_F = rgb(0x13, 0x73, 0x33);
const DOT_EXPANDED: D2D1_COLOR_F = rgb(0x18, 0x80, 0x38);
const DOT_ROLLED: D2D1_COLOR_F = rgb(0xE3, 0x74, 0x00);
const DOT_HIDDEN: D2D1_COLOR_F = rgb(0x80, 0x86, 0x8B);

const DANGER_BG: D2D1_COLOR_F = rgb(0xFC, 0xE8, 0xE6);
const DANGER_FG: D2D1_COLOR_F = rgb(0xC5, 0x22, 0x1F);

const ROADMAP_PILLS: [&str; 3] = ["Hình dạng giấy", "Độ trong suốt", "Checklist"];

const fn rgb(r: u8, g: u8, b: u8) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

const fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a,
    }
}

const fn palette_color(rgb_tuple: (u8, u8, u8)) -> D2D1_COLOR_F {
    rgb(rgb_tuple.0, rgb_tuple.1, rgb_tuple.2)
}

const fn to_d2d_rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

const fn rounded(r: RectF, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: to_d2d_rect(r),
        radiusX: radius,
        radiusY: radius,
    }
}

const fn pt(x: f32, y: f32) -> Vector2 {
    Vector2 { x, y }
}

/// Per-frame visual state supplied when painting the Notes view.
#[derive(Debug)]
pub struct NotesRenderState<'a> {
    pub filter: crate::mgr_layout::VisibilityFilter,
    pub layout_mode: LayoutMode,
    pub search_focused: bool,
    pub has_search_text: bool,
    pub quick_focused: bool,
    pub has_quick_text: bool,
    pub hover: &'a ManagerHit,
    pub pressed: &'a ManagerHit,
    pub hovered_card: Option<&'a str>,
    pub total_notes_count: usize,
}

/// Per-frame visual state supplied when painting the Settings view.
#[derive(Debug)]
pub struct SettingsRenderState<'a> {
    pub settings: &'a AppSettings,
    pub data_dir_display: &'a str,
    pub saved_badge_visible: bool,
    pub hover: &'a ManagerHit,
    pub pressed: &'a ManagerHit,
}

struct TextFormats {
    brand: IDWriteTextFormat,
    card_title: IDWriteTextFormat,
    card_body: IDWriteTextFormat,
    card_empty: IDWriteTextFormat,
    ui_regular: IDWriteTextFormat,
    ui_medium: IDWriteTextFormat,
    ui_semibold: IDWriteTextFormat,
    ui_small: IDWriteTextFormat,
    ui_small_center: IDWriteTextFormat,
    ui_semibold_center: IDWriteTextFormat,
    section_title: IDWriteTextFormat,
    empty_title: IDWriteTextFormat,
    empty_body: IDWriteTextFormat,
}

impl TextFormats {
    fn new(factory: &IDWriteFactory) -> Result<Self> {
        let make = |weight, style, size: f32, wrap, h_align, v_align, ellipsis| -> Result<IDWriteTextFormat> {
            // SAFETY: `factory` is a live DirectWrite factory; font family and locale are valid
            // NUL-terminated UTF-16 literals.
            let fmt = unsafe {
                factory.CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    weight,
                    style,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("vi-VN"),
                )?
            };
            // SAFETY: `fmt` is freshly constructed and valid for the duration of this call.
            unsafe {
                fmt.SetWordWrapping(wrap)?;
                fmt.SetTextAlignment(h_align)?;
                fmt.SetParagraphAlignment(v_align)?;
                if ellipsis {
                    let sign: IDWriteInlineObject = factory.CreateEllipsisTrimmingSign(&fmt)?;
                    let trimming = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    fmt.SetTrimming(&trimming, &sign)?;
                }
            }
            Ok(fmt)
        };

        Ok(Self {
            brand: make(
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                15.0,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?,
            card_title: make(
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                13.5,
                DWRITE_WORD_WRAPPING_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                true,
            )?,
            card_body: make(
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                12.0,
                DWRITE_WORD_WRAPPING_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                true,
            )?,
            card_empty: make(
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_ITALIC,
                12.0,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                true,
            )?,
            ui_regular: make(
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                12.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            ui_medium: make(
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_FONT_STYLE_NORMAL,
                12.0,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            ui_semibold: make(
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                12.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            ui_small: make(
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_FONT_STYLE_NORMAL,
                10.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            ui_small_center: make(
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_FONT_STYLE_NORMAL,
                11.0,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            ui_semibold_center: make(
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                12.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            section_title: make(
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                13.5,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                true,
            )?,
            empty_title: make(
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                15.0,
                DWRITE_WORD_WRAPPING_NO_WRAP,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                false,
            )?,
            empty_body: make(
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                12.5,
                DWRITE_WORD_WRAPPING_WRAP,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                false,
            )?,
        })
    }
}

/// Hardware-accelerated Direct2D + DirectWrite renderer for the RiNotes Manager & Settings UI.
pub struct D2dManagerRenderer {
    d2d_factory: ID2D1Factory,
    dwrite_factory: IDWriteFactory,
    round_stroke: ID2D1StrokeStyle,
    formats: TextFormats,
    rt: Option<ID2D1HwndRenderTarget>,
    brush: Option<ID2D1SolidColorBrush>,
    cached_hwnd: HWND,
    last_size: (u32, u32),
    last_dpi: u32,
}

impl D2dManagerRenderer {
    pub fn new() -> Result<Self> {
        // SAFETY: Creating a single-threaded Direct2D factory with default options.
        let d2d_factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        // SAFETY: Creating a shared DirectWrite factory.
        let dwrite_factory: IDWriteFactory =
            unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };

        let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 10.0,
            ..Default::default()
        };
        // SAFETY: `d2d_factory` is live and `stroke_props` is a valid stack struct with no dashes.
        let round_stroke = unsafe { d2d_factory.CreateStrokeStyle(&stroke_props, None)? };
        let formats = TextFormats::new(&dwrite_factory)?;

        Ok(Self {
            d2d_factory,
            dwrite_factory,
            round_stroke,
            formats,
            rt: None,
            brush: None,
            cached_hwnd: HWND::default(),
            last_size: (0, 0),
            last_dpi: 0,
        })
    }

    pub fn resize(&mut self, phys_w: u32, phys_h: u32, dpi: u32) {
        if let Some(rt) = &self.rt {
            let safe_dpi_u32 = dpi.max(96);
            let safe_size = (phys_w.max(1), phys_h.max(1));
            // SAFETY: `rt` is a valid live `ID2D1HwndRenderTarget` created by this renderer.
            unsafe {
                if self.last_dpi != safe_dpi_u32 {
                    let safe_dpi = safe_dpi_u32 as f32;
                    rt.SetDpi(safe_dpi, safe_dpi);
                    self.last_dpi = safe_dpi_u32;
                }
                if self.last_size != safe_size {
                    let size = D2D_SIZE_U {
                        width: safe_size.0,
                        height: safe_size.1,
                    };
                    if rt.Resize(&size).is_ok() {
                        self.last_size = safe_size;
                    }
                }
            }
        }
    }

    fn reset_target(&mut self) {
        self.rt = None;
        self.brush = None;
        self.last_size = (0, 0);
        self.last_dpi = 0;
    }

    pub fn paint_notes_view(
        &mut self,
        hwnd: HWND,
        phys_w: u32,
        phys_h: u32,
        dpi: u32,
        layout: &NotesViewLayout,
        state: &NotesRenderState<'_>,
    ) -> Result<()> {
        for attempt in 0..2 {
            let (rt, brush) = self.ensure_target(hwnd, phys_w, phys_h, dpi)?;
            // SAFETY: `rt` is valid and `BeginDraw`/`EndDraw` are strictly paired below.
            unsafe {
                rt.BeginDraw();
                rt.Clear(Some(&BG_CANVAS));
            }

            self.draw_notes_scene(&rt, &brush, layout, state);

            // SAFETY: Pairs the `BeginDraw` call directly above on the same `rt`.
            let end_res = unsafe { rt.EndDraw(None, None) };
            match end_res {
                Ok(()) => return Ok(()),
                Err(err) if err.code() == D2DERR_RECREATE_TARGET => {
                    self.reset_target();
                    if attempt == 1 {
                        return Err(err);
                    }
                }
                Err(err) => return Err(err),
            }
        }
        Ok(())
    }

    pub fn paint_settings_view(
        &mut self,
        hwnd: HWND,
        phys_w: u32,
        phys_h: u32,
        dpi: u32,
        layout: &SettingsViewLayout,
        state: &SettingsRenderState<'_>,
    ) -> Result<()> {
        for attempt in 0..2 {
            let (rt, brush) = self.ensure_target(hwnd, phys_w, phys_h, dpi)?;
            // SAFETY: `rt` is valid and `BeginDraw`/`EndDraw` are strictly paired below.
            unsafe {
                rt.BeginDraw();
                rt.Clear(Some(&BG_CANVAS));
            }

            self.draw_settings_scene(&rt, &brush, layout, state);

            // SAFETY: Pairs the `BeginDraw` call directly above on the same `rt`.
            let end_res = unsafe { rt.EndDraw(None, None) };
            match end_res {
                Ok(()) => return Ok(()),
                Err(err) if err.code() == D2DERR_RECREATE_TARGET => {
                    self.reset_target();
                    if attempt == 1 {
                        return Err(err);
                    }
                }
                Err(err) => return Err(err),
            }
        }
        Ok(())
    }

    fn ensure_target(
        &mut self,
        hwnd: HWND,
        phys_w: u32,
        phys_h: u32,
        dpi: u32,
    ) -> Result<(ID2D1HwndRenderTarget, ID2D1SolidColorBrush)> {
        if self.cached_hwnd != hwnd {
            self.reset_target();
            self.cached_hwnd = hwnd;
        }

        let safe_dpi_u32 = dpi.max(96);
        let safe_dpi = safe_dpi_u32 as f32;
        let safe_size = (phys_w.max(1), phys_h.max(1));
        let size = D2D_SIZE_U {
            width: safe_size.0,
            height: safe_size.1,
        };

        if self.rt.is_none() || self.brush.is_none() {
            let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                dpiX: safe_dpi,
                dpiY: safe_dpi,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: Default::default(),
            };
            let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd,
                pixelSize: size,
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            // SAFETY: `hwnd` is supplied by the owning `ManagerWindow` and remains alive while
            // rendering; `rt_props` and `hwnd_props` are valid stack structs.
            let rt = unsafe {
                self.d2d_factory
                    .CreateHwndRenderTarget(&rt_props, &hwnd_props)?
            };
            // SAFETY: Opaque BGRA target supports crisp ClearType text rendering.
            unsafe {
                rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE);
            }
            // SAFETY: `rt` is valid and `TEXT_PRIMARY` is a valid stack color.
            let brush = unsafe { rt.CreateSolidColorBrush(&TEXT_PRIMARY, None)? };
            self.rt = Some(rt);
            self.brush = Some(brush);
            self.last_size = safe_size;
            self.last_dpi = safe_dpi_u32;
        } else if let Some(rt) = &self.rt {
            // SAFETY: `rt` is valid and matches `hwnd`.
            unsafe {
                if self.last_dpi != safe_dpi_u32 {
                    rt.SetDpi(safe_dpi, safe_dpi);
                    self.last_dpi = safe_dpi_u32;
                }
                if self.last_size != safe_size && rt.Resize(&size).is_ok() {
                    self.last_size = safe_size;
                }
            }
        }

        Ok((
            self.rt.as_ref().expect("rt initialized").clone(),
            self.brush.as_ref().expect("brush initialized").clone(),
        ))
    }

    fn draw_notes_scene(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        layout: &NotesViewLayout,
        state: &NotesRenderState<'_>,
    ) {
        self.draw_notes_header(rt, brush, layout, state);
        self.draw_filter_strip(rt, brush, layout, state);

        // Clip scrolled card masonry cleanly to viewport_rect.
        let clip_rect = to_d2d_rect(layout.viewport_rect);
        // SAFETY: `PushAxisAlignedClip` is always paired with `PopAxisAlignedClip` below.
        unsafe {
            rt.PushAxisAlignedClip(&clip_rect, D2D1_ANTIALIAS_MODE_ALIASED);
        }
        if layout.cards.is_empty() {
            self.draw_empty_state(rt, brush, layout.viewport_rect, state.total_notes_count == 0);
        } else {
            for card in &layout.cards {
                if card.rect.bottom < layout.viewport_rect.top - 4.0
                    || card.rect.top > layout.viewport_rect.bottom + 4.0
                {
                    continue;
                }
                self.draw_note_card(rt, brush, card, state);
            }
        }
        // SAFETY: Matches `PushAxisAlignedClip` directly above.
        unsafe {
            rt.PopAxisAlignedClip();
        }

        self.draw_scrollbar(rt, brush, layout, state);
        self.draw_quick_bar(rt, brush, layout, state);
    }

    fn draw_notes_header(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        layout: &NotesViewLayout,
        state: &NotesRenderState<'_>,
    ) {
        fill_rect(rt, brush, layout.header_rect, BG_SURFACE);
        draw_line(
            rt,
            brush,
            0.0,
            layout.header_rect.bottom - 0.5,
            layout.width,
            layout.header_rect.bottom - 0.5,
            BORDER_HAIRLINE,
            1.0,
            None,
        );

        // Brand badge + wordmark.
        let badge = RectF::from_xywh(layout.brand_rect.left, layout.brand_rect.top + 2.0, 28.0, 28.0);
        fill_round_rect(rt, brush, badge, 7.0, ACCENT_AMBER);
        self.draw_lightbulb_icon(rt, brush, badge.center_x(), badge.center_y(), 1.0, BG_SURFACE);
        if layout.brand_rect.width() > 48.0 {
            let text_rect = RectF::new(
                badge.right + 8.0,
                layout.brand_rect.top,
                layout.brand_rect.right,
                layout.brand_rect.bottom,
            );
            self.draw_text(rt, brush, "RiNotes", &self.formats.brand, text_rect, TEXT_PRIMARY);
        }

        // Search pill.
        let pill_fill = if state.search_focused {
            BG_SURFACE
        } else {
            BG_SEARCH
        };
        fill_round_rect(rt, brush, layout.search_pill_rect, 10.0, pill_fill);
        if state.search_focused {
            stroke_round_rect(rt, brush, layout.search_pill_rect, 10.0, ACCENT_AMBER, 1.5);
        } else {
            stroke_round_rect(rt, brush, layout.search_pill_rect, 10.0, BORDER_HAIRLINE, 1.0);
        }

        let mag_x = layout.search_pill_rect.left + 17.0;
        let mag_y = layout.search_pill_rect.center_y();
        self.draw_magnifier(
            rt,
            brush,
            mag_x,
            mag_y,
            if state.search_focused {
                TEXT_PRIMARY
            } else {
                TEXT_SECONDARY
            },
        );

        if !state.has_search_text && !state.search_focused {
            self.draw_text(
                rt,
                brush,
                "Tìm kiếm ghi chú…",
                &self.formats.ui_regular,
                layout.search_edit_rect,
                TEXT_MUTED,
            );
        }

        if let Some(clear) = layout.search_clear_btn {
            let is_hover = *state.hover == ManagerHit::SearchClear;
            let is_press = *state.pressed == ManagerHit::SearchClear;
            if is_hover || is_press {
                fill_circle(
                    rt,
                    brush,
                    clear.center_x(),
                    clear.center_y(),
                    clear.width() * 0.5,
                    if is_press {
                        BG_PRESS_NEUTRAL
                    } else {
                        BG_HOVER_NEUTRAL
                    },
                );
            }
            self.draw_clear_x(rt, brush, clear.center_x(), clear.center_y(), 4.5, TEXT_SECONDARY);
        }

        // Layout toggle & settings buttons.
        self.draw_icon_button(
            rt,
            brush,
            layout.layout_toggle_btn,
            *state.hover == ManagerHit::LayoutToggle,
            *state.pressed == ManagerHit::LayoutToggle,
        );
        self.draw_layout_toggle_icon(
            rt,
            brush,
            layout.layout_toggle_btn.center_x(),
            layout.layout_toggle_btn.center_y(),
            state.layout_mode,
            TEXT_SECONDARY,
        );

        self.draw_icon_button(
            rt,
            brush,
            layout.settings_btn,
            *state.hover == ManagerHit::OpenSettings,
            *state.pressed == ManagerHit::OpenSettings,
        );
        self.draw_gear_icon(
            rt,
            brush,
            layout.settings_btn.center_x(),
            layout.settings_btn.center_y(),
            TEXT_SECONDARY,
        );
    }

    fn draw_filter_strip(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        layout: &NotesViewLayout,
        state: &NotesRenderState<'_>,
    ) {
        fill_rect(rt, brush, layout.filter_strip_rect, BG_CANVAS);
        draw_line(
            rt,
            brush,
            0.0,
            layout.filter_strip_rect.bottom - 0.5,
            layout.width,
            layout.filter_strip_rect.bottom - 0.5,
            BORDER_HAIRLINE,
            1.0,
            None,
        );

        for (filter, rect, count) in &layout.filter_chips {
            if rect.width() < 24.0 {
                continue;
            }
            let active = *filter == state.filter;
            let hit = ManagerHit::FilterChip(*filter);
            let hover = *state.hover == hit;
            let press = *state.pressed == hit;
            let fill = if active {
                ACCENT_AMBER_SOFT
            } else if press {
                BG_PRESS_NEUTRAL
            } else if hover {
                BG_HOVER_NEUTRAL
            } else {
                BG_SURFACE
            };
            let border = if active {
                ACCENT_AMBER
            } else {
                BORDER_HAIRLINE
            };
            let fg = if active {
                TEXT_PRIMARY
            } else {
                TEXT_SECONDARY
            };
            let radius = rect.height() * 0.5;
            fill_round_rect(rt, brush, *rect, radius, fill);
            stroke_round_rect(rt, brush, *rect, radius, border, 1.0);
            let text = format!("{} {}", filter_chip_label(*filter, layout.compact_filters), count);
            self.draw_text(rt, brush, &text, &self.formats.ui_small_center, *rect, fg);
        }

        for (rect, label, is_hide_all, hit) in [
            (layout.show_all_btn, "Hiện hết", false, ManagerHit::ShowAll),
            (layout.hide_all_btn, "Ẩn hết", true, ManagerHit::HideAll),
        ] {
            if rect.width() < 20.0 {
                continue;
            }
            let hover = *state.hover == hit;
            let press = *state.pressed == hit;
            let fill = if press {
                BG_PRESS_NEUTRAL
            } else if hover {
                BG_HOVER_NEUTRAL
            } else {
                BG_SURFACE
            };
            let radius = rect.height() * 0.5;
            fill_round_rect(rt, brush, rect, radius, fill);
            stroke_round_rect(rt, brush, rect, radius, BORDER_HAIRLINE, 1.0);
            if layout.compact_filters {
                self.draw_visibility_icon(
                    rt,
                    brush,
                    rect.center_x(),
                    rect.center_y(),
                    is_hide_all,
                    TEXT_SECONDARY,
                );
            } else {
                self.draw_text(rt, brush, label, &self.formats.ui_small_center, rect, TEXT_SECONDARY);
            }
        }
    }

    fn draw_note_card(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        card: &CardItemLayout,
        state: &NotesRenderState<'_>,
    ) {
        let palette = PaperPalette::from_theme(&card.theme);
        let is_card_hovered = state.hovered_card == Some(card.note_id.as_str());

        // Soft elevation shadow.
        let shadow_rect = RectF::from_xywh(
            card.rect.left,
            card.rect.top + if is_card_hovered { 2.0 } else { 1.0 },
            card.rect.width(),
            card.rect.height(),
        );
        fill_round_rect(
            rt,
            brush,
            shadow_rect,
            CARD_RADIUS_DIP,
            rgba(0, 0, 0, if is_card_hovered { 0.08 } else { 0.03 }),
        );

        // Card paper fill & border.
        fill_round_rect(
            rt,
            brush,
            card.rect,
            CARD_RADIUS_DIP,
            palette_color(palette.paper_rgb),
        );
        if is_card_hovered {
            stroke_round_rect(rt, brush, card.rect, CARD_RADIUS_DIP, rgba(0x20, 0x21, 0x24, 0.28), 1.5);
        } else {
            stroke_round_rect(
                rt,
                brush,
                card.rect,
                CARD_RADIUS_DIP,
                palette_color(palette.border_rgb),
                1.0,
            );
        }

        // Title & body preview.
        let text_left = card.rect.left + 14.0;
        let text_right = (card.rect.right - 14.0).max(text_left);
        let title_top = card.rect.top + 12.0;
        let content_bottom = (card.status_pill_rect.top - 8.0).max(title_top);

        if card.is_empty_note {
            let empty_rc = RectF::new(text_left, title_top + 2.0, text_right, content_bottom);
            self.draw_text(rt, brush, "Ghi chú trống", &self.formats.card_empty, empty_rc, TEXT_MUTED);
        } else {
            let title_h = 38.0_f32.min((content_bottom - title_top).max(0.0));
            let title_rc = RectF::new(text_left, title_top, text_right, title_top + title_h);
            let measured_h = self.draw_text_measured(
                rt,
                brush,
                &card.title,
                &self.formats.card_title,
                title_rc,
                TEXT_PRIMARY,
            );

            if !card.preview.is_empty() {
                let body_top = title_top + measured_h.clamp(16.0_f32.min(title_h), title_h) + 4.0;
                if body_top + 14.0 <= content_bottom {
                    let body_rc = RectF::new(text_left, body_top, text_right, content_bottom);
                    self.draw_text(
                        rt,
                        brush,
                        &card.preview,
                        &self.formats.card_body,
                        body_rc,
                        TEXT_BODY,
                    );
                }
            }
        }

        // Status pill (bottom-left).
        let (status_label, dot_color) = match card.visibility {
            Visibility::Expanded => ("Đang mở", DOT_EXPANDED),
            Visibility::RolledUp => ("Cuộn gọn", DOT_ROLLED),
            Visibility::Hidden => ("Đang ẩn", DOT_HIDDEN),
        };
        if card.status_pill_rect.width() >= 48.0 {
            let pill_r = card.status_pill_rect.height() * 0.5;
            fill_round_rect(rt, brush, card.status_pill_rect, pill_r, rgba(255, 255, 255, 0.72));
            fill_circle(
                rt,
                brush,
                card.status_pill_rect.left + 9.0,
                card.status_pill_rect.center_y(),
                3.2,
                dot_color,
            );
            let label_rc = RectF::new(
                card.status_pill_rect.left + 16.0,
                card.status_pill_rect.top,
                card.status_pill_rect.right - 4.0,
                card.status_pill_rect.bottom,
            );
            self.draw_text(rt, brush, status_label, &self.formats.ui_small, label_rc, TEXT_SECONDARY);
        }

        // Action buttons (bottom-right).
        let icon_alpha = if is_card_hovered { 1.0 } else { 0.62 };
        let color_hit = ManagerHit::CardColor(card.note_id.clone());
        let vis_hit = ManagerHit::CardToggleVisibility(card.note_id.clone());
        let del_hit = ManagerHit::CardDelete(card.note_id.clone());

        self.draw_card_action_bg(
            rt,
            brush,
            card.color_btn,
            *state.hover == color_hit,
            *state.pressed == color_hit,
            false,
        );
        self.draw_palette_icon(
            rt,
            brush,
            card.color_btn.center_x(),
            card.color_btn.center_y(),
            icon_alpha,
        );

        self.draw_card_action_bg(
            rt,
            brush,
            card.toggle_vis_btn,
            *state.hover == vis_hit,
            *state.pressed == vis_hit,
            false,
        );
        self.draw_visibility_icon(
            rt,
            brush,
            card.toggle_vis_btn.center_x(),
            card.toggle_vis_btn.center_y(),
            matches!(card.visibility, Visibility::Hidden),
            rgba(0x4A, 0x4D, 0x51, icon_alpha),
        );

        let del_hover = *state.hover == del_hit;
        let del_press = *state.pressed == del_hit;
        self.draw_card_action_bg(rt, brush, card.delete_btn, del_hover, del_press, true);
        self.draw_trash_icon(
            rt,
            brush,
            card.delete_btn.center_x(),
            card.delete_btn.center_y(),
            if del_hover || del_press {
                DANGER_FG
            } else {
                rgba(0x4A, 0x4D, 0x51, icon_alpha)
            },
        );
    }

    fn draw_empty_state(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        viewport: RectF,
        no_notes_at_all: bool,
    ) {
        let cx = viewport.center_x();
        let cy = viewport.center_y() - 16.0;
        fill_circle(rt, brush, cx, cy - 26.0, 26.0, ACCENT_AMBER_SOFT);
        self.draw_lightbulb_icon(rt, brush, cx, cy - 26.0, 1.55, ACCENT_AMBER_PRESS);

        let title = if no_notes_at_all {
            "Chưa có ghi chú nào"
        } else {
            "Không tìm thấy ghi chú phù hợp"
        };
        let subtitle = if no_notes_at_all {
            "Nhập nhanh ở thanh phía dưới hoặc nhấn \"+ Mới\" để ghim ghi chú đầu tiên."
        } else {
            "Thử từ khóa khác hoặc chuyển bộ lọc sang \"Tất cả\"."
        };
        let title_rc = RectF::from_xywh(viewport.left + 24.0, cy + 12.0, (viewport.width() - 48.0).max(0.0), 26.0);
        let sub_rc = RectF::from_xywh(viewport.left + 40.0, cy + 40.0, (viewport.width() - 80.0).max(0.0), 48.0);
        self.draw_text(rt, brush, title, &self.formats.empty_title, title_rc, TEXT_PRIMARY);
        self.draw_text(rt, brush, subtitle, &self.formats.empty_body, sub_rc, TEXT_SECONDARY);
    }

    fn draw_scrollbar(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        layout: &NotesViewLayout,
        state: &NotesRenderState<'_>,
    ) {
        let Some(thumb) = layout.scrollbar_thumb else {
            return;
        };
        let active = *state.hover == ManagerHit::ScrollbarThumb
            || *state.pressed == ManagerHit::ScrollbarThumb;
        fill_round_rect(
            rt,
            brush,
            thumb,
            thumb.width() * 0.5,
            if active {
                rgba(0x5F, 0x63, 0x68, 0.65)
            } else {
                rgba(0x80, 0x86, 0x8B, 0.36)
            },
        );
    }

    fn draw_quick_bar(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        layout: &NotesViewLayout,
        state: &NotesRenderState<'_>,
    ) {
        fill_rect(rt, brush, layout.quick_bar_rect, BG_SURFACE);
        draw_line(
            rt,
            brush,
            0.0,
            layout.quick_bar_rect.top + 0.5,
            layout.width,
            layout.quick_bar_rect.top + 0.5,
            BORDER_HAIRLINE,
            1.0,
            None,
        );

        let shadow_pill = RectF::from_xywh(
            layout.quick_pill_rect.left,
            layout.quick_pill_rect.top + 1.5,
            layout.quick_pill_rect.width(),
            layout.quick_pill_rect.height(),
        );
        fill_round_rect(rt, brush, shadow_pill, 12.0, rgba(0, 0, 0, 0.04));
        fill_round_rect(rt, brush, layout.quick_pill_rect, 12.0, BG_SURFACE);
        stroke_round_rect(
            rt,
            brush,
            layout.quick_pill_rect,
            12.0,
            if state.quick_focused {
                ACCENT_AMBER
            } else {
                BORDER_SUBTLE
            },
            if state.quick_focused { 1.5 } else { 1.0 },
        );

        if !state.has_quick_text && !state.quick_focused {
            self.draw_text(
                rt,
                brush,
                "Tạo ghi chú nhanh…",
                &self.formats.ui_regular,
                layout.quick_edit_rect,
                TEXT_MUTED,
            );
        }

        // Primary amber "+ Mới" CTA button.
        let cta_hover = *state.hover == ManagerHit::QuickNewNote;
        let cta_press = *state.pressed == ManagerHit::QuickNewNote;
        let cta_fill = if cta_press {
            ACCENT_AMBER_PRESS
        } else if cta_hover {
            ACCENT_AMBER_HOVER
        } else {
            ACCENT_AMBER
        };
        let cta_r = layout.new_note_cta_btn.height() * 0.5;
        fill_round_rect(rt, brush, layout.new_note_cta_btn, cta_r, cta_fill);
        self.draw_text(
            rt,
            brush,
            "+ Mới",
            &self.formats.ui_semibold_center,
            layout.new_note_cta_btn,
            TEXT_PRIMARY,
        );
    }

    fn draw_settings_scene(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        layout: &SettingsViewLayout,
        state: &SettingsRenderState<'_>,
    ) {
        // Header.
        fill_rect(rt, brush, layout.header_rect, BG_SURFACE);
        draw_line(
            rt,
            brush,
            0.0,
            layout.header_rect.bottom - 0.5,
            layout.width,
            layout.header_rect.bottom - 0.5,
            BORDER_HAIRLINE,
            1.0,
            None,
        );

        let back_hover = *state.hover == ManagerHit::BackToNotes;
        let back_press = *state.pressed == ManagerHit::BackToNotes;
        let back_fill = if back_press {
            BG_PRESS_NEUTRAL
        } else if back_hover {
            BG_HOVER_NEUTRAL
        } else {
            BG_SEARCH
        };
        fill_round_rect(rt, brush, layout.back_btn, 16.0, back_fill);
        self.draw_back_arrow(rt, brush, layout.back_btn.left + 16.0, layout.back_btn.center_y(), TEXT_PRIMARY);
        let back_text_rc = RectF::new(
            layout.back_btn.left + 26.0,
            layout.back_btn.top,
            layout.back_btn.right - 8.0,
            layout.back_btn.bottom,
        );
        self.draw_text(rt, brush, "Ghi chú", &self.formats.ui_semibold, back_text_rc, TEXT_PRIMARY);

        let title_rc = RectF::new(
            layout.back_btn.right + 12.0,
            0.0,
            (layout.saved_badge_rect.left - 12.0).max(layout.back_btn.right + 12.0),
            layout.header_rect.height(),
        );
        self.draw_text(rt, brush, "Cài đặt", &self.formats.brand, title_rc, TEXT_PRIMARY);

        if state.saved_badge_visible {
            fill_round_rect(rt, brush, layout.saved_badge_rect, 14.0, SUCCESS_BG);
            self.draw_checkmark(
                rt,
                brush,
                layout.saved_badge_rect.right - 16.0,
                layout.saved_badge_rect.center_y(),
                4.0,
                SUCCESS_FG,
            );
            let badge_rc = RectF::new(
                layout.saved_badge_rect.left + 10.0,
                layout.saved_badge_rect.top,
                layout.saved_badge_rect.right - 22.0,
                layout.saved_badge_rect.bottom,
            );
            self.draw_text(rt, brush, "Đã lưu", &self.formats.ui_small_center, badge_rc, SUCCESS_FG);
        }

        // Card 1: Size steppers.
        self.draw_settings_card(rt, brush, layout.size_card_rect, "Kích thước ghi chú mới");
        self.draw_stepper_row(
            rt,
            brush,
            RectF::new(
                layout.size_card_rect.left + 18.0,
                layout.width_minus_btn.top,
                layout.width_minus_btn.left - 8.0,
                layout.width_minus_btn.bottom,
            ),
            "Chiều rộng mặc định (px)",
            &state.settings.default_width.to_string(),
            layout.width_minus_btn,
            layout.width_value_rect,
            layout.width_plus_btn,
            ManagerHit::SettingWidthMinus,
            ManagerHit::SettingWidthPlus,
            state,
        );
        self.draw_stepper_row(
            rt,
            brush,
            RectF::new(
                layout.size_card_rect.left + 18.0,
                layout.height_minus_btn.top,
                layout.height_minus_btn.left - 8.0,
                layout.height_minus_btn.bottom,
            ),
            "Chiều cao mặc định (px)",
            &state.settings.default_height.to_string(),
            layout.height_minus_btn,
            layout.height_value_rect,
            layout.height_plus_btn,
            ManagerHit::SettingHeightMinus,
            ManagerHit::SettingHeightPlus,
            state,
        );

        // Card 2: Theme swatches.
        self.draw_settings_card(rt, brush, layout.theme_card_rect, "Màu giấy mặc định");
        for (theme_id, rect) in &layout.theme_swatches {
            let pal = PaperPalette::from_theme(theme_id);
            let selected = state.settings.default_style.theme == *theme_id;
            let hit = ManagerHit::SettingTheme(theme_id.clone());
            let hover = *state.hover == hit;
            let cx = rect.center_x();
            let cy = rect.center_y();
            let r = rect.width() * 0.5;
            if selected || hover {
                stroke_circle(
                    rt,
                    brush,
                    cx,
                    cy,
                    r + 2.5,
                    if selected { ACCENT_AMBER } else { BORDER_SUBTLE },
                    if selected { 2.0 } else { 1.5 },
                );
            }
            fill_circle(rt, brush, cx, cy, r, palette_color(pal.paper_rgb));
            stroke_circle(rt, brush, cx, cy, r, palette_color(pal.border_rgb), 1.0);
            if selected {
                self.draw_checkmark(rt, brush, cx, cy, 5.5, TEXT_PRIMARY);
            }
        }

        // Card 3: Display behavior.
        self.draw_settings_card(rt, brush, layout.behavior_card_rect, "Hành vi hiển thị");
        let label_rc = RectF::new(
            layout.behavior_card_rect.left + 18.0,
            layout.always_on_top_toggle_rect.top,
            (layout.always_on_top_toggle_rect.left - 12.0).max(layout.behavior_card_rect.left + 18.0),
            layout.always_on_top_toggle_rect.bottom,
        );
        self.draw_text(
            rt,
            brush,
            "Luôn ghim trên cùng màn hình",
            &self.formats.ui_regular,
            label_rc,
            TEXT_BODY,
        );
        let on = state.settings.default_always_on_top;
        let toggle = layout.always_on_top_toggle_rect;
        fill_round_rect(
            rt,
            brush,
            toggle,
            toggle.height() * 0.5,
            if on { ACCENT_AMBER } else { BORDER_SUBTLE },
        );
        let thumb_r = toggle.height() * 0.5 - 3.0;
        let thumb_x = if on {
            toggle.right - 3.0 - thumb_r
        } else {
            toggle.left + 3.0 + thumb_r
        };
        fill_circle(rt, brush, thumb_x, toggle.center_y(), thumb_r, BG_SURFACE);

        // Card 4: Storage & Roadmap.
        self.draw_settings_card(rt, brush, layout.storage_card_rect, "Lưu trữ & Lộ trình");
        let dir_rc = RectF::new(
            layout.storage_card_rect.left + 18.0,
            layout.storage_card_rect.top + 36.0,
            layout.storage_card_rect.right - 18.0,
            layout.storage_card_rect.top + 56.0,
        );
        self.draw_text(
            rt,
            brush,
            state.data_dir_display,
            &self.formats.ui_medium,
            dir_rc,
            TEXT_SECONDARY,
        );

        let mut pill_x = layout.storage_card_rect.left + 18.0;
        let pill_y = layout.storage_card_rect.top + 64.0;
        for label in ROADMAP_PILLS {
            let pw = label.chars().count() as f32 * 6.4 + 20.0;
            let prc = RectF::from_xywh(pill_x, pill_y, pw, 24.0);
            if prc.right <= layout.storage_card_rect.right - 12.0 {
                fill_round_rect(rt, brush, prc, 12.0, BG_SEARCH);
                self.draw_text(rt, brush, label, &self.formats.ui_small_center, prc, TEXT_MUTED);
            }
            pill_x = prc.right + 8.0;
        }
    }

    fn draw_settings_card(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: RectF,
        title: &str,
    ) {
        let shadow = RectF::from_xywh(rect.left, rect.top + 1.0, rect.width(), rect.height());
        fill_round_rect(rt, brush, shadow, CARD_RADIUS_DIP, rgba(0, 0, 0, 0.03));
        fill_round_rect(rt, brush, rect, CARD_RADIUS_DIP, BG_SURFACE);
        stroke_round_rect(rt, brush, rect, CARD_RADIUS_DIP, BORDER_HAIRLINE, 1.0);
        let title_rc = RectF::new(rect.left + 18.0, rect.top + 10.0, rect.right - 18.0, rect.top + 30.0);
        self.draw_text(rt, brush, title, &self.formats.section_title, title_rc, TEXT_PRIMARY);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_stepper_row(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        label_rc: RectF,
        label: &str,
        value: &str,
        minus_rc: RectF,
        val_rc: RectF,
        plus_rc: RectF,
        minus_hit: ManagerHit,
        plus_hit: ManagerHit,
        state: &SettingsRenderState<'_>,
    ) {
        self.draw_text(rt, brush, label, &self.formats.ui_regular, label_rc, TEXT_BODY);
        self.draw_stepper_button(
            rt,
            brush,
            minus_rc,
            false,
            *state.hover == minus_hit,
            *state.pressed == minus_hit,
        );
        fill_round_rect(rt, brush, val_rc, 8.0, BG_SEARCH);
        self.draw_text(rt, brush, value, &self.formats.ui_semibold_center, val_rc, TEXT_PRIMARY);
        self.draw_stepper_button(
            rt,
            brush,
            plus_rc,
            true,
            *state.hover == plus_hit,
            *state.pressed == plus_hit,
        );
    }

    fn draw_stepper_button(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: RectF,
        is_plus: bool,
        hover: bool,
        press: bool,
    ) {
        let fill = if press {
            BG_PRESS_NEUTRAL
        } else if hover {
            BG_HOVER_NEUTRAL
        } else {
            BG_SURFACE
        };
        fill_round_rect(rt, brush, rect, 8.0, fill);
        stroke_round_rect(rt, brush, rect, 8.0, BORDER_SUBTLE, 1.0);
        let cx = rect.center_x();
        let cy = rect.center_y();
        draw_line(rt, brush, cx - 5.0, cy, cx + 5.0, cy, TEXT_PRIMARY, 1.6, Some(&self.round_stroke));
        if is_plus {
            draw_line(rt, brush, cx, cy - 5.0, cx, cy + 5.0, TEXT_PRIMARY, 1.6, Some(&self.round_stroke));
        }
    }

    fn draw_icon_button(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: RectF,
        hover: bool,
        press: bool,
    ) {
        if hover || press {
            fill_circle(
                rt,
                brush,
                rect.center_x(),
                rect.center_y(),
                rect.width() * 0.5,
                if press {
                    BG_PRESS_NEUTRAL
                } else {
                    BG_HOVER_NEUTRAL
                },
            );
        }
    }

    fn draw_card_action_bg(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: RectF,
        hover: bool,
        press: bool,
        danger: bool,
    ) {
        if hover || press {
            let color = if danger {
                if press {
                    rgba(0xC5, 0x22, 0x1F, 0.22)
                } else {
                    DANGER_BG
                }
            } else if press {
                rgba(0, 0, 0, 0.14)
            } else {
                rgba(0, 0, 0, 0.08)
            };
            fill_circle(rt, brush, rect.center_x(), rect.center_y(), rect.width() * 0.5, color);
        }
    }

    fn draw_text(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        text: &str,
        format: &IDWriteTextFormat,
        rect: RectF,
        color: D2D1_COLOR_F,
    ) {
        let _ = self.draw_text_measured(rt, brush, text, format, rect, color);
    }

    fn draw_text_measured(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        text: &str,
        format: &IDWriteTextFormat,
        rect: RectF,
        color: D2D1_COLOR_F,
    ) -> f32 {
        if rect.width() <= 0.5 || rect.height() <= 0.5 || text.is_empty() {
            return 0.0;
        }
        let utf16: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: `dwrite_factory` and `format` are live; `utf16` lives across all calls below.
        let Ok(layout) = (unsafe {
            self.dwrite_factory
                .CreateTextLayout(&utf16, format, rect.width(), rect.height())
        }) else {
            return 0.0;
        };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: `layout` is valid and `metrics` is a writable stack struct.
        let measured_h = unsafe {
            if layout.GetMetrics(&mut metrics).is_ok() {
                metrics.height
            } else {
                0.0
            }
        };
        // SAFETY: `rt`, `brush`, and `layout` are valid; `D2D1_DRAW_TEXT_OPTIONS_CLIP` bounds
        // glyphs cleanly to `rect`.
        unsafe {
            brush.SetColor(&color);
            rt.DrawTextLayout(
                pt(rect.left, rect.top),
                &layout,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
        measured_h
    }

    fn draw_lightbulb_icon(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        scale: f32,
        color: D2D1_COLOR_F,
    ) {
        let s = scale;
        stroke_circle(rt, brush, cx, cy - 2.0 * s, 5.2 * s, color, 1.7 * s);
        draw_line(
            rt,
            brush,
            cx - 2.6 * s,
            cy + 4.8 * s,
            cx + 2.6 * s,
            cy + 4.8 * s,
            color,
            1.6 * s,
            Some(&self.round_stroke),
        );
        draw_line(
            rt,
            brush,
            cx - 1.8 * s,
            cy + 7.2 * s,
            cx + 1.8 * s,
            cy + 7.2 * s,
            color,
            1.5 * s,
            Some(&self.round_stroke),
        );
    }

    fn draw_magnifier(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        color: D2D1_COLOR_F,
    ) {
        stroke_circle(rt, brush, cx - 1.5, cy - 1.5, 5.2, color, 1.6);
        draw_line(rt, brush, cx + 2.3, cy + 2.3, cx + 6.0, cy + 6.0, color, 1.7, Some(&self.round_stroke));
    }

    fn draw_clear_x(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        r: f32,
        color: D2D1_COLOR_F,
    ) {
        draw_line(rt, brush, cx - r, cy - r, cx + r, cy + r, color, 1.6, Some(&self.round_stroke));
        draw_line(rt, brush, cx + r, cy - r, cx - r, cy + r, color, 1.6, Some(&self.round_stroke));
    }

    fn draw_layout_toggle_icon(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        current_mode: LayoutMode,
        color: D2D1_COLOR_F,
    ) {
        match current_mode {
            // In Grid mode, icon shows stacked list bars (click switches to List).
            LayoutMode::Grid => {
                for dy in [-5.0, 0.0, 5.0] {
                    let row = RectF::from_xywh(cx - 7.0, cy + dy - 1.4, 14.0, 2.8);
                    fill_round_rect(rt, brush, row, 1.4, color);
                }
            }
            // In List mode, icon shows 2x2 tiles (click switches to Grid).
            LayoutMode::List => {
                for (dx, dy) in [(-6.5, -6.5), (1.0, -6.5), (-6.5, 1.0), (1.0, 1.0)] {
                    let tile = RectF::from_xywh(cx + dx, cy + dy, 5.5, 5.5);
                    stroke_round_rect(rt, brush, tile, 1.4, color, 1.5);
                }
            }
        }
    }

    fn draw_gear_icon(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        color: D2D1_COLOR_F,
    ) {
        stroke_circle(rt, brush, cx, cy, 4.8, color, 1.7);
        stroke_circle(rt, brush, cx, cy, 2.0, color, 1.3);
        for i in 0..8 {
            let angle = (i as f32) * std::f32::consts::FRAC_PI_4;
            let (sin_a, cos_a) = angle.sin_cos();
            draw_line(
                rt,
                brush,
                cx + cos_a * 5.2,
                cy + sin_a * 5.2,
                cx + cos_a * 7.6,
                cy + sin_a * 7.6,
                color,
                1.8,
                Some(&self.round_stroke),
            );
        }
    }

    fn draw_back_arrow(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        color: D2D1_COLOR_F,
    ) {
        draw_line(rt, brush, cx - 5.0, cy, cx + 5.0, cy, color, 1.7, Some(&self.round_stroke));
        draw_line(rt, brush, cx - 5.0, cy, cx - 0.8, cy - 4.2, color, 1.7, Some(&self.round_stroke));
        draw_line(rt, brush, cx - 5.0, cy, cx - 0.8, cy + 4.2, color, 1.7, Some(&self.round_stroke));
    }

    fn draw_palette_icon(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        alpha: f32,
    ) {
        stroke_circle(rt, brush, cx, cy, 6.2, rgba(0x4A, 0x4D, 0x51, alpha), 1.35);
        fill_circle(rt, brush, cx - 2.3, cy - 1.6, 1.45, rgba(0xFB, 0xBC, 0x04, alpha));
        fill_circle(rt, brush, cx + 2.2, cy - 1.5, 1.45, rgba(0x5C, 0x9C, 0xE6, alpha));
        fill_circle(rt, brush, cx + 0.0, cy + 2.4, 1.45, rgba(0xEC, 0x70, 0x9B, alpha));
    }

    fn draw_visibility_icon(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        hidden: bool,
        color: D2D1_COLOR_F,
    ) {
        // Almond eye contour via ID2D1PathGeometry quadratic curves.
        // SAFETY: `self.d2d_factory` is live and produces an owned `ID2D1PathGeometry`.
        if let Ok(geom) = unsafe { self.d2d_factory.CreatePathGeometry() }
            // SAFETY: `geom` is freshly created and its returned sink is closed before drawing.
            && let Ok(sink) = unsafe { geom.Open() }
        {
            // SAFETY: Valid open sink matching figure begin/end and close lifecycle.
            unsafe {
                sink.BeginFigure(pt(cx - 7.0, cy), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                    point1: pt(cx, cy - 5.6),
                    point2: pt(cx + 7.0, cy),
                });
                sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                    point1: pt(cx, cy + 5.6),
                    point2: pt(cx - 7.0, cy),
                });
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                let _ = sink.Close();
                brush.SetColor(&color);
                rt.DrawGeometry(&geom, brush, 1.35, Some(&self.round_stroke));
            }
        }
        fill_circle(rt, brush, cx, cy, 2.0, color);
        if hidden {
            draw_line(rt, brush, cx - 6.0, cy + 5.2, cx + 6.0, cy - 5.2, color, 1.5, Some(&self.round_stroke));
        }
    }

    fn draw_trash_icon(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        color: D2D1_COLOR_F,
    ) {
        // Top lid and handle.
        draw_line(rt, brush, cx - 5.5, cy - 3.6, cx + 5.5, cy - 3.6, color, 1.4, Some(&self.round_stroke));
        draw_line(rt, brush, cx - 2.0, cy - 5.6, cx + 2.0, cy - 5.6, color, 1.4, Some(&self.round_stroke));
        // Tapered bin outline.
        // SAFETY: `self.d2d_factory` is live and produces an owned `ID2D1PathGeometry`.
        if let Ok(geom) = unsafe { self.d2d_factory.CreatePathGeometry() }
            // SAFETY: `geom` is freshly created and its returned sink is closed before drawing.
            && let Ok(sink) = unsafe { geom.Open() }
        {
            // SAFETY: Valid open sink with balanced BeginFigure/EndFigure/Close calls.
            unsafe {
                sink.BeginFigure(pt(cx - 4.2, cy - 3.2), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddLines(&[
                    pt(cx - 3.4, cy + 5.6),
                    pt(cx + 3.4, cy + 5.6),
                    pt(cx + 4.2, cy - 3.2),
                ]);
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                let _ = sink.Close();
                brush.SetColor(&color);
                rt.DrawGeometry(&geom, brush, 1.35, Some(&self.round_stroke));
            }
        }
        draw_line(rt, brush, cx - 1.5, cy - 0.8, cx - 1.2, cy + 3.2, color, 1.2, Some(&self.round_stroke));
        draw_line(rt, brush, cx + 1.5, cy - 0.8, cx + 1.2, cy + 3.2, color, 1.2, Some(&self.round_stroke));
    }

    fn draw_checkmark(
        &self,
        rt: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        cx: f32,
        cy: f32,
        r: f32,
        color: D2D1_COLOR_F,
    ) {
        draw_line(
            rt,
            brush,
            cx - r * 0.85,
            cy + r * 0.05,
            cx - r * 0.15,
            cy + r * 0.72,
            color,
            1.8,
            Some(&self.round_stroke),
        );
        draw_line(
            rt,
            brush,
            cx - r * 0.15,
            cy + r * 0.72,
            cx + r * 0.9,
            cy - r * 0.62,
            color,
            1.8,
            Some(&self.round_stroke),
        );
    }
}

fn fill_rect(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    rect: RectF,
    color: D2D1_COLOR_F,
) {
    let d2d = to_d2d_rect(rect);
    // SAFETY: `rt` and `brush` are live during `BeginDraw`..`EndDraw`.
    unsafe {
        brush.SetColor(&color);
        rt.FillRectangle(&d2d, brush);
    }
}

fn fill_round_rect(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    rect: RectF,
    radius: f32,
    color: D2D1_COLOR_F,
) {
    let rr = rounded(rect, radius);
    // SAFETY: `rt` and `brush` are live during `BeginDraw`..`EndDraw`.
    unsafe {
        brush.SetColor(&color);
        rt.FillRoundedRectangle(&rr, brush);
    }
}

fn stroke_round_rect(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    rect: RectF,
    radius: f32,
    color: D2D1_COLOR_F,
    width: f32,
) {
    let rr = rounded(rect, radius);
    // SAFETY: `rt` and `brush` are live during `BeginDraw`..`EndDraw`.
    unsafe {
        brush.SetColor(&color);
        rt.DrawRoundedRectangle(&rr, brush, width, None);
    }
}

fn fill_circle(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    cx: f32,
    cy: f32,
    radius: f32,
    color: D2D1_COLOR_F,
) {
    let e = D2D1_ELLIPSE {
        point: pt(cx, cy),
        radiusX: radius,
        radiusY: radius,
    };
    // SAFETY: `rt` and `brush` are live during `BeginDraw`..`EndDraw`.
    unsafe {
        brush.SetColor(&color);
        rt.FillEllipse(&e, brush);
    }
}

fn stroke_circle(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    cx: f32,
    cy: f32,
    radius: f32,
    color: D2D1_COLOR_F,
    width: f32,
) {
    let e = D2D1_ELLIPSE {
        point: pt(cx, cy),
        radiusX: radius,
        radiusY: radius,
    };
    // SAFETY: `rt` and `brush` are live during `BeginDraw`..`EndDraw`.
    unsafe {
        brush.SetColor(&color);
        rt.DrawEllipse(&e, brush, width, None);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_line(
    rt: &ID2D1HwndRenderTarget,
    brush: &ID2D1SolidColorBrush,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    color: D2D1_COLOR_F,
    width: f32,
    style: Option<&ID2D1StrokeStyle>,
) {
    // SAFETY: `rt` and `brush` are live during `BeginDraw`..`EndDraw`; optional `style` borrows
    // a live `ID2D1StrokeStyle` for this call.
    unsafe {
        brush.SetColor(&color);
        rt.DrawLine(pt(x0, y0), pt(x1, y1), brush, width, style);
    }
}
