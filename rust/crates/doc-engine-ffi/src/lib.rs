use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use doc_engine_core::{DocumentSession, EngineError, ReadingTheme};
use serde::Serialize;

static NEXT_HANDLE: AtomicI64 = AtomicI64::new(1);
static SESSIONS: OnceLock<Mutex<HashMap<i64, Arc<DocumentSession>>>> = OnceLock::new();

thread_local! {
    static LAST_ERROR: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
}

fn sessions() -> &'static Mutex<HashMap<i64, Arc<DocumentSession>>> {
    SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn clear_last_error() {
    LAST_ERROR.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

fn set_last_error(code: impl Into<String>, message: impl Into<String>) {
    LAST_ERROR.with(|slot| {
        *slot.borrow_mut() = Some((code.into(), message.into()));
    });
}

fn last_error_json() -> String {
    LAST_ERROR.with(|slot| match slot.borrow().as_ref() {
        Some((code, message)) => serde_json::json!({
            "code": code,
            "message": message,
        })
        .to_string(),
        None => serde_json::json!({
            "code": "NONE",
            "message": "",
        })
        .to_string(),
    })
}

fn get_session(handle: i64) -> Result<Arc<DocumentSession>, EngineError> {
    let guard = sessions()
        .lock()
        .map_err(|_| EngineError::Render("session registry poisoned".into()))?;
    guard
        .get(&handle)
        .cloned()
        .ok_or_else(|| EngineError::Invalid(format!("invalid document handle {handle}")))
}

fn open_session_impl(bytes: Vec<u8>, hint: Option<&str>, password: Option<&str>) -> i64 {
    clear_last_error();
    let result = catch_unwind(AssertUnwindSafe(|| DocumentSession::open(bytes, hint, password)));
    match result {
        Ok(Ok(session)) => {
            let handle = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
            if let Ok(mut map) = sessions().lock() {
                map.insert(handle, Arc::new(session));
                handle
            } else {
                set_last_error("INTERNAL", "session registry poisoned");
                0
            }
        }
        Ok(Err(err)) => {
            set_last_error(err.code(), err.to_string());
            0
        }
        Err(_) => {
            set_last_error("INTERNAL", "native panic while opening document");
            0
        }
    }
}

fn close_session_impl(handle: i64) {
    if let Ok(mut map) = sessions().lock() {
        map.remove(&handle);
    }
}

#[derive(Serialize)]
struct JsonEnvelope<T: Serialize> {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
}

fn json_ok<T: Serialize>(data: T) -> String {
    serde_json::to_string(&JsonEnvelope {
        ok: true,
        data: Some(data),
        code: None,
        message: None,
    })
    .unwrap_or_else(|e| json_err("INTERNAL", &e.to_string()))
}

fn json_err(code: &str, message: &str) -> String {
    serde_json::to_string(&JsonEnvelope::<()> {
        ok: false,
        data: None,
        code: Some(code.to_string()),
        message: Some(message.to_string()),
    })
    .unwrap_or_else(|_| "{\"ok\":false,\"code\":\"INTERNAL\",\"message\":\"serialization error\"}".into())
}

fn pack_rgba_frame(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + rgba.len());
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&height.to_be_bytes());
    out.extend_from_slice(rgba);
    out
}

// ============================================================================
// C-ABI (for iOS / Apple targets via Kotlin/Native cinterop)
// ============================================================================

#[repr(C)]
pub struct DocEngineBytes {
    pub ptr: *mut u8,
    pub len: usize,
}

fn vec_into_c_bytes(mut v: Vec<u8>) -> DocEngineBytes {
    v.shrink_to_fit();
    let len = v.len();
    let ptr = v.as_mut_ptr();
    std::mem::forget(v);
    DocEngineBytes { ptr, len }
}

fn string_into_c_char(s: String) -> *mut c_char {
    CString::new(s)
        .unwrap_or_else(|_| CString::new("{\"ok\":false,\"code\":\"INTERNAL\",\"message\":\"nul byte\"}").unwrap())
        .into_raw()
}

unsafe fn c_str_opt<'a>(ptr: *const c_char) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(ptr) }.to_str().ok().filter(|s| !s.is_empty())
}

#[unsafe(no_mangle)]
pub extern "C" fn doc_engine_supported_formats_json() -> *mut c_char {
    string_into_c_char(json_ok(doc_engine_core::supported_formats()))
}

#[unsafe(no_mangle)]
pub extern "C" fn doc_engine_last_error_json() -> *mut c_char {
    string_into_c_char(last_error_json())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn doc_engine_open(
    data: *const u8,
    len: usize,
    hint: *const c_char,
    password: *const c_char,
) -> i64 {
    if data.is_null() || len == 0 {
        set_last_error("INVALID", "empty input buffer");
        return 0;
    }
    let slice = unsafe { std::slice::from_raw_parts(data, len) };
    let hint_str = unsafe { c_str_opt(hint) };
    let pass_str = unsafe { c_str_opt(password) };
    open_session_impl(slice.to_vec(), hint_str, pass_str)
}

#[unsafe(no_mangle)]
pub extern "C" fn doc_engine_close(handle: i64) {
    close_session_impl(handle);
}

#[unsafe(no_mangle)]
pub extern "C" fn doc_engine_metadata_json(handle: i64) -> *mut c_char {
    let json = match get_session(handle) {
        Ok(session) => json_ok(session.metadata()),
        Err(e) => json_err(e.code(), &e.to_string()),
    };
    string_into_c_char(json)
}

#[unsafe(no_mangle)]
pub extern "C" fn doc_engine_render_page(
    handle: i64,
    page_index: u32,
    scale: f32,
    theme_code: i32,
) -> DocEngineBytes {
    clear_last_error();
    let res = get_session(handle).and_then(|s| {
        s.render_page(page_index as usize, scale, ReadingTheme::from_code(theme_code))
    });
    match res {
        Ok(img) => vec_into_c_bytes(pack_rgba_frame(img.width, img.height, &img.rgba)),
        Err(e) => {
            set_last_error(e.code(), e.to_string());
            DocEngineBytes {
                ptr: std::ptr::null_mut(),
                len: 0,
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn doc_engine_render_tile(
    handle: i64,
    page_index: u32,
    scale: f32,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    theme_code: i32,
) -> DocEngineBytes {
    clear_last_error();
    let res = get_session(handle).and_then(|s| {
        s.render_tile(
            page_index as usize,
            scale,
            x,
            y,
            w,
            h,
            ReadingTheme::from_code(theme_code),
        )
    });
    match res {
        Ok(img) => vec_into_c_bytes(pack_rgba_frame(img.width, img.height, &img.rgba)),
        Err(e) => {
            set_last_error(e.code(), e.to_string());
            DocEngineBytes {
                ptr: std::ptr::null_mut(),
                len: 0,
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn doc_engine_extract_page_text_json(handle: i64, page_index: u32) -> *mut c_char {
    let json = match get_session(handle).and_then(|s| s.extract_page_text(page_index as usize)) {
        Ok(text) => json_ok(text),
        Err(e) => json_err(e.code(), &e.to_string()),
    };
    string_into_c_char(json)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn doc_engine_search_json(
    handle: i64,
    query: *const c_char,
    case_sensitive: bool,
    whole_words: bool,
    max_results: u32,
) -> *mut c_char {
    let q = unsafe { c_str_opt(query) }.unwrap_or("");
    let json = match get_session(handle)
        .and_then(|s| s.search(q, case_sensitive, whole_words, max_results as usize))
    {
        Ok(hits) => json_ok(hits),
        Err(e) => json_err(e.code(), &e.to_string()),
    };
    string_into_c_char(json)
}

#[unsafe(no_mangle)]
pub extern "C" fn doc_engine_page_links_json(handle: i64, page_index: u32) -> *mut c_char {
    let json = match get_session(handle).and_then(|s| s.page_links(page_index as usize)) {
        Ok(links) => json_ok(links),
        Err(e) => json_err(e.code(), &e.to_string()),
    };
    string_into_c_char(json)
}

#[unsafe(no_mangle)]
pub extern "C" fn doc_engine_page_annotations_json(handle: i64, page_index: u32) -> *mut c_char {
    let json = match get_session(handle).and_then(|s| s.page_annotations(page_index as usize)) {
        Ok(annots) => json_ok(annots),
        Err(e) => json_err(e.code(), &e.to_string()),
    };
    string_into_c_char(json)
}

#[unsafe(no_mangle)]
pub extern "C" fn doc_engine_select_word_at_json(
    handle: i64,
    page_index: u32,
    x: f32,
    y: f32,
) -> *mut c_char {
    let json = match get_session(handle).and_then(|s| s.select_word_at(page_index as usize, x, y)) {
        Ok(sel) => json_ok(sel),
        Err(e) => json_err(e.code(), &e.to_string()),
    };
    string_into_c_char(json)
}

#[unsafe(no_mangle)]
pub extern "C" fn doc_engine_select_line_at_json(
    handle: i64,
    page_index: u32,
    x: f32,
    y: f32,
) -> *mut c_char {
    let json = match get_session(handle).and_then(|s| s.select_line_at(page_index as usize, x, y)) {
        Ok(sel) => json_ok(sel),
        Err(e) => json_err(e.code(), &e.to_string()),
    };
    string_into_c_char(json)
}

#[unsafe(no_mangle)]
pub extern "C" fn doc_engine_select_range_json(
    handle: i64,
    page_index: u32,
    start_x: f32,
    start_y: f32,
    end_x: f32,
    end_y: f32,
) -> *mut c_char {
    let json = match get_session(handle)
        .and_then(|s| s.select_range(page_index as usize, start_x, start_y, end_x, end_y))
    {
        Ok(sel) => json_ok(sel),
        Err(e) => json_err(e.code(), &e.to_string()),
    };
    string_into_c_char(json)
}

#[unsafe(no_mangle)]
pub extern "C" fn doc_engine_render_thumbnail(
    handle: i64,
    page_index: u32,
    max_side_px: u32,
    theme_code: i32,
) -> DocEngineBytes {
    clear_last_error();
    let res = get_session(handle).and_then(|s| {
        s.render_thumbnail(
            page_index as usize,
            max_side_px,
            ReadingTheme::from_code(theme_code),
        )
    });
    match res {
        Ok(img) => vec_into_c_bytes(pack_rgba_frame(img.width, img.height, &img.rgba)),
        Err(e) => {
            set_last_error(e.code(), e.to_string());
            DocEngineBytes {
                ptr: std::ptr::null_mut(),
                len: 0,
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn doc_engine_export_pdf(handle: i64) -> DocEngineBytes {
    clear_last_error();
    match get_session(handle) {
        Ok(session) => vec_into_c_bytes(session.export_pdf()),
        Err(e) => {
            set_last_error(e.code(), e.to_string());
            DocEngineBytes {
                ptr: std::ptr::null_mut(),
                len: 0,
            }
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn doc_engine_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        let _ = unsafe { CString::from_raw(ptr) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn doc_engine_free_bytes(bytes: DocEngineBytes) {
    if !bytes.ptr.is_null() && bytes.len > 0 {
        let _ = unsafe { Vec::from_raw_parts(bytes.ptr, bytes.len, bytes.len) };
    }
}

// ============================================================================
// JNI (Android .so and JVM host tests .dll/.so/.dylib)
// ============================================================================

#[cfg(feature = "jni")]
mod jni_bridge {
    use super::*;
    use jni::JNIEnv;
    use jni::objects::{JByteArray, JClass, JString};
    use jni::sys::{jboolean, jbyteArray, jfloat, jint, jlong, jstring};

    fn opt_string(env: &mut JNIEnv, value: JString) -> Option<String> {
        if value.is_null() {
            return None;
        }
        env.get_string(&value)
            .ok()
            .map(|s| s.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
    }

    fn to_jstring(env: &mut JNIEnv, value: &str) -> jstring {
        env.new_string(value)
            .map(|s| s.into_raw())
            .unwrap_or(std::ptr::null_mut())
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_anto426_docengine_internal_NativeDocEngine_nativeSupportedFormatsJson(
        mut env: JNIEnv,
        _class: JClass,
    ) -> jstring {
        to_jstring(&mut env, &json_ok(doc_engine_core::supported_formats()))
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_anto426_docengine_internal_NativeDocEngine_nativeLastErrorJson(
        mut env: JNIEnv,
        _class: JClass,
    ) -> jstring {
        to_jstring(&mut env, &last_error_json())
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_anto426_docengine_internal_NativeDocEngine_nativeOpen(
        mut env: JNIEnv,
        _class: JClass,
        bytes: JByteArray,
        hint: JString,
        password: JString,
    ) -> jlong {
        let Ok(raw) = env.convert_byte_array(&bytes) else {
            set_last_error("INVALID", "unable to read input byte array");
            return 0;
        };
        let hint_str = opt_string(&mut env, hint);
        let pass_str = opt_string(&mut env, password);
        open_session_impl(raw, hint_str.as_deref(), pass_str.as_deref())
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_anto426_docengine_internal_NativeDocEngine_nativeClose(
        _env: JNIEnv,
        _class: JClass,
        handle: jlong,
    ) {
        close_session_impl(handle);
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_anto426_docengine_internal_NativeDocEngine_nativeMetadataJson(
        mut env: JNIEnv,
        _class: JClass,
        handle: jlong,
    ) -> jstring {
        let json = match get_session(handle) {
            Ok(session) => json_ok(session.metadata()),
            Err(e) => json_err(e.code(), &e.to_string()),
        };
        to_jstring(&mut env, &json)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_anto426_docengine_internal_NativeDocEngine_nativeRenderPage(
        env: JNIEnv,
        _class: JClass,
        handle: jlong,
        page_index: jint,
        scale: jfloat,
        theme_code: jint,
    ) -> jbyteArray {
        clear_last_error();
        if page_index < 0 {
            set_last_error("BAD_PAGE", "negative page index");
            return std::ptr::null_mut();
        }
        let res = get_session(handle).and_then(|s| {
            s.render_page(page_index as usize, scale, ReadingTheme::from_code(theme_code))
        });
        match res {
            Ok(img) => {
                let packed = pack_rgba_frame(img.width, img.height, &img.rgba);
                env.byte_array_from_slice(&packed)
                    .map(|arr| arr.into_raw())
                    .unwrap_or(std::ptr::null_mut())
            }
            Err(e) => {
                set_last_error(e.code(), e.to_string());
                std::ptr::null_mut()
            }
        }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_anto426_docengine_internal_NativeDocEngine_nativeRenderTile(
        env: JNIEnv,
        _class: JClass,
        handle: jlong,
        page_index: jint,
        scale: jfloat,
        x: jint,
        y: jint,
        w: jint,
        h: jint,
        theme_code: jint,
    ) -> jbyteArray {
        clear_last_error();
        if page_index < 0 || x < 0 || y < 0 || w <= 0 || h <= 0 {
            set_last_error("INVALID", "invalid tile dimensions");
            return std::ptr::null_mut();
        }
        let res = get_session(handle).and_then(|s| {
            s.render_tile(
                page_index as usize,
                scale,
                x as u32,
                y as u32,
                w as u32,
                h as u32,
                ReadingTheme::from_code(theme_code),
            )
        });
        match res {
            Ok(img) => {
                let packed = pack_rgba_frame(img.width, img.height, &img.rgba);
                env.byte_array_from_slice(&packed)
                    .map(|arr| arr.into_raw())
                    .unwrap_or(std::ptr::null_mut())
            }
            Err(e) => {
                set_last_error(e.code(), e.to_string());
                std::ptr::null_mut()
            }
        }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_anto426_docengine_internal_NativeDocEngine_nativeExtractPageTextJson(
        mut env: JNIEnv,
        _class: JClass,
        handle: jlong,
        page_index: jint,
    ) -> jstring {
        let json = if page_index < 0 {
            json_err("BAD_PAGE", "negative page index")
        } else {
            match get_session(handle).and_then(|s| s.extract_page_text(page_index as usize)) {
                Ok(text) => json_ok(text),
                Err(e) => json_err(e.code(), &e.to_string()),
            }
        };
        to_jstring(&mut env, &json)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_anto426_docengine_internal_NativeDocEngine_nativeSearchJson(
        mut env: JNIEnv,
        _class: JClass,
        handle: jlong,
        query: JString,
        case_sensitive: jboolean,
        whole_words: jboolean,
        max_results: jint,
    ) -> jstring {
        let q = opt_string(&mut env, query).unwrap_or_default();
        let limit = max_results.max(0) as usize;
        let json = match get_session(handle)
            .and_then(|s| s.search(&q, case_sensitive != 0, whole_words != 0, limit))
        {
            Ok(hits) => json_ok(hits),
            Err(e) => json_err(e.code(), &e.to_string()),
        };
        to_jstring(&mut env, &json)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_anto426_docengine_internal_NativeDocEngine_nativePageLinksJson(
        mut env: JNIEnv,
        _class: JClass,
        handle: jlong,
        page_index: jint,
    ) -> jstring {
        let json = if page_index < 0 {
            json_err("BAD_PAGE", "negative page index")
        } else {
            match get_session(handle).and_then(|s| s.page_links(page_index as usize)) {
                Ok(links) => json_ok(links),
                Err(e) => json_err(e.code(), &e.to_string()),
            }
        };
        to_jstring(&mut env, &json)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_anto426_docengine_internal_NativeDocEngine_nativePageAnnotationsJson(
        mut env: JNIEnv,
        _class: JClass,
        handle: jlong,
        page_index: jint,
    ) -> jstring {
        let json = if page_index < 0 {
            json_err("BAD_PAGE", "negative page index")
        } else {
            match get_session(handle).and_then(|s| s.page_annotations(page_index as usize)) {
                Ok(annots) => json_ok(annots),
                Err(e) => json_err(e.code(), &e.to_string()),
            }
        };
        to_jstring(&mut env, &json)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_anto426_docengine_internal_NativeDocEngine_nativeSelectWordAtJson(
        mut env: JNIEnv,
        _class: JClass,
        handle: jlong,
        page_index: jint,
        x: jfloat,
        y: jfloat,
    ) -> jstring {
        let json = if page_index < 0 {
            json_err("BAD_PAGE", "negative page index")
        } else {
            match get_session(handle).and_then(|s| s.select_word_at(page_index as usize, x, y)) {
                Ok(sel) => json_ok(sel),
                Err(e) => json_err(e.code(), &e.to_string()),
            }
        };
        to_jstring(&mut env, &json)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_anto426_docengine_internal_NativeDocEngine_nativeSelectLineAtJson(
        mut env: JNIEnv,
        _class: JClass,
        handle: jlong,
        page_index: jint,
        x: jfloat,
        y: jfloat,
    ) -> jstring {
        let json = if page_index < 0 {
            json_err("BAD_PAGE", "negative page index")
        } else {
            match get_session(handle).and_then(|s| s.select_line_at(page_index as usize, x, y)) {
                Ok(sel) => json_ok(sel),
                Err(e) => json_err(e.code(), &e.to_string()),
            }
        };
        to_jstring(&mut env, &json)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_anto426_docengine_internal_NativeDocEngine_nativeSelectRangeJson(
        mut env: JNIEnv,
        _class: JClass,
        handle: jlong,
        page_index: jint,
        start_x: jfloat,
        start_y: jfloat,
        end_x: jfloat,
        end_y: jfloat,
    ) -> jstring {
        let json = if page_index < 0 {
            json_err("BAD_PAGE", "negative page index")
        } else {
            match get_session(handle)
                .and_then(|s| s.select_range(page_index as usize, start_x, start_y, end_x, end_y))
            {
                Ok(sel) => json_ok(sel),
                Err(e) => json_err(e.code(), &e.to_string()),
            }
        };
        to_jstring(&mut env, &json)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_anto426_docengine_internal_NativeDocEngine_nativeRenderThumbnail(
        env: JNIEnv,
        _class: JClass,
        handle: jlong,
        page_index: jint,
        max_side_px: jint,
        theme_code: jint,
    ) -> jbyteArray {
        clear_last_error();
        if page_index < 0 || max_side_px <= 0 {
            set_last_error("INVALID", "invalid thumbnail parameters");
            return std::ptr::null_mut();
        }
        let res = get_session(handle).and_then(|s| {
            s.render_thumbnail(
                page_index as usize,
                max_side_px as u32,
                ReadingTheme::from_code(theme_code),
            )
        });
        match res {
            Ok(img) => {
                let packed = pack_rgba_frame(img.width, img.height, &img.rgba);
                env.byte_array_from_slice(&packed)
                    .map(|arr| arr.into_raw())
                    .unwrap_or(std::ptr::null_mut())
            }
            Err(e) => {
                set_last_error(e.code(), e.to_string());
                std::ptr::null_mut()
            }
        }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_anto426_docengine_internal_NativeDocEngine_nativeExportPdf(
        env: JNIEnv,
        _class: JClass,
        handle: jlong,
    ) -> jbyteArray {
        clear_last_error();
        match get_session(handle) {
            Ok(session) => {
                let bytes = session.export_pdf();
                env.byte_array_from_slice(&bytes)
                    .map(|arr| arr.into_raw())
                    .unwrap_or(std::ptr::null_mut())
            }
            Err(e) => {
                set_last_error(e.code(), e.to_string());
                std::ptr::null_mut()
            }
        }
    }
}
