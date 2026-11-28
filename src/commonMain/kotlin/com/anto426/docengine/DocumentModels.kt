package com.anto426.docengine

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

@Serializable
enum class DocumentFormat {
    @SerialName("PDF")
    PDF,

    @SerialName("DOCX")
    DOCX,

    @SerialName("DOC")
    DOC,

    @SerialName("ODT")
    ODT,

    @SerialName("FODT")
    FODT,

    @SerialName("RTF")
    RTF,

    @SerialName("MARKDOWN")
    MARKDOWN,

    @SerialName("HTML")
    HTML,

    @SerialName("MHT")
    MHT,

    @SerialName("LATEX")
    LATEX,

    @SerialName("PLAIN_TEXT")
    PLAIN_TEXT,
}

enum class ReadingTheme(val nativeCode: Int) {
    ORIGINAL(0),
    DARK(1),
    HIGH_CONTRAST_DARK(2),
    SEPIA(3),
}

@Serializable
data class PageInfo(
    val index: Int,
    val width: Float,
    val height: Float,
    val rotation: Int = 0,
    val label: String = "",
)

@Serializable
data class OutlineEntry(
    val title: String,
    val page: Int? = null,
    val children: List<OutlineEntry> = emptyList(),
)

@Serializable
data class DocumentMetadata(
    val sourceFormat: DocumentFormat,
    val title: String? = null,
    val author: String? = null,
    val subject: String? = null,
    val keywords: String? = null,
    val creator: String? = null,
    val producer: String? = null,
    val pdfVersion: String = "",
    val pageCount: Int,
    val fileSizeBytes: Int,
    val encrypted: Boolean = false,
    val annotationCount: Int = 0,
    val pages: List<PageInfo> = emptyList(),
    val outline: List<OutlineEntry> = emptyList(),
)

data class PageRect(
    val left: Float,
    val top: Float,
    val right: Float,
    val bottom: Float,
)

data class PageLink(
    val page: Int,
    val rect: PageRect,
    val uri: String? = null,
    val targetPage: Int? = null,
)

data class PageAnnotation(
    val page: Int,
    val subtype: String,
    val author: String? = null,
    val contents: String? = null,
    val rect: PageRect,
)

data class TextSelection(
    val page: Int,
    val startGlyph: Int,
    val endGlyph: Int,
    val text: String,
    val rects: List<PageRect>,
)

data class SearchHit(
    val page: Int,
    val snippet: String,
    val rects: List<PageRect>,
)

class RenderedPageBitmap(
    val width: Int,
    val height: Int,
    /** Premultiplied RGBA8 pixels, row-major (`width * height * 4` bytes). */
    val rgbaBytes: ByteArray,
)

sealed class DocumentEngineException(
    message: String,
    cause: Throwable? = null,
) : Exception(message, cause)

class NeedsPasswordException(message: String = "Document requires a password") :
    DocumentEngineException(message)

class WrongPasswordException(message: String = "Incorrect document password") :
    DocumentEngineException(message)

class UnsupportedFormatException(message: String) :
    DocumentEngineException(message)

class InvalidDocumentException(message: String) :
    DocumentEngineException(message)

class PageOutOfRangeException(message: String) :
    DocumentEngineException(message)

class RenderException(message: String) :
    DocumentEngineException(message)
