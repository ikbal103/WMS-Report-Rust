# Cara Menambah Halaman Baru Tanpa Compile Ulang Rust

Anda cukup membuat file `.toml` baru di dalam folder `rust-app/pages/`:

| Lokasi Folder | URL & Tampilan |
| --- | --- |
| `pages/modules/Nama Halaman.toml` | Muncul di menu utama Desktop (`/`) |
| `pages/mobile-modules/Nama Halaman.toml` | Muncul di menu utama Mobile (`/`) |
| `pages/<folder-lain>/Nama Halaman.toml` | Otomatis membuat grup rute baru `/<folder-lain>` |

*(File berawalan `_` atau bukan `.toml` diabaikan, sehingga `_template.toml.example` aman sebagai template.)*

## Format Minimal `.toml`

```toml
title = "📦 Cek DO Harian"
db = "mssql"          # Pilihan: "mssql", "pg", "dtw", "sqlite"
export_csv = true     # Tampilkan tombol Export CSV
pivot_chart = false   # Jika true, tampilkan tab Pivot Table & Chart

[[params]]
name = "wh_code"
label = "WHS Code"
type = "text"
default = "40"

[[params]]
name = "sku"
label = "SKU (Opsional)"
type = "text"
default = ""
optional_sql = "and prod_code = :sku"

query = """
select top 100 *
from inv_prod_whs with(nolock)
where whs_code = :wh_code
{{sku}}
"""
```

## Tipe Parameter yang Didukung
- `type = "text"` — input teks standar
- `type = "number"` — input angka (`i64` / `f64`)
- `type = "date"` — date picker (`YYYY-MM-DD`)
- `type = "select"` — dropdown (`options = ["A", "B"]` atau `options = [{ value = "40", label = "40 - DC MMART" }]`)
- `type = "checkbox"` — centang (`true` / `false`)

## Parameter Opsional & Multi-Value (`IN (...)`)
- Gunakan `:nama_param` di dalam `query` untuk binding parameter aman (anti SQL injection). Nama yang sama boleh dipakai berulang kali di dalam `query`.
- Gunakan `{{nama_param}}` di dalam `query` + `optional_sql = "..."` jika klausa SQL hanya ingin disisipkan ketika input tidak kosong.
- Tambahkan `in_list = true` pada parameter yang menerima daftar dipisah koma (misal `75259191, 75259192`) dengan `optional_sql = "and prod_code in (:sku)"`.

Setelah menyimpan file `.toml`, cukup **refresh browser** — halaman langsung muncul di sidebar dan siap digunakan!
