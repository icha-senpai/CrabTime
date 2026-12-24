use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const MAX_IMAGE_BYTES: u32 = 2 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    #[default]
    Paragraph,
    Heading,
    Subheading,
    Heading3,
    Heading4,
    Heading5,
    Heading6,
    Bullet,
    Numbered,
    Quote,
    Code,
}

impl BlockKind {
    pub const HEADINGS: [Self; 6] = [
        Self::Heading,
        Self::Subheading,
        Self::Heading3,
        Self::Heading4,
        Self::Heading5,
        Self::Heading6,
    ];

    pub fn heading_level(self) -> Option<usize> {
        Self::HEADINGS
            .iter()
            .position(|kind| *kind == self)
            .map(|level| level + 1)
    }

    pub fn continues_on_enter(self) -> bool {
        matches!(
            self,
            Self::Bullet | Self::Numbered | Self::Quote | Self::Code
        )
    }

    pub fn is_list(self) -> bool {
        matches!(self, Self::Bullet | Self::Numbered)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marks {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub underline: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strike: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub highlight: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_color: Option<RgbColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight_color: Option<RgbColor>,
}

/// An opaque sRGB color. Three channels keep the stored value in range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RgbColor(pub [u8; 3]);

impl RgbColor {
    pub const fn from_rgb(value: u32) -> Self {
        Self([(value >> 16) as u8, (value >> 8) as u8, value as u8])
    }

    pub const fn rgb(self) -> u32 {
        let [r, g, b] = self.0;
        (r as u32) << 16 | (g as u32) << 8 | b as u32
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    #[serde(flatten)]
    pub marks: Marks,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub kind: BlockKind,
    pub spans: Vec<Span>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub depth: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<ImageAttachment>,
}

impl Block {
    pub fn encode(&self) -> Result<String, &'static str> {
        serde_json::to_string(self).map_err(|_| "Could not encode draft block")
    }

    pub fn decode(json: &str) -> Result<Self, &'static str> {
        serde_json::from_str(json).map_err(|_| "Invalid draft block")
    }
}

fn is_zero(value: &usize) -> bool {
    *value == 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageSide {
    Left,
    Center,
    Right,
    Free(ImagePosition),
}

impl ImageSide {
    pub fn horizontal_fraction(self) -> f32 {
        match self {
            Self::Left => 0.,
            Self::Center => 0.5,
            Self::Right => 1.,
            Self::Free(position) => {
                f32::from(position.horizontal) / f32::from(ImagePosition::HORIZONTAL_SCALE)
            }
        }
    }
}

/// Coordinates relative to the paragraph, so the same placement can reflow at
/// a different viewport size. The horizontal value is a fraction of the space
/// the image can travel across; the vertical value is in thousandths of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImagePosition {
    pub horizontal: u16,
    pub vertical: u32,
}

impl ImagePosition {
    pub const HORIZONTAL_SCALE: u16 = 10_000;
    pub const VERTICAL_SCALE: u32 = 1_000;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageType {
    Png,
    Jpeg,
    Webp,
}

pub fn image_type(bytes: &[u8]) -> Option<ImageType> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(ImageType::Png)
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some(ImageType::Jpeg)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some(ImageType::Webp)
    } else {
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageAttachment {
    #[serde(with = "image_bytes")]
    pub bytes: Arc<Vec<u8>>,
    pub alt: String,
    pub side: ImageSide,
    pub width_percent: u8,
}

mod image_bytes {
    use super::*;
    pub fn serialize<S: serde::Serializer>(
        bytes: &Arc<Vec<u8>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        bytes.as_ref().serialize(serializer)
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Arc<Vec<u8>>, D::Error> {
        Vec::deserialize(deserializer).map(Arc::new)
    }
}

pub fn https_link(text: &str) -> bool {
    if text
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace() || ch == '\\')
    {
        return false;
    }
    let Some(url) = text.strip_prefix("https://") else {
        return false;
    };
    let Some(authority) = url.split(['/', '?', '#']).next() else {
        return false;
    };
    let (host, port) = authority
        .split_once(':')
        .map_or((authority, None), |(host, port)| (host, Some(port)));
    !host.is_empty()
        && host.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        && port.is_none_or(|port| port.parse::<u16>().is_ok_and(|port| port != 0))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    pub blocks: Vec<Block>,
}

/// In-place replacements against the indices of a saved draft. Block count
/// changes use a full snapshot instead.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftPatch {
    pub title: Option<String>,
    pub blocks: Vec<BlockReplacement>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockReplacement {
    pub index: u32,
    pub block: Block,
}

impl DraftPatch {
    pub fn between(base_title: &str, base: &Document, title: &str, doc: &Document) -> Option<Self> {
        if base.blocks.len() != doc.blocks.len() {
            return None;
        }
        let title = (base_title != title).then(|| title.to_owned());
        let mut blocks = Vec::new();
        for (index, (before, after)) in base.blocks.iter().zip(&doc.blocks).enumerate() {
            if before != after {
                blocks.push(BlockReplacement {
                    index: u32::try_from(index).ok()?,
                    block: after.clone(),
                });
            }
        }
        (title.is_some() || !blocks.is_empty()).then_some(Self { title, blocks })
    }

    pub fn encode(&self) -> Result<String, &'static str> {
        serde_json::to_string(self).map_err(|_| "Could not encode draft changes")
    }

    pub fn decode(json: &str) -> Result<Self, &'static str> {
        let patch: Self = serde_json::from_str(json).map_err(|_| "Invalid draft changes")?;
        if (patch.title.is_none() && patch.blocks.is_empty())
            || !patch
                .blocks
                .windows(2)
                .all(|pair| pair[0].index < pair[1].index)
        {
            return Err("Draft changes must target distinct blocks in order");
        }
        Ok(patch)
    }
}

impl Default for Document {
    fn default() -> Self {
        Self {
            blocks: vec![Block::default()],
        }
    }
}

impl Document {
    pub fn encode(&self) -> Result<String, &'static str> {
        self.validate()?;
        serde_json::to_string(self).map_err(|_| "Could not encode the document")
    }

    pub fn decode(json: &str) -> Result<Self, &'static str> {
        let document: Self = serde_json::from_str(json).map_err(|_| "Invalid blog document")?;
        document.validate()?;
        Ok(document)
    }

    pub fn has_text(&self) -> bool {
        self.blocks
            .iter()
            .flat_map(|block| &block.spans)
            .any(|span| !span.text.trim().is_empty())
    }

    pub fn has_content(&self) -> bool {
        self.has_text() || self.blocks.iter().any(|block| block.image.is_some())
    }

    fn validate(&self) -> Result<(), &'static str> {
        if self.blocks.is_empty() {
            return Err("A document must have at least one block");
        }
        for block in &self.blocks {
            if block.depth != 0 && !block.kind.is_list() {
                return Err("Only list items can be nested");
            }
            if let Some(image) = &block.image {
                if image_type(&image.bytes).is_none() || !(15..=65).contains(&image.width_percent) {
                    return Err("Use a PNG, JPEG or WebP and a width between 15% and 65%");
                }
                if image.alt.trim().is_empty() || image.alt.chars().any(char::is_control) {
                    return Err("Give the image a single-line description");
                }
                if let ImageSide::Free(position) = image.side
                    && position.horizontal > ImagePosition::HORIZONTAL_SCALE
                {
                    return Err("Place the image within its paragraph");
                }
            }
            for span in &block.spans {
                if span.text.is_empty() || span.text.chars().any(char::is_control) {
                    return Err("Block spans must contain single-line text");
                }
                if span.link.as_deref().is_some_and(|link| !https_link(link)) {
                    return Err("Use an HTTPS link without credentials");
                }
            }
        }
        Ok(())
    }
}

pub fn title(text: &str) -> Result<&str, &'static str> {
    let text = text.trim();
    if text.chars().any(char::is_control) {
        return Err("Use a single-line title");
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draft_patch_sends_only_replacements_and_leaves_block_count_changes_to_snapshots() {
        let base = Document {
            blocks: vec![Block::default(); 2],
        };
        let mut working = base.clone();
        working.blocks[1].kind = BlockKind::Quote;
        let patch = DraftPatch::between("Draft", &base, "Draft", &working).unwrap();
        assert_eq!(patch.title, None);
        assert_eq!(patch.blocks[0].index, 1);
        assert_eq!(patch.blocks.len(), 1);
        assert_eq!(DraftPatch::decode(&patch.encode().unwrap()).unwrap(), patch);
        working.blocks.push(Block::default());
        assert!(DraftPatch::between("Draft", &base, "Draft", &working).is_none());
        assert!(DraftPatch::between("Draft", &base, "Draft", &base).is_none());
    }

    #[test]
    fn headings_and_custom_colors_round_trip_without_changing_legacy_mark_format() {
        let mut document = Document::default();
        document.blocks = BlockKind::HEADINGS
            .into_iter()
            .map(|kind| Block {
                kind,
                spans: vec![Span {
                    text: "Section".into(),
                    link: None,
                    marks: Marks {
                        text_color: Some(RgbColor::from_rgb(0xff2050)),
                        highlight_color: Some(RgbColor::from_rgb(0x0503fe)),
                        ..Marks::default()
                    },
                }],
                ..Block::default()
            })
            .collect();
        let encoded = document.encode().unwrap();
        assert_eq!(Document::decode(&encoded).unwrap(), document);
        assert!(encoded.contains("\"heading6\""));
        assert_eq!(
            document.blocks[0].spans[0].marks.text_color.unwrap().rgb(),
            0xff2050
        );
        let legacy = Document::decode(
            r#"{"blocks":[{"kind":"subheading","spans":[{"text":"Note","highlight":true}]}]}"#,
        )
        .unwrap();
        assert_eq!(legacy.blocks[0].kind.heading_level(), Some(2));
        assert!(legacy.blocks[0].spans[0].marks.highlight);
        assert_eq!(legacy.blocks[0].spans[0].marks.highlight_color, None);
        assert!(!legacy.encode().unwrap().contains("highlight_color"));
    }

    #[test]
    fn free_image_positions_round_trip_and_legacy_alignments_stay_readable() {
        let mut image = ImageAttachment {
            bytes: Arc::new(b"\x89PNG\r\n\x1a\n".to_vec()),
            alt: "A photo".into(),
            side: ImageSide::Right,
            width_percent: 40,
        };
        assert_eq!(serde_json::to_value(&image).unwrap()["side"], "right");
        image.side = ImageSide::Free(ImagePosition {
            horizontal: 3800,
            vertical: 2700,
        });
        let mut doc = Document::default();
        doc.blocks[0].image = Some(image);
        assert_eq!(Document::decode(&doc.encode().unwrap()).unwrap(), doc);
        doc.blocks[0].image.as_mut().unwrap().side = ImageSide::Free(ImagePosition {
            horizontal: 10001,
            vertical: 0,
        });
        assert!(doc.encode().is_err());
    }

    #[test]
    fn document_preserves_rich_text_and_rejects_invalid_blocks() {
        let mut doc = Document {
            blocks: vec![Block {
                kind: BlockKind::Heading,
                spans: vec![Span {
                    text: "Crab 🦀".into(),
                    link: None,
                    marks: Marks {
                        bold: true,
                        ..Marks::default()
                    },
                }],
                ..Block::default()
            }],
        };
        assert_eq!(Document::decode(&doc.encode().unwrap()).unwrap(), doc);
        assert!(doc.has_text());
        doc.blocks[0].spans[0].text = "crab\nblog".into();
        assert!(doc.encode().is_err());
        assert!(!Document::default().has_text());
    }

    #[test]
    fn long_articles_and_new_formats_round_trip() {
        let title_text = "A long title ".repeat(60);
        assert_eq!(title(&title_text).unwrap(), title_text.trim());
        assert!(title("title\nstill a title").is_err());
        let blocks = [BlockKind::Subheading, BlockKind::Numbered, BlockKind::Code]
            .into_iter()
            .cycle()
            .take(120)
            .map(|kind| Block {
                kind,
                spans: vec![Span {
                    text: "🦀 after dark ".repeat(100),
                    link: None,
                    marks: Marks {
                        underline: true,
                        strike: true,
                        highlight: true,
                        ..Marks::default()
                    },
                }],
                ..Block::default()
            })
            .collect();
        let doc = Document { blocks };
        let encoded = doc.encode().unwrap();
        assert!(encoded.len() > 64 * 1024);
        assert_eq!(Document::decode(&encoded).unwrap(), doc);
    }

    #[test]
    fn legacy_posts_get_default_marks() {
        let doc = Document::decode(
            r#"{"blocks":[{"kind":"quote","spans":[{"text":"After dark","italic":true}]}]}"#,
        )
        .unwrap();
        assert_eq!(
            doc.blocks[0].spans[0].marks,
            Marks {
                italic: true,
                ..Marks::default()
            }
        );
    }
}
