# Third-Party Attribution

`doc-engine-sdk` packages pure-Rust document engines from the Storytold Craft ecosystem (licensed under **MIT OR Apache-2.0**):

| Upstream Project | Repository | License | Extracted Crates |
|---|---|---|---|
| **PdfCraft** | https://github.com/storytold/pdfcraft | MIT OR Apache-2.0 | `pdfcraft-geom`, `pdfcraft-cos`, `pdfcraft-fonts`, `pdfcraft-render` + vendored `lopdf`, `vello_common`, `vello_cpu` |
| **WordCraft** | https://github.com/storytold/wordcraft | MIT OR Apache-2.0 | `wordcraft-geom`, `wordcraft-doc`, `wordcraft-fonts`, `wordcraft-layout`, `wordcraft-docx`, `wordcraft-docbin`, `wordcraft-formats`, `wordcraft-pdf` |
| **Craft-Libs** | https://github.com/storytold/craft-libs | MIT OR Apache-2.0 | `craft-pdf`, `craft-docx`, `craft-doc-binary`, `craft-odf`, `craft-rtf`, `craft-markdown`, `craft-html`, `craft-latex`, `craft-wordmodel`, `hayro*`, `krilla` |

Future modular backends (via Cargo feature flags `grid` and `deck`):
- **GridCraft** (`https://github.com/storytold/gridcraft`, MIT OR Apache-2.0) — `.xlsx`, `.xls`, `.ods`, `.csv`
- **DeckCraft** (`https://github.com/storytold/deckcraft`, MIT OR Apache-2.0) — `.pptx`, `.odp`
