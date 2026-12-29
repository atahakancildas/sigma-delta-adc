use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    Theme, vec2,
};
use sdscope::bits::Order;

const fn hex(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub ground: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub line: Color32,
    pub ink: Color32,
    pub ink2: Color32,
    pub brand: Color32,
    pub second: Color32,
    pub first: Color32,
    pub good: Color32,
    pub warn: Color32,
}

const DARK: Palette = Palette {
    ground: hex(0x101419),
    panel: hex(0x191e25),
    raised: hex(0x262d37),
    line: hex(0x2f3843),
    ink: hex(0xe9edf2),
    ink2: hex(0x9da8b6),
    brand: hex(0x2c659c),
    second: hex(0x338ced),
    first: hex(0xe76624),
    good: hex(0x0aac23),
    warn: hex(0xfbb315),
};

const LIGHT: Palette = Palette {
    ground: hex(0xeef1f4),
    panel: hex(0xffffff),
    raised: hex(0xe6eaef),
    line: hex(0xdce2e8),
    ink: hex(0x151b22),
    ink2: hex(0x586472),
    brand: hex(0x1f4e79),
    second: hex(0x257de0),
    first: hex(0xe8611c),
    good: hex(0x0aac23),
    warn: hex(0xc98700),
};

impl Palette {
    pub fn of(ui: &egui::Ui) -> Self {
        if ui.visuals().dark_mode { DARK } else { LIGHT }
    }
    pub fn order(&self, o: Order) -> Color32 {
        match o {
            Order::Second => self.second,
            Order::First => self.first,
        }
    }
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn install(ctx: &egui::Context) {
    let mut f = FontDefinitions::default();
    let mut add = |name: &str, data: &'static [u8], family: FontFamily| {
        f.font_data.insert(name.into(), FontData::from_static(data).into());
        let mut chain = vec![name.to_string()];
        chain.extend(f.families.get(&FontFamily::Proportional).into_iter().flatten().cloned());
        f.families.insert(family, chain);
    };
    add("plex", include_bytes!("../../assets/IBMPlexSans-Regular.ttf"), FontFamily::Proportional);
    add("plex-m", include_bytes!("../../assets/IBMPlexSans-Medium.ttf"), FontFamily::Name("medium".into()));
    add("plex-sb", include_bytes!("../../assets/IBMPlexSans-SemiBold.ttf"), FontFamily::Name("semibold".into()));
    add("plex-mono", include_bytes!("../../assets/IBMPlexMono-Regular.ttf"), FontFamily::Monospace);
    ctx.set_fonts(f);

    for (theme, p) in [(Theme::Dark, DARK), (Theme::Light, LIGHT)] {
        ctx.style_mut_of(theme, |s| {
            s.text_styles = [
                (TextStyle::Small, FontId::proportional(12.0)),
                (TextStyle::Body, FontId::proportional(14.0)),
                (TextStyle::Button, FontId::proportional(14.0)),
                (TextStyle::Heading, semibold(20.0)),
                (TextStyle::Monospace, FontId::monospace(13.0)),
            ]
            .into();
            let sp = &mut s.spacing;
            sp.item_spacing = vec2(8.0, 6.0);
            sp.button_padding = vec2(12.0, 6.0);
            sp.interact_size = vec2(36.0, 28.0);
            sp.slider_rail_height = 4.0;
            sp.icon_width = 16.0;
            sp.icon_width_inner = 8.0;

            let v = &mut s.visuals;
            v.override_text_color = Some(p.ink);
            v.weak_text_color = Some(p.ink2);
            v.panel_fill = p.ground;
            v.window_fill = p.panel;
            v.window_stroke = Stroke::new(1.0, p.line);
            v.extreme_bg_color = p.panel;
            v.text_edit_bg_color = Some(p.raised);
            v.faint_bg_color = p.raised;
            v.selection.bg_fill = p.brand;
            v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
            v.hyperlink_color = p.second;
            v.warn_fg_color = p.warn;
            v.slider_trailing_fill = true;
            v.handle_shape = egui::style::HandleShape::Circle;
            v.window_corner_radius = CornerRadius::same(10);
            v.menu_corner_radius = CornerRadius::same(8);
            for (w, fill) in [
                (&mut v.widgets.noninteractive, p.panel),
                (&mut v.widgets.inactive, p.raised),
                (&mut v.widgets.hovered, p.line),
                (&mut v.widgets.active, p.line),
                (&mut v.widgets.open, p.raised),
            ] {
                w.bg_fill = fill;
                w.weak_bg_fill = fill;
                w.bg_stroke = Stroke::NONE;
                w.fg_stroke = Stroke::new(1.0, p.ink);
                w.corner_radius = CornerRadius::same(6);
                w.expansion = 0.0;
            }
            v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
            v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.ink2);
        });
    }
}
