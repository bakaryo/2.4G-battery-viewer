//! 最小 GDI+ 平面 API 绑定（链接 gdiplus.dll），用于抗锯齿自绘界面与托盘图标。
#![allow(non_snake_case)]

use std::ffi::c_void;
use std::sync::OnceLock;

pub type GpGraphics = c_void;
pub type GpBrush = c_void;
pub type GpFont = c_void;
pub type GpFontFamily = c_void;
pub type GpPath = c_void;
pub type GpStringFormat = c_void;
pub type GpImage = c_void;
pub type GpBitmap = c_void;

const UNIT_PIXEL: i32 = 2;
const FONT_STYLE_REGULAR: i32 = 0;
const FONT_STYLE_BOLD: i32 = 1;
const SMOOTHING_ANTIALIAS: i32 = 4;
const TEXT_RENDER_ANTIALIAS_GRIDFIT: i32 = 3;
const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000E_200B;
const ALIGN_NEAR: i32 = 0;
const ALIGN_CENTER: i32 = 1;
const ALIGN_FAR: i32 = 2;
const TRIMMING_NONE: i32 = 0;
const TRIMMING_ELLIPSIS_CHAR: i32 = 3;
const SF_NO_WRAP: i32 = 0x1000;

#[repr(C)]
struct GdiplusStartupInput {
    version: u32,
    debug_event_callback: *mut c_void,
    suppress_background_thread: i32,
    suppress_external_codecs: i32,
}

#[repr(C)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> RectF {
        RectF { x, y, w, h }
    }
}

// gdiplus.dll 的导入库随项目放在 vendor/ 里，避免依赖构建机的 MinGW 安装。
#[link(name = "gdiplus")]
extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const GdiplusStartupInput, output: *mut c_void) -> i32;
    fn GdiplusShutdown(token: usize);
    fn GdipCreateFromHDC(hdc: *mut c_void, graphics: *mut *mut GpGraphics) -> i32;
    fn GdipDeleteGraphics(graphics: *mut GpGraphics) -> i32;
    fn GdipSetSmoothingMode(graphics: *mut GpGraphics, mode: i32) -> i32;
    fn GdipSetTextRenderingHint(graphics: *mut GpGraphics, hint: i32) -> i32;
    fn GdipGraphicsClear(graphics: *mut GpGraphics, color: u32) -> i32;
    fn GdipCreateSolidFill(color: u32, brush: *mut *mut GpBrush) -> i32;
    fn GdipDeleteBrush(brush: *mut GpBrush) -> i32;
    fn GdipFillRectangle(graphics: *mut GpGraphics, brush: *mut GpBrush, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipFillEllipse(graphics: *mut GpGraphics, brush: *mut GpBrush, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipFillPath(graphics: *mut GpGraphics, brush: *mut GpBrush, path: *mut GpPath) -> i32;
    fn GdipCreatePath(fill_mode: i32, path: *mut *mut GpPath) -> i32;
    fn GdipDeletePath(path: *mut GpPath) -> i32;
    fn GdipAddPathArc(path: *mut GpPath, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32) -> i32;
    fn GdipAddPathLine(path: *mut GpPath, x1: f32, y1: f32, x2: f32, y2: f32) -> i32;
    fn GdipClosePathFigure(path: *mut GpPath) -> i32;
    fn GdipCreatePen1(color: u32, width: f32, unit: i32, pen: *mut *mut GpBrush) -> i32;
    fn GdipDeletePen(pen: *mut GpBrush) -> i32;
    fn GdipDrawLine(graphics: *mut GpGraphics, pen: *mut GpBrush, x1: f32, y1: f32, x2: f32, y2: f32) -> i32;
    fn GdipDrawPath(graphics: *mut GpGraphics, pen: *mut GpBrush, path: *mut GpPath) -> i32;
    fn GdipCreateFontFamilyFromName(name: *const u16, collection: *mut c_void, family: *mut *mut GpFontFamily) -> i32;
    fn GdipDeleteFontFamily(family: *mut GpFontFamily) -> i32;
    fn GdipCreateFont(family: *mut GpFontFamily, em: f32, style: i32, unit: i32, font: *mut *mut GpFont) -> i32;
    fn GdipDeleteFont(font: *mut GpFont) -> i32;
    fn GdipDrawString(
        graphics: *mut GpGraphics,
        text: *const u16,
        length: i32,
        font: *mut GpFont,
        layout: *const RectF,
        format: *const GpStringFormat,
        brush: *mut GpBrush,
    ) -> i32;
    fn GdipMeasureString(
        graphics: *mut GpGraphics,
        text: *const u16,
        length: i32,
        font: *mut GpFont,
        layout: *const RectF,
        format: *const GpStringFormat,
        bounding: *mut RectF,
        fitted: *mut i32,
        lines: *mut i32,
    ) -> i32;
    fn GdipCreateStringFormat(flags: i32, language: u16, format: *mut *mut GpStringFormat) -> i32;
    fn GdipDeleteStringFormat(format: *mut GpStringFormat) -> i32;
    fn GdipSetStringFormatAlign(format: *mut GpStringFormat, align: i32) -> i32;
    fn GdipSetStringFormatLineAlign(format: *mut GpStringFormat, align: i32) -> i32;
    fn GdipSetStringFormatTrimming(format: *mut GpStringFormat, trimming: i32) -> i32;
    fn GdipCreateBitmapFromScan0(
        width: i32,
        height: i32,
        stride: i32,
        format: i32,
        scan0: *const u8,
        bitmap: *mut *mut GpBitmap,
    ) -> i32;
    fn GdipDisposeImage(image: *mut GpImage) -> i32;
    fn GdipGetImageGraphicsContext(image: *mut GpImage, graphics: *mut *mut GpGraphics) -> i32;
    fn GdipCreateHICONFromBitmap(bitmap: *mut GpBitmap, hicon: *mut *mut c_void) -> i32;
    fn GdipSetClipPath(graphics: *mut GpGraphics, path: *mut GpPath, combine_mode: i32) -> i32;
    fn GdipResetClip(graphics: *mut GpGraphics) -> i32;
}

static GP_TOKEN: OnceLock<usize> = OnceLock::new();

/// 进程内初始化 GDI+（幂等）。
pub fn startup() -> bool {
    if GP_TOKEN.get().is_some() {
        return true;
    }
    unsafe {
        let input = GdiplusStartupInput {
            version: 1,
            debug_event_callback: std::ptr::null_mut(),
            suppress_background_thread: 0,
            suppress_external_codecs: 0,
        };
        let mut token: usize = 0;
        if GdiplusStartup(&mut token, &input, std::ptr::null_mut()) == 0 {
            let _ = GP_TOKEN.set(token);
            true
        } else {
            false
        }
    }
}

pub struct Graphics {
    ptr: *mut GpGraphics,
}

impl Graphics {
    pub fn from_hdc(hdc: *mut c_void) -> Option<Graphics> {
        unsafe {
            let mut g: *mut GpGraphics = std::ptr::null_mut();
            if GdipCreateFromHDC(hdc, &mut g) == 0 && !g.is_null() {
                GdipSetSmoothingMode(g, SMOOTHING_ANTIALIAS);
                GdipSetTextRenderingHint(g, TEXT_RENDER_ANTIALIAS_GRIDFIT);
                Some(Graphics { ptr: g })
            } else {
                None
            }
        }
    }

    pub fn clear(&self, color: u32) {
        unsafe {
            GdipGraphicsClear(self.ptr, color);
        }
    }

    fn fill(&self, color: u32, x: f32, y: f32, w: f32, h: f32) {
        unsafe {
            let mut brush: *mut GpBrush = std::ptr::null_mut();
            if GdipCreateSolidFill(color, &mut brush) == 0 && !brush.is_null() {
                GdipFillRectangle(self.ptr, brush, x, y, w, h);
                GdipDeleteBrush(brush);
            }
        }
    }

    pub fn fill_rect(&self, x: f32, y: f32, w: f32, h: f32, color: u32) {
        self.fill(color, x, y, w, h);
    }

    pub fn fill_circle(&self, cx: f32, cy: f32, r: f32, color: u32) {
        unsafe {
            let mut brush: *mut GpBrush = std::ptr::null_mut();
            if GdipCreateSolidFill(color, &mut brush) == 0 && !brush.is_null() {
                GdipFillEllipse(self.ptr, brush, cx - r, cy - r, r * 2.0, r * 2.0);
                GdipDeleteBrush(brush);
            }
        }
    }

    /// 圆角矩形路径（四个 90° 圆弧 + 四条边）。
    fn round_path(&self, x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<*mut GpPath> {
        let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
        unsafe {
            let mut path: *mut GpPath = std::ptr::null_mut();
            if GdipCreatePath(0, &mut path) != 0 || path.is_null() {
                return None;
            }
            if r > 0.01 {
                GdipAddPathArc(path, x, y, r * 2.0, r * 2.0, 180.0, 90.0);
                GdipAddPathArc(path, x + w - r * 2.0, y, r * 2.0, r * 2.0, 270.0, 90.0);
                GdipAddPathArc(path, x + w - r * 2.0, y + h - r * 2.0, r * 2.0, r * 2.0, 0.0, 90.0);
                GdipAddPathArc(path, x, y + h - r * 2.0, r * 2.0, r * 2.0, 90.0, 90.0);
                GdipClosePathFigure(path);
            } else {
                GdipAddPathLine(path, x, y, x + w, y);
                GdipAddPathLine(path, x + w, y, x + w, y + h);
                GdipAddPathLine(path, x + w, y + h, x, y + h);
                GdipAddPathLine(path, x, y + h, x, y);
                GdipClosePathFigure(path);
            }
            Some(path)
        }
    }

    pub fn fill_round_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32) {
        unsafe {
            if let Some(path) = self.round_path(x, y, w, h, r) {
                let mut brush: *mut GpBrush = std::ptr::null_mut();
                if GdipCreateSolidFill(color, &mut brush) == 0 && !brush.is_null() {
                    GdipFillPath(self.ptr, brush, path);
                    GdipDeleteBrush(brush);
                }
                GdipDeletePath(path);
            }
        }
    }

    /// 用圆角矩形裁剪后续绘制（画卡片内的装饰圆环用）。
    pub fn set_round_clip(&self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        unsafe {
            if let Some(path) = self.round_path(x, y, w, h, r) {
                GdipSetClipPath(self.ptr, path, 1);
                GdipDeletePath(path);
            }
        }
    }

    pub fn reset_clip(&self) {
        unsafe {
            GdipResetClip(self.ptr);
        }
    }

    pub fn stroke_round_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, color: u32) {
        unsafe {
            if let Some(path) = self.round_path(x + width / 2.0, y + width / 2.0, w - width, h - width, r) {
                let mut pen: *mut GpBrush = std::ptr::null_mut();
                if GdipCreatePen1(color, width, UNIT_PIXEL, &mut pen) == 0 && !pen.is_null() {
                    GdipDrawPath(self.ptr, pen, path);
                    GdipDeletePen(pen);
                }
                GdipDeletePath(path);
            }
        }
    }

    pub fn draw_line(&self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: u32) {
        unsafe {
            let mut pen: *mut GpBrush = std::ptr::null_mut();
            if GdipCreatePen1(color, width, UNIT_PIXEL, &mut pen) == 0 && !pen.is_null() {
                GdipDrawLine(self.ptr, pen, x1, y1, x2, y2);
                GdipDeletePen(pen);
            }
        }
    }

    fn font(&self, size_px: f32, bold: bool) -> Option<(*mut GpFontFamily, *mut GpFont)> {
        unsafe {
            let mut family: *mut GpFontFamily = std::ptr::null_mut();
            let names = ["Microsoft YaHei UI", "Microsoft YaHei", "Segoe UI"];
            let mut ok = false;
            for name in names {
                let wname = crate::util::wide(name);
                if GdipCreateFontFamilyFromName(wname.as_ptr(), std::ptr::null_mut(), &mut family) == 0
                    && !family.is_null()
                {
                    ok = true;
                    break;
                }
                family = std::ptr::null_mut();
            }
            if !ok {
                return None;
            }
            let mut font: *mut GpFont = std::ptr::null_mut();
            let style = if bold { FONT_STYLE_BOLD } else { FONT_STYLE_REGULAR };
            if GdipCreateFont(family, size_px, style, UNIT_PIXEL, &mut font) != 0 || font.is_null() {
                GdipDeleteFontFamily(family);
                return None;
            }
            Some((family, font))
        }
    }

    fn format(&self, align: i32, trim: bool) -> *mut GpStringFormat {
        unsafe {
            let mut format: *mut GpStringFormat = std::ptr::null_mut();
            if GdipCreateStringFormat(SF_NO_WRAP, 0, &mut format) != 0 || format.is_null() {
                return std::ptr::null_mut();
            }
            GdipSetStringFormatAlign(format, align);
            GdipSetStringFormatLineAlign(format, ALIGN_CENTER);
            GdipSetStringFormatTrimming(format, if trim { TRIMMING_ELLIPSIS_CHAR } else { TRIMMING_NONE });
            format
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size_px: f32,
        bold: bool,
        color: u32,
        align: i32,
        trim: bool,
    ) {
        if text.is_empty() || w <= 0.0 {
            return;
        }
        unsafe {
            let Some((family, font)) = self.font(size_px, bold) else {
                return;
            };
            let format = self.format(align, trim);
            let mut brush: *mut GpBrush = std::ptr::null_mut();
            if GdipCreateSolidFill(color, &mut brush) == 0 && !brush.is_null() {
                let utf16: Vec<u16> = text.encode_utf16().collect();
                let rect = RectF::new(x, y, w, h);
                GdipDrawString(
                    self.ptr,
                    utf16.as_ptr(),
                    utf16.len() as i32,
                    font,
                    &rect,
                    format,
                    brush,
                );
                GdipDeleteBrush(brush);
            }
            if !format.is_null() {
                GdipDeleteStringFormat(format);
            }
            GdipDeleteFont(font);
            GdipDeleteFontFamily(family);
        }
    }

    /// 返回文字宽度（px）；用于把文字和 chip 背景对齐。
    pub fn measure_text(&self, text: &str, size_px: f32, bold: bool) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        unsafe {
            let Some((family, font)) = self.font(size_px, bold) else {
                return 0.0;
            };
            let format = self.format(ALIGN_NEAR, false);
            let utf16: Vec<u16> = text.encode_utf16().collect();
            let layout = RectF::new(0.0, 0.0, 4096.0, 4096.0);
            let mut bounding = RectF::new(0.0, 0.0, 0.0, 0.0);
            let mut fitted: i32 = 0;
            let mut lines: i32 = 0;
            GdipMeasureString(
                self.ptr,
                utf16.as_ptr(),
                utf16.len() as i32,
                font,
                &layout,
                format,
                &mut bounding,
                &mut fitted,
                &mut lines,
            );
            if !format.is_null() {
                GdipDeleteStringFormat(format);
            }
            GdipDeleteFont(font);
            GdipDeleteFontFamily(family);
            bounding.w.max(0.0)
        }
    }

    pub fn text_center(&self, text: &str, x: f32, y: f32, w: f32, h: f32, size_px: f32, bold: bool, color: u32) {
        self.draw_text(text, x, y, w, h, size_px, bold, color, ALIGN_CENTER, true);
    }

    pub fn text_left(&self, text: &str, x: f32, y: f32, w: f32, h: f32, size_px: f32, bold: bool, color: u32) {
        self.draw_text(text, x, y, w, h, size_px, bold, color, ALIGN_NEAR, true);
    }

    pub fn text_right(&self, text: &str, x: f32, y: f32, w: f32, h: f32, size_px: f32, bold: bool, color: u32) {
        self.draw_text(text, x, y, w, h, size_px, bold, color, ALIGN_FAR, true);
    }
}

impl Drop for Graphics {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteGraphics(self.ptr);
        }
    }
}

/// 用 GDI+ 画一个 RGBA 位图并转成 HICON（托盘图标/窗口图标）。
pub fn make_hicon(size: u32, draw: impl FnOnce(&Graphics, f32)) -> *mut c_void {
    unsafe {
        let mut bitmap: *mut GpBitmap = std::ptr::null_mut();
        if GdipCreateBitmapFromScan0(
            size as i32,
            size as i32,
            0,
            PIXEL_FORMAT_32BPP_PARGB,
            std::ptr::null(),
            &mut bitmap,
        ) != 0
            || bitmap.is_null()
        {
            return std::ptr::null_mut();
        }
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        if GdipGetImageGraphicsContext(bitmap, &mut g) != 0 || g.is_null() {
            GdipDisposeImage(bitmap);
            return std::ptr::null_mut();
        }
        GdipSetSmoothingMode(g, SMOOTHING_ANTIALIAS);
        GdipSetTextRenderingHint(g, TEXT_RENDER_ANTIALIAS_GRIDFIT);
        GdipGraphicsClear(g, 0x0000_0000);
        {
            let graphics = Graphics { ptr: g };
            draw(&graphics, size as f32);
            std::mem::forget(graphics);
        }
        GdipDeleteGraphics(g);
        let mut hicon: *mut c_void = std::ptr::null_mut();
        let status = GdipCreateHICONFromBitmap(bitmap, &mut hicon);
        GdipDisposeImage(bitmap);
        if status == 0 {
            hicon
        } else {
            std::ptr::null_mut()
        }
    }
}