use serde::{Deserialize, Serialize};
pub const MAX_PACKAGE_BYTES: usize = 8 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(
    tag = "style",
    content = "parameters",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum ActionStyle {
    #[default]
    Plain,
    Brackets,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(
    tag = "style",
    content = "parameters",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum PanelStyle {
    #[default]
    Plain,
    Chamfered {
        cut: u8,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Package {
    pub schema: u32,
    pub id: String,
    pub name: String,
    pub version: u32,
    pub palette: Palette,
    pub panel: PanelStyle,
    pub action: ActionStyle,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Palette {
    pub canvas: Color,
    pub surface: Color,
    pub inset: Color,
    pub border: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(try_from = "String")]
pub struct Color(pub u32);

impl TryFrom<String> for Color {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let digits = text
            .strip_prefix('#')
            .filter(|digits| {
                digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit())
            })
            .ok_or("Colors must use #RRGGBB")?;
        u32::from_str_radix(digits, 16)
            .map(Self)
            .map_err(|_| "Invalid color")
    }
}

impl Color {
    fn luminance(self) -> f64 {
        let channel = |shift: u8| {
            let value = f64::from((self.0 >> shift) & 0xff) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    }

    fn contrast(self, other: Self) -> f64 {
        let a = self.luminance();
        let b = other.luminance();
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

pub fn decode(body: &str) -> Result<Package, String> {
    if body.len() > MAX_PACKAGE_BYTES {
        return Err("Skin package exceeds 8 KiB".into());
    }
    let package: Package = serde_json::from_str(body).map_err(|error| {
        // Avoid echoing clipboard contents, including unknown field names.
        format!(
            "Invalid skin package at line {}, column {}",
            error.line(),
            error.column()
        )
    })?;
    if package.schema != 1 {
        return Err("This client supports skin schema 1 only".into());
    }
    if package.id.is_empty()
        || package.id.len() > 32
        || !package
            .id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        || package.name.trim().is_empty()
        || package.name.chars().count() > 48
        || package.name.chars().any(char::is_control)
        || package.version == 0
    {
        return Err("Use a lowercase package ID, a display name, and a positive version".into());
    }
    if matches!(package.panel, PanelStyle::Chamfered { cut } if !(4..=24).contains(&cut)) {
        return Err("Panel chamfer must be between 4 and 24 pixels".into());
    }
    let p = &package.palette;
    for (role, ink) in [
        ("text", p.text),
        ("muted", p.muted),
        ("accent", p.accent),
        ("success", p.success),
        ("warning", p.warning),
        ("danger", p.danger),
    ] {
        for (surface, background) in [
            ("canvas", p.canvas),
            ("surface", p.surface),
            ("inset", p.inset),
        ] {
            if ink.contrast(background) < 4.5 {
                return Err(format!(
                    "Palette {role} on {surface} must have at least 4.5:1 contrast"
                ));
            }
        }
    }
    if p.on_accent.contrast(p.accent) < 4.5 {
        return Err("Palette on_accent on accent must have at least 4.5:1 contrast".into());
    }
    if [p.canvas, p.surface, p.inset]
        .into_iter()
        .any(|background| p.border.contrast(background) < 3.0)
    {
        return Err(
            "Palette border must have at least 3:1 contrast against the canvas, surface, and inset"
                .into(),
        );
    }
    Ok(package)
}
