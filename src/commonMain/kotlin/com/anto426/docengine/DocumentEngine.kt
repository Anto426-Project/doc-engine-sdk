package com.anto426.docengine

/**
 * Unified pure-Rust document engine supporting PDF, Word (.docx/.doc), ODT, RTF,
 * Markdown, HTML, LaTeX, and Plain Text via extracted Storytold Craft crates.
 */
expect object DocumentEngine {
    /** Returns the list of formats compiled into the native engine binary. */
    fun supportedFormats(): List<DocumentFormat>

    /**
     * Opens a document from raw bytes.
     *
     * @param bytes Document content bytes.
     * @param hint Optional filename, extension, or MIME type used to disambiguate text/ZIP formats.
     * @param password Optional password for encrypted PDF/DOCX/DOC documents.
     */
    fun open(
        bytes: ByteArray,
        hint: String? = null,
        password: String? = null,
    ): DocumentSession
}

interface DocumentSession : AutoCloseable {
    val metadata: DocumentMetadata
    val pageCount: Int
    val sourceFormat: DocumentFormat

    fun renderPage(
        pageIndex: Int,
        scale: Float = 1.5f,
        theme: ReadingTheme = ReadingTheme.ORIGINAL,
    ): RenderedPageBitmap

    fun renderTile(
        pageIndex: Int,
        scale: Float,
        x: Int,
        y: Int,
        width: Int,
        height: Int,
        theme: ReadingTheme = ReadingTheme.ORIGINAL,
    ): RenderedPageBitmap

    fun renderThumbnail(
        pageIndex: Int,
        maxSidePx: Int = 280,
        theme: ReadingTheme = ReadingTheme.ORIGINAL,
    ): RenderedPageBitmap

    fun extractPageText(pageIndex: Int): String

    fun selectWordAt(pageIndex: Int, x: Float, y: Float): TextSelection?

    fun selectLineAt(pageIndex: Int, x: Float, y: Float): TextSelection?

    fun selectRange(
        pageIndex: Int,
        startX: Float,
        startY: Float,
        endX: Float,
        endY: Float,
    ): TextSelection?

    fun search(
        query: String,
        caseSensitive: Boolean = false,
        wholeWords: Boolean = false,
        maxResults: Int = 100,
    ): List<SearchHit>

    fun pageLinks(pageIndex: Int): List<PageLink>

    fun pageAnnotations(pageIndex: Int): List<PageAnnotation>

    /** Returns the document as PDF bytes (original PDF or rendered Word-to-PDF output). */
    fun exportPdf(): ByteArray

    override fun close()
}
