use crate::database::{
    get_connection, get_dtw_conn, get_mssql_conn_from_source, get_pg_conn,
    get_pg_conn_from_source, get_sqlite_connection, tiberius_rows_to_table,
};
use crate::portal_db::{
    get_db_source, get_stored_page_by_route, list_stored_pages, DbSourceRecord, StoredPageRecord,
};
use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use tiberius::Query;
use wms_shared::{
    format_page_title, json_objects_to_table, DbSourceType, DynamicPageSchema, DynamicParamSchema,
    PageInfo, PageKind, PageParamConfigDto, ParamSelectOption, ParamType, PermissionPageOption,
    RouteGroup, TableData,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbEngine {
    Mssql,
    Pg,
    Dtw,
    Sqlite,
}

impl DbEngine {
    fn from_str(raw: &str) -> Result<Self> {
        match raw.trim().to_lowercase().as_str() {
            "" | "mssql" | "sqlserver" => Ok(DbEngine::Mssql),
            "pg" | "postgres" | "postgresql" => Ok(DbEngine::Pg),
            "dtw" | "pg_dtw" => Ok(DbEngine::Dtw),
            "sqlite" | "sqlite3" => Ok(DbEngine::Sqlite),
            other => Err(anyhow!(
                "Database '{other}' tidak dikenal (gunakan: mssql, pg, dtw, sqlite)"
            )),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum TomlSelectOption {
    Simple(String),
    Detailed { value: String, label: String },
}

impl From<TomlSelectOption> for ParamSelectOption {
    fn from(opt: TomlSelectOption) -> Self {
        match opt {
            TomlSelectOption::Simple(s) => ParamSelectOption {
                value: s.clone(),
                label: s,
            },
            TomlSelectOption::Detailed { value, label } => ParamSelectOption { value, label },
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct TomlParamConfig {
    pub name: String,
    #[serde(default)]
    pub label: String,
    #[serde(default, rename = "type")]
    pub param_type: ParamType,
    #[serde(default)]
    pub default: String,
    #[serde(default)]
    pub placeholder: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub optional_sql: Option<String>,
    #[serde(default)]
    pub in_list: bool,
    #[serde(default)]
    pub options: Vec<TomlSelectOption>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TomlPageConfig {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub db: String,
    #[serde(default = "default_true")]
    pub export_csv: bool,
    #[serde(default)]
    pub pivot_chart: bool,
    #[serde(default)]
    pub params: Vec<TomlParamConfig>,
    pub query: String,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone)]
pub struct LoadedPage {
    pub folder_name: String,
    pub slug: String,
    pub file_name: String,
    pub config: TomlPageConfig,
}

impl LoadedPage {
    pub fn to_schema(&self) -> DynamicPageSchema {
        let title = if self.config.title.trim().is_empty() {
            format_page_title(&self.slug)
        } else {
            self.config.title.clone()
        };

        let params = self
            .config
            .params
            .iter()
            .map(|p| DynamicParamSchema {
                name: p.name.clone(),
                label: if p.label.trim().is_empty() {
                    format_page_title(&p.name)
                } else {
                    p.label.clone()
                },
                param_type: p.param_type.clone(),
                default_value: p.default.clone(),
                placeholder: p.placeholder.clone(),
                required: p.required,
                options: p.options.iter().cloned().map(Into::into).collect(),
            })
            .collect();

        DynamicPageSchema {
            folder_name: self.folder_name.clone(),
            slug: self.slug.clone(),
            title,
            description: self.config.description.clone(),
            export_csv: self.config.export_csv,
            pivot_chart: self.config.pivot_chart,
            params,
        }
    }
}

pub fn slugify(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

/// Menemukan folder `pages/` secara fleksibel (mendukung dijalankan dari `backend/`, `rust-app/`, atau `target/debug/`).
pub fn find_pages_root() -> Option<PathBuf> {
    if let Ok(explicit) = env::var("PAGES_DIR") {
        let p = PathBuf::from(explicit);
        if p.is_dir() {
            return Some(p);
        }
    }

    let mut candidates = vec![
        PathBuf::from("pages"),
        PathBuf::from("../pages"),
        PathBuf::from("../../pages"),
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../pages")),
    ];
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("pages"));
            if let Some(p1) = dir.parent() {
                candidates.push(p1.join("pages"));
                if let Some(p2) = p1.parent() {
                    candidates.push(p2.join("pages"));
                }
            }
        }
    }

    candidates.into_iter().find(|p| p.is_dir())
}

fn load_pages_in_folder(folder_path: &Path, folder_name: &str) -> Vec<LoadedPage> {
    let Ok(entries) = fs::read_dir(folder_path) else {
        return Vec::new();
    };

    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|de| de.path()))
        .filter(|p| {
            p.is_file()
                && p.extension().and_then(|s| s.to_str()) == Some("toml")
                && !p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with('_') || n.starts_with('.'))
                    .unwrap_or(false)
        })
        .collect();
    paths.sort();

    let mut loaded = Vec::new();
    for path in paths {
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some(file_name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        match toml::from_str::<TomlPageConfig>(&content) {
            Ok(config) => {
                loaded.push(LoadedPage {
                    folder_name: folder_name.to_string(),
                    slug: slugify(stem),
                    file_name: file_name.to_string(),
                    config,
                });
            }
            Err(e) => {
                tracing::warn!("Gagal parsing halaman TOML {:?}: {e}", path);
            }
        }
    }
    loaded
}

/// Memindai seluruh subfolder `pages/` dan mengonversinya menjadi daftar `PageInfo` per folder.
pub fn discover_dynamic_folders() -> BTreeMap<String, Vec<PageInfo>> {
    let mut map: BTreeMap<String, Vec<PageInfo>> = BTreeMap::new();
    let Some(root) = find_pages_root() else {
        return map;
    };

    let Ok(entries) = fs::read_dir(&root) else {
        return map;
    };

    let mut dirs: Vec<(String, PathBuf)> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let path = e.path();
            let name = e.file_name().to_str()?.to_string();
            if path.is_dir() && !name.starts_with('.') && !name.starts_with('_') {
                Some((name, path))
            } else {
                None
            }
        })
        .collect();
    dirs.sort_by(|a, b| a.0.cmp(&b.0));

    for (folder_name, path) in dirs {
        let pages = load_pages_in_folder(&path, &folder_name)
            .into_iter()
            .map(|lp| {
                let schema = lp.to_schema();
                PageInfo {
                    slug: schema.slug,
                    title: schema.title,
                    file_name: lp.file_name,
                    kind: PageKind::Dynamic,
                }
            })
            .collect::<Vec<_>>();
        if !pages.is_empty() {
            map.insert(folder_name, pages);
        }
    }

    map
}

/// Menggabungkan rute bawaan (Rust custom), halaman tersimpan di SQLite portal, dan file `.toml` di `pages/`.
pub fn merge_route_groups(mut base_groups: Vec<RouteGroup>) -> Vec<RouteGroup> {
    // 1. Gabungkan halaman yang disimpan di database SQLite (Page Builder)
    if let Ok(stored) = list_stored_pages() {
        for sp in stored.into_iter().filter(|p| p.is_active) {
            let page_info = PageInfo {
                slug: sp.slug.clone(),
                title: sp.title.clone(),
                file_name: format!("db:{}", sp.id),
                kind: PageKind::Dynamic,
            };
            upsert_page_into_groups(&mut base_groups, &sp.folder_name, page_info);
        }
    }

    // 2. Gabungkan halaman dari file `.toml` di folder `pages/`
    let dynamic_map = discover_dynamic_folders();
    for (folder_name, dyn_pages) in dynamic_map {
        for dp in dyn_pages {
            upsert_page_into_groups(&mut base_groups, &folder_name, dp);
        }
    }

    base_groups
}

fn upsert_page_into_groups(
    groups: &mut Vec<RouteGroup>,
    folder_name: &str,
    page_info: PageInfo,
) {
    if let Some(existing) = groups.iter_mut().find(|g| g.folder_name == folder_name) {
        if let Some(slot) = existing.pages.iter_mut().find(|p| p.slug == page_info.slug) {
            *slot = page_info;
        } else {
            existing.pages.push(page_info);
        }
    } else if folder_name != "modules" && folder_name != "mobile-modules" {
        let route_slug = folder_name.to_lowercase();
        let nav_title = format!("{} Navigation", format_page_title(folder_name));
        groups.push(RouteGroup {
            folder_name: folder_name.to_string(),
            url_path: route_slug,
            title: nav_title,
            is_default: false,
            pages: vec![page_info],
        });
    }
}

/// Mengembalikan seluruh daftar halaman (bawaan + DB + TOML) untuk pemilihan permission di Role Management.
pub fn list_all_permission_pages() -> Vec<PermissionPageOption> {
    let mut base = vec![
        RouteGroup {
            folder_name: "modules".to_string(),
            url_path: "".to_string(),
            title: "Desktop WMS".to_string(),
            is_default: true,
            pages: vec![
                PageInfo {
                    slug: "stock-card".to_string(),
                    title: "Stock Card".to_string(),
                    file_name: "Stock Card.rs".to_string(),
                    kind: PageKind::BuiltIn,
                },
                PageInfo {
                    slug: "stock-wms".to_string(),
                    title: "Stock Wms".to_string(),
                    file_name: "Stock WMS.rs".to_string(),
                    kind: PageKind::BuiltIn,
                },
            ],
        },
        RouteGroup {
            folder_name: "mobile-modules".to_string(),
            url_path: "mobile".to_string(),
            title: "Mobile WMS".to_string(),
            is_default: false,
            pages: vec![PageInfo {
                slug: "cek-booking-tbx".to_string(),
                title: "Cek Booking No By Tbx".to_string(),
                file_name: "Cek Booking No By TBX.rs".to_string(),
                kind: PageKind::BuiltIn,
            }],
        },
        RouteGroup {
            folder_name: "oss".to_string(),
            url_path: "oss".to_string(),
            title: "OSS".to_string(),
            is_default: false,
            pages: vec![PageInfo {
                slug: "stock-detail".to_string(),
                title: "Stock Detail".to_string(),
                file_name: "Stock Detail.rs".to_string(),
                kind: PageKind::BuiltIn,
            }],
        },
    ];
    base = merge_route_groups(base);

    let mut out = Vec::new();
    for g in base {
        for p in g.pages {
            out.push(PermissionPageOption {
                key: format!("{}/{}", g.folder_name, p.slug),
                folder_name: g.folder_name.clone(),
                title: p.title,
            });
        }
    }
    out
}

/// Mencari halaman dinamis: prioritas dari database SQLite (`dynamic_pages`), lalu fallback ke `.toml`.
pub enum ResolvedDynamicPage {
    Stored(StoredPageRecord),
    Toml(LoadedPage),
}

impl ResolvedDynamicPage {
    pub fn to_schema(&self) -> DynamicPageSchema {
        match self {
            ResolvedDynamicPage::Stored(sp) => DynamicPageSchema {
                folder_name: sp.folder_name.clone(),
                slug: sp.slug.clone(),
                title: sp.title.clone(),
                description: sp.description.clone(),
                export_csv: sp.export_csv,
                pivot_chart: sp.pivot_chart,
                params: sp
                    .params
                    .iter()
                    .map(|p| DynamicParamSchema {
                        name: p.name.clone(),
                        label: if p.label.trim().is_empty() {
                            format_page_title(&p.name)
                        } else {
                            p.label.clone()
                        },
                        param_type: p.param_type.clone(),
                        default_value: p.default_value.clone(),
                        placeholder: p.placeholder.clone(),
                        required: p.required,
                        options: p.options.clone(),
                    })
                    .collect(),
            },
            ResolvedDynamicPage::Toml(lp) => lp.to_schema(),
        }
    }

    pub fn log_name(&self) -> String {
        match self {
            ResolvedDynamicPage::Stored(sp) => format!("{}.db", sp.slug),
            ResolvedDynamicPage::Toml(lp) => lp.file_name.clone(),
        }
    }
}

pub fn resolve_dynamic_page(folder: &str, slug: &str) -> Result<ResolvedDynamicPage> {
    if folder.contains("..")
        || folder.contains('/')
        || folder.contains('\\')
        || slug.contains("..")
        || slug.contains('/')
        || slug.contains('\\')
    {
        return Err(anyhow!("Folder atau slug tidak valid"));
    }

    if let Ok(Some(stored)) = get_stored_page_by_route(folder, slug) {
        return Ok(ResolvedDynamicPage::Stored(stored));
    }

    let lp = find_dynamic_page(folder, slug)?;
    Ok(ResolvedDynamicPage::Toml(lp))
}

fn param_dtos_to_toml_configs(dtos: &[PageParamConfigDto]) -> Vec<TomlParamConfig> {
    dtos.iter()
        .map(|d| TomlParamConfig {
            name: d.name.clone(),
            label: d.label.clone(),
            param_type: d.param_type.clone(),
            default: d.default_value.clone(),
            placeholder: d.placeholder.clone(),
            required: d.required,
            optional_sql: if d.optional_sql.trim().is_empty() {
                None
            } else {
                Some(d.optional_sql.clone())
            },
            in_list: d.in_list,
            options: d
                .options
                .iter()
                .map(|o| TomlSelectOption::Detailed {
                    value: o.value.clone(),
                    label: o.label.clone(),
                })
                .collect(),
        })
        .collect()
}

/// Mengeksekusi query menggunakan `DbSourceRecord` (atau fallback MSSQL `.env` jika `source_id` None).
pub async fn execute_query_with_source(
    source_id: Option<i64>,
    raw_sql: &str,
    params_dto: &[PageParamConfigDto],
    input_values: &BTreeMap<String, String>,
    http_client: &reqwest::Client,
) -> Result<TableData> {
    let source: Option<DbSourceRecord> = match source_id {
        Some(sid) => {
            let s = get_db_source(sid)?;
            if !s.is_active {
                return Err(anyhow!("Database source '{}' sedang nonaktif.", s.name));
            }
            Some(s)
        }
        None => None,
    };

    let params_cfg = param_dtos_to_toml_configs(params_dto);

    match source.as_ref().map(|s| &s.db_type) {
        None | Some(DbSourceType::Mssql) => {
            let (sql, bound) = build_parameterized_sql(
                raw_sql,
                &params_cfg,
                input_values,
                PlaceholderStyle::Mssql,
            )?;
            let client = match &source {
                Some(src) => get_mssql_conn_from_source(src).await?,
                None => get_connection().await?,
            };
            run_mssql_query(client, sql, bound).await
        }
        Some(DbSourceType::Postgres) => {
            let src = source.as_ref().unwrap();
            let (sql, bound) = build_parameterized_sql(
                raw_sql,
                &params_cfg,
                input_values,
                PlaceholderStyle::Postgres,
            )?;
            let client = get_pg_conn_from_source(src).await?;
            run_postgres_query(client, sql, bound).await
        }
        Some(DbSourceType::Sqlite) => {
            let src = source.as_ref().unwrap();
            let db_path = src.database_name.clone();
            let (sql, bound) = build_parameterized_sql(
                raw_sql,
                &params_cfg,
                input_values,
                PlaceholderStyle::Sqlite,
            )?;
            tokio::task::spawn_blocking(move || -> Result<TableData> {
                let conn = rusqlite::Connection::open(&db_path)
                    .with_context(|| format!("Gagal membuka SQLite {db_path}"))?;
                run_sqlite_query(&conn, &sql, bound)
            })
            .await?
        }
        Some(DbSourceType::Oracle) => Err(anyhow!(
            "Eksekusi dinamis Oracle memerlukan fitur `--features oracle`."
        )),
        Some(DbSourceType::RestApi) => {
            let src = source.as_ref().unwrap();
            let base = src.host.trim_end_matches('/');
            let endpoint = raw_sql.trim().trim_start_matches('/');
            let url = if endpoint.is_empty() {
                base.to_string()
            } else {
                format!("{base}/{endpoint}")
            };
            let extra_val: serde_json::Value =
                serde_json::from_str(&src.extra_options).unwrap_or_default();
            let api_key = extra_val
                .get("api_key")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let query_params: Vec<(&String, &String)> = input_values.iter().collect();
            let mut req = http_client
                .get(&url)
                .query(&query_params)
                .timeout(std::time::Duration::from_secs(60));
            if !api_key.is_empty() {
                req = req.header("X-API-KEY", api_key);
            }
            let resp = req.send().await?;
            let status = resp.status();
            if !status.is_success() {
                let body = resp.text().await.unwrap_or_default();
                return Err(anyhow!("REST API error {status}: {body}"));
            }
            let json_val: serde_json::Value = resp.json().await?;
            let items = if let Some(arr) = json_val.as_array() {
                arr.clone()
            } else {
                json_val
                    .get("data")
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default()
            };
            Ok(json_objects_to_table(&items))
        }
    }
}

pub async fn execute_resolved_dynamic_page(
    resolved: &ResolvedDynamicPage,
    input_values: &BTreeMap<String, String>,
    http_client: &reqwest::Client,
) -> Result<TableData> {
    match resolved {
        ResolvedDynamicPage::Stored(sp) => {
            execute_query_with_source(
                sp.source_id,
                &sp.query_sql,
                &sp.params,
                input_values,
                http_client,
            )
            .await
        }
        ResolvedDynamicPage::Toml(lp) => execute_dynamic_page(lp, input_values).await,
    }
}

async fn run_mssql_query(
    mut client: crate::database::MssqlClient,
    sql: String,
    bound: Vec<BoundValue>,
) -> Result<TableData> {
    let mut query = Query::new(sql);
    for val in &bound {
        match val {
            BoundValue::Text(s) => query.bind(s.as_str()),
            BoundValue::Int(i) => query.bind(*i),
            BoundValue::Float(f) => query.bind(*f),
            BoundValue::Bool(b) => query.bind(*b),
            BoundValue::Date(d) => query.bind(*d),
        }
    }
    let stream = query
        .query(&mut client)
        .await
        .context("Gagal eksekusi query MSSQL")?;
    let rows = stream
        .into_first_result()
        .await
        .context("Gagal membaca hasil query MSSQL")?;
    Ok(tiberius_rows_to_table(rows))
}

async fn run_postgres_query(
    client: tokio_postgres::Client,
    sql: String,
    bound: Vec<BoundValue>,
) -> Result<TableData> {
    let params_refs: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> = bound
        .iter()
        .map(|v| -> &(dyn tokio_postgres::types::ToSql + Sync) {
            match v {
                BoundValue::Text(s) => s,
                BoundValue::Int(i) => i,
                BoundValue::Float(f) => f,
                BoundValue::Bool(b) => b,
                BoundValue::Date(d) => d,
            }
        })
        .collect();
    let rows = client
        .query(&sql, &params_refs)
        .await
        .context("Gagal eksekusi query PostgreSQL")?;
    Ok(pg_rows_to_table(&rows))
}

fn run_sqlite_query(
    conn: &rusqlite::Connection,
    sql: &str,
    bound: Vec<BoundValue>,
) -> Result<TableData> {
    let mut stmt = conn.prepare(sql).context("Gagal prepare query SQLite")?;
    let col_names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();

    let sqlite_params: Vec<rusqlite::types::Value> = bound
        .into_iter()
        .map(|v| match v {
            BoundValue::Text(s) => rusqlite::types::Value::Text(s),
            BoundValue::Int(i) => rusqlite::types::Value::Integer(i),
            BoundValue::Float(f) => rusqlite::types::Value::Real(f),
            BoundValue::Bool(b) => rusqlite::types::Value::Integer(if b { 1 } else { 0 }),
            BoundValue::Date(d) => rusqlite::types::Value::Text(d.format("%Y-%m-%d").to_string()),
        })
        .collect();

    let mut rows_iter = stmt
        .query(rusqlite::params_from_iter(sqlite_params.iter()))
        .context("Gagal eksekusi query SQLite")?;

    let mut out_rows = Vec::new();
    while let Some(row) = rows_iter.next()? {
        let mut cells = Vec::with_capacity(col_names.len());
        for idx in 0..col_names.len() {
            let cell = match row.get_ref(idx)? {
                rusqlite::types::ValueRef::Null => serde_json::Value::Null,
                rusqlite::types::ValueRef::Integer(i) => serde_json::Value::from(i),
                rusqlite::types::ValueRef::Real(f) => serde_json::Number::from_f64(f)
                    .map(serde_json::Value::Number)
                    .unwrap_or(serde_json::Value::Null),
                rusqlite::types::ValueRef::Text(bytes) => {
                    serde_json::Value::String(String::from_utf8_lossy(bytes).to_string())
                }
                rusqlite::types::ValueRef::Blob(b) => {
                    serde_json::Value::String(format!("<BLOB {} bytes>", b.len()))
                }
            };
            cells.push(cell);
        }
        out_rows.push(cells);
    }

    Ok(TableData {
        columns: col_names,
        rows: out_rows,
    })
}

/// Mencari konfigurasi halaman `.toml` berdasarkan `folder` dan `slug`.
pub fn find_dynamic_page(folder: &str, slug: &str) -> Result<LoadedPage> {
    if folder.contains("..")
        || folder.contains('/')
        || folder.contains('\\')
        || slug.contains("..")
        || slug.contains('/')
        || slug.contains('\\')
    {
        return Err(anyhow!("Folder atau slug tidak valid"));
    }

    let root = find_pages_root().ok_or_else(|| anyhow!("Folder pages/ tidak ditemukan"))?;
    let folder_path = root.join(folder);
    let pages = load_pages_in_folder(&folder_path, folder);

    pages
        .into_iter()
        .find(|p| p.slug == slug)
        .ok_or_else(|| anyhow!("Halaman '{folder}/{slug}' tidak ditemukan"))
}

#[derive(Debug, Clone, Copy)]
pub enum PlaceholderStyle {
    Mssql,    // @P1, @P2
    Postgres, // $1, $2
    Sqlite,   // ?1, ?2
}

#[derive(Debug, Clone, PartialEq)]
pub enum BoundValue {
    Text(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    Date(NaiveDate),
}

fn parse_naive_date(raw: &str) -> Result<NaiveDate> {
    let t = raw.trim();
    if t.is_empty() {
        return Err(anyhow!(
            "Parameter tanggal belum diisi (gunakan format YYYY-MM-DD)."
        ));
    }
    for fmt in ["%Y-%m-%d", "%d/%m/%Y", "%d-%m-%Y", "%Y/%m/%d"] {
        if let Ok(d) = NaiveDate::parse_from_str(t, fmt) {
            return Ok(d);
        }
    }
    Err(anyhow!(
        "Format tanggal tidak valid: '{raw}' (gunakan YYYY-MM-DD, mis. 2026-12-07)."
    ))
}

fn parse_bound_value(raw: &str, param_type: &ParamType) -> Result<BoundValue> {
    match param_type {
        ParamType::Number => {
            let t = raw.trim();
            if let Ok(i) = t.parse::<i64>() {
                Ok(BoundValue::Int(i))
            } else if let Ok(f) = t.parse::<f64>() {
                Ok(BoundValue::Float(f))
            } else {
                Err(anyhow!("Nilai angka tidak valid: '{raw}'"))
            }
        }
        ParamType::Date => Ok(BoundValue::Date(parse_naive_date(raw)?)),
        ParamType::Checkbox => {
            let lower = raw.trim().to_lowercase();
            Ok(BoundValue::Bool(
                lower == "true" || lower == "1" || lower == "yes" || lower == "on",
            ))
        }
        _ => Ok(BoundValue::Text(raw.to_string())),
    }
}

fn format_placeholder(style: PlaceholderStyle, one_based_idx: usize) -> String {
    match style {
        PlaceholderStyle::Mssql => format!("@P{one_based_idx}"),
        PlaceholderStyle::Postgres => format!("${one_based_idx}"),
        PlaceholderStyle::Sqlite => format!("?{one_based_idx}"),
    }
}

/// Mengganti `{{optional}}` serta mengikat `:param_name` menjadi placeholder SQL yang aman dari SQL injection.
pub fn build_parameterized_sql(
    raw_sql: &str,
    params_cfg: &[TomlParamConfig],
    input_values: &BTreeMap<String, String>,
    style: PlaceholderStyle,
) -> Result<(String, Vec<BoundValue>)> {
    let mut effective_values: HashMap<String, (String, ParamType)> = HashMap::new();
    for cfg in params_cfg {
        let val = input_values
            .get(&cfg.name)
            .cloned()
            .unwrap_or_else(|| cfg.default.clone());
        if cfg.required && val.trim().is_empty() {
            let lbl = if cfg.label.trim().is_empty() {
                cfg.name.as_str()
            } else {
                cfg.label.as_str()
            };
            return Err(anyhow!("Parameter '{lbl}' wajib diisi."));
        }
        effective_values.insert(cfg.name.clone(), (val, cfg.param_type.clone()));
    }

    // Langkah 1: Proses blok kondisional `{{param_name}}`
    let mut expanded_sql = raw_sql.to_string();
    for cfg in params_cfg {
        let token = format!("{{{{{}}}}}", cfg.name);
        if !expanded_sql.contains(&token) {
            continue;
        }
        let raw_val = effective_values
            .get(&cfg.name)
            .map(|(v, _)| v.trim().to_string())
            .unwrap_or_default();

        if raw_val.is_empty() {
            expanded_sql = expanded_sql.replace(&token, "");
        } else if let Some(opt_sql) = &cfg.optional_sql {
            if cfg.in_list {
                let items: Vec<String> = raw_val
                    .split(',')
                    .map(|s| s.trim().trim_matches('\'').trim_matches('"').trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if items.is_empty() {
                    expanded_sql = expanded_sql.replace(&token, "");
                } else {
                    let mut list_placeholders = Vec::with_capacity(items.len());
                    for (idx, item) in items.into_iter().enumerate() {
                        let synth_name = format!("__list_{}_{}", cfg.name, idx);
                        effective_values.insert(synth_name.clone(), (item, cfg.param_type.clone()));
                        list_placeholders.push(format!(":{synth_name}"));
                    }
                    let colon_name = format!(":{}", cfg.name);
                    let filled = opt_sql.replace(&colon_name, &list_placeholders.join(", "));
                    expanded_sql = expanded_sql.replace(&token, &filled);
                }
            } else {
                expanded_sql = expanded_sql.replace(&token, opt_sql);
            }
        } else {
            expanded_sql = expanded_sql.replace(&token, "");
        }
    }

    // Langkah 2: Scan SQL dan ganti `:param_name` menjadi placeholder berurutan sambil melewati string literal & komentar
    let bytes = expanded_sql.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut out_sql = String::with_capacity(len + 32);
    let mut name_to_idx: HashMap<String, usize> = HashMap::new();
    let mut bound_values: Vec<BoundValue> = Vec::new();

    while i < len {
        let ch = bytes[i] as char;

        // Single-quoted SQL string literal '...'
        if ch == '\'' {
            out_sql.push('\'');
            i += 1;
            while i < len {
                let c = bytes[i] as char;
                out_sql.push(c);
                i += 1;
                if c == '\'' {
                    if i < len && bytes[i] as char == '\'' {
                        out_sql.push('\'');
                        i += 1;
                    } else {
                        break;
                    }
                }
            }
            continue;
        }

        // Double-quoted identifier "..."
        if ch == '"' {
            out_sql.push('"');
            i += 1;
            while i < len {
                let c = bytes[i] as char;
                out_sql.push(c);
                i += 1;
                if c == '"' {
                    break;
                }
            }
            continue;
        }

        // Line comment --
        if ch == '-' && i + 1 < len && bytes[i + 1] as char == '-' {
            while i < len && bytes[i] as char != '\n' {
                out_sql.push(bytes[i] as char);
                i += 1;
            }
            continue;
        }

        // Block comment /* ... */
        if ch == '/' && i + 1 < len && bytes[i + 1] as char == '*' {
            out_sql.push_str("/*");
            i += 2;
            while i < len {
                if bytes[i] as char == '*' && i + 1 < len && bytes[i + 1] as char == '/' {
                    out_sql.push_str("*/");
                    i += 2;
                    break;
                }
                out_sql.push(bytes[i] as char);
                i += 1;
            }
            continue;
        }

        // PostgreSQL cast `::`
        if ch == ':' && i + 1 < len && bytes[i + 1] as char == ':' {
            out_sql.push_str("::");
            i += 2;
            continue;
        }

        // Named parameter `:param_name`
        if ch == ':' && i + 1 < len {
            let next = bytes[i + 1] as char;
            if next.is_ascii_alphabetic() || next == '_' {
                let start = i + 1;
                let mut end = start;
                while end < len {
                    let c = bytes[end] as char;
                    if c.is_ascii_alphanumeric() || c == '_' {
                        end += 1;
                    } else {
                        break;
                    }
                }
                let pname = &expanded_sql[start..end];
                if let Some((raw_val, ptype)) = effective_values.get(pname) {
                    let param_idx = if let Some(&existing) = name_to_idx.get(pname) {
                        existing
                    } else {
                        let parsed = parse_bound_value(raw_val, ptype)?;
                        bound_values.push(parsed);
                        let new_idx = bound_values.len();
                        name_to_idx.insert(pname.to_string(), new_idx);
                        new_idx
                    };
                    out_sql.push_str(&format_placeholder(style, param_idx));
                    i = end;
                    continue;
                }
            }
        }

        out_sql.push(ch);
        i += 1;
    }

    Ok((out_sql, bound_values))
}

/// Mengeksekusi halaman dinamis `.toml` sesuai database target (`mssql`, `pg`, `dtw`, `sqlite`).
pub async fn execute_dynamic_page(
    page: &LoadedPage,
    input_values: &BTreeMap<String, String>,
) -> Result<TableData> {
    let engine = DbEngine::from_str(&page.config.db)?;

    match engine {
        DbEngine::Mssql => {
            let (sql, bound) = build_parameterized_sql(
                &page.config.query,
                &page.config.params,
                input_values,
                PlaceholderStyle::Mssql,
            )?;
            let client = get_connection().await?;
            run_mssql_query(client, sql, bound).await
        }
        DbEngine::Pg | DbEngine::Dtw => {
            let (sql, bound) = build_parameterized_sql(
                &page.config.query,
                &page.config.params,
                input_values,
                PlaceholderStyle::Postgres,
            )?;
            let client = match engine {
                DbEngine::Dtw => get_dtw_conn().await?,
                _ => get_pg_conn().await?,
            };
            run_postgres_query(client, sql, bound).await
        }
        DbEngine::Sqlite => {
            let (sql, bound) = build_parameterized_sql(
                &page.config.query,
                &page.config.params,
                input_values,
                PlaceholderStyle::Sqlite,
            )?;
            tokio::task::spawn_blocking(move || -> Result<TableData> {
                let conn = get_sqlite_connection()?;
                run_sqlite_query(&conn, &sql, bound)
            })
            .await?
        }
    }
}

fn pg_rows_to_table(rows: &[tokio_postgres::Row]) -> TableData {
    use tokio_postgres::types::Type;

    let Some(first) = rows.first() else {
        return TableData::default();
    };

    let columns: Vec<String> = first
        .columns()
        .iter()
        .map(|c| c.name().to_string())
        .collect();

    let converted = rows
        .iter()
        .map(|row| {
            row.columns()
                .iter()
                .enumerate()
                .map(|(idx, col)| match *col.type_() {
                    Type::BOOL => row
                        .try_get::<_, Option<bool>>(idx)
                        .ok()
                        .flatten()
                        .map(serde_json::Value::Bool)
                        .unwrap_or(serde_json::Value::Null),
                    Type::INT2 => row
                        .try_get::<_, Option<i16>>(idx)
                        .ok()
                        .flatten()
                        .map(|v| serde_json::Value::from(v))
                        .unwrap_or(serde_json::Value::Null),
                    Type::INT4 => row
                        .try_get::<_, Option<i32>>(idx)
                        .ok()
                        .flatten()
                        .map(|v| serde_json::Value::from(v))
                        .unwrap_or(serde_json::Value::Null),
                    Type::INT8 => row
                        .try_get::<_, Option<i64>>(idx)
                        .ok()
                        .flatten()
                        .map(|v| serde_json::Value::from(v))
                        .unwrap_or(serde_json::Value::Null),
                    Type::FLOAT4 => row
                        .try_get::<_, Option<f32>>(idx)
                        .ok()
                        .flatten()
                        .and_then(|v| serde_json::Number::from_f64(v as f64))
                        .map(serde_json::Value::Number)
                        .unwrap_or(serde_json::Value::Null),
                    Type::FLOAT8 => row
                        .try_get::<_, Option<f64>>(idx)
                        .ok()
                        .flatten()
                        .and_then(serde_json::Number::from_f64)
                        .map(serde_json::Value::Number)
                        .unwrap_or(serde_json::Value::Null),
                    Type::DATE => row
                        .try_get::<_, Option<NaiveDate>>(idx)
                        .ok()
                        .flatten()
                        .map(|d| serde_json::Value::String(d.format("%Y-%m-%d").to_string()))
                        .unwrap_or(serde_json::Value::Null),
                    Type::TIMESTAMP => row
                        .try_get::<_, Option<NaiveDateTime>>(idx)
                        .ok()
                        .flatten()
                        .map(|dt| serde_json::Value::String(dt.format("%Y-%m-%d %H:%M:%S").to_string()))
                        .unwrap_or(serde_json::Value::Null),
                    Type::TIMESTAMPTZ => row
                        .try_get::<_, Option<DateTime<Utc>>>(idx)
                        .ok()
                        .flatten()
                        .map(|dt| serde_json::Value::String(dt.to_rfc3339()))
                        .unwrap_or(serde_json::Value::Null),
                    _ => row
                        .try_get::<_, Option<String>>(idx)
                        .ok()
                        .flatten()
                        .map(serde_json::Value::String)
                        .unwrap_or(serde_json::Value::Null),
                })
                .collect()
        })
        .collect();

    TableData {
        columns,
        rows: converted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binds_named_optional_and_in_list_params_safely() {
        let cfg = vec![
            TomlParamConfig {
                name: "wh_code".to_string(),
                label: "WHS".to_string(),
                param_type: ParamType::Text,
                default: "40".to_string(),
                placeholder: String::new(),
                required: true,
                optional_sql: None,
                in_list: false,
                options: vec![],
            },
            TomlParamConfig {
                name: "sku".to_string(),
                label: "SKU".to_string(),
                param_type: ParamType::Text,
                default: String::new(),
                placeholder: String::new(),
                required: false,
                optional_sql: Some("and prod_code in (:sku)".to_string()),
                in_list: true,
                options: vec![],
            },
        ];

        let sql = "select * from tbl where wh = :wh_code and tag = ':wh_code' and dt::date >= '2026-01-01' {{sku}} and wh2 = :wh_code";
        let mut inputs = BTreeMap::new();
        inputs.insert("wh_code".to_string(), "40".to_string());
        inputs.insert("sku".to_string(), "111, '222'".to_string());

        let (built, vals) =
            build_parameterized_sql(sql, &cfg, &inputs, PlaceholderStyle::Mssql).unwrap();
        assert_eq!(
            built,
            "select * from tbl where wh = @P1 and tag = ':wh_code' and dt::date >= '2026-01-01' and prod_code in (@P2, @P3) and wh2 = @P1"
        );
        assert_eq!(
            vals,
            vec![
                BoundValue::Text("40".to_string()),
                BoundValue::Text("111".to_string()),
                BoundValue::Text("222".to_string()),
            ]
        );
    }

    #[test]
    fn binds_date_param_natively_and_rejects_empty_required_date() {
        let cfg = vec![TomlParamConfig {
            name: "trx_date".to_string(),
            label: "Tanggal".to_string(),
            param_type: ParamType::Date,
            default: String::new(),
            placeholder: String::new(),
            required: false,
            optional_sql: None,
            in_list: false,
            options: vec![],
        }];

        let mut inputs = BTreeMap::new();
        inputs.insert("trx_date".to_string(), "2026-12-07".to_string());
        let (built, vals) = build_parameterized_sql(
            "SELECT * FROM tbl WHERE dt = :trx_date",
            &cfg,
            &inputs,
            PlaceholderStyle::Postgres,
        )
        .unwrap();
        assert_eq!(built, "SELECT * FROM tbl WHERE dt = $1");
        assert_eq!(
            vals,
            vec![BoundValue::Date(NaiveDate::from_ymd_opt(2026, 12, 7).unwrap())]
        );

        let empty_inputs = BTreeMap::new();
        assert!(build_parameterized_sql(
            "SELECT * FROM tbl WHERE dt = :trx_date",
            &cfg,
            &empty_inputs,
            PlaceholderStyle::Mssql,
        )
        .is_err());
    }
}
