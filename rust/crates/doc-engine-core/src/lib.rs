#![forbid(unsafe_code)]

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use pdfcraft_render::{
    DocInfo, LinkTarget, OpenError, OutlineItem, PageInfo, PageText, PersistentRenderer,
    ReadingColors, ReadingParams, RenderConfig, RenderRequest, RequestKind, Tile,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DocumentFormat {
    Pdf,
    Docx,
    Doc,
    Odt,
    Fodt,
    Rtf,
    Markdown,
    Html,
    Mht,
    Latex,
    PlainText,
}

impl DocumentFormat {
    pub fn from_hint(hint: &str) -> Option<Self> {
        let lower = hint.trim().to_ascii_lowercase();
        let mime = lower.split(';').next().unwrap_or("").trim();
        match mime {
            "application/pdf" | "pdf" => return Some(Self::Pdf),
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
            | "application/vnd.ms-word.document.macroenabled.12"
            | "docx"
            | "docm"
            | "dotx" => return Some(Self::Docx),
            "application/msword" | "doc" => return Some(Self::Doc),
            "application/vnd.oasis.opendocument.text"
            | "application/vnd.oasis.opendocument.text-template"
            | "odt"
            | "ott" => return Some(Self::Odt),
            "fodt" => return Some(Self::Fodt),
            "application/rtf" | "text/rtf" | "rtf" => return Some(Self::Rtf),
            "text/markdown" | "text/x-markdown" | "md" | "markdown" => return Some(Self::Markdown),
            "text/html" | "application/xhtml+xml" | "html" | "htm" | "xhtml" => {
                return Some(Self::Html);
            }
            "message/rfc822" | "multipart/related" | "mht" | "mhtml" => return Some(Self::Mht),
            "application/x-tex" | "application/x-latex" | "text/x-tex" | "tex" | "latex" | "ltx" => {
                return Some(Self::Latex);
            }
            "text/plain" | "txt" | "text" => return Some(Self::PlainText),
            _ => {}
        }

        // Strip query string / fragment and inspect file extension
        let path_part = lower.split(['?', '#']).next().unwrap_or(&lower);
        let ext = path_part.rsplit('.').next()?;
        if ext == path_part {
            return None;
        }
        match ext {
            "pdf" => Some(Self::Pdf),
            "docx" | "docm" | "dotx" => Some(Self::Docx),
            "doc" => Some(Self::Doc),
            "odt" | "ott" => Some(Self::Odt),
            "fodt" => Some(Self::Fodt),
            "rtf" => Some(Self::Rtf),
            "md" | "markdown" => Some(Self::Markdown),
            "html" | "htm" | "xhtml" => Some(Self::Html),
            "mht" | "mhtml" => Some(Self::Mht),
            "tex" | "latex" | "ltx" => Some(Self::Latex),
            "txt" | "text" | "log" => Some(Self::PlainText),
            _ => None,
        }
    }

    pub fn detect(bytes: &[u8], hint: Option<&str>) -> Option<Self> {
        let head = &bytes[..bytes.len().min(1024)];
        if head.windows(5).any(|w| w == b"%PDF-") {
            return Some(Self::Pdf);
        }

        // RTF magic
        let trimmed_start = head
            .iter()
            .position(|b| !b.is_ascii_whitespace())
            .map_or(head, |idx| &head[idx..]);
        if trimmed_start.starts_with(b"{\\rtf") {
            return Some(Self::Rtf);
        }

        // ZIP container (DOCX or ODT)
        if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") {
            if let Some(hint_fmt) = hint.and_then(Self::from_hint) {
                if matches!(hint_fmt, Self::Docx | Self::Odt) {
                    return Some(hint_fmt);
                }
            }
            let scan = &bytes[..bytes.len().min(16384)];
            if scan.windows(23).any(|w| w == b"application/vnd.oasis.o")
                || scan.windows(11).any(|w| w == b"content.xml")
            {
                return Some(Self::Odt);
            }
            if scan.windows(17).any(|w| w == b"word/document.xml")
                || scan.windows(19).any(|w| w == b"[Content_Types].xml")
            {
                return Some(Self::Docx);
            }
            return Some(Self::Docx);
        }

        // OLE2 Compound File Binary (encrypted OOXML DOCX or Word 97-2003 DOC)
        if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
            #[cfg(feature = "word")]
            {
                if wordcraft_docx::is_encrypted(bytes) {
                    return Some(Self::Docx);
                }
            }
            if let Some(Self::Docx) = hint.and_then(Self::from_hint) {
                return Some(Self::Docx);
            }
            return Some(Self::Doc);
        }

        // Explicit hint for text-based formats
        if let Some(hint_fmt) = hint.and_then(Self::from_hint) {
            return Some(hint_fmt);
        }

        // Flat OpenDocument XML
        if let Ok(text_head) = std::str::from_utf8(trimmed_start) {
            let low = text_head.to_ascii_lowercase();
            if low.contains("<office:document") {
                return Some(Self::Fodt);
            }
            if low.starts_with("<!doctype html") || low.starts_with("<html") {
                return Some(Self::Html);
            }
            if low.contains("\\documentclass") || low.contains("\\begin{document}") {
                return Some(Self::Latex);
            }
            if !bytes.contains(&0) {
                return Some(Self::PlainText);
            }
        }

        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum ReadingTheme {
    #[default]
    Original,
    Dark,
    HighContrastDark,
    Sepia,
}

impl ReadingTheme {
    pub fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Dark,
            2 => Self::HighContrastDark,
            3 => Self::Sepia,
            _ => Self::Original,
        }
    }

    pub fn to_reading_colors(self) -> ReadingColors {
        match self {
            Self::Original => ReadingColors::default(),
            Self::Dark => ReadingColors {
                params: Some(ReadingParams {
                    text: [0xEA, 0xEE, 0xF5],
                    background: [0x14, 0x17, 0x1D],
                    only_black: false,
                    line_art: true,
                }),
            },
            Self::HighContrastDark => ReadingColors::WHITE_ON_BLACK,
            Self::Sepia => ReadingColors {
                params: Some(ReadingParams {
                    text: [0x3B, 0x2F, 0x23],
                    background: [0xF4, 0xEC, 0xD8],
                    only_black: false,
                    line_art: true,
                }),
            },
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("document requires a password")]
    NeedsPassword,
    #[error("wrong password")]
    WrongPassword,
    #[error("unsupported document format: {0}")]
    Unsupported(String),
    #[error("invalid document: {0}")]
    Invalid(String),
    #[error("page {0} out of range")]
    BadPage(usize),
    #[error("render failed: {0}")]
    Render(String),
}

impl EngineError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::NeedsPassword => "NEEDS_PASSWORD",
            Self::WrongPassword => "WRONG_PASSWORD",
            Self::Unsupported(_) => "UNSUPPORTED",
            Self::Invalid(_) => "INVALID",
            Self::BadPage(_) => "BAD_PAGE",
            Self::Render(_) => "RENDER_ERROR",
        }
    }
}

impl From<OpenError> for EngineError {
    fn from(value: OpenError) -> Self {
        match value {
            OpenError::NeedsPassword => Self::NeedsPassword,
            OpenError::WrongPassword => Self::WrongPassword,
            OpenError::Unsupported(s) => Self::Unsupported(s),
            OpenError::Invalid(s) => Self::Invalid(s),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageMetadata {
    pub index: usize,
    pub width: f32,
    pub height: f32,
    pub rotation: u16,
    pub label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutlineEntry {
    pub title: String,
    pub page: Option<usize>,
    pub children: Vec<OutlineEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentMetadata {
    pub source_format: DocumentFormat,
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Option<String>,
    pub creator: Option<String>,
    pub producer: Option<String>,
    pub pdf_version: String,
    pub page_count: usize,
    pub file_size_bytes: usize,
    pub encrypted: bool,
    pub annotation_count: usize,
    pub pages: Vec<PageMetadata>,
    pub outline: Vec<OutlineEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageLinkInfo {
    pub page: usize,
    pub rect: [f32; 4],
    pub uri: Option<String>,
    pub target_page: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageAnnotationInfo {
    pub page: usize,
    pub subtype: String,
    pub author: Option<String>,
    pub contents: Option<String>,
    pub rect: [f32; 4],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextSelectionInfo {
    pub page: usize,
    pub start_glyph: usize,
    pub end_glyph: usize,
    pub text: String,
    pub rects: Vec<[f32; 4]>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub page: usize,
    pub snippet: String,
    pub rects: Vec<[f32; 4]>,
}

#[derive(Clone, Debug)]
pub struct RenderedImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Native RAM cache key for rendered page frames (scale quantized to 1/100th).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct FrameCacheKey {
    page_index: usize,
    scale_centi: u32,
    theme: ReadingTheme,
}

/// Bounded in-memory LRU cache of RGBA frames inside each open session (default 48 MiB).
struct FrameLruCache {
    max_bytes: usize,
    current_bytes: usize,
    entries: HashMap<FrameCacheKey, Arc<RenderedImage>>,
    order: VecDeque<FrameCacheKey>,
}

impl FrameLruCache {
    fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes,
            current_bytes: 0,
            entries: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    fn get(&mut self, key: FrameCacheKey) -> Option<Arc<RenderedImage>> {
        let img = self.entries.get(&key)?.clone();
        if let Some(pos) = self.order.iter().position(|k| *k == key) {
            self.order.remove(pos);
        }
        self.order.push_back(key);
        Some(img)
    }

    fn insert(&mut self, key: FrameCacheKey, img: Arc<RenderedImage>) {
        let size = img.rgba.len();
        if size > self.max_bytes {
            return;
        }
        if let Some(old) = self.entries.remove(&key) {
            self.current_bytes = self.current_bytes.saturating_sub(old.rgba.len());
            if let Some(pos) = self.order.iter().position(|k| *k == key) {
                self.order.remove(pos);
            }
        }
        while self.current_bytes + size > self.max_bytes {
            let Some(evict_key) = self.order.pop_front() else {
                break;
            };
            if let Some(evicted) = self.entries.remove(&evict_key) {
                self.current_bytes = self.current_bytes.saturating_sub(evicted.rgba.len());
            }
        }
        self.current_bytes += size;
        self.entries.insert(key, img);
        self.order.push_back(key);
    }
}

const DEFAULT_FRAME_CACHE_BYTES: usize = 48 * 1024 * 1024;

pub struct DocumentSession {
    source_format: DocumentFormat,
    pdf_bytes: Arc<Vec<u8>>,
    doc_info: DocInfo,
    /// Persistent multi-worker renderer sharing ONE parsed `Arc<Pdf>` and keeping per-worker
    /// `RenderCache` warm in RAM across all pages and reading-theme switches.
    renderer: PersistentRenderer,
    frame_cache: Mutex<FrameLruCache>,
    text_cache: Mutex<HashMap<usize, Arc<PageText>>>,
}

impl DocumentSession {
    pub fn open(
        bytes: Vec<u8>,
        hint: Option<&str>,
        password: Option<&str>,
    ) -> Result<Self, EngineError> {
        if bytes.is_empty() {
            return Err(EngineError::Invalid("empty document".into()));
        }

        let format = DocumentFormat::detect(&bytes, hint).ok_or_else(|| {
            EngineError::Unsupported(hint.unwrap_or("unknown binary format").to_string())
        })?;

        let (pdf_bytes, effective_password) = match format {
            DocumentFormat::Pdf => (Arc::new(bytes), password.map(Arc::<str>::from)),
            #[cfg(feature = "word")]
            word_fmt => {
                let converted = convert_word_format_to_pdf(word_fmt, &bytes, password)?;
                (Arc::new(converted), None)
            }
            #[cfg(not(feature = "word"))]
            other => {
                return Err(EngineError::Unsupported(format!(
                    "format {other:?} requires the 'word' feature"
                )));
            }
        };

        // Single parse: inspect structure + keep Arc<Pdf> alive for the persistent renderer!
        let (doc_info, parsed_pdf) =
            pdfcraft_render::inspect_and_open(pdf_bytes.clone(), effective_password.as_deref())?;
        let config = RenderConfig {
            password: effective_password,
            ..RenderConfig::default()
        }
        .on_screen();
        let workers = std::thread::available_parallelism()
            .map(|n| (n.get() / 2).clamp(2, 4))
            .unwrap_or(2);
        let renderer = PersistentRenderer::from_parsed(parsed_pdf, config, workers);

        Ok(Self {
            source_format: format,
            pdf_bytes,
            doc_info,
            renderer,
            frame_cache: Mutex::new(FrameLruCache::new(DEFAULT_FRAME_CACHE_BYTES)),
            text_cache: Mutex::new(HashMap::new()),
        })
    }

    pub fn source_format(&self) -> DocumentFormat {
        self.source_format
    }

    pub fn page_count(&self) -> usize {
        self.doc_info.pages.len()
    }

    pub fn metadata(&self) -> DocumentMetadata {
        DocumentMetadata {
            source_format: self.source_format,
            title: self.doc_info.title.clone(),
            author: self.doc_info.author.clone(),
            subject: self.doc_info.subject.clone(),
            keywords: self.doc_info.keywords.clone(),
            creator: self.doc_info.creator.clone(),
            producer: self.doc_info.producer.clone(),
            pdf_version: self.doc_info.pdf_version.clone(),
            page_count: self.doc_info.pages.len(),
            file_size_bytes: self.doc_info.file_size,
            encrypted: self.doc_info.encrypted,
            annotation_count: self
                .doc_info
                .annotations
                .iter()
                .filter(|a| a.contents.as_ref().is_some_and(|c| !c.trim().is_empty()))
                .count(),
            pages: self
                .doc_info
                .pages
                .iter()
                .enumerate()
                .map(|(index, p)| page_metadata(index, p))
                .collect(),
            outline: self.doc_info.outline.iter().map(outline_entry).collect(),
        }
    }

    pub fn render_page(
        &self,
        page_index: usize,
        scale: f32,
        theme: ReadingTheme,
    ) -> Result<RenderedImage, EngineError> {
        if page_index >= self.doc_info.pages.len() {
            return Err(EngineError::BadPage(page_index));
        }
        let safe_scale = if scale.is_finite() && scale > 0.05 {
            scale.clamp(0.1, 8.0)
        } else {
            1.5
        };
        let cache_key = FrameCacheKey {
            page_index,
            scale_centi: (safe_scale * 100.0).round() as u32,
            theme,
        };
        if let Ok(mut cache) = self.frame_cache.lock()
            && let Some(hit) = cache.get(cache_key)
        {
            return Ok((*hit).clone());
        }

        let img = self.render_internal(page_index, safe_scale, None, theme, false)?;
        if let Ok(mut cache) = self.frame_cache.lock() {
            cache.insert(cache_key, Arc::new(img.clone()));
        }
        Ok(img)
    }

    pub fn render_tile(
        &self,
        page_index: usize,
        scale: f32,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        theme: ReadingTheme,
    ) -> Result<RenderedImage, EngineError> {
        self.render_internal(page_index, scale, Some(Tile { x, y, w, h }), theme, false)
    }

    /// Fast low-detail thumbnail render (`preview = true` skips tiny sub-pixel images).
    pub fn render_thumbnail(
        &self,
        page_index: usize,
        max_side_px: u32,
        theme: ReadingTheme,
    ) -> Result<RenderedImage, EngineError> {
        let Some(page_info) = self.doc_info.pages.get(page_index) else {
            return Err(EngineError::BadPage(page_index));
        };
        let target = max_side_px.clamp(64, 512) as f32;
        let longest = page_info.width.max(page_info.height).max(1.0);
        let scale = (target / longest).clamp(0.08, 1.0);
        let cache_key = FrameCacheKey {
            page_index,
            scale_centi: ((scale * 100.0).round() as u32).max(1) | 0x8000_0000,
            theme,
        };
        if let Ok(mut cache) = self.frame_cache.lock()
            && let Some(hit) = cache.get(cache_key)
        {
            return Ok((*hit).clone());
        }
        let img = self.render_internal(page_index, scale, None, theme, true)?;
        if let Ok(mut cache) = self.frame_cache.lock() {
            cache.insert(cache_key, Arc::new(img.clone()));
        }
        Ok(img)
    }

    fn render_internal(
        &self,
        page_index: usize,
        scale: f32,
        tile: Option<Tile>,
        theme: ReadingTheme,
        preview: bool,
    ) -> Result<RenderedImage, EngineError> {
        if page_index >= self.doc_info.pages.len() {
            return Err(EngineError::BadPage(page_index));
        }
        let safe_scale = if scale.is_finite() && scale > 0.05 {
            scale.clamp(0.05, 8.0)
        } else {
            1.5
        };

        let rendered = self.renderer.render_with_reading(
            RenderRequest {
                page: page_index,
                kind: RequestKind::Pixels,
                tile,
                scale: safe_scale,
                tag: 0,
                preview,
            },
            theme.to_reading_colors(),
        );

        if let Some(err) = rendered.error {
            return Err(EngineError::Render(err));
        }

        Ok(RenderedImage {
            width: rendered.width,
            height: rendered.height,
            rgba: rendered.rgba.to_vec(),
        })
    }

    fn get_or_extract_text(&self, page_index: usize) -> Result<Arc<PageText>, EngineError> {
        if page_index >= self.doc_info.pages.len() {
            return Err(EngineError::BadPage(page_index));
        }
        {
            let cache = self
                .text_cache
                .lock()
                .map_err(|_| EngineError::Render("text cache mutex poisoned".into()))?;
            if let Some(existing) = cache.get(&page_index) {
                return Ok(existing.clone());
            }
        }

        let rendered = self.renderer.render_with_reading(
            RenderRequest {
                page: page_index,
                kind: RequestKind::Text,
                tile: None,
                scale: 1.0,
                tag: 0,
                preview: false,
            },
            ReadingColors::default(),
        );

        if let Some(err) = rendered.error {
            return Err(EngineError::Render(err));
        }
        let page_text = rendered.text.unwrap_or_else(|| Arc::new(PageText::default()));

        let mut cache = self
            .text_cache
            .lock()
            .map_err(|_| EngineError::Render("text cache mutex poisoned".into()))?;
        cache.insert(page_index, page_text.clone());
        Ok(page_text)
    }

    pub fn extract_page_text(&self, page_index: usize) -> Result<String, EngineError> {
        let text = self.get_or_extract_text(page_index)?;
        Ok(text.plain_text())
    }

    /// Selects the word nearest to `(x, y)` in PDF view-space points (`[0..width, 0..height]`).
    pub fn select_word_at(
        &self,
        page_index: usize,
        x: f32,
        y: f32,
    ) -> Result<Option<TextSelectionInfo>, EngineError> {
        let page_text = self.get_or_extract_text(page_index)?;
        if page_text.is_empty() {
            return Ok(None);
        }
        let Some(glyph_idx) = page_text.glyph_at(x, y).or_else(|| page_text.nearest(x, y)) else {
            return Ok(None);
        };
        let Some((first, last)) = page_text.word_at(glyph_idx) else {
            return Ok(None);
        };
        let range = first..(last + 1);
        let text = page_text.text_of(range.clone());
        if text.trim().is_empty() {
            return Ok(None);
        }
        let rects = page_text.line_rects(range);
        Ok(Some(TextSelectionInfo {
            page: page_index,
            start_glyph: first,
            end_glyph: last,
            text,
            rects,
        }))
    }

    /// Selects the full line nearest to `(x, y)` in PDF view-space points.
    pub fn select_line_at(
        &self,
        page_index: usize,
        x: f32,
        y: f32,
    ) -> Result<Option<TextSelectionInfo>, EngineError> {
        let page_text = self.get_or_extract_text(page_index)?;
        if page_text.is_empty() {
            return Ok(None);
        }
        let Some(glyph_idx) = page_text.glyph_at(x, y).or_else(|| page_text.nearest(x, y)) else {
            return Ok(None);
        };
        let Some((first, last)) = page_text.line_at(glyph_idx) else {
            return Ok(None);
        };
        let range = first..(last + 1);
        let text = page_text.text_of(range.clone());
        if text.trim().is_empty() {
            return Ok(None);
        }
        let rects = page_text.line_rects(range);
        Ok(Some(TextSelectionInfo {
            page: page_index,
            start_glyph: first,
            end_glyph: last,
            text,
            rects,
        }))
    }

    /// Selects text between `(start_x, start_y)` and `(end_x, end_y)` using PdfCraft's visual
    /// multi-column row selection (matching Apple Preview), falling back to reading order.
    pub fn select_range(
        &self,
        page_index: usize,
        start_x: f32,
        start_y: f32,
        end_x: f32,
        end_y: f32,
    ) -> Result<Option<TextSelectionInfo>, EngineError> {
        let page_text = self.get_or_extract_text(page_index)?;
        if page_text.is_empty() {
            return Ok(None);
        }
        let Some(anchor) = page_text
            .glyph_at(start_x, start_y)
            .or_else(|| page_text.nearest(start_x, start_y))
        else {
            return Ok(None);
        };
        let Some(head) = page_text
            .glyph_at(end_x, end_y)
            .or_else(|| page_text.nearest(end_x, end_y))
        else {
            return Ok(None);
        };
        if let Some(visual_glyphs) = page_text.visual_between(anchor, head, Some(end_x))
            && !visual_glyphs.is_empty()
        {
            let mut text = String::new();
            let mut prev_line = None;
            for (pos, &g_idx) in visual_glyphs.iter().enumerate() {
                let Some(g) = page_text.glyphs.get(g_idx) else {
                    continue;
                };
                if pos > 0 {
                    if prev_line != Some(page_text.line_of[g_idx]) {
                        text.push('\n');
                    } else if page_text.space_before[g_idx] {
                        text.push(' ');
                    }
                }
                text.push_str(&g.text);
                prev_line = Some(page_text.line_of[g_idx]);
            }
            let rects = page_text.glyph_rects(&visual_glyphs);
            let first = *visual_glyphs.first().unwrap_or(&anchor);
            let last = *visual_glyphs.last().unwrap_or(&head);
            return Ok(Some(TextSelectionInfo {
                page: page_index,
                start_glyph: first,
                end_glyph: last,
                text,
                rects,
            }));
        }
        let first = anchor.min(head);
        let last = anchor.max(head);
        let range = first..(last + 1);
        let text = page_text.text_of(range.clone());
        let rects = page_text.line_rects(range);
        Ok(Some(TextSelectionInfo {
            page: page_index,
            start_glyph: first,
            end_glyph: last,
            text,
            rects,
        }))
    }

    pub fn page_annotations(&self, page_index: usize) -> Result<Vec<PageAnnotationInfo>, EngineError> {
        let Some(page_info) = self.doc_info.pages.get(page_index) else {
            return Err(EngineError::BadPage(page_index));
        };
        let mut out = Vec::new();
        for annot in self.doc_info.annotations.iter().filter(|a| a.page == page_index) {
            let contents = annot.contents.as_deref().map(str::trim).filter(|s| !s.is_empty());
            if contents.is_none() {
                continue;
            }
            let [x0, y0, x1, y1] = annot.rect;
            let a = page_info.user_to_view(x0, y0);
            let b = page_info.user_to_view(x1, y1);
            out.push(PageAnnotationInfo {
                page: page_index,
                subtype: annot.subtype.clone(),
                author: annot.author.clone(),
                contents: contents.map(str::to_string),
                rect: [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[0].max(b[0]),
                    a[1].max(b[1]),
                ],
            });
        }
        Ok(out)
    }

    pub fn search(
        &self,
        query: &str,
        case_sensitive: bool,
        whole_words: bool,
        max_results: usize,
    ) -> Result<Vec<SearchHit>, EngineError> {
        let needle = query.trim();
        if needle.is_empty() || max_results == 0 {
            return Ok(Vec::new());
        }

        let mut hits = Vec::new();
        for page_idx in 0..self.doc_info.pages.len() {
            if hits.len() >= max_results {
                break;
            }
            let remaining = max_results - hits.len();
            let page_text = self.get_or_extract_text(page_idx)?;
            let ranges = page_text.find_opts_limited(needle, case_sensitive, whole_words, remaining);
            for range in ranges {
                let ctx_start = range.start.saturating_sub(24);
                let ctx_end = (range.end + 24).min(page_text.glyphs.len());
                let snippet = page_text
                    .text_of(ctx_start..ctx_end)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                let rects = page_text.line_rects(range);
                hits.push(SearchHit {
                    page: page_idx,
                    snippet,
                    rects,
                });
            }
        }
        Ok(hits)
    }

    pub fn page_links(&self, page_index: usize) -> Result<Vec<PageLinkInfo>, EngineError> {
        let Some(page_info) = self.doc_info.pages.get(page_index) else {
            return Err(EngineError::BadPage(page_index));
        };
        let mut out = Vec::new();
        for link in self.doc_info.links.iter().filter(|l| l.page == page_index) {
            let [x0, y0, x1, y1] = link.rect;
            let a = page_info.user_to_view(x0, y0);
            let b = page_info.user_to_view(x1, y1);
            let view_rect = [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[0].max(b[0]),
                a[1].max(b[1]),
            ];
            match &link.target {
                LinkTarget::Uri(uri) => out.push(PageLinkInfo {
                    page: page_index,
                    rect: view_rect,
                    uri: Some(uri.clone()),
                    target_page: None,
                }),
                LinkTarget::Page(target_page, _) => out.push(PageLinkInfo {
                    page: page_index,
                    rect: view_rect,
                    uri: None,
                    target_page: Some(*target_page),
                }),
                _ => {}
            }
        }
        Ok(out)
    }

    pub fn export_pdf(&self) -> Vec<u8> {
        (*self.pdf_bytes).clone()
    }
}

fn page_metadata(index: usize, p: &PageInfo) -> PageMetadata {
    PageMetadata {
        index,
        width: p.width,
        height: p.height,
        rotation: p.rotation,
        label: p.label.clone(),
    }
}

fn outline_entry(item: &OutlineItem) -> OutlineEntry {
    OutlineEntry {
        title: item.title.clone(),
        page: item.page,
        children: item.children.iter().map(outline_entry).collect(),
    }
}

#[cfg(feature = "word")]
fn convert_word_format_to_pdf(
    format: DocumentFormat,
    bytes: &[u8],
    password: Option<&str>,
) -> Result<Vec<u8>, EngineError> {
    let doc = match format {
        DocumentFormat::Docx => wordcraft_docx::read_with_password(bytes, password).map_err(|e| {
            let msg = e.to_string();
            if msg.contains(wordcraft_docx::PASSWORD_REQUIRED) {
                EngineError::NeedsPassword
            } else if msg.contains(wordcraft_docx::WRONG_PASSWORD) {
                EngineError::WrongPassword
            } else {
                EngineError::Invalid(msg)
            }
        })?,
        DocumentFormat::Doc => {
            wordcraft_docbin::read_with_password(bytes, password).map_err(|e| {
                let msg = e.to_string();
                let low = msg.to_ascii_lowercase();
                if low.contains("password") && low.contains("wrong") {
                    EngineError::WrongPassword
                } else if low.contains("password") || low.contains("encrypted") {
                    EngineError::NeedsPassword
                } else {
                    EngineError::Invalid(msg)
                }
            })?
        }
        DocumentFormat::Odt => import_via_formats("odt", bytes)?,
        DocumentFormat::Fodt => import_via_formats("fodt", bytes)?,
        DocumentFormat::Rtf => import_via_formats("rtf", bytes)?,
        DocumentFormat::Markdown => import_via_formats("md", bytes)?,
        DocumentFormat::Html => import_via_formats("html", bytes)?,
        DocumentFormat::Mht => import_via_formats("mht", bytes)?,
        DocumentFormat::Latex => import_via_formats("tex", bytes)?,
        DocumentFormat::PlainText => import_via_formats("txt", bytes)?,
        DocumentFormat::Pdf => unreachable!(),
    };

    wordcraft_pdf::export(&doc, &wordcraft_pdf::PdfOptions::default())
        .map_err(|e| EngineError::Render(format!("word-to-pdf export failed: {e}")))
}

#[cfg(feature = "word")]
fn import_via_formats(ext: &str, bytes: &[u8]) -> Result<wordcraft_doc::Document, EngineError> {
    wordcraft_formats::import(ext, bytes)
        .ok_or_else(|| EngineError::Unsupported(format!("unsupported extension: {ext}")))?
        .map_err(|msg| {
            let low = msg.to_ascii_lowercase();
            if low.contains("password") {
                EngineError::NeedsPassword
            } else {
                EngineError::Invalid(msg)
            }
        })
}

pub fn supported_formats() -> Vec<DocumentFormat> {
    let mut out = Vec::new();
    #[cfg(feature = "pdf")]
    out.push(DocumentFormat::Pdf);
    #[cfg(feature = "word")]
    out.extend_from_slice(&[
        DocumentFormat::Docx,
        DocumentFormat::Doc,
        DocumentFormat::Odt,
        DocumentFormat::Fodt,
        DocumentFormat::Rtf,
        DocumentFormat::Markdown,
        DocumentFormat::Html,
        DocumentFormat::Mht,
        DocumentFormat::Latex,
        DocumentFormat::PlainText,
    ]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_render_search_and_export_markdown_and_docx() {
        let md = b"# Universita degli Studi del Molise\n\nAvviso importante per gli studenti del corso di Informatica.\n\n- Tasse PagoPA\n- Navette trasporti\n";
        let session = DocumentSession::open(md.to_vec(), Some("avviso.md"), None).expect("open md");
        assert_eq!(session.source_format(), DocumentFormat::Markdown);
        assert!(session.page_count() >= 1);

        let meta = session.metadata();
        assert_eq!(meta.page_count, session.page_count());
        assert!(meta.pages[0].width > 100.0);

        let img_light = session.render_page(0, 1.0, ReadingTheme::Original).expect("render light");
        assert!(img_light.width > 100 && img_light.height > 100);
        assert_eq!(img_light.rgba.len(), (img_light.width * img_light.height * 4) as usize);

        let img_dark = session.render_page(0, 1.0, ReadingTheme::Dark).expect("render dark");
        assert_eq!(img_dark.width, img_light.width);
        // Background corner pixel in dark theme should be dark (#14171D)
        assert!(img_dark.rgba[0] < 40 && img_dark.rgba[1] < 40 && img_dark.rgba[2] < 40);

        let text = session.extract_page_text(0).expect("extract text");
        assert!(text.contains("Molise"), "extracted text: {text}");

        let hits = session.search("pagopa", false, false, 10).expect("search");
        assert!(!hits.is_empty(), "expected search hit for pagopa");

        // Exported PDF bytes must reopen natively as PDF
        let exported_pdf = session.export_pdf();
        assert!(exported_pdf.starts_with(b"%PDF-"));
        let reopened = DocumentSession::open(exported_pdf, Some("out.pdf"), None).expect("reopen pdf");
        assert_eq!(reopened.source_format(), DocumentFormat::Pdf);
        assert_eq!(reopened.page_count(), session.page_count());

        // Also round-trip a real DOCX created by wordcraft-docx!
        let word_doc = wordcraft_formats::txt::import(b"Ricevuta PagoPA UniMol 2026");
        let docx_bytes = wordcraft_docx::write(&word_doc).expect("write docx");
        let docx_session = DocumentSession::open(docx_bytes, Some("ricevuta.docx"), None).expect("open docx");
        assert_eq!(docx_session.source_format(), DocumentFormat::Docx);
        let docx_text = docx_session.extract_page_text(0).expect("docx text");
        assert!(docx_text.contains("Ricevuta"), "docx text: {docx_text}");
    }
}
