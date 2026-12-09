use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Jenis halaman: bawaan (komponen Rust khusus) atau dinamis (berbasis file `.toml`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum PageKind {
    #[default]
    BuiltIn,
    Dynamic,
}

/// Informasi halaman dalam satu grup folder navigasi.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PageInfo {
    pub slug: String,
    pub title: String,
    pub file_name: String,
    #[serde(default)]
    pub kind: PageKind,
}

/// Grup navigasi yang dipetakan dari folder (`modules`, `mobile-modules`, `oss`, dll.).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RouteGroup {
    pub folder_name: String,
    pub url_path: String,
    pub title: String,
    pub is_default: bool,
    pub pages: Vec<PageInfo>,
}

/// Respons bootstrap untuk inisialisasi navigasi desktop vs mobile.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BootstrapResponse {
    pub is_mobile: bool,
    pub user_agent: String,
    #[serde(default)]
    pub user: Option<AuthUser>,
    pub groups: Vec<RouteGroup>,
}

/// Request logging akses halaman.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageLogRequest {
    pub folder_name: String,
    pub page_name: String,
    pub duration_secs: f64,
}

/// Representasi tabel generik (kolom + baris string/JSON) agar dinamis seperti DataFrame.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TableData {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<serde_json::Value>>,
}

impl TableData {
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }
}

/// Request untuk Cek Booking No By TBX.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TbxSearchRequest {
    pub pack_id: String,
}

/// Request untuk Stock Card After SO.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockCardRequest {
    pub wh_code: String,
    pub sku: String,
}

/// Request untuk Stock WMS.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockWmsRequest {
    pub wh_code: String,
    pub sku: String,
}

/// Opsi warehouse dari Master WHS API.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WhsOption {
    pub code: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MasterWhsResponse {
    pub options: Vec<WhsOption>,
    pub is_fallback: bool,
}

/// Request pencarian Stock Detail (API OSS).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockDetailRequest {
    pub whscode: String,
    pub prodcode: String,
    pub loccode: String,
    pub show_all: bool,
    pub page: usize,
    pub limit: usize,
}

/// Respons terstandarisasi untuk Stock Detail.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockDetailResponse {
    pub table: TableData,
    pub total_rows: usize,
    pub total_pages: usize,
    pub current_page: usize,
    pub error: Option<String>,
}

/// Request pembuatan PDF Release Document (RTD).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfRtdRequest {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// Header informasi untuk Transfer Out Document (TOD).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TodHeaderInfo {
    pub do_no: String,
    pub date: String,
    pub time: String,
    pub cust_code: String,
    pub cust_name: String,
    pub user_id: String,
    pub user_name: String,
}

/// Satu baris item pada Transfer Out Document (TOD).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TodItem {
    pub pack_id: String,
    pub prod_code: String,
    pub barcode: String,
    pub name1: String,
    pub total_qty_loaded: i64,
}

/// Request pembuatan PDF Transfer Out Document (TOD).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfTodRequest {
    pub header_info: TodHeaderInfo,
    pub items: Vec<TodItem>,
}

/// Respons standar error API.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiErrorResponse {
    pub error: String,
}

/// Tipe input parameter pada halaman dinamis `.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ParamType {
    #[default]
    Text,
    Number,
    Date,
    Select,
    Checkbox,
}

/// Opsi dropdown untuk parameter bertipe `select`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ParamSelectOption {
    pub value: String,
    pub label: String,
}

/// Definisi satu parameter input untuk frontend dinamis.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DynamicParamSchema {
    pub name: String,
    pub label: String,
    #[serde(default)]
    pub param_type: ParamType,
    #[serde(default)]
    pub default_value: String,
    #[serde(default)]
    pub placeholder: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub options: Vec<ParamSelectOption>,
}

/// Skema lengkap halaman dinamis yang dikirim ke frontend.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DynamicPageSchema {
    pub folder_name: String,
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_true")]
    pub export_csv: bool,
    #[serde(default)]
    pub pivot_chart: bool,
    #[serde(default)]
    pub params: Vec<DynamicParamSchema>,
}

fn default_true() -> bool {
    true
}

/// Request eksekusi halaman dinamis dengan nilai parameter dari form.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DynamicExecuteRequest {
    pub params: BTreeMap<String, String>,
}

/// Respons eksekusi halaman dinamis.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DynamicExecuteResponse {
    pub table: TableData,
    pub row_count: usize,
}

// ============================================================================
// AUTH, ROLE MANAGEMENT, USER MANAGEMENT, DB SOURCES, DAN PAGE BUILDER
// ============================================================================

/// Informasi user yang sedang login beserta hak akses rolenya.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuthUser {
    pub id: i64,
    pub username: String,
    pub full_name: String,
    pub role_id: i64,
    pub role_name: String,
    pub is_admin: bool,
    pub can_manage_users: bool,
    pub can_manage_roles: bool,
    pub can_manage_sources: bool,
    pub can_manage_pages: bool,
    pub allowed_pages: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

/// DTO Role untuk Role Management.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RoleDto {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub is_admin: bool,
    pub can_manage_users: bool,
    pub can_manage_roles: bool,
    pub can_manage_sources: bool,
    pub can_manage_pages: bool,
    pub allowed_pages: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertRoleRequest {
    pub name: String,
    pub description: String,
    pub is_admin: bool,
    pub can_manage_users: bool,
    pub can_manage_roles: bool,
    pub can_manage_sources: bool,
    pub can_manage_pages: bool,
    pub allowed_pages: Vec<String>,
}

/// DTO User untuk User Management.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UserDto {
    pub id: i64,
    pub username: String,
    pub full_name: String,
    pub role_id: i64,
    pub role_name: String,
    pub is_active: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertUserRequest {
    pub username: String,
    pub full_name: String,
    pub password: String,
    pub role_id: i64,
    pub is_active: bool,
}

/// Jenis koneksi database / data source yang didukung.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum DbSourceType {
    #[default]
    Mssql,
    Postgres,
    Sqlite,
    Oracle,
    RestApi,
}

impl DbSourceType {
    pub fn as_str(&self) -> &'static str {
        match self {
            DbSourceType::Mssql => "mssql",
            DbSourceType::Postgres => "postgres",
            DbSourceType::Sqlite => "sqlite",
            DbSourceType::Oracle => "oracle",
            DbSourceType::RestApi => "rest_api",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_lowercase().as_str() {
            "postgres" | "postgresql" | "pg" | "dtw" => DbSourceType::Postgres,
            "sqlite" | "sqlite3" => DbSourceType::Sqlite,
            "oracle" => DbSourceType::Oracle,
            "rest_api" | "api" => DbSourceType::RestApi,
            _ => DbSourceType::Mssql,
        }
    }
}

/// DTO Database Source (password tidak dikirim balik ke UI; gunakan `has_password`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DbSourceDto {
    pub id: i64,
    pub name: String,
    pub db_type: DbSourceType,
    pub host: String,
    pub port: i64,
    pub database_name: String,
    pub username: String,
    pub has_password: bool,
    pub extra_options: String,
    pub is_active: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertDbSourceRequest {
    pub name: String,
    pub db_type: DbSourceType,
    pub host: String,
    pub port: i64,
    pub database_name: String,
    pub username: String,
    /// Kosongkan saat edit untuk mempertahankan password lama.
    pub password: String,
    pub extra_options: String,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestDbSourceResponse {
    pub ok: bool,
    pub message: String,
    pub latency_ms: u64,
}

/// Definisi parameter yang bisa di-edit di form Page Builder dan disimpan di database.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PageParamConfigDto {
    pub name: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub param_type: ParamType,
    #[serde(default)]
    pub default_value: String,
    #[serde(default)]
    pub placeholder: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub optional_sql: String,
    #[serde(default)]
    pub in_list: bool,
    #[serde(default)]
    pub options: Vec<ParamSelectOption>,
}

/// DTO Halaman Dinamis tersimpan di database (untuk Page Builder CRUD).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoredPageDto {
    pub id: i64,
    pub folder_name: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub source_id: Option<i64>,
    pub source_name: String,
    pub query_sql: String,
    pub params: Vec<PageParamConfigDto>,
    pub export_csv: bool,
    pub pivot_chart: bool,
    pub is_active: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertStoredPageRequest {
    pub folder_name: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub source_id: Option<i64>,
    pub query_sql: String,
    pub params: Vec<PageParamConfigDto>,
    pub export_csv: bool,
    pub pivot_chart: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewStoredPageRequest {
    pub source_id: Option<i64>,
    pub query_sql: String,
    pub params: Vec<PageParamConfigDto>,
    pub input_values: BTreeMap<String, String>,
}

/// Daftar semua halaman terdaftar (untuk pemetaan permission di Role Management).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PermissionPageOption {
    pub key: String,
    pub folder_name: String,
    pub title: String,
}

/// Utilitas memformat slug/nama file menjadi Title Case seperti `x.replace("_", " ").title()`.
pub fn format_page_title(name: &str) -> String {
    name.replace(['_', '-'], " ")
        .split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => {
                    let upper: String = first.to_uppercase().collect();
                    let rest: String = chars.as_str().to_lowercase();
                    format!("{upper}{rest}")
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Mengonversi daftar objek JSON menjadi `TableData` dengan mempertahankan urutan kolom.
pub fn json_objects_to_table(items: &[serde_json::Value]) -> TableData {
    let mut columns: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for item in items {
        if let Some(obj) = item.as_object() {
            for key in obj.keys() {
                if seen.insert(key.clone()) {
                    columns.push(key.clone());
                }
            }
        }
    }

    let rows = items
        .iter()
        .map(|item| {
            let map: BTreeMap<String, serde_json::Value> = item
                .as_object()
                .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                .unwrap_or_default();
            columns
                .iter()
                .map(|col| map.get(col).cloned().unwrap_or(serde_json::Value::Null))
                .collect()
        })
        .collect();

    TableData { columns, rows }
}
