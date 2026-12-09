mod admin_routes;
mod database;
mod dynamic_pages;
mod portal_db;
mod reports_pdf;
mod routes;

use axum::{
    routing::{get, post},
    Router,
};
use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;
use tower_http::{
    cors::CorsLayer,
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};
use tracing::info;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "wms_backend=info,tower_http=info".into()),
        )
        .init();

    database::init_env();
    database::init_oracle_thick_mode();
    if let Err(e) = portal_db::init_portal_db() {
        panic!("Gagal inisialisasi portal SQLite DB: {e}");
    }

    let state = routes::AppState::new();

    let api_router = Router::new()
        .route("/bootstrap", get(routes::bootstrap))
        .route("/log-page", post(routes::log_page))
        // Auth
        .route("/auth/login", post(admin_routes::login))
        .route("/auth/logout", post(admin_routes::logout))
        .route("/auth/me", get(admin_routes::auth_me))
        .route("/auth/change-password", post(admin_routes::change_password))
        // Admin: Roles & Permissions
        .route(
            "/admin/roles",
            get(admin_routes::admin_list_roles).post(admin_routes::admin_create_role),
        )
        .route(
            "/admin/roles/:id",
            axum::routing::put(admin_routes::admin_update_role)
                .delete(admin_routes::admin_delete_role),
        )
        .route(
            "/admin/permission-pages",
            get(admin_routes::admin_list_permission_pages),
        )
        // Admin: Users
        .route(
            "/admin/users",
            get(admin_routes::admin_list_users).post(admin_routes::admin_create_user),
        )
        .route(
            "/admin/users/:id",
            axum::routing::put(admin_routes::admin_update_user)
                .delete(admin_routes::admin_delete_user),
        )
        // Admin: Database Sources
        .route(
            "/admin/sources",
            get(admin_routes::admin_list_sources).post(admin_routes::admin_create_source),
        )
        .route(
            "/admin/sources/test",
            post(admin_routes::admin_test_source_inline),
        )
        .route(
            "/admin/sources/:id",
            axum::routing::put(admin_routes::admin_update_source)
                .delete(admin_routes::admin_delete_source),
        )
        .route(
            "/admin/sources/:id/test",
            post(admin_routes::admin_test_source_by_id),
        )
        // Admin: Dynamic Pages (Page Builder)
        .route(
            "/admin/pages",
            get(admin_routes::admin_list_pages).post(admin_routes::admin_create_page),
        )
        .route(
            "/admin/pages/preview",
            post(admin_routes::admin_preview_page),
        )
        .route(
            "/admin/pages/:id",
            axum::routing::put(admin_routes::admin_update_page)
                .delete(admin_routes::admin_delete_page),
        )
        // Operational Pages & PDF
        .route("/tbx", post(routes::search_tbx))
        .route("/stock-card", post(routes::search_stock_card))
        .route("/stock-wms", post(routes::search_stock_wms))
        .route("/master-whs", get(routes::fetch_master_whs))
        .route("/stock-detail", post(routes::fetch_stock_detail))
        .route(
            "/dynamic-page/:folder/:slug",
            get(routes::get_dynamic_page_schema).post(routes::execute_dynamic_page_handler),
        )
        .route("/pdf/rtd", post(routes::generate_pdf_rtd))
        .route("/pdf/tod", post(routes::generate_pdf_tod))
        .with_state(state);

    let dist_dir = env::var("FRONTEND_DIST")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            [
                PathBuf::from("frontend/dist"),
                PathBuf::from("../frontend/dist"),
                PathBuf::from("../../frontend/dist"),
                PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../frontend/dist")),
            ]
            .into_iter()
            .find(|p| p.join("index.html").exists())
            .unwrap_or_else(|| PathBuf::from("../frontend/dist"))
        });
    let index_file = dist_dir.join("index.html");

    let mut app = Router::new()
        .nest("/api", api_router)
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http());

    if index_file.exists() {
        info!("Menyajikan frontend WASM dari {:?}", dist_dir);
        let spa = ServeDir::new(&dist_dir).not_found_service(ServeFile::new(&index_file));
        app = app.fallback_service(spa);
    } else {
        info!(
            "Folder frontend {:?} belum dibuild; menjalankan mode API-only (jalankan `trunk serve` di frontend/ untuk dev).",
            dist_dir
        );
    }

    let port: u16 = env::var("BACKEND_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8000);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));

    info!("WMS Monitoring System (Rust Backend) berjalan di http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("Gagal bind port server");

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
    .expect("Server berhenti dengan error");
}
