use serde::{Deserialize, Serialize};

pub const MAX_TITLE_CHARS: usize = 100;
pub const MAX_BLOCKS: usize = 80;
pub const MAX_BLOCK_CHARS: usize = 600;
pub const MAX_DOCUMENT_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    #[default]
    Paragraph,
    Heading,
    Bullet,
    Quote,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marks {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub text: String,
    #[serde(flatten)]
    pub marks: Marks,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub kind: BlockKind,
    pub spans: Vec<Span>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    pub blocks: Vec<Block>,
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
        let json = serde_json::to_string(self).map_err(|_| "Could not encode the document")?;
        if json.len() > MAX_DOCUMENT_BYTES {
            return Err("Document exceeds 64 KiB");
        }
        Ok(json)
    }

    pub fn decode(json: &str) -> Result<Self, &'static str> {
        if json.len() > MAX_DOCUMENT_BYTES {
            return Err("Document exceeds 64 KiB");
        }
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

    fn validate(&self) -> Result<(), &'static str> {
        if self.blocks.is_empty() || self.blocks.len() > MAX_BLOCKS {
            return Err("A document must have between 1 and 80 blocks");
        }
        for block in &self.blocks {
            let mut count = 0;
            for span in &block.spans {
                if span.text.is_empty() || span.text.chars().any(char::is_control) {
                    return Err("Block spans must contain single-line text");
                }
                count += span.text.chars().count();
            }
            if count > MAX_BLOCK_CHARS {
                return Err("A block can contain at most 600 characters");
            }
        }
        Ok(())
    }
}

pub fn title(text: &str) -> Result<&str, &'static str> {
    let text = text.trim();
    if text.chars().count() > MAX_TITLE_CHARS || text.chars().any(char::is_control) {
        return Err("Use a single-line title of at most 100 characters");
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_preserves_rich_text_and_rejects_invalid_blocks() {
        let mut doc = Document {
            blocks: vec![Block {
                kind: BlockKind::Heading,
                spans: vec![Span {
                    text: "Crab 🦀".into(),
                    marks: Marks {
                        bold: true,
                        italic: false,
                    },
                }],
            }],
        };
        assert_eq!(Document::decode(&doc.encode().unwrap()).unwrap(), doc);
        assert!(doc.has_text());
        doc.blocks[0].spans[0].text = "crab\nblog".into();
        assert!(doc.encode().is_err());
        assert!(Document::decode(&" ".repeat(MAX_DOCUMENT_BYTES + 1)).is_err());
        assert!(!Document::default().has_text());
    }
}
