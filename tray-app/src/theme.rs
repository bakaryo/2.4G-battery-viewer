//! Material 3 风格设计令牌：淡紫灰画布、近白卡片、单一深靛主色、大圆角、无阴影。
//! 基于 Material 3 设计语言的 surface / card / brand token（light / dark）。
#![allow(dead_code)]

use std::sync::OnceLock;

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    // 画布与表面
    pub bg: u32,
    pub bg_soft: u32,
    pub card: u32,
    pub card_alt: u32,
    pub chip: u32,
    pub chip_alt: u32,
    pub border: u32,
    pub divider: u32,
    // 文字
    pub text: u32,
    pub text_default: u32,
    pub text_tertiary: u32,
    pub on_brand: u32,
    // 品牌
    pub brand: u32,
    pub brand_soft: u32,
    pub brand_soft_2: u32,
    pub brand_gradient_to: u32,
    pub focus: u32,
    // 语义
    pub ok: u32,
    pub warn: u32,
    pub danger: u32,
    pub danger_bg: u32,
    pub track: u32,
    pub knob: u32,
    // 标题栏（COLORREF 0x00BBGGRR）
    pub caption: u32,
    pub caption_text: u32,
    pub caption_border: u32,
}

const fn rgb(hex: u32) -> u32 {
    0xFF00_0000 | (hex & 0x00FF_FFFF)
}

pub const LIGHT: Palette = Palette {
    dark: false,
    bg: rgb(0xEFEDF1),
    bg_soft: rgb(0xE8E5EC),
    card: rgb(0xFAF8FD),
    card_alt: rgb(0xFFFFFF),
    chip: rgb(0xF2F0F5),
    chip_alt: rgb(0xE3E0E7),
    border: rgb(0xD9D5DE),
    divider: rgb(0xC9C4D0),
    text: rgb(0x16141A),
    text_default: rgb(0x3B3843),
    text_tertiary: rgb(0x6E6A78),
    on_brand: rgb(0xFFFFFF),
    brand: rgb(0x364473),
    brand_soft: rgb(0xE3E2EE),
    brand_soft_2: rgb(0xD8D7E6),
    brand_gradient_to: rgb(0x6C7AB2),
    focus: rgb(0x4A5A91),
    ok: rgb(0x364473),
    warn: rgb(0x9A6B25),
    danger: rgb(0xA83838),
    danger_bg: rgb(0xF5E7E7),
    track: rgb(0xE3E0E7),
    knob: rgb(0xFFFFFF),
    caption: 0x00F1EDEF,       // #EFEDF1 → COLORREF BBGGRR
    caption_text: 0x001A1416,  // #16141A
    caption_border: 0x00DED5D9,// #D9D5DE
};

pub const DARK: Palette = Palette {
    dark: true,
    bg: rgb(0x0F0E13),
    bg_soft: rgb(0x131218),
    card: rgb(0x17161D),
    card_alt: rgb(0x1A1921),
    chip: rgb(0x1C1B23),
    chip_alt: rgb(0x24222C),
    border: rgb(0x2E2B37),
    divider: rgb(0x26232E),
    text: rgb(0xF4F2F8),
    text_default: rgb(0xC7C3D1),
    text_tertiary: rgb(0x8E8A9A),
    on_brand: rgb(0xFFFFFF),
    brand: rgb(0x5B69A6),
    brand_soft: rgb(0x23283D),
    brand_soft_2: rgb(0x2A3049),
    brand_gradient_to: rgb(0xA3AEDD),
    focus: rgb(0x8C9AD8),
    ok: rgb(0x8C9AD8),
    warn: rgb(0xD9A45A),
    danger: rgb(0xE06A6A),
    danger_bg: rgb(0x3A2226),
    track: rgb(0x2E2B37),
    knob: rgb(0xF2F0F5),
    caption: 0x00130E0F,       // #0F0E13
    caption_text: 0x00F8F2F4,  // #F4F2F8
    caption_border: 0x00372B2E,// #2E2B37
};

static ACTIVE: OnceLock<Palette> = OnceLock::new();

/// Material 风格固定浅色皮肤（淡紫灰画布 + 近白卡片 + 深靛主色）。
pub fn init() {
    ACTIVE.get_or_init(|| LIGHT);
}

pub fn palette() -> &'static Palette {
    ACTIVE.get_or_init(|| LIGHT)
}

/// 电量等级色：高=深靛、中=琥珀、低=红、未知=灰。
pub fn level_color(percent: Option<i32>) -> u32 {
    let pal = palette();
    match percent {
        None => pal.text_tertiary,
        Some(p) if p >= 60 => pal.brand,
        Some(p) if p >= 30 => pal.warn,
        Some(_) => pal.danger,
    }
}

pub fn level_name(percent: Option<i32>) -> &'static str {
    match percent {
        None => "unknown",
        Some(p) if p >= 60 => "high",
        Some(p) if p >= 30 => "mid",
        Some(_) => "low",
    }
}