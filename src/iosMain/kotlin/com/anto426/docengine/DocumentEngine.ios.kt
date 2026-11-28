package com.anto426.docengine

/**
 * iOS entry point for [DocumentEngine].
 *
 * The Rust C-ABI library (`libdoc_engine.a` + `include/doc_engine.h`) is built on macOS via
 * `scripts/build-native-ios.sh` (targets `aarch64-apple-ios` and `aarch64-apple-ios-sim`).
 * Until an iOS static archive is linked on a macOS runner, calls fail fast with
 * [UnsupportedFormatException] so callers can degrade gracefully to platform QuickLook / WebView.
 */
actual object DocumentEngine {
    actual fun supportedFormats(): List<DocumentFormat> = emptyList()

    actual fun open(
        bytes: ByteArray,
        hint: String?,
        password: String?,
    ): DocumentSession {
        throw UnsupportedFormatException(
            "Native iOS libdoc_engine.a is not bundled in this build; run scripts/build-native-ios.sh on macOS.",
        )
    }
}
