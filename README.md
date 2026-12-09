# WMS Monitoring System (Rust: Axum + Leptos)

Konversi penuh aplikasi Python Streamlit (`app.py`, `database.py`, `reports_pdf.py`, `modules/`, `mobile-modules/`, `oss/`) ke bahasa **Rust** menggunakan workspace Cargo:

- `shared/` (`wms-shared`): Struct DTO bersama, helper formatting judul halaman, dan konversi JSON ke tabel.
- `backend/` (`wms-backend`): Server web **Axum** + driver database + generator PDF pure Rust (`printpdf`).
- `frontend/` (`wms-frontend`): WebAssembly SPA menggunakan **Leptos 0.7** (navigasi dinamis, tabel data, ekspor CSV, pivot table engine pure Rust, dan grafik SVG Bar/Line/Area).

## Pemetaan File Python -> Rust

| Python | Rust |
| --- | --- |
| `app.py` | `backend/src/routes.rs` (`/api/bootstrap`, `/api/log-page`) & `frontend/src/app.rs` |
| `database.py` | `backend/src/database.rs` (`tiberius` MSSQL, `tokio-postgres`, `rusqlite`, `oracle` opsional) |
| `reports_pdf.py` | `backend/src/reports_pdf.rs` (`create_pdf_rtd`, `export_to_pdf` + endpoint `/api/pdf/rtd` & `/api/pdf/tod`) |
| `mobile-modules/Cek Booking No By TBX.py` | `POST /api/tbx` & `frontend/src/pages/cek_booking_tbx.rs` |
| `modules/Stock Card.py` | `POST /api/stock-card` & `frontend/src/pages/stock_card.rs` |
| `modules/Stock WMS.py` | `POST /api/stock-wms` & `frontend/src/pages/stock_wms.rs` |
| `oss/Stock Detail.py` | `GET /api/master-whs`, `POST /api/stock-detail`, & `frontend/src/pages/stock_detail.rs` |

## Prasyarat Build & Jalankan

1. Pasang Rust toolchain (`rustup`, `rustc`, `cargo`) dari <https://rustup.rs/>.
2. Tambahkan target WebAssembly dan `trunk`:
   ```powershell
   rustup target add wasm32-unknown-unknown
   cargo install trunk
   ```
3. Build frontend WASM ke `frontend/dist`:
   ```powershell
   cd "c:\app phyton\mmart\rust-app\frontend"
   trunk build --release
   ```
4. Jalankan backend Axum (otomatis membaca `../.env` dan menyajikan `../frontend/dist` di port `8000`):
   ```powershell
   cd "c:\app phyton\mmart\rust-app\backend"
   cargo run --release
   ```
   *(Opsional: tambahkan `--features oracle` bila Oracle Instant Client terpasang dan driver Oracle dibutuhkan.)*
5. Mode development (hot reload frontend):
   - Terminal 1: `cd backend && cargo run`
   - Terminal 2: `cd frontend && trunk serve`

## Menambah Halaman Baru Tanpa Compile Ulang

Cukup buat file `.toml` baru di dalam `rust-app/pages/modules/` (desktop), `rust-app/pages/mobile-modules/` (mobile), atau folder baru `rust-app/pages/<nama-folder>/` lalu refresh browser. Lihat panduan lengkap di [pages/CARA_TAMBAH_HALAMAN.md](pages/CARA_TAMBAH_HALAMAN.md) dan contoh [pages/modules/_template.toml.example](pages/modules/_template.toml.example).
