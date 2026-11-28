#ifndef DOC_ENGINE_H
#define DOC_ENGINE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct DocEngineBytes {
    uint8_t* ptr;
    size_t len;
} DocEngineBytes;

char* doc_engine_supported_formats_json(void);
char* doc_engine_last_error_json(void);
int64_t doc_engine_open(const uint8_t* data, size_t len, const char* hint, const char* password);
void doc_engine_close(int64_t handle);
char* doc_engine_metadata_json(int64_t handle);
DocEngineBytes doc_engine_render_page(int64_t handle, uint32_t page_index, float scale, int32_t theme_code);
DocEngineBytes doc_engine_render_tile(int64_t handle, uint32_t page_index, float scale, uint32_t x, uint32_t y, uint32_t w, uint32_t h, int32_t theme_code);
char* doc_engine_extract_page_text_json(int64_t handle, uint32_t page_index);
char* doc_engine_search_json(int64_t handle, const char* query, bool case_sensitive, bool whole_words, uint32_t max_results);
char* doc_engine_page_links_json(int64_t handle, uint32_t page_index);
char* doc_engine_page_annotations_json(int64_t handle, uint32_t page_index);
char* doc_engine_select_word_at_json(int64_t handle, uint32_t page_index, float x, float y);
char* doc_engine_select_line_at_json(int64_t handle, uint32_t page_index, float x, float y);
char* doc_engine_select_range_json(int64_t handle, uint32_t page_index, float start_x, float start_y, float end_x, float end_y);
DocEngineBytes doc_engine_render_thumbnail(int64_t handle, uint32_t page_index, uint32_t max_side_px, int32_t theme_code);
DocEngineBytes doc_engine_export_pdf(int64_t handle);
void doc_engine_free_string(char* ptr);
void doc_engine_free_bytes(DocEngineBytes bytes);

#ifdef __cplusplus
}
#endif

#endif
