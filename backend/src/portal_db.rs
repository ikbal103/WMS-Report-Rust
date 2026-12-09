use anyhow::{anyhow, Context, Result};
use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use chrono::{Duration, Utc};
use rusqlite::{params, Connection};
use std::env;
use std::path::PathBuf;
use tracing::info;
use uuid::Uuid;
use wms_shared::{
    AuthUser, DbSourceDto, DbSourceType, PageParamConfigDto, RoleDto, StoredPageDto,
    UpsertDbSourceRequest, UpsertRoleRequest, UpsertStoredPageRequest, UpsertUserRequest, UserDto,
};

#[derive(Debug, Clone)]
pub struct DbSourceRecord {
    pub id: i64,
    pub name: String,
    pub db_type: DbSourceType,
    pub host: String,
    pub port: i64,
    pub database_name: String,
    pub username: String,
    pub password: String,
    pub extra_options: String,
    pub is_active: bool,
    pub updated_at: String,
}

impl DbSourceRecord {
    pub fn to_dto(&self) -> DbSourceDto {
        DbSourceDto {
            id: self.id,
            name: self.name.clone(),
            db_type: self.db_type.clone(),
            host: self.host.clone(),
            port: self.port,
            database_name: self.database_name.clone(),
            username: self.username.clone(),
            has_password: !self.password.is_empty(),
            extra_options: self.extra_options.clone(),
            is_active: self.is_active,
            updated_at: self.updated_at.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct StoredPageRecord {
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

impl StoredPageRecord {
    pub fn to_dto(&self) -> StoredPageDto {
        StoredPageDto {
            id: self.id,
            folder_name: self.folder_name.clone(),
            slug: self.slug.clone(),
            title: self.title.clone(),
            description: self.description.clone(),
            source_id: self.source_id,
            source_name: self.source_name.clone(),
            query_sql: self.query_sql.clone(),
            params: self.params.clone(),
            export_csv: self.export_csv,
            pivot_chart: self.pivot_chart,
            is_active: self.is_active,
            updated_at: self.updated_at.clone(),
        }
    }
}

pub fn hash_password(password: &str) -> Result<String> {
    let salt = SaltString::encode_b64(Uuid::new_v4().as_bytes())
        .map_err(|e| anyhow!("Gagal membuat salt password: {e}"))?;
    let hash = Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| anyhow!("Gagal hash password: {e}"))?
        .to_string();
    Ok(hash)
}

pub fn verify_password(password: &str, hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

fn portal_db_path() -> PathBuf {
    if let Ok(p) = env::var("PORTAL_DB_PATH") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    let candidate = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../data/wms_portal.db"));
    if let Some(parent) = candidate.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    candidate
}

pub fn open_portal_db() -> Result<Connection> {
    let path = portal_db_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let conn = Connection::open(&path)
        .with_context(|| format!("Gagal membuka database portal {:?}", path))?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    Ok(conn)
}

fn now_iso() -> String {
    Utc::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Inisialisasi skema SQLite portal + seed default role, user admin, dan source dari `.env`.
pub fn init_portal_db() -> Result<()> {
    let conn = open_portal_db()?;
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS roles (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL UNIQUE,
            description TEXT NOT NULL DEFAULT '',
            is_admin INTEGER NOT NULL DEFAULT 0,
            can_manage_users INTEGER NOT NULL DEFAULT 0,
            can_manage_roles INTEGER NOT NULL DEFAULT 0,
            can_manage_sources INTEGER NOT NULL DEFAULT 0,
            can_manage_pages INTEGER NOT NULL DEFAULT 0,
            allowed_pages_json TEXT NOT NULL DEFAULT '[]'
        );

        CREATE TABLE IF NOT EXISTS users (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            username TEXT NOT NULL UNIQUE,
            full_name TEXT NOT NULL DEFAULT '',
            password_hash TEXT NOT NULL,
            role_id INTEGER NOT NULL REFERENCES roles(id),
            is_active INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS sessions (
            token TEXT PRIMARY KEY,
            user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            expires_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS db_sources (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL UNIQUE,
            db_type TEXT NOT NULL,
            host TEXT NOT NULL DEFAULT '',
            port INTEGER NOT NULL DEFAULT 0,
            database_name TEXT NOT NULL DEFAULT '',
            username TEXT NOT NULL DEFAULT '',
            password TEXT NOT NULL DEFAULT '',
            extra_options TEXT NOT NULL DEFAULT '{}',
            is_active INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS dynamic_pages (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            folder_name TEXT NOT NULL,
            slug TEXT NOT NULL,
            title TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            source_id INTEGER REFERENCES db_sources(id) ON DELETE SET NULL,
            query_sql TEXT NOT NULL,
            params_json TEXT NOT NULL DEFAULT '[]',
            export_csv INTEGER NOT NULL DEFAULT 1,
            pivot_chart INTEGER NOT NULL DEFAULT 0,
            is_active INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            UNIQUE(folder_name, slug)
        );
        "#,
    )?;

    // Seed roles jika masih kosong
    let role_count: i64 = conn.query_row("SELECT COUNT(*) FROM roles", [], |r| r.get(0))?;
    if role_count == 0 {
        conn.execute(
            r#"INSERT INTO roles (name, description, is_admin, can_manage_users, can_manage_roles, can_manage_sources, can_manage_pages, allowed_pages_json)
               VALUES (?1, ?2, 1, 1, 1, 1, 1, '["*"]')"#,
            params!["admin", "Administrator penuh (akses semua halaman & pengaturan)"],
        )?;
        conn.execute(
            r#"INSERT INTO roles (name, description, is_admin, can_manage_users, can_manage_roles, can_manage_sources, can_manage_pages, allowed_pages_json)
               VALUES (?1, ?2, 0, 0, 0, 0, 0, ?3)"#,
            params![
                "operator",
                "Operator WMS (akses laporan operasional)",
                r#"["modules/stock-card","modules/stock-wms","mobile-modules/cek-booking-tbx","oss/stock-detail"]"#
            ],
        )?;
        info!("[*] Default roles (admin, operator) dibuat di portal DB.");
    }

    // Seed user admin default jika tabel users masih kosong
    let user_count: i64 = conn.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))?;
    if user_count == 0 {
        let admin_role_id: i64 =
            conn.query_row("SELECT id FROM roles WHERE name = 'admin'", [], |r| r.get(0))?;
        let hash = hash_password("admin123")?;
        conn.execute(
            "INSERT INTO users (username, full_name, password_hash, role_id, is_active, created_at) VALUES (?1, ?2, ?3, ?4, 1, ?5)",
            params!["admin", "System Administrator", hash, admin_role_id, now_iso()],
        )?;
        info!("[*] Default user 'admin' (password awal: 'admin123') dibuat di portal DB.");
    }

    // Seed database sources dari .env jika tabel db_sources kosong
    let src_count: i64 = conn.query_row("SELECT COUNT(*) FROM db_sources", [], |r| r.get(0))?;
    if src_count == 0 {
        seed_sources_from_env(&conn)?;
    }

    Ok(())
}

fn seed_sources_from_env(conn: &Connection) -> Result<()> {
    let ts = now_iso();
    if let Ok(server_raw) = env::var("MSSQL_SERVER") {
        if !server_raw.trim().is_empty() {
            let (host, port) = parse_host_port(&server_raw, 1433);
            let db = env::var("MSSQL_DATABASE").unwrap_or_default();
            let uid = env::var("MSSQL_UID").unwrap_or_default();
            let pwd = env::var("MSSQL_PWD").unwrap_or_default();
            let encrypt = env::var("MSSQL_ENCRYPT").unwrap_or_else(|_| "off".to_string());
            let extra = serde_json::json!({ "encrypt": encrypt }).to_string();
            conn.execute(
                "INSERT INTO db_sources (name, db_type, host, port, database_name, username, password, extra_options, is_active, created_at, updated_at) VALUES (?1, 'mssql', ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8, ?8)",
                params!["Default MSSQL (.env)", host, port as i64, db, uid, pwd, extra, ts],
            )?;
        }
    }

    if let Ok(pg_host) = env::var("PG_HOST") {
        if !pg_host.trim().is_empty() {
            let port: i64 = env::var("PG_PORT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(5432);
            conn.execute(
                "INSERT INTO db_sources (name, db_type, host, port, database_name, username, password, extra_options, is_active, created_at, updated_at) VALUES (?1, 'postgres', ?2, ?3, ?4, ?5, ?6, '{}', 1, ?7, ?7)",
                params![
                    "Default PostgreSQL (.env)",
                    pg_host,
                    port,
                    env::var("PG_DATABASE").unwrap_or_default(),
                    env::var("PG_USER").unwrap_or_default(),
                    env::var("PG_PASSWORD").unwrap_or_default(),
                    ts
                ],
            )?;
        }
    }

    if let Ok(dtw_host) = env::var("PG_DTW_HOST") {
        if !dtw_host.trim().is_empty() {
            let port: i64 = env::var("PG_DTW_PORT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(5432);
            conn.execute(
                "INSERT INTO db_sources (name, db_type, host, port, database_name, username, password, extra_options, is_active, created_at, updated_at) VALUES (?1, 'postgres', ?2, ?3, ?4, ?5, ?6, '{}', 1, ?7, ?7)",
                params![
                    "Default DTW PostgreSQL (.env)",
                    dtw_host,
                    port,
                    env::var("PG_DTW_DATABASE").unwrap_or_default(),
                    env::var("PG_DTW_USER").unwrap_or_default(),
                    env::var("PG_DTW_PASSWORD").unwrap_or_default(),
                    ts
                ],
            )?;
        }
    }

    if let Ok(sqlite_path) = env::var("SQLITE_PATH") {
        if !sqlite_path.trim().is_empty() {
            conn.execute(
                "INSERT INTO db_sources (name, db_type, host, port, database_name, username, password, extra_options, is_active, created_at, updated_at) VALUES (?1, 'sqlite', '', 0, ?2, '', '', '{}', 1, ?3, ?3)",
                params!["Default SQLite (.env)", sqlite_path, ts],
            )?;
        }
    }

    if env::var("API_BASE_URL").is_ok() || env::var("API_URL_V2").is_ok() {
        let base_url = env::var("API_URL_V2")
            .unwrap_or_else(|_| "http://192.168.168.40:8000/api/v2/combined".to_string());
        let api_key = env::var("API_KEY").unwrap_or_default();
        let extra = serde_json::json!({ "api_key": api_key }).to_string();
        conn.execute(
            "INSERT INTO db_sources (name, db_type, host, port, database_name, username, password, extra_options, is_active, created_at, updated_at) VALUES (?1, 'rest_api', ?2, 8000, '', '', '', ?3, 1, ?4, ?4)",
            params!["Default OSS REST API (.env)", base_url, extra, ts],
        )?;
    }

    Ok(())
}

pub fn parse_host_port(raw: &str, default_port: u16) -> (String, u16) {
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
    (trimmed.to_string(), default_port)
}

// ============================================================================
// AUTH & SESSIONS
// ============================================================================

pub fn authenticate_user(username: &str, password: &str) -> Result<AuthUser> {
    let conn = open_portal_db()?;
    let mut stmt = conn.prepare(
        r#"
        SELECT u.id, u.username, u.full_name, u.password_hash, u.is_active,
               r.id, r.name, r.is_admin, r.can_manage_users, r.can_manage_roles,
               r.can_manage_sources, r.can_manage_pages, r.allowed_pages_json
        FROM users u
        JOIN roles r ON u.role_id = r.id
        WHERE lower(u.username) = lower(?1)
        "#,
    )?;

    let row_res = stmt.query_row(params![username.trim()], |row| {
        let allowed_json: String = row.get(12)?;
        let allowed_pages: Vec<String> = serde_json::from_str(&allowed_json).unwrap_or_default();
        Ok((
            row.get::<_, String>(3)?,
            row.get::<_, i64>(4)? != 0,
            AuthUser {
                id: row.get(0)?,
                username: row.get(1)?,
                full_name: row.get(2)?,
                role_id: row.get(5)?,
                role_name: row.get(6)?,
                is_admin: row.get::<_, i64>(7)? != 0,
                can_manage_users: row.get::<_, i64>(8)? != 0,
                can_manage_roles: row.get::<_, i64>(9)? != 0,
                can_manage_sources: row.get::<_, i64>(10)? != 0,
                can_manage_pages: row.get::<_, i64>(11)? != 0,
                allowed_pages,
            },
        ))
    });

    let (hash, is_active, user) =
        row_res.map_err(|_| anyhow!("Username atau password salah."))?;
    if !is_active {
        return Err(anyhow!("Akun dinonaktifkan. Hubungi administrator."));
    }
    if !verify_password(password, &hash) {
        return Err(anyhow!("Username atau password salah."));
    }

    Ok(user)
}

pub fn create_session(user_id: i64) -> Result<String> {
    let conn = open_portal_db()?;
    let token = Uuid::new_v4().to_string();
    let expires_at = (Utc::now() + Duration::days(7))
        .format("%Y-%m-%d %H:%M:%S")
        .to_string();
    conn.execute(
        "INSERT INTO sessions (token, user_id, expires_at) VALUES (?1, ?2, ?3)",
        params![token, user_id, expires_at],
    )?;
    Ok(token)
}

pub fn get_user_by_session(token: &str) -> Result<Option<AuthUser>> {
    let conn = open_portal_db()?;
    let now = now_iso();
    let mut stmt = conn.prepare(
        r#"
        SELECT u.id, u.username, u.full_name, u.is_active,
               r.id, r.name, r.is_admin, r.can_manage_users, r.can_manage_roles,
               r.can_manage_sources, r.can_manage_pages, r.allowed_pages_json
        FROM sessions s
        JOIN users u ON s.user_id = u.id
        JOIN roles r ON u.role_id = r.id
        WHERE s.token = ?1 AND s.expires_at > ?2
        "#,
    )?;

    let res = stmt.query_row(params![token, now], |row| {
        let is_active = row.get::<_, i64>(3)? != 0;
        let allowed_json: String = row.get(11)?;
        let allowed_pages: Vec<String> = serde_json::from_str(&allowed_json).unwrap_or_default();
        Ok((
            is_active,
            AuthUser {
                id: row.get(0)?,
                username: row.get(1)?,
                full_name: row.get(2)?,
                role_id: row.get(4)?,
                role_name: row.get(5)?,
                is_admin: row.get::<_, i64>(6)? != 0,
                can_manage_users: row.get::<_, i64>(7)? != 0,
                can_manage_roles: row.get::<_, i64>(8)? != 0,
                can_manage_sources: row.get::<_, i64>(9)? != 0,
                can_manage_pages: row.get::<_, i64>(10)? != 0,
                allowed_pages,
            },
        ))
    });

    match res {
        Ok((true, user)) => Ok(Some(user)),
        Ok((false, _)) => Ok(None),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn delete_session(token: &str) -> Result<()> {
    let conn = open_portal_db()?;
    conn.execute("DELETE FROM sessions WHERE token = ?1", params![token])?;
    Ok(())
}

pub fn change_user_password(user_id: i64, current_pw: &str, new_pw: &str) -> Result<()> {
    if new_pw.trim().len() < 4 {
        return Err(anyhow!("Password baru minimal 4 karakter."));
    }
    let conn = open_portal_db()?;
    let existing_hash: String = conn.query_row(
        "SELECT password_hash FROM users WHERE id = ?1",
        params![user_id],
        |r| r.get(0),
    )?;
    if !verify_password(current_pw, &existing_hash) {
        return Err(anyhow!("Password saat ini tidak sesuai."));
    }
    let new_hash = hash_password(new_pw)?;
    conn.execute(
        "UPDATE users SET password_hash = ?1 WHERE id = ?2",
        params![new_hash, user_id],
    )?;
    Ok(())
}

pub fn user_can_access_page(user: &AuthUser, folder: &str, slug: &str) -> bool {
    if user.is_admin {
        return true;
    }
    let key = format!("{folder}/{slug}");
    user.allowed_pages
        .iter()
        .any(|p| p == "*" || p == &key || p == &format!("{folder}/*"))
}

// ============================================================================
// ROLES CRUD
// ============================================================================

pub fn list_roles() -> Result<Vec<RoleDto>> {
    let conn = open_portal_db()?;
    let mut stmt = conn.prepare(
        "SELECT id, name, description, is_admin, can_manage_users, can_manage_roles, can_manage_sources, can_manage_pages, allowed_pages_json FROM roles ORDER BY id",
    )?;
    let rows = stmt.query_map([], |r| {
        let allowed_json: String = r.get(8)?;
        let allowed_pages: Vec<String> = serde_json::from_str(&allowed_json).unwrap_or_default();
        Ok(RoleDto {
            id: r.get(0)?,
            name: r.get(1)?,
            description: r.get(2)?,
            is_admin: r.get::<_, i64>(3)? != 0,
            can_manage_users: r.get::<_, i64>(4)? != 0,
            can_manage_roles: r.get::<_, i64>(5)? != 0,
            can_manage_sources: r.get::<_, i64>(6)? != 0,
            can_manage_pages: r.get::<_, i64>(7)? != 0,
            allowed_pages,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn create_role(req: &UpsertRoleRequest) -> Result<RoleDto> {
    let name = req.name.trim();
    if name.is_empty() {
        return Err(anyhow!("Nama role tidak boleh kosong."));
    }
    let conn = open_portal_db()?;
    let allowed_json = serde_json::to_string(&req.allowed_pages)?;
    conn.execute(
        "INSERT INTO roles (name, description, is_admin, can_manage_users, can_manage_roles, can_manage_sources, can_manage_pages, allowed_pages_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            name,
            req.description.trim(),
            req.is_admin as i64,
            req.can_manage_users as i64,
            req.can_manage_roles as i64,
            req.can_manage_sources as i64,
            req.can_manage_pages as i64,
            allowed_json
        ],
    )?;
    let id = conn.last_insert_rowid();
    Ok(RoleDto {
        id,
        name: name.to_string(),
        description: req.description.trim().to_string(),
        is_admin: req.is_admin,
        can_manage_users: req.can_manage_users,
        can_manage_roles: req.can_manage_roles,
        can_manage_sources: req.can_manage_sources,
        can_manage_pages: req.can_manage_pages,
        allowed_pages: req.allowed_pages.clone(),
    })
}

pub fn update_role(id: i64, req: &UpsertRoleRequest) -> Result<RoleDto> {
    let name = req.name.trim();
    if name.is_empty() {
        return Err(anyhow!("Nama role tidak boleh kosong."));
    }
    let conn = open_portal_db()?;
    let allowed_json = serde_json::to_string(&req.allowed_pages)?;
    let affected = conn.execute(
        "UPDATE roles SET name=?1, description=?2, is_admin=?3, can_manage_users=?4, can_manage_roles=?5, can_manage_sources=?6, can_manage_pages=?7, allowed_pages_json=?8 WHERE id=?9",
        params![
            name,
            req.description.trim(),
            req.is_admin as i64,
            req.can_manage_users as i64,
            req.can_manage_roles as i64,
            req.can_manage_sources as i64,
            req.can_manage_pages as i64,
            allowed_json,
            id
        ],
    )?;
    if affected == 0 {
        return Err(anyhow!("Role tidak ditemukan."));
    }
    Ok(RoleDto {
        id,
        name: name.to_string(),
        description: req.description.trim().to_string(),
        is_admin: req.is_admin,
        can_manage_users: req.can_manage_users,
        can_manage_roles: req.can_manage_roles,
        can_manage_sources: req.can_manage_sources,
        can_manage_pages: req.can_manage_pages,
        allowed_pages: req.allowed_pages.clone(),
    })
}

pub fn delete_role(id: i64) -> Result<()> {
    let conn = open_portal_db()?;
    let used: i64 = conn.query_row(
        "SELECT COUNT(*) FROM users WHERE role_id = ?1",
        params![id],
        |r| r.get(0),
    )?;
    if used > 0 {
        return Err(anyhow!(
            "Role masih dipakai oleh {used} user. Pindahkan user ke role lain terlebih dahulu."
        ));
    }
    let affected = conn.execute("DELETE FROM roles WHERE id = ?1", params![id])?;
    if affected == 0 {
        return Err(anyhow!("Role tidak ditemukan."));
    }
    Ok(())
}

// ============================================================================
// USERS CRUD
// ============================================================================

pub fn list_users() -> Result<Vec<UserDto>> {
    let conn = open_portal_db()?;
    let mut stmt = conn.prepare(
        r#"
        SELECT u.id, u.username, u.full_name, u.role_id, r.name, u.is_active, u.created_at
        FROM users u
        JOIN roles r ON u.role_id = r.id
        ORDER BY u.id
        "#,
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(UserDto {
            id: r.get(0)?,
            username: r.get(1)?,
            full_name: r.get(2)?,
            role_id: r.get(3)?,
            role_name: r.get(4)?,
            is_active: r.get::<_, i64>(5)? != 0,
            created_at: r.get(6)?,
        })
    })?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn create_user(req: &UpsertUserRequest) -> Result<UserDto> {
    let username = req.username.trim();
    if username.is_empty() {
        return Err(anyhow!("Username tidak boleh kosong."));
    }
    if req.password.trim().len() < 4 {
        return Err(anyhow!("Password minimal 4 karakter."));
    }
    let conn = open_portal_db()?;
    let hash = hash_password(&req.password)?;
    let ts = now_iso();
    conn.execute(
        "INSERT INTO users (username, full_name, password_hash, role_id, is_active, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            username,
            req.full_name.trim(),
            hash,
            req.role_id,
            req.is_active as i64,
            ts
        ],
    )?;
    let id = conn.last_insert_rowid();
    let role_name: String = conn.query_row(
        "SELECT name FROM roles WHERE id = ?1",
        params![req.role_id],
        |r| r.get(0),
    )?;
    Ok(UserDto {
        id,
        username: username.to_string(),
        full_name: req.full_name.trim().to_string(),
        role_id: req.role_id,
        role_name,
        is_active: req.is_active,
        created_at: ts,
    })
}

pub fn update_user(id: i64, req: &UpsertUserRequest) -> Result<UserDto> {
    let username = req.username.trim();
    if username.is_empty() {
        return Err(anyhow!("Username tidak boleh kosong."));
    }
    let conn = open_portal_db()?;
    if req.password.trim().is_empty() {
        let affected = conn.execute(
            "UPDATE users SET username=?1, full_name=?2, role_id=?3, is_active=?4 WHERE id=?5",
            params![
                username,
                req.full_name.trim(),
                req.role_id,
                req.is_active as i64,
                id
            ],
        )?;
        if affected == 0 {
            return Err(anyhow!("User tidak ditemukan."));
        }
    } else {
        if req.password.trim().len() < 4 {
            return Err(anyhow!("Password minimal 4 karakter."));
        }
        let hash = hash_password(&req.password)?;
        let affected = conn.execute(
            "UPDATE users SET username=?1, full_name=?2, password_hash=?3, role_id=?4, is_active=?5 WHERE id=?6",
            params![
                username,
                req.full_name.trim(),
                hash,
                req.role_id,
                req.is_active as i64,
                id
            ],
        )?;
        if affected == 0 {
            return Err(anyhow!("User tidak ditemukan."));
        }
    }

    let (role_name, created_at): (String, String) = conn.query_row(
        "SELECT r.name, u.created_at FROM users u JOIN roles r ON u.role_id = r.id WHERE u.id = ?1",
        params![id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;

    Ok(UserDto {
        id,
        username: username.to_string(),
        full_name: req.full_name.trim().to_string(),
        role_id: req.role_id,
        role_name,
        is_active: req.is_active,
        created_at,
    })
}

pub fn delete_user(id: i64, current_user_id: i64) -> Result<()> {
    if id == current_user_id {
        return Err(anyhow!("Tidak dapat menghapus akun Anda sendiri yang sedang login."));
    }
    let conn = open_portal_db()?;
    let affected = conn.execute("DELETE FROM users WHERE id = ?1", params![id])?;
    if affected == 0 {
        return Err(anyhow!("User tidak ditemukan."));
    }
    Ok(())
}

// ============================================================================
// DATABASE SOURCES CRUD
// ============================================================================

fn map_db_source_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<DbSourceRecord> {
    let db_type_str: String = r.get(2)?;
    Ok(DbSourceRecord {
        id: r.get(0)?,
        name: r.get(1)?,
        db_type: DbSourceType::from_str_lossy(&db_type_str),
        host: r.get(3)?,
        port: r.get(4)?,
        database_name: r.get(5)?,
        username: r.get(6)?,
        password: r.get(7)?,
        extra_options: r.get(8)?,
        is_active: r.get::<_, i64>(9)? != 0,
        updated_at: r.get(10)?,
    })
}

pub fn list_db_sources() -> Result<Vec<DbSourceRecord>> {
    let conn = open_portal_db()?;
    let mut stmt = conn.prepare(
        "SELECT id, name, db_type, host, port, database_name, username, password, extra_options, is_active, updated_at FROM db_sources ORDER BY id",
    )?;
    let rows = stmt.query_map([], map_db_source_row)?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn get_db_source(id: i64) -> Result<DbSourceRecord> {
    let conn = open_portal_db()?;
    conn.query_row(
        "SELECT id, name, db_type, host, port, database_name, username, password, extra_options, is_active, updated_at FROM db_sources WHERE id = ?1",
        params![id],
        map_db_source_row,
    )
    .map_err(|_| anyhow!("Database source id={id} tidak ditemukan."))
}

pub fn create_db_source(req: &UpsertDbSourceRequest) -> Result<DbSourceRecord> {
    let name = req.name.trim();
    if name.is_empty() {
        return Err(anyhow!("Nama database source tidak boleh kosong."));
    }
    let conn = open_portal_db()?;
    let ts = now_iso();
    let extra = if req.extra_options.trim().is_empty() {
        "{}".to_string()
    } else {
        req.extra_options.trim().to_string()
    };
    conn.execute(
        "INSERT INTO db_sources (name, db_type, host, port, database_name, username, password, extra_options, is_active, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
        params![
            name,
            req.db_type.as_str(),
            req.host.trim(),
            req.port,
            req.database_name.trim(),
            req.username.trim(),
            req.password,
            extra,
            req.is_active as i64,
            ts
        ],
    )?;
    get_db_source(conn.last_insert_rowid())
}

pub fn update_db_source(id: i64, req: &UpsertDbSourceRequest) -> Result<DbSourceRecord> {
    let name = req.name.trim();
    if name.is_empty() {
        return Err(anyhow!("Nama database source tidak boleh kosong."));
    }
    let conn = open_portal_db()?;
    let existing = get_db_source(id)?;
    let pwd = if req.password.is_empty() {
        existing.password
    } else {
        req.password.clone()
    };
    let extra = if req.extra_options.trim().is_empty() {
        "{}".to_string()
    } else {
        req.extra_options.trim().to_string()
    };
    conn.execute(
        "UPDATE db_sources SET name=?1, db_type=?2, host=?3, port=?4, database_name=?5, username=?6, password=?7, extra_options=?8, is_active=?9, updated_at=?10 WHERE id=?11",
        params![
            name,
            req.db_type.as_str(),
            req.host.trim(),
            req.port,
            req.database_name.trim(),
            req.username.trim(),
            pwd,
            extra,
            req.is_active as i64,
            now_iso(),
            id
        ],
    )?;
    get_db_source(id)
}

pub fn delete_db_source(id: i64) -> Result<()> {
    let conn = open_portal_db()?;
    let affected = conn.execute("DELETE FROM db_sources WHERE id = ?1", params![id])?;
    if affected == 0 {
        return Err(anyhow!("Database source tidak ditemukan."));
    }
    Ok(())
}

// ============================================================================
// STORED DYNAMIC PAGES CRUD
// ============================================================================

fn map_stored_page_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<StoredPageRecord> {
    let params_json: String = r.get(7)?;
    let params: Vec<PageParamConfigDto> = serde_json::from_str(&params_json).unwrap_or_default();
    Ok(StoredPageRecord {
        id: r.get(0)?,
        folder_name: r.get(1)?,
        slug: r.get(2)?,
        title: r.get(3)?,
        description: r.get(4)?,
        source_id: r.get(5)?,
        source_name: r.get::<_, Option<String>>(6)?.unwrap_or_default(),
        query_sql: r.get(8)?,
        params,
        export_csv: r.get::<_, i64>(9)? != 0,
        pivot_chart: r.get::<_, i64>(10)? != 0,
        is_active: r.get::<_, i64>(11)? != 0,
        updated_at: r.get(12)?,
    })
}

pub fn list_stored_pages() -> Result<Vec<StoredPageRecord>> {
    let conn = open_portal_db()?;
    let mut stmt = conn.prepare(
        r#"
        SELECT p.id, p.folder_name, p.slug, p.title, p.description, p.source_id,
               s.name, p.params_json, p.query_sql, p.export_csv, p.pivot_chart, p.is_active, p.updated_at
        FROM dynamic_pages p
        LEFT JOIN db_sources s ON p.source_id = s.id
        ORDER BY p.folder_name, p.title
        "#,
    )?;
    let rows = stmt.query_map([], map_stored_page_row)?;
    Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
}

pub fn get_stored_page(id: i64) -> Result<StoredPageRecord> {
    let conn = open_portal_db()?;
    conn.query_row(
        r#"
        SELECT p.id, p.folder_name, p.slug, p.title, p.description, p.source_id,
               s.name, p.params_json, p.query_sql, p.export_csv, p.pivot_chart, p.is_active, p.updated_at
        FROM dynamic_pages p
        LEFT JOIN db_sources s ON p.source_id = s.id
        WHERE p.id = ?1
        "#,
        params![id],
        map_stored_page_row,
    )
    .map_err(|_| anyhow!("Halaman id={id} tidak ditemukan."))
}

pub fn get_stored_page_by_route(folder: &str, slug: &str) -> Result<Option<StoredPageRecord>> {
    let conn = open_portal_db()?;
    let res = conn.query_row(
        r#"
        SELECT p.id, p.folder_name, p.slug, p.title, p.description, p.source_id,
               s.name, p.params_json, p.query_sql, p.export_csv, p.pivot_chart, p.is_active, p.updated_at
        FROM dynamic_pages p
        LEFT JOIN db_sources s ON p.source_id = s.id
        WHERE p.folder_name = ?1 AND p.slug = ?2 AND p.is_active = 1
        "#,
        params![folder, slug],
        map_stored_page_row,
    );
    match res {
        Ok(p) => Ok(Some(p)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn create_stored_page(req: &UpsertStoredPageRequest, slug: &str) -> Result<StoredPageRecord> {
    if req.folder_name.trim().is_empty() || req.title.trim().is_empty() || req.query_sql.trim().is_empty() {
        return Err(anyhow!("Folder, Title, dan Query SQL wajib diisi."));
    }
    let conn = open_portal_db()?;
    let params_json = serde_json::to_string(&req.params)?;
    let ts = now_iso();
    conn.execute(
        r#"INSERT INTO dynamic_pages (folder_name, slug, title, description, source_id, query_sql, params_json, export_csv, pivot_chart, is_active, created_at, updated_at)
           VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)"#,
        params![
            req.folder_name.trim().to_lowercase(),
            slug,
            req.title.trim(),
            req.description.trim(),
            req.source_id,
            req.query_sql,
            params_json,
            req.export_csv as i64,
            req.pivot_chart as i64,
            req.is_active as i64,
            ts
        ],
    )?;
    get_stored_page(conn.last_insert_rowid())
}

pub fn update_stored_page(
    id: i64,
    req: &UpsertStoredPageRequest,
    slug: &str,
) -> Result<StoredPageRecord> {
    if req.folder_name.trim().is_empty() || req.title.trim().is_empty() || req.query_sql.trim().is_empty() {
        return Err(anyhow!("Folder, Title, dan Query SQL wajib diisi."));
    }
    let conn = open_portal_db()?;
    let params_json = serde_json::to_string(&req.params)?;
    let affected = conn.execute(
        r#"UPDATE dynamic_pages
           SET folder_name=?1, slug=?2, title=?3, description=?4, source_id=?5, query_sql=?6, params_json=?7, export_csv=?8, pivot_chart=?9, is_active=?10, updated_at=?11
           WHERE id=?12"#,
        params![
            req.folder_name.trim().to_lowercase(),
            slug,
            req.title.trim(),
            req.description.trim(),
            req.source_id,
            req.query_sql,
            params_json,
            req.export_csv as i64,
            req.pivot_chart as i64,
            req.is_active as i64,
            now_iso(),
            id
        ],
    )?;
    if affected == 0 {
        return Err(anyhow!("Halaman tidak ditemukan."));
    }
    get_stored_page(id)
}

pub fn delete_stored_page(id: i64) -> Result<()> {
    let conn = open_portal_db()?;
    let affected = conn.execute("DELETE FROM dynamic_pages WHERE id = ?1", params![id])?;
    if affected == 0 {
        return Err(anyhow!("Halaman tidak ditemukan."));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use wms_shared::{PageParamConfigDto, ParamType};

    #[test]
    fn portal_db_crud_and_auth_roundtrip() {
        let tmp_db = std::env::temp_dir().join(format!("wms_portal_test_{}.db", Uuid::new_v4()));
        env::set_var("PORTAL_DB_PATH", &tmp_db);

        init_portal_db().expect("init_portal_db harus berhasil");

        // Default admin login works
        let admin = authenticate_user("admin", "admin123").expect("admin login harus berhasil");
        assert!(admin.is_admin);

        // Session roundtrip
        let token = create_session(admin.id).unwrap();
        let fetched = get_user_by_session(&token).unwrap().unwrap();
        assert_eq!(fetched.username, "admin");
        delete_session(&token).unwrap();
        assert!(get_user_by_session(&token).unwrap().is_none());

        // Role & user CRUD
        let role = create_role(&UpsertRoleRequest {
            name: "finance".to_string(),
            description: "Finance team".to_string(),
            is_admin: false,
            can_manage_users: false,
            can_manage_roles: false,
            can_manage_sources: false,
            can_manage_pages: true,
            allowed_pages: vec!["modules/cek-do".to_string()],
        })
        .unwrap();
        assert!(user_can_access_page(
            &AuthUser {
                id: 99,
                username: "fin".to_string(),
                full_name: "Fin".to_string(),
                role_id: role.id,
                role_name: role.name.clone(),
                is_admin: role.is_admin,
                can_manage_users: role.can_manage_users,
                can_manage_roles: role.can_manage_roles,
                can_manage_sources: role.can_manage_sources,
                can_manage_pages: role.can_manage_pages,
                allowed_pages: role.allowed_pages.clone(),
            },
            "modules",
            "cek-do"
        ));

        let usr = create_user(&UpsertUserRequest {
            username: "budi".to_string(),
            full_name: "Budi".to_string(),
            password: "secret123".to_string(),
            role_id: role.id,
            is_active: true,
        })
        .unwrap();
        let budi = authenticate_user("budi", "secret123").unwrap();
        assert_eq!(budi.id, usr.id);

        // DB source & stored page CRUD
        let src = create_db_source(&UpsertDbSourceRequest {
            name: "Test SQLite".to_string(),
            db_type: DbSourceType::Sqlite,
            host: String::new(),
            port: 0,
            database_name: tmp_db.to_string_lossy().to_string(),
            username: String::new(),
            password: String::new(),
            extra_options: "{}".to_string(),
            is_active: true,
        })
        .unwrap();

        let page = create_stored_page(
            &UpsertStoredPageRequest {
                folder_name: "modules".to_string(),
                slug: "cek-do".to_string(),
                title: "Cek DO".to_string(),
                description: "Desc".to_string(),
                source_id: Some(src.id),
                query_sql: "SELECT 1 AS ok WHERE 1 = :flag".to_string(),
                params: vec![PageParamConfigDto {
                    name: "flag".to_string(),
                    label: "Flag".to_string(),
                    param_type: ParamType::Number,
                    default_value: "1".to_string(),
                    placeholder: String::new(),
                    required: true,
                    optional_sql: String::new(),
                    in_list: false,
                    options: vec![],
                }],
                export_csv: true,
                pivot_chart: false,
                is_active: true,
            },
            "cek-do",
        )
        .unwrap();
        assert_eq!(page.slug, "cek-do");
        assert!(get_stored_page_by_route("modules", "cek-do").unwrap().is_some());

        let _ = std::fs::remove_file(&tmp_db);
    }
}
