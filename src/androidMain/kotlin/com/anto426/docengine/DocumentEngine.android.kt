package com.anto426.docengine

import android.graphics.Bitmap
import com.anto426.docengine.internal.EngineProtocol
import com.anto426.docengine.internal.NativeDocEngine
import java.nio.ByteBuffer
import java.util.concurrent.atomic.AtomicBoolean

actual object DocumentEngine {
    actual fun supportedFormats(): List<DocumentFormat> {
        val raw = NativeDocEngine.nativeSupportedFormatsJson()
        return EngineProtocol.decodeEnvelope(raw)
    }

    actual fun open(
        bytes: ByteArray,
        hint: String?,
        password: String?,
    ): DocumentSession {
        val handle = NativeDocEngine.nativeOpen(bytes, hint, password)
        if (handle == 0L) {
            EngineProtocol.throwLastError(NativeDocEngine.nativeLastErrorJson())
        }
        val metadata = try {
            EngineProtocol.decodeEnvelope<DocumentMetadata>(
                NativeDocEngine.nativeMetadataJson(handle),
            )
        } catch (t: Throwable) {
            NativeDocEngine.nativeClose(handle)
            throw t
        }
        return AndroidDocumentSession(handle = handle, metadata = metadata)
    }
}

private class AndroidDocumentSession(
    private val handle: Long,
    override val metadata: DocumentMetadata,
) : DocumentSession {
    private val closed = AtomicBoolean(false)

    override val pageCount: Int get() = metadata.pageCount
    override val sourceFormat: DocumentFormat get() = metadata.sourceFormat

    private fun requireOpen() {
        if (closed.get()) {
            throw InvalidDocumentException("DocumentSession is already closed")
        }
    }

    override fun renderPage(
        pageIndex: Int,
        scale: Float,
        theme: ReadingTheme,
    ): RenderedPageBitmap {
        requireOpen()
        val packed = NativeDocEngine.nativeRenderPage(handle, pageIndex, scale, theme.nativeCode)
            ?: EngineProtocol.throwLastError(NativeDocEngine.nativeLastErrorJson())
        return EngineProtocol.decodePackedRgbaFrame(packed)
    }

    override fun renderTile(
        pageIndex: Int,
        scale: Float,
        x: Int,
        y: Int,
        width: Int,
        height: Int,
        theme: ReadingTheme,
    ): RenderedPageBitmap {
        requireOpen()
        val packed = NativeDocEngine.nativeRenderTile(
            handle = handle,
            pageIndex = pageIndex,
            scale = scale,
            x = x,
            y = y,
            w = width,
            h = height,
            themeCode = theme.nativeCode,
        ) ?: EngineProtocol.throwLastError(NativeDocEngine.nativeLastErrorJson())
        return EngineProtocol.decodePackedRgbaFrame(packed)
    }

    override fun renderThumbnail(
        pageIndex: Int,
        maxSidePx: Int,
        theme: ReadingTheme,
    ): RenderedPageBitmap {
        requireOpen()
        val packed = NativeDocEngine.nativeRenderThumbnail(handle, pageIndex, maxSidePx, theme.nativeCode)
            ?: EngineProtocol.throwLastError(NativeDocEngine.nativeLastErrorJson())
        return EngineProtocol.decodePackedRgbaFrame(packed)
    }

    override fun extractPageText(pageIndex: Int): String {
        requireOpen()
        return EngineProtocol.decodeEnvelope(NativeDocEngine.nativeExtractPageTextJson(handle, pageIndex))
    }

    override fun selectWordAt(pageIndex: Int, x: Float, y: Float): TextSelection? {
        requireOpen()
        val raw: EngineProtocol.RawTextSelection? = EngineProtocol.decodeNullableEnvelope(
            NativeDocEngine.nativeSelectWordAtJson(handle, pageIndex, x, y),
        )
        return raw?.toDomain()
    }

    override fun selectLineAt(pageIndex: Int, x: Float, y: Float): TextSelection? {
        requireOpen()
        val raw: EngineProtocol.RawTextSelection? = EngineProtocol.decodeNullableEnvelope(
            NativeDocEngine.nativeSelectLineAtJson(handle, pageIndex, x, y),
        )
        return raw?.toDomain()
    }

    override fun selectRange(
        pageIndex: Int,
        startX: Float,
        startY: Float,
        endX: Float,
        endY: Float,
    ): TextSelection? {
        requireOpen()
        val raw: EngineProtocol.RawTextSelection? = EngineProtocol.decodeNullableEnvelope(
            NativeDocEngine.nativeSelectRangeJson(handle, pageIndex, startX, startY, endX, endY),
        )
        return raw?.toDomain()
    }

    override fun search(
        query: String,
        caseSensitive: Boolean,
        wholeWords: Boolean,
        maxResults: Int,
    ): List<SearchHit> {
        requireOpen()
        val rawHits: List<EngineProtocol.RawSearchHit> = EngineProtocol.decodeEnvelope(
            NativeDocEngine.nativeSearchJson(handle, query, caseSensitive, wholeWords, maxResults),
        )
        return rawHits.map { it.toDomain() }
    }

    override fun pageLinks(pageIndex: Int): List<PageLink> {
        requireOpen()
        val rawLinks: List<EngineProtocol.RawPageLink> = EngineProtocol.decodeEnvelope(
            NativeDocEngine.nativePageLinksJson(handle, pageIndex),
        )
        return rawLinks.map { it.toDomain() }
    }

    override fun pageAnnotations(pageIndex: Int): List<PageAnnotation> {
        requireOpen()
        val rawAnnotations: List<EngineProtocol.RawPageAnnotation> = EngineProtocol.decodeEnvelope(
            NativeDocEngine.nativePageAnnotationsJson(handle, pageIndex),
        )
        return rawAnnotations.map { it.toDomain() }
    }

    override fun exportPdf(): ByteArray {
        requireOpen()
        return NativeDocEngine.nativeExportPdf(handle)
            ?: EngineProtocol.throwLastError(NativeDocEngine.nativeLastErrorJson())
    }

    override fun close() {
        if (closed.compareAndSet(false, true)) {
            NativeDocEngine.nativeClose(handle)
        }
    }
}

/**
 * Converts premultiplied RGBA8 bytes returned by [DocumentSession.renderPage] or
 * [DocumentSession.renderTile] directly into an Android [Bitmap] (`ARGB_8888`).
 */
fun RenderedPageBitmap.toAndroidBitmap(): Bitmap {
    val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
    bitmap.copyPixelsFromBuffer(ByteBuffer.wrap(rgbaBytes))
    return bitmap
}

/**
 * Converts premultiplied RGBA8 bytes into a GPU-resident [Bitmap.Config.HARDWARE] bitmap
 * (GraphicBuffer) and calls [Bitmap.prepareToDraw] so Skia/HWUI composites pages directly
 * from GPU memory without per-frame CPU->GPU texture uploads. Falls back to `ARGB_8888`
 * if hardware bitmaps are unsupported (e.g., Robolectric host tests).
 */
fun RenderedPageBitmap.toHardwareAndroidBitmap(): Bitmap {
    val software = toAndroidBitmap()
    val hardware = runCatching { software.copy(Bitmap.Config.HARDWARE, false) }.getOrNull()
    return if (hardware != null) {
        software.recycle()
        runCatching { hardware.prepareToDraw() }
        hardware
    } else {
        runCatching { software.prepareToDraw() }
        software
    }
}
