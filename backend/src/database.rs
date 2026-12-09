use crate::portal_db::DbSourceRecord;
use anyhow::{anyhow, Context, Result};
use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use rust_decimal::Decimal;
use std::env;
use std::time::{Duration, Instant};
use tiberius::{AuthMethod, Client, ColumnType, Config, EncryptionLevel, Query, Row};
use tokio::net::TcpStream;
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};
use tracing::{info, warn};
use wms_shared::{DbSourceType, TableData, TestDbSourceResponse};

pub type MssqlClient = Client<Compat<TcpStream>>;

/// Memuat variabel environment dari `.env` (kompatibel dengan format `python-dotenv`,
/// termasuk nilai tanpa tanda kutip yang mengandung spasi/kurung kurawal seperti `{SQL Server}`).
pub fn init_env() {
    let env_path = find_env_file();
    if let Some(path) = env_path {
        match load_env_file(&path) {
            Ok(count) => info!("Loaded {count} env vars from {:?}", path),
            Err(e) => warn!("Gagal membaca file .env {:?}: {e}", path),
        }
    } else {
        warn!("File .env tidak ditemukan di direktori kerja maupun parent directory.");
    }
}

fn find_env_file() -> Option<std::path::PathBuf> {
    let mut search_roots: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(cwd) = env::current_dir() {
        search_roots.push(cwd);
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            search_roots.push(dir.to_path_buf());
        }
    }
    search_roots.push(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")));

    for root in search_roots {
        let mut cur = Some(root.as_path());
        while let Some(dir) = cur {
            let candidate = dir.join(".env");
            if candidate.is_file() {
                return Some(candidate);
            }
            cur = dir.parent();
        }
    }
    None
}

fn load_env_file(path: &std::path::Path) -> Result<usize> {
    let content = std::fs::read_to_string(path)
        .with_context(|| format!("Tidak dapat membuka {:?}", path))?;
    let mut loaded = 0usize;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").map(str::trim).unwrap_or(line);
        let Some((raw_key, raw_val)) = line.split_once('=') else {
            continue;
        };
        let key = raw_key.trim();
        if key.is_empty() {
            continue;
        }

        let mut val = raw_val.trim();
        if (val.starts_with('"') && val.ends_with('"') && val.len() >= 2)
            || (val.starts_with('\'') && val.ends_with('\'') && val.len() >= 2)
        {
            val = &val[1..val.len() - 1];
        }

        if env::var_os(key).is_none() {
            env::set_var(key, val);
            loaded += 1;
        }
    }

    Ok(loaded)
}

/// Mem-parse string `MSSQL_SERVER` (`host`, `host,port`, atau `host:port`) menjadi `(host, port)`.
fn parse_mssql_host_port(raw: &str) -> (String, u16) {
    let trimmed = raw.trim();
    if let Some((h, p)) = trimmed.split_once(',') {
        if let Ok(port) = p.trim().parse::<u16>() {
            return (h.trim().to_string(), port);
        }
    }
    if let Some((h, p)) = trimmed.split_once(':') {
        if let Ok(port) = p.trim().parse::<u16>() {
            return (h.trim().to_string(), port);
        }
    }
    (trimmed.to_string(), 1433)
}

/// Setara dengan `get_connection()` di Python (`pyodbc` ke MSSQL).
pub async fn get_connection() -> Result<MssqlClient> {
    let _driver = env::var("MSSQL_DRIVER").unwrap_or_default();
    let server_raw = env::var("MSSQL_SERVER").context("MSSQL_SERVER belum diset di .env")?;
    let database = env::var("MSSQL_DATABASE").context("MSSQL_DATABASE belum diset di .env")?;
    let uid = env::var("MSSQL_UID").context("MSSQL_UID belum diset di .env")?;
    let pwd = env::var("MSSQL_PWD").context("MSSQL_PWD belum diset di .env")?;

    let (host, port) = parse_mssql_host_port(&server_raw);

    let mut config = Config::new();
    config.host(&host);
    config.port(port);
    config.database(&database);
    config.authentication(AuthMethod::sql_server(uid, pwd));
    config.application_name("Report_Portal");

    // Sesuaikan enkripsi bila dibutuhkan via MSSQL_ENCRYPT=required
    match env::var("MSSQL_ENCRYPT").as_deref() {
        Ok("required") => {
            config.encryption(EncryptionLevel::Required);
            config.trust_cert();
        }
        _ => {
            config.encryption(EncryptionLevel::NotSupported);
        }
    }

    let tcp = TcpStream::connect(config.get_addr())
        .await
        .with_context(|| format!("Gagal membuka TCP ke MSSQL {host}:{port}"))?;
    tcp.set_nodelay(true)?;

    let client = Client::connect(config, tcp.compat_write())
        .await
        .context("Gagal autentikasi ke SQL Server (tiberius)")?;
    Ok(client)
}

/// Helper koneksi PostgreSQL generik.
#[allow(dead_code)]
async fn connect_postgres(
    host_var: &str,
    db_var: &str,
    user_var: &str,
    pass_var: &str,
    port_var: &str,
) -> Result<tokio_postgres::Client> {
    let host = env::var(host_var).with_context(|| format!("{host_var} belum diset"))?;
    let database = env::var(db_var).with_context(|| format!("{db_var} belum diset"))?;
    let user = env::var(user_var).with_context(|| format!("{user_var} belum diset"))?;
    let password = env::var(pass_var).with_context(|| format!("{pass_var} belum diset"))?;
    let port = env::var(port_var).unwrap_or_else(|_| "5432".to_string());

    let conn_str = format!(
        "host={host} port={port} dbname={database} user={user} password={password} application_name=Report_Portal"
    );

    let (client, connection) = tokio_postgres::connect(&conn_str, tokio_postgres::NoTls)
        .await
        .context("Gagal koneksi ke PostgreSQL")?;

    tokio::spawn(async move {
        if let Err(e) = connection.await {
            warn!("PostgreSQL connection error: {e}");
        }
    });

    Ok(client)
}

/// Setara dengan `get_pg_conn()` di Python.
#[allow(dead_code)]
pub async fn get_pg_conn() -> Result<tokio_postgres::Client> {
    connect_postgres("PG_HOST", "PG_DATABASE", "PG_USER", "PG_PASSWORD", "PG_PORT").await
}

/// Setara dengan `get_dtw_conn()` di Python.
#[allow(dead_code)]
pub async fn get_dtw_conn() -> Result<tokio_postgres::Client> {
    connect_postgres(
        "PG_DTW_HOST",
        "PG_DTW_DATABASE",
        "PG_DTW_USER",
        "PG_DTW_PASSWORD",
        "PG_DTW_PORT",
    )
    .await
}

/// Setara dengan `get_sqlite_connection()` di Python.
#[allow(dead_code)]
pub fn get_sqlite_connection() -> Result<rusqlite::Connection> {
    let path = env::var("SQLITE_PATH").context("SQLITE_PATH belum diset di .env")?;
    let conn = rusqlite::Connection::open(&path)
        .with_context(|| format!("Gagal membuka SQLite di {path}"))?;
    Ok(conn)
}

/// Membuka koneksi MSSQL berdasarkan record `DbSourceRecord` yang tersimpan di database portal.
pub async fn get_mssql_conn_from_source(src: &DbSourceRecord) -> Result<MssqlClient> {
    let (host, parsed_port) = crate::portal_db::parse_host_port(&src.host, 1433);
    let port = if src.port > 0 {
        src.port as u16
    } else {
        parsed_port
    };

    let mut config = Config::new();
    config.host(&host);
    config.port(port);
    config.database(&src.database_name);
    config.authentication(AuthMethod::sql_server(&src.username, &src.password));
    config.application_name("Report_Portal");

    let extra_val: serde_json::Value =
        serde_json::from_str(&src.extra_options).unwrap_or_else(|_| serde_json::json!({}));
    let encrypt_opt = extra_val
        .get("encrypt")
        .and_then(|v| v.as_str())
        .unwrap_or("off");

    if encrypt_opt.eq_ignore_ascii_case("required") {
        config.encryption(EncryptionLevel::Required);
        config.trust_cert();
    } else {
        config.encryption(EncryptionLevel::NotSupported);
    }

    let tcp = TcpStream::connect(config.get_addr())
        .await
        .with_context(|| format!("Gagal membuka TCP ke MSSQL {host}:{port}"))?;
    tcp.set_nodelay(true)?;

    let client = Client::connect(config, tcp.compat_write())
        .await
        .context("Gagal autentikasi ke SQL Server")?;
    Ok(client)
}

/// Membuka koneksi PostgreSQL berdasarkan record `DbSourceRecord`.
pub async fn get_pg_conn_from_source(src: &DbSourceRecord) -> Result<tokio_postgres::Client> {
    let port = if src.port > 0 { src.port } else { 5432 };
    let conn_str = format!(
        "host={} port={} dbname={} user={} password={} application_name=Report_Portal",
        src.host, port, src.database_name, src.username, src.password
    );
    let (client, connection) = tokio_postgres::connect(&conn_str, tokio_postgres::NoTls)
        .await
        .context("Gagal koneksi ke PostgreSQL")?;
    tokio::spawn(async move {
        if let Err(e) = connection.await {
            warn!("PostgreSQL connection error: {e}");
        }
    });
    Ok(client)
}

/// Menguji konektivitas `DbSourceRecord` secara langsung (untuk tombol Test Connection).
pub async fn test_db_source_connection(
    src: &DbSourceRecord,
    http_client: &reqwest::Client,
) -> TestDbSourceResponse {
    let started = Instant::now();
    let res: Result<String> = match src.db_type {
        DbSourceType::Mssql => async {
            let mut client = get_mssql_conn_from_source(src).await?;
            let q = Query::new("SELECT 1 AS ok");
            let stream = q.query(&mut client).await?;
            let _ = stream.into_first_result().await?;
            Ok("Koneksi MSSQL berhasil (SELECT 1 OK).".to_string())
        }
        .await,
        DbSourceType::Postgres => async {
            let client = get_pg_conn_from_source(src).await?;
            client.simple_query("SELECT 1").await?;
            Ok("Koneksi PostgreSQL berhasil (SELECT 1 OK).".to_string())
        }
        .await,
        DbSourceType::Sqlite => {
            let path = src.database_name.clone();
            tokio::task::spawn_blocking(move || -> Result<String> {
                if path.trim().is_empty() {
                    return Err(anyhow!("Path file SQLite (database_name) belum diisi."));
                }
                let conn = rusqlite::Connection::open(&path)?;
                let _: i64 = conn.query_row("SELECT 1", [], |r| r.get(0))?;
                Ok(format!("Koneksi SQLite berhasil ({path})."))
            })
            .await
            .unwrap_or_else(|e| Err(anyhow!(e.to_string())))
        }
        DbSourceType::Oracle => Err(anyhow!(
            "Test koneksi Oracle memerlukan build dengan fitur `--features oracle` dan Oracle Instant Client."
        )),
        DbSourceType::RestApi => async {
            let url = src.host.trim();
            if url.is_empty() {
                return Err(anyhow!("URL API (host) belum diisi."));
            }
            let extra_val: serde_json::Value =
                serde_json::from_str(&src.extra_options).unwrap_or_default();
            let api_key = extra_val
                .get("api_key")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let mut req = http_client.get(url).timeout(Duration::from_secs(10));
            if !api_key.is_empty() {
                req = req.header("X-API-KEY", api_key);
            }
            let resp = req.send().await?;
            Ok(format!("REST API merespons HTTP {}", resp.status()))
        }
        .await,
    };

    let latency_ms = started.elapsed().as_millis() as u64;
    match res {
        Ok(message) => TestDbSourceResponse {
            ok: true,
            message,
            latency_ms,
        },
        Err(e) => TestDbSourceResponse {
            ok: false,
            message: e.to_string(),
            latency_ms,
        },
    }
}

/// Inisialisasi Oracle Thick Mode (`ORACLE_INSTANT_CLIENT_DIR`), setara blok startup di `database.py`.
pub fn init_oracle_thick_mode() {
    #[cfg(feature = "oracle")]
    {
        match env::var("ORACLE_INSTANT_CLIENT_DIR") {
            Ok(lib_dir) if !lib_dir.trim().is_empty() => {
                // Pastikan path library Instant Client tersedia di PATH proses
                let current_path = env::var("PATH").unwrap_or_default();
                if !current_path.contains(&lib_dir) {
                    env::set_var("PATH", format!("{lib_dir};{current_path}"));
                }
                info!("[*] Oracle Thick Mode disiapkan dengan Instant Client: {lib_dir}");
            }
            _ => {
                warn!("[!] ORACLE_INSTANT_CLIENT_DIR tidak diset.");
            }
        }
    }
    #[cfg(not(feature = "oracle"))]
    {
        info!("[*] Oracle driver dinonaktifkan (compile dengan `--features oracle` untuk mengaktifkan).");
    }
}

/// Setara dengan `get_oracle_conn()` di Python.
#[cfg(feature = "oracle")]
#[allow(dead_code)]
pub fn get_oracle_conn() -> Result<oracle::Connection> {
    let user = env::var("ORACLE_USER").context("ORACLE_USER belum diset")?;
    let password = env::var("ORACLE_PASSWORD").context("ORACLE_PASSWORD belum diset")?;
    let host = env::var("ORACLE_HOST").context("ORACLE_HOST belum diset")?;
    let service_name =
        env::var("ORACLE_SERVICE_NAME").context("ORACLE_SERVICE_NAME belum diset")?;

    let connect_str = format!("//{host}:1521/{service_name}");
    let conn = oracle::Connection::connect(&user, &password, &connect_str)
        .with_context(|| format!("Gagal koneksi ke Oracle ({connect_str})"))?;
    Ok(conn)
}

#[cfg(not(feature = "oracle"))]
#[allow(dead_code)]
pub fn get_oracle_conn() -> Result<()> {
    Err(anyhow!(
        "Driver Oracle belum diaktifkan. Build backend dengan `--features oracle` dan pastikan Oracle Instant Client terpasang."
    ))
}

/// Mengonversi baris hasil query `tiberius` menjadi `TableData` (JSON-friendly).
pub fn tiberius_rows_to_table(rows: Vec<Row>) -> TableData {
    let Some(first) = rows.first() else {
        return TableData::default();
    };

    let columns: Vec<String> = first
        .columns()
        .iter()
        .map(|c| c.name().to_string())
        .collect();

    let converted_rows = rows
        .iter()
        .map(|row| {
            row.columns()
                .iter()
                .enumerate()
                .map(|(idx, col)| extract_tiberius_cell(row, idx, col.column_type()))
                .collect()
        })
        .collect();

    TableData {
        columns,
        rows: converted_rows,
    }
}

fn extract_tiberius_cell(row: &Row, idx: usize, col_type: ColumnType) -> serde_json::Value {
    match col_type {
        ColumnType::Bit | ColumnType::Bitn => row
            .try_get::<bool, _>(idx)
            .ok()
            .flatten()
            .map(serde_json::Value::Bool)
            .unwrap_or(serde_json::Value::Null),
        ColumnType::Int1 => row
            .try_get::<u8, _>(idx)
            .ok()
            .flatten()
            .map(|v| serde_json::Value::Number(v.into()))
            .unwrap_or(serde_json::Value::Null),
        ColumnType::Int2 => row
            .try_get::<i16, _>(idx)
            .ok()
            .flatten()
            .map(|v| serde_json::Value::Number(v.into()))
            .unwrap_or(serde_json::Value::Null),
        ColumnType::Int4 => row
            .try_get::<i32, _>(idx)
            .ok()
            .flatten()
            .map(|v| serde_json::Value::Number(v.into()))
            .unwrap_or(serde_json::Value::Null),
        ColumnType::Int8 => row
            .try_get::<i64, _>(idx)
            .ok()
            .flatten()
            .map(|v| serde_json::Value::Number(v.into()))
            .unwrap_or(serde_json::Value::Null),
        ColumnType::Intn => {
            if let Ok(Some(v)) = row.try_get::<i64, _>(idx) {
                serde_json::Value::Number(v.into())
            } else if let Ok(Some(v)) = row.try_get::<i32, _>(idx) {
                serde_json::Value::Number(v.into())
            } else if let Ok(Some(v)) = row.try_get::<i16, _>(idx) {
                serde_json::Value::Number(v.into())
            } else if let Ok(Some(v)) = row.try_get::<u8, _>(idx) {
                serde_json::Value::Number(v.into())
            } else {
                serde_json::Value::Null
            }
        }
        ColumnType::Float4 => row
            .try_get::<f32, _>(idx)
            .ok()
            .flatten()
            .and_then(|v| serde_json::Number::from_f64(v as f64))
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null),
        ColumnType::Float8 | ColumnType::Floatn => {
            if let Ok(Some(v)) = row.try_get::<f64, _>(idx) {
                serde_json::Number::from_f64(v)
                    .map(serde_json::Value::Number)
                    .unwrap_or(serde_json::Value::Null)
            } else if let Ok(Some(v)) = row.try_get::<f32, _>(idx) {
                serde_json::Number::from_f64(v as f64)
                    .map(serde_json::Value::Number)
                    .unwrap_or(serde_json::Value::Null)
            } else {
                serde_json::Value::Null
            }
        }
        ColumnType::Decimaln | ColumnType::Numericn | ColumnType::Money | ColumnType::Money4 => row
            .try_get::<Decimal, _>(idx)
            .ok()
            .flatten()
            .map(|d| {
                let normalized = d.normalize();
                if normalized.scale() == 0 {
                    if let Ok(i) = normalized.to_string().parse::<i64>() {
                        return serde_json::Value::Number(i.into());
                    }
                }
                normalized
                    .to_string()
                    .parse::<f64>()
                    .ok()
                    .and_then(serde_json::Number::from_f64)
                    .map(serde_json::Value::Number)
                    .unwrap_or_else(|| serde_json::Value::String(normalized.to_string()))
            })
            .unwrap_or(serde_json::Value::Null),
        ColumnType::Daten => row
            .try_get::<NaiveDate, _>(idx)
            .ok()
            .flatten()
            .map(|d| serde_json::Value::String(d.format("%Y-%m-%d").to_string()))
            .unwrap_or(serde_json::Value::Null),
        ColumnType::Timen => row
            .try_get::<NaiveTime, _>(idx)
            .ok()
            .flatten()
            .map(|t| serde_json::Value::String(t.format("%H:%M:%S").to_string()))
            .unwrap_or(serde_json::Value::Null),
        ColumnType::Datetime | ColumnType::Datetime2 | ColumnType::Datetime4 | ColumnType::Datetimen => {
            if let Ok(Some(dt)) = row.try_get::<NaiveDateTime, _>(idx) {
                serde_json::Value::String(dt.format("%Y-%m-%d %H:%M:%S").to_string())
            } else if let Ok(Some(d)) = row.try_get::<NaiveDate, _>(idx) {
                serde_json::Value::String(d.format("%Y-%m-%d").to_string())
            } else {
                serde_json::Value::Null
            }
        }
        ColumnType::Guid => row
            .try_get::<uuid::Uuid, _>(idx)
            .ok()
            .flatten()
            .map(|u| serde_json::Value::String(u.to_string()))
            .unwrap_or(serde_json::Value::Null),
        _ => row
            .try_get::<&str, _>(idx)
            .ok()
            .flatten()
            .map(|s| serde_json::Value::String(s.to_string()))
            .unwrap_or(serde_json::Value::Null),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_file_loads_mssql_server_and_api_key() {
        init_env();
        let server = env::var("MSSQL_SERVER").expect("MSSQL_SERVER harus terbaca dari .env");
        assert!(!server.trim().is_empty(), "MSSQL_SERVER tidak boleh kosong");
        let api_key = env::var("API_KEY").expect("API_KEY harus terbaca dari .env");
        assert!(!api_key.starts_with(' '), "API_KEY tidak boleh diawali spasi");
    }
}
