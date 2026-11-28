package com.anto426.docengine.internal

import java.io.File

internal object NativeDocEngine {
    init {
        loadNativeLibrary()
    }

    private fun loadNativeLibrary() {
        val explicitPath = System.getProperty("doc.engine.native.lib")
            ?: System.getenv("DOC_ENGINE_NATIVE_LIB")
        if (!explicitPath.isNullOrBlank() && File(explicitPath).isFile) {
            @Suppress("UnsafeDynamicallyLoadedCode")
            System.load(File(explicitPath).absolutePath)
            return
        }
        try {
            System.loadLibrary("doc_engine")
        } catch (first: UnsatisfiedLinkError) {
            // Fallback for desktop JVM host tests when invoked directly from IDE/Gradle
            val candidates = listOf(
                File("rust/target/release/doc_engine.dll"),
                File("rust/target/release/libdoc_engine.so"),
                File("rust/target/release/libdoc_engine.dylib"),
                File("rust/target/debug/doc_engine.dll"),
                File("rust/target/debug/libdoc_engine.so"),
                File("rust/target/debug/libdoc_engine.dylib"),
            )
            val found = candidates.firstOrNull { it.isFile }
            if (found != null) {
                @Suppress("UnsafeDynamicallyLoadedCode")
                System.load(found.absolutePath)
            } else {
                throw first
            }
        }
    }

    external fun nativeSupportedFormatsJson(): String
    external fun nativeLastErrorJson(): String
    external fun nativeOpen(bytes: ByteArray, hint: String?, password: String?): Long
    external fun nativeClose(handle: Long)
    external fun nativeMetadataJson(handle: Long): String
    external fun nativeRenderPage(handle: Long, pageIndex: Int, scale: Float, themeCode: Int): ByteArray?
    external fun nativeRenderTile(
        handle: Long,
        pageIndex: Int,
        scale: Float,
        x: Int,
        y: Int,
        w: Int,
        h: Int,
        themeCode: Int,
    ): ByteArray?
    external fun nativeRenderThumbnail(handle: Long, pageIndex: Int, maxSidePx: Int, themeCode: Int): ByteArray?
    external fun nativeExtractPageTextJson(handle: Long, pageIndex: Int): String
    external fun nativeSelectWordAtJson(handle: Long, pageIndex: Int, x: Float, y: Float): String
    external fun nativeSelectLineAtJson(handle: Long, pageIndex: Int, x: Float, y: Float): String
    external fun nativeSelectRangeJson(
        handle: Long,
        pageIndex: Int,
        startX: Float,
        startY: Float,
        endX: Float,
        endY: Float,
    ): String
    external fun nativeSearchJson(
        handle: Long,
        query: String,
        caseSensitive: Boolean,
        wholeWords: Boolean,
        maxResults: Int,
    ): String
    external fun nativePageLinksJson(handle: Long, pageIndex: Int): String
    external fun nativePageAnnotationsJson(handle: Long, pageIndex: Int): String
    external fun nativeExportPdf(handle: Long): ByteArray?
}
