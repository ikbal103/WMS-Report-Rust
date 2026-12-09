use crate::database::test_db_source_connection;
use crate::dynamic_pages::{execute_query_with_source, list_all_permission_pages, slugify};
use crate::portal_db::{
    authenticate_user, change_user_password, create_db_source, create_role, create_session,
    create_stored_page, create_user, delete_db_source, delete_role, delete_session,
    delete_stored_page, delete_user, get_db_source, get_user_by_session, list_db_sources,
    list_roles, list_stored_pages, list_users, update_db_source, update_role, update_stored_page,
    update_user, user_can_access_page, DbSourceRecord,
};
use crate::routes::AppState;
use axum::{
    extract::{Path, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use wms_shared::{
    ApiErrorResponse, AuthUser, ChangePasswordRequest, DbSourceDto, DynamicExecuteResponse,
    LoginRequest, PreviewStoredPageRequest, UpsertDbSourceRequest, UpsertRoleRequest,
    UpsertStoredPageRequest, UpsertUserRequest,
};

const SESSION_COOKIE_NAME: &str = "wms_session";

pub fn api_error(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(ApiErrorResponse { error: msg.into() })).into_response()
}

pub fn extract_session_token(headers: &HeaderMap) -> Option<String> {
    if let Some(auth) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(token) = auth.strip_prefix("Bearer ").map(str::trim) {
            if !token.is_empty() {
                return Some(token.to_string());
            }
        }
    }

    let cookie_hdr = headers.get(header::COOKIE).and_then(|v| v.to_str().ok())?;
    for part in cookie_hdr.split(';') {
        let trimmed = part.trim();
        if let Some((k, v)) = trimmed.split_once('=') {
            if k.trim() == SESSION_COOKIE_NAME && !v.trim().is_empty() {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

pub fn current_user_opt(headers: &HeaderMap) -> Option<AuthUser> {
    let token = extract_session_token(headers)?;
    get_user_by_session(&token).ok().flatten()
}

pub fn require_user(headers: &HeaderMap) -> Result<AuthUser, Response> {
    current_user_opt(headers)
        .ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, "Silakan login terlebih dahulu."))
}

pub fn require_page_access(
    headers: &HeaderMap,
    folder: &str,
    slug: &str,
) -> Result<AuthUser, Response> {
    let user = require_user(headers)?;
    if !user_can_access_page(&user, folder, slug) {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Anda tidak memiliki izin akses untuk halaman ini.",
        ));
    }
    Ok(user)
}

fn require_cap(
    headers: &HeaderMap,
    check: impl FnOnce(&AuthUser) -> bool,
) -> Result<AuthUser, Response> {
    let user = require_user(headers)?;
    if !(user.is_admin || check(&user)) {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "Akses ditolak: role Anda tidak memiliki izin untuk fitur ini.",
        ));
    }
    Ok(user)
}

// ============================================================================
// AUTH HANDLERS
// ============================================================================

pub async fn login(Json(req): Json<LoginRequest>) -> Response {
    let user = match authenticate_user(&req.username, &req.password) {
        Ok(u) => u,
        Err(e) => return api_error(StatusCode::UNAUTHORIZED, e.to_string()),
    };

    let token = match create_session(user.id) {
        Ok(t) => t,
        Err(e) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };

    let cookie = format!(
        "{SESSION_COOKIE_NAME}={token}; HttpOnly; Path=/; SameSite=Lax; Max-Age=604800"
    );

    (
        StatusCode::OK,
        [(header::SET_COOKIE, cookie)],
        Json(user),
    )
        .into_response()
}

pub async fn logout(headers: HeaderMap) -> Response {
    if let Some(token) = extract_session_token(&headers) {
        let _ = delete_session(&token);
    }
    let clear_cookie =
        format!("{SESSION_COOKIE_NAME}=; HttpOnly; Path=/; SameSite=Lax; Max-Age=0");
    (
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, clear_cookie)],
    )
        .into_response()
}

pub async fn auth_me(headers: HeaderMap) -> Json<Option<AuthUser>> {
    Json(current_user_opt(&headers))
}

pub async fn change_password(
    headers: HeaderMap,
    Json(req): Json<ChangePasswordRequest>,
) -> Response {
    let user = match require_user(&headers) {
        Ok(u) => u,
        Err(r) => return r,
    };
    match change_user_password(user.id, &req.current_password, &req.new_password) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

// ============================================================================
// ROLES MANAGEMENT
// ============================================================================

pub async fn admin_list_roles(headers: HeaderMap) -> Response {
    if let Err(r) = require_cap(&headers, |u| u.can_manage_roles || u.can_manage_users) {
        return r;
    }
    match list_roles() {
        Ok(roles) => Json(roles).into_response(),
        Err(e) => api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

pub async fn admin_list_permission_pages(headers: HeaderMap) -> Response {
    if let Err(r) = require_cap(&headers, |u| u.can_manage_roles) {
        return r;
    }
    Json(list_all_permission_pages()).into_response()
}

pub async fn admin_create_role(
    headers: HeaderMap,
    Json(req): Json<UpsertRoleRequest>,
) -> Response {
    if let Err(r) = require_cap(&headers, |u| u.can_manage_roles) {
        return r;
    }
    match create_role(&req) {
        Ok(role) => (StatusCode::CREATED, Json(role)).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

pub async fn admin_update_role(
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(req): Json<UpsertRoleRequest>,
) -> Response {
    if let Err(r) = require_cap(&headers, |u| u.can_manage_roles) {
        return r;
    }
    match update_role(id, &req) {
        Ok(role) => Json(role).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

pub async fn admin_delete_role(headers: HeaderMap, Path(id): Path<i64>) -> Response {
    if let Err(r) = require_cap(&headers, |u| u.can_manage_roles) {
        return r;
    }
    match delete_role(id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

// ============================================================================
// USERS MANAGEMENT
// ============================================================================

pub async fn admin_list_users(headers: HeaderMap) -> Response {
    if let Err(r) = require_cap(&headers, |u| u.can_manage_users) {
        return r;
    }
    match list_users() {
        Ok(users) => Json(users).into_response(),
        Err(e) => api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

pub async fn admin_create_user(
    headers: HeaderMap,
    Json(req): Json<UpsertUserRequest>,
) -> Response {
    if let Err(r) = require_cap(&headers, |u| u.can_manage_users) {
        return r;
    }
    match create_user(&req) {
        Ok(u) => (StatusCode::CREATED, Json(u)).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

pub async fn admin_update_user(
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(req): Json<UpsertUserRequest>,
) -> Response {
    if let Err(r) = require_cap(&headers, |u| u.can_manage_users) {
        return r;
    }
    match update_user(id, &req) {
        Ok(u) => Json(u).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

pub async fn admin_delete_user(headers: HeaderMap, Path(id): Path<i64>) -> Response {
    let user = match require_cap(&headers, |u| u.can_manage_users) {
        Ok(u) => u,
        Err(r) => return r,
    };
    match delete_user(id, user.id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

// ============================================================================
// DATABASE SOURCES MANAGEMENT
// ============================================================================

pub async fn admin_list_sources(headers: HeaderMap) -> Response {
    if let Err(r) = require_cap(&headers, |u| u.can_manage_sources || u.can_manage_pages) {
        return r;
    }
    match list_db_sources() {
        Ok(list) => {
            let dtos: Vec<DbSourceDto> = list.into_iter().map(|s| s.to_dto()).collect();
            Json(dtos).into_response()
        }
        Err(e) => api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

pub async fn admin_create_source(
    headers: HeaderMap,
    Json(req): Json<UpsertDbSourceRequest>,
) -> Response {
    if let Err(r) = require_cap(&headers, |u| u.can_manage_sources) {
        return r;
    }
    match create_db_source(&req) {
        Ok(s) => (StatusCode::CREATED, Json(s.to_dto())).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

pub async fn admin_update_source(
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(req): Json<UpsertDbSourceRequest>,
) -> Response {
    if let Err(r) = require_cap(&headers, |u| u.can_manage_sources) {
        return r;
    }
    match update_db_source(id, &req) {
        Ok(s) => Json(s.to_dto()).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

pub async fn admin_delete_source(headers: HeaderMap, Path(id): Path<i64>) -> Response {
    if let Err(r) = require_cap(&headers, |u| u.can_manage_sources) {
        return r;
    }
    match delete_db_source(id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

pub async fn admin_test_source_by_id(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Response {
    if let Err(r) = require_cap(&headers, |u| u.can_manage_sources || u.can_manage_pages) {
        return r;
    }
    let src = match get_db_source(id) {
        Ok(s) => s,
        Err(e) => return api_error(StatusCode::NOT_FOUND, e.to_string()),
    };
    let resp = test_db_source_connection(&src, &state.http_client).await;
    Json(resp).into_response()
}

pub async fn admin_test_source_inline(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<UpsertDbSourceRequest>,
) -> Response {
    if let Err(r) = require_cap(&headers, |u| u.can_manage_sources) {
        return r;
    }
    let rec = DbSourceRecord {
        id: 0,
        name: req.name,
        db_type: req.db_type,
        host: req.host,
        port: req.port,
        database_name: req.database_name,
        username: req.username,
        password: req.password,
        extra_options: req.extra_options,
        is_active: req.is_active,
        updated_at: String::new(),
    };
    let resp = test_db_source_connection(&rec, &state.http_client).await;
    Json(resp).into_response()
}

// ============================================================================
// STORED DYNAMIC PAGES (PAGE BUILDER)
// ============================================================================

pub async fn admin_list_pages(headers: HeaderMap) -> Response {
    if let Err(r) = require_cap(&headers, |u| u.can_manage_pages) {
        return r;
    }
    match list_stored_pages() {
        Ok(pages) => Json(pages.into_iter().map(|p| p.to_dto()).collect::<Vec<_>>()).into_response(),
        Err(e) => api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

pub async fn admin_create_page(
    headers: HeaderMap,
    Json(req): Json<UpsertStoredPageRequest>,
) -> Response {
    if let Err(r) = require_cap(&headers, |u| u.can_manage_pages) {
        return r;
    }
    let slug = if req.slug.trim().is_empty() {
        slugify(&req.title)
    } else {
        slugify(&req.slug)
    };
    if slug.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "Slug halaman tidak valid.");
    }
    match create_stored_page(&req, &slug) {
        Ok(p) => (StatusCode::CREATED, Json(p.to_dto())).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

pub async fn admin_update_page(
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(req): Json<UpsertStoredPageRequest>,
) -> Response {
    if let Err(r) = require_cap(&headers, |u| u.can_manage_pages) {
        return r;
    }
    let slug = if req.slug.trim().is_empty() {
        slugify(&req.title)
    } else {
        slugify(&req.slug)
    };
    if slug.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "Slug halaman tidak valid.");
    }
    match update_stored_page(id, &req, &slug) {
        Ok(p) => Json(p.to_dto()).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

pub async fn admin_delete_page(headers: HeaderMap, Path(id): Path<i64>) -> Response {
    if let Err(r) = require_cap(&headers, |u| u.can_manage_pages) {
        return r;
    }
    match delete_stored_page(id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

pub async fn admin_preview_page(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<PreviewStoredPageRequest>,
) -> Response {
    if let Err(r) = require_cap(&headers, |u| u.can_manage_pages) {
        return r;
    }
    match execute_query_with_source(
        req.source_id,
        &req.query_sql,
        &req.params,
        &req.input_values,
        &state.http_client,
    )
    .await
    {
        Ok(table) => {
            let row_count = table.len();
            Json(DynamicExecuteResponse { table, row_count }).into_response()
        }
        Err(e) => api_error(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}
