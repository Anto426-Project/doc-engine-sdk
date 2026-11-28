package com.anto426.docengine

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertTrue

class DocumentEngineIntegrationTest {
    @Test
    fun reportsCompiledPdfAndWordFormats() {
        val formats = DocumentEngine.supportedFormats()
        assertTrue(DocumentFormat.PDF in formats)
        assertTrue(DocumentFormat.DOCX in formats)
        assertTrue(DocumentFormat.DOC in formats)
        assertTrue(DocumentFormat.ODT in formats)
        assertTrue(DocumentFormat.RTF in formats)
        assertTrue(DocumentFormat.MARKDOWN in formats)
        assertTrue(DocumentFormat.PLAIN_TEXT in formats)
    }

    @Test
    fun opensRendersSearchesAndExportsMarkdownAndReopensPdf() {
        val md = """
            # Universita degli Studi del Molise

            Avviso tasse PagoPA 2026 e prenotazione navette universitarie.
            Codice avviso: 301000001234567890
        """.trimIndent().encodeToByteArray()

        DocumentEngine.open(md, hint = "avviso.md").use { session ->
            assertEquals(DocumentFormat.MARKDOWN, session.sourceFormat)
            assertTrue(session.pageCount >= 1)
            assertEquals(session.pageCount, session.metadata.pages.size)

            val light = session.renderPage(0, scale = 1.0f, theme = ReadingTheme.ORIGINAL)
            assertTrue(light.width > 100 && light.height > 100)
            assertEquals(light.width * light.height * 4, light.rgbaBytes.size)

            val dark = session.renderPage(0, scale = 1.0f, theme = ReadingTheme.DARK)
            assertEquals(light.width, dark.width)
            // Top-left background pixel must be dark in DARK reading theme (#14171D)
            val r = dark.rgbaBytes[0].toInt() and 0xFF
            val g = dark.rgbaBytes[1].toInt() and 0xFF
            val b = dark.rgbaBytes[2].toInt() and 0xFF
            assertTrue(r < 40 && g < 40 && b < 40, "Expected dark background, got rgb($r,$g,$b)")

            val tile = session.renderTile(0, scale = 1.0f, x = 0, y = 0, width = 128, height = 128)
            assertEquals(128, tile.width)
            assertEquals(128, tile.height)

            val text = session.extractPageText(0)
            assertTrue(text.contains("Molise"), "Unexpected extracted text: $text")

            val hits = session.search("pagopa", caseSensitive = false)
            assertTrue(hits.isNotEmpty(), "Expected at least one match for 'pagopa'")
            assertTrue(hits.first().rects.isNotEmpty())

            // Test word selection, line selection, range selection, and fast thumbnail rendering
            val hitRect = hits.first().rects.first()
            val cx = (hitRect.left + hitRect.right) / 2f
            val cy = (hitRect.top + hitRect.bottom) / 2f
            val wordSel = session.selectWordAt(0, cx, cy)
            assertTrue(wordSel != null && wordSel.text.contains("PagoPA", ignoreCase = true), "wordSel=$wordSel")
            assertTrue(wordSel.rects.isNotEmpty())

            val lineSel = session.selectLineAt(0, cx, cy)
            assertTrue(lineSel != null && lineSel.text.length >= wordSel.text.length, "lineSel=$lineSel")

            val rangeSel = session.selectRange(0, hitRect.left, cy, hitRect.right, cy)
            assertTrue(rangeSel != null && rangeSel.text.isNotBlank(), "rangeSel=$rangeSel")

            val thumb = session.renderThumbnail(0, maxSidePx = 200)
            assertTrue(thumb.width in 1..200 && thumb.height in 1..200)

            val pdfBytes = session.exportPdf()
            assertTrue(pdfBytes.size > 100)
            assertEquals("%PDF-", pdfBytes.decodeToString(0, 5))

            DocumentEngine.open(pdfBytes, hint = "exported.pdf").use { pdfSession ->
                assertEquals(DocumentFormat.PDF, pdfSession.sourceFormat)
                assertEquals(session.pageCount, pdfSession.pageCount)
                val reopenedText = pdfSession.extractPageText(0)
                assertTrue(reopenedText.contains("Molise"))
            }
        }
    }

    @Test
    fun opensRtfAndPlainTextAndHandlesErrors() {
        val rtf = """{\rtf1\ansi\deff0 {\fonttbl {\f0 Times New Roman;}} \f0\fs24 Comunicazione Segreteria Studenti UniMol.}""".encodeToByteArray()
        DocumentEngine.open(rtf, hint = "comunicazione.rtf").use { session ->
            assertEquals(DocumentFormat.RTF, session.sourceFormat)
            assertTrue(session.pageCount >= 1)
            assertTrue(session.extractPageText(0).contains("Segreteria"))
        }

        assertFailsWith<InvalidDocumentException> {
            DocumentEngine.open(ByteArray(0), hint = "empty.pdf")
        }

        val session = DocumentEngine.open("Testo semplice UniMol".encodeToByteArray(), hint = "note.txt")
        assertFailsWith<PageOutOfRangeException> {
            session.renderPage(99)
        }
        session.close()
        assertFailsWith<InvalidDocumentException> {
            session.renderPage(0)
        }
    }
}
