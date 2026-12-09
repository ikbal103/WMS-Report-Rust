use gloo_net::http::Request;
use serde::{de::DeserializeOwned, Serialize};
use wasm_bindgen::JsCast;
use std::collections::BTreeMap;
use wms_shared::{
    ApiErrorResponse, AuthUser, BootstrapResponse, ChangePasswordRequest, DbSourceDto,
    DynamicExecuteRequest, DynamicExecuteResponse, DynamicPageSchema, LoginRequest,
    MasterWhsResponse, PermissionPageOption, PreviewStoredPageRequest, RoleDto, StockCardRequest,
    StockDetailRequest, StockDetailResponse, StockWmsRequest, StoredPageDto, TableData,
    TbxSearchRequest, TestDbSourceResponse, UpsertDbSourceRequest, UpsertRoleRequest,
    UpsertStoredPageRequest, UpsertUserRequest, UserDto,
};

async fn send_json<Req: Serialize, Resp: DeserializeOwned>(
    method: &str,
    url: &str,
    body: &Req,
) -> Result<Resp, String> {
    let builder = match method {
        "PUT" => Request::put(url),
        _ => Request::post(url),
    };
    let resp = builder
        .json(body)
        .map_err(|e| format!("Gagal serialisasi request: {e}"))?
        .send()
        .await
        .map_err(|e| format!("Gagal menghubungi server: {e}"))?;

    if resp.ok() {
        resp.json::<Resp>()
            .await
            .map_err(|e| format!("Gagal parsing respons JSON: {e}"))
    } else {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if let Ok(err) = serde_json::from_str::<ApiErrorResponse>(&text) {
            Err(err.error)
        } else {
            Err(format!("HTTP {status}: {text}"))
        }
    }
}

async fn post_json<Req: Serialize, Resp: DeserializeOwned>(
    url: &str,
    body: &Req,
) -> Result<Resp, String> {
    send_json("POST", url, body).await
}

async fn put_json<Req: Serialize, Resp: DeserializeOwned>(
    url: &str,
    body: &Req,
) -> Result<Resp, String> {
    send_json("PUT", url, body).await
}

async fn get_json<Resp: DeserializeOwned>(url: &str) -> Result<Resp, String> {
    let resp = Request::get(url)
        .send()
        .await
        .map_err(|e| format!("Gagal menghubungi server: {e}"))?;
    if resp.ok() {
        resp.json::<Resp>()
            .await
            .map_err(|e| format!("Gagal parsing respons JSON: {e}"))
    } else {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if let Ok(err) = serde_json::from_str::<ApiErrorResponse>(&text) {
            Err(err.error)
        } else {
            Err(format!("HTTP {status}: {text}"))
        }
    }
}

async fn delete_req(url: &str) -> Result<(), String> {
    let resp = Request::delete(url)
        .send()
        .await
        .map_err(|e| format!("Gagal menghubungi server: {e}"))?;
    if resp.ok() {
        Ok(())
    } else {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if let Ok(err) = serde_json::from_str::<ApiErrorResponse>(&text) {
            Err(err.error)
        } else {
            Err(format!("HTTP {status}: {text}"))
        }
    }
}

pub async fn fetch_bootstrap() -> Result<BootstrapResponse, String> {
    let resp = Request::get("/api/bootstrap")
        .send()
        .await
        .map_err(|e| format!("Gagal memuat navigasi: {e}"))?;
    if resp.ok() {
        resp.json::<BootstrapResponse>()
            .await
            .map_err(|e| format!("Gagal parsing bootstrap: {e}"))
    } else {
        Err(format!("HTTP {}", resp.status()))
    }
}

pub async fn search_tbx(pack_id: String) -> Result<TableData, String> {
    post_json("/api/tbx", &TbxSearchRequest { pack_id }).await
}

pub async fn search_stock_card(wh_code: String, sku: String) -> Result<TableData, String> {
    post_json("/api/stock-card", &StockCardRequest { wh_code, sku }).await
}

pub async fn search_stock_wms(wh_code: String, sku: String) -> Result<TableData, String> {
    post_json("/api/stock-wms", &StockWmsRequest { wh_code, sku }).await
}

pub async fn fetch_master_whs() -> Result<MasterWhsResponse, String> {
    let resp = Request::get("/api/master-whs")
        .send()
        .await
        .map_err(|e| format!("Gagal memuat master WHS: {e}"))?;
    if resp.ok() {
        resp.json::<MasterWhsResponse>()
            .await
            .map_err(|e| format!("Gagal parsing master WHS: {e}"))
    } else {
        Err(format!("HTTP {}", resp.status()))
    }
}

pub async fn fetch_stock_detail(req: StockDetailRequest) -> Result<StockDetailResponse, String> {
    post_json("/api/stock-detail", &req).await
}

pub async fn fetch_dynamic_page_schema(
    folder: &str,
    slug: &str,
) -> Result<DynamicPageSchema, String> {
    let url = format!("/api/dynamic-page/{folder}/{slug}");
    let resp = Request::get(&url)
        .send()
        .await
        .map_err(|e| format!("Gagal memuat skema halaman: {e}"))?;
    if resp.ok() {
        resp.json::<DynamicPageSchema>()
            .await
            .map_err(|e| format!("Gagal parsing skema halaman: {e}"))
    } else {
        Err(format!("HTTP {}", resp.status()))
    }
}

pub async fn execute_dynamic_page(
    folder: &str,
    slug: &str,
    params: BTreeMap<String, String>,
) -> Result<DynamicExecuteResponse, String> {
    let url = format!("/api/dynamic-page/{folder}/{slug}");
    post_json(&url, &DynamicExecuteRequest { params }).await
}

// ============================================================================
// AUTH & ADMIN API CLIENT
// ============================================================================

pub async fn login(username: String, password: String) -> Result<AuthUser, String> {
    post_json("/api/auth/login", &LoginRequest { username, password }).await
}

pub async fn logout() -> Result<(), String> {
    let _ = Request::post("/api/auth/logout").send().await;
    Ok(())
}

pub async fn change_password(
    current_password: String,
    new_password: String,
) -> Result<(), String> {
    let resp = Request::post("/api/auth/change-password")
        .json(&ChangePasswordRequest {
            current_password,
            new_password,
        })
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if resp.ok() {
        Ok(())
    } else {
        let text = resp.text().await.unwrap_or_default();
        if let Ok(err) = serde_json::from_str::<ApiErrorResponse>(&text) {
            Err(err.error)
        } else {
            Err(format!("HTTP {}: {text}", resp.status()))
        }
    }
}

pub async fn admin_list_roles() -> Result<Vec<RoleDto>, String> {
    get_json("/api/admin/roles").await
}

pub async fn admin_list_permission_pages() -> Result<Vec<PermissionPageOption>, String> {
    get_json("/api/admin/permission-pages").await
}

pub async fn admin_create_role(req: &UpsertRoleRequest) -> Result<RoleDto, String> {
    post_json("/api/admin/roles", req).await
}

pub async fn admin_update_role(id: i64, req: &UpsertRoleRequest) -> Result<RoleDto, String> {
    put_json(&format!("/api/admin/roles/{id}"), req).await
}

pub async fn admin_delete_role(id: i64) -> Result<(), String> {
    delete_req(&format!("/api/admin/roles/{id}")).await
}

pub async fn admin_list_users() -> Result<Vec<UserDto>, String> {
    get_json("/api/admin/users").await
}

pub async fn admin_create_user(req: &UpsertUserRequest) -> Result<UserDto, String> {
    post_json("/api/admin/users", req).await
}

pub async fn admin_update_user(id: i64, req: &UpsertUserRequest) -> Result<UserDto, String> {
    put_json(&format!("/api/admin/users/{id}"), req).await
}

pub async fn admin_delete_user(id: i64) -> Result<(), String> {
    delete_req(&format!("/api/admin/users/{id}")).await
}

pub async fn admin_list_sources() -> Result<Vec<DbSourceDto>, String> {
    get_json("/api/admin/sources").await
}

pub async fn admin_create_source(req: &UpsertDbSourceRequest) -> Result<DbSourceDto, String> {
    post_json("/api/admin/sources", req).await
}

pub async fn admin_update_source(
    id: i64,
    req: &UpsertDbSourceRequest,
) -> Result<DbSourceDto, String> {
    put_json(&format!("/api/admin/sources/{id}"), req).await
}

pub async fn admin_delete_source(id: i64) -> Result<(), String> {
    delete_req(&format!("/api/admin/sources/{id}")).await
}

pub async fn admin_test_source_by_id(id: i64) -> Result<TestDbSourceResponse, String> {
    post_json(&format!("/api/admin/sources/{id}/test"), &serde_json::json!({})).await
}

pub async fn admin_test_source_inline(
    req: &UpsertDbSourceRequest,
) -> Result<TestDbSourceResponse, String> {
    post_json("/api/admin/sources/test", req).await
}

pub async fn admin_list_pages() -> Result<Vec<StoredPageDto>, String> {
    get_json("/api/admin/pages").await
}

pub async fn admin_create_page(req: &UpsertStoredPageRequest) -> Result<StoredPageDto, String> {
    post_json("/api/admin/pages", req).await
}

pub async fn admin_update_page(
    id: i64,
    req: &UpsertStoredPageRequest,
) -> Result<StoredPageDto, String> {
    put_json(&format!("/api/admin/pages/{id}"), req).await
}

pub async fn admin_delete_page(id: i64) -> Result<(), String> {
    delete_req(&format!("/api/admin/pages/{id}")).await
}

pub async fn admin_preview_page(
    req: &PreviewStoredPageRequest,
) -> Result<DynamicExecuteResponse, String> {
    post_json("/api/admin/pages/preview", req).await
}

/// Mengonversi `TableData` menjadi CSV string (UTF-8) dan memicu download di browser.
pub fn download_table_csv(table: &TableData, filename: &str) {
    let mut csv = String::new();
    csv.push_str(
        &table
            .columns
            .iter()
            .map(|c| escape_csv_field(c))
            .collect::<Vec<_>>()
            .join(","),
    );
    csv.push('\n');

    for row in &table.rows {
        let line = row
            .iter()
            .map(|cell| escape_csv_field(&format_cell_value(cell)))
            .collect::<Vec<_>>()
            .join(",");
        csv.push_str(&line);
        csv.push('\n');
    }

    trigger_browser_download(&csv, filename, "text/csv;charset=utf-8;");
}

pub fn format_cell_value(val: &serde_json::Value) -> String {
    match val {
        serde_json::Value::Null => String::new(),
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Bool(b) => b.to_string(),
        serde_json::Value::Number(n) => n.to_string(),
        other => other.to_string(),
    }
}

fn escape_csv_field(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn trigger_browser_download(content: &str, filename: &str, mime: &str) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(document) = window.document() else {
        return;
    };
    let parts = js_sys::Array::of1(&wasm_bindgen::JsValue::from_str(content));
    let bag = web_sys::BlobPropertyBag::new();
    bag.set_type(mime);
    let Ok(blob) = web_sys::Blob::new_with_str_sequence_and_options(&parts, &bag) else {
        return;
    };
    let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else {
        return;
    };
    let Ok(elem) = document.create_element("a") else {
        return;
    };
    let Ok(anchor) = elem.dyn_into::<web_sys::HtmlAnchorElement>() else {
        return;
    };
    anchor.set_href(&url);
    anchor.set_download(filename);
    anchor.click();
    let _ = web_sys::Url::revoke_object_url(&url);
}
