package com.anto426.docengine.internal

import com.anto426.docengine.DocumentEngineException
import com.anto426.docengine.InvalidDocumentException
import com.anto426.docengine.NeedsPasswordException
import com.anto426.docengine.PageAnnotation
import com.anto426.docengine.PageLink
import com.anto426.docengine.PageOutOfRangeException
import com.anto426.docengine.PageRect
import com.anto426.docengine.RenderException
import com.anto426.docengine.RenderedPageBitmap
import com.anto426.docengine.SearchHit
import com.anto426.docengine.TextSelection
import com.anto426.docengine.UnsupportedFormatException
import com.anto426.docengine.WrongPasswordException
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

internal object EngineProtocol {
    val json: Json = Json {
        ignoreUnknownKeys = true
        isLenient = true
    }

    @Serializable
    data class Envelope<T>(
        val ok: Boolean,
        val data: T? = null,
        val code: String? = null,
        val message: String? = null,
    )

    @Serializable
    data class LastErrorPayload(
        val code: String = "INTERNAL",
        val message: String = "",
    )

    @Serializable
    data class RawPageLink(
        val page: Int,
        val rect: List<Float>,
        val uri: String? = null,
        val targetPage: Int? = null,
    ) {
        fun toDomain(): PageLink = PageLink(
            page = page,
            rect = rect.toPageRect(),
            uri = uri,
            targetPage = targetPage,
        )
    }

    @Serializable
    data class RawSearchHit(
        val page: Int,
        val snippet: String,
        val rects: List<List<Float>> = emptyList(),
    ) {
        fun toDomain(): SearchHit = SearchHit(
            page = page,
            snippet = snippet,
            rects = rects.map { it.toPageRect() },
        )
    }

    @Serializable
    data class RawPageAnnotation(
        val page: Int,
        val subtype: String,
        val author: String? = null,
        val contents: String? = null,
        val rect: List<Float>,
    ) {
        fun toDomain(): PageAnnotation = PageAnnotation(
            page = page,
            subtype = subtype,
            author = author,
            contents = contents,
            rect = rect.toPageRect(),
        )
    }

    @Serializable
    data class RawTextSelection(
        val page: Int,
        val startGlyph: Int,
        val endGlyph: Int,
        val text: String,
        val rects: List<List<Float>> = emptyList(),
    ) {
        fun toDomain(): TextSelection = TextSelection(
            page = page,
            startGlyph = startGlyph,
            endGlyph = endGlyph,
            text = text,
            rects = rects.map { it.toPageRect() },
        )
    }

    inline fun <reified T> decodeNullableEnvelope(rawJson: String): T? {
        val envelope = json.decodeFromString<Envelope<T?>>(rawJson)
        if (!envelope.ok) {
            throw mapEngineError(envelope.code ?: "INTERNAL", envelope.message ?: "Unknown native engine error")
        }
        return envelope.data
    }

    private fun List<Float>.toPageRect(): PageRect = PageRect(
        left = getOrElse(0) { 0f },
        top = getOrElse(1) { 0f },
        right = getOrElse(2) { 0f },
        bottom = getOrElse(3) { 0f },
    )

    inline fun <reified T> decodeEnvelope(rawJson: String): T {
        val envelope = json.decodeFromString<Envelope<T>>(rawJson)
        if (!envelope.ok) {
            throw mapEngineError(envelope.code ?: "INTERNAL", envelope.message ?: "Unknown native engine error")
        }
        return envelope.data ?: throw RenderException("Missing payload in native response")
    }

    fun throwLastError(rawLastErrorJson: String): Nothing {
        val err = runCatching { json.decodeFromString<LastErrorPayload>(rawLastErrorJson) }
            .getOrElse { LastErrorPayload("INTERNAL", rawLastErrorJson) }
        throw mapEngineError(err.code, err.message.ifBlank { "Native operation failed" })
    }

    fun mapEngineError(code: String, message: String): DocumentEngineException = when (code) {
        "NEEDS_PASSWORD" -> NeedsPasswordException(message)
        "WRONG_PASSWORD" -> WrongPasswordException(message)
        "UNSUPPORTED" -> UnsupportedFormatException(message)
        "INVALID" -> InvalidDocumentException(message)
        "BAD_PAGE" -> PageOutOfRangeException(message)
        else -> RenderException(message)
    }

    fun decodePackedRgbaFrame(packed: ByteArray): RenderedPageBitmap {
        if (packed.size < 8) {
            throw RenderException("Truncated RGBA frame (${packed.size} bytes)")
        }
        val width = ((packed[0].toInt() and 0xFF) shl 24) or
            ((packed[1].toInt() and 0xFF) shl 16) or
            ((packed[2].toInt() and 0xFF) shl 8) or
            (packed[3].toInt() and 0xFF)
        val height = ((packed[4].toInt() and 0xFF) shl 24) or
            ((packed[5].toInt() and 0xFF) shl 16) or
            ((packed[6].toInt() and 0xFF) shl 8) or
            (packed[7].toInt() and 0xFF)
        val expectedBytes = width * height * 4
        if (width <= 0 || height <= 0 || packed.size - 8 != expectedBytes) {
            throw RenderException("Invalid RGBA frame header ${width}x${height} for ${packed.size - 8} payload bytes")
        }
        return RenderedPageBitmap(
            width = width,
            height = height,
            rgbaBytes = packed.copyOfRange(8, packed.size),
        )
    }
}
