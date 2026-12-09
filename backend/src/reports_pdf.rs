use anyhow::Result;
use chrono::Local;
use printpdf::path::{PaintMode, WindingOrder};
use printpdf::*;
use std::collections::BTreeMap;
use std::io::BufWriter;
use wms_shared::{TodHeaderInfo, TodItem};

const A4_WIDTH_MM: f32 = 210.0;
const A4_HEIGHT_MM: f32 = 297.0;
const MARGIN_LR_MM: f32 = 10.0;

/// Estimasi lebar teks Helvetica dalam milimeter untuk auto-fit kolom (setara `get_string_width`).
fn estimate_text_width_mm(text: &str, font_size_pt: f32) -> f32 {
    let pt_to_mm = 0.352_778;
    let avg_char_factor = 0.54;
    text.chars().count() as f32 * font_size_pt * avg_char_factor * pt_to_mm
}

/// Menggambar sel persegi panjang dengan border opsional, fill abu-abu opsional, dan teks rata kiri/tengah/kanan.
#[derive(Clone, Copy)]
enum Align {
    Left,
    Center,
    Right,
}

#[allow(clippy::too_many_arguments)]
fn draw_cell(
    layer: &PdfLayerReference,
    x_mm: f32,
    y_top_mm: f32,
    w_mm: f32,
    h_mm: f32,
    text: &str,
    font: &IndirectFontRef,
    font_size_pt: f32,
    border: bool,
    fill_gray: Option<f32>,
    align: Align,
) {
    let y_bottom_mm = y_top_mm - h_mm;

    if fill_gray.is_some() || border {
        let points = vec![
            (Point::new(Mm(x_mm), Mm(y_bottom_mm)), false),
            (Point::new(Mm(x_mm + w_mm), Mm(y_bottom_mm)), false),
            (Point::new(Mm(x_mm + w_mm), Mm(y_top_mm)), false),
            (Point::new(Mm(x_mm), Mm(y_top_mm)), false),
        ];

        let mode = match (fill_gray.is_some(), border) {
            (true, true) => PaintMode::FillStroke,
            (true, false) => PaintMode::Fill,
            (false, true) => PaintMode::Stroke,
            (false, false) => PaintMode::Stroke,
        };

        if let Some(gray) = fill_gray {
            layer.set_fill_color(Color::Rgb(Rgb::new(gray, gray, gray, None)));
        }
        layer.set_outline_color(Color::Rgb(Rgb::new(0.0, 0.0, 0.0, None)));
        layer.set_outline_thickness(0.4);

        let poly = Polygon {
            rings: vec![points],
            mode,
            winding_order: WindingOrder::NonZero,
        };
        layer.add_polygon(poly);
        // Reset warna fill ke hitam untuk teks berikutnya
        layer.set_fill_color(Color::Rgb(Rgb::new(0.0, 0.0, 0.0, None)));
    }

    if !text.is_empty() {
        let text_w = estimate_text_width_mm(text, font_size_pt);
        let text_x = match align {
            Align::Left => x_mm + 1.5,
            Align::Center => x_mm + ((w_mm - text_w) / 2.0).max(1.0),
            Align::Right => (x_mm + w_mm - text_w - 1.5).max(x_mm + 1.0),
        };
        let text_y = y_bottom_mm + (h_mm - font_size_pt * 0.352_778) / 2.0 + 0.5;
        layer.use_text(text, font_size_pt, Mm(text_x), Mm(text_y), font);
    }
}

/// Konversi koordinat top-down (mm dari atas kertas A4) ke bottom-up `printpdf`.
fn y_from_top(top_mm: f32) -> f32 {
    A4_HEIGHT_MM - top_mm
}

/// Setara dengan `create_pdf_rtd(df)` di `reports_pdf.py`.
pub fn create_pdf_rtd(columns: &[String], rows: &[Vec<String>]) -> Result<Vec<u8>> {
    let margin_padding = 6.0;
    let printable_width = A4_WIDTH_MM - 2.0 * MARGIN_LR_MM;

    // Langkah 1: Hitung lebar kolom auto-fit
    let mut col_widths: Vec<f32> = columns
        .iter()
        .enumerate()
        .map(|(col_idx, col)| {
            let clean_col_name = col.replace('_', " ").to_uppercase();
            let mut max_text = col.as_str();
            for row in rows {
                if let Some(cell) = row.get(col_idx) {
                    if cell.chars().count() > max_text.chars().count() {
                        max_text = cell.as_str();
                    }
                }
            }
            let w_val = estimate_text_width_mm(max_text, 10.0) + margin_padding;
            let w_hdr = estimate_text_width_mm(&clean_col_name, 10.0) + margin_padding;
            w_val.max(w_hdr)
        })
        .collect();

    let total_width_calc: f32 = col_widths.iter().sum();
    if total_width_calc > printable_width && total_width_calc > 0.0 {
        let ratio = printable_width / total_width_calc;
        for w in &mut col_widths {
            *w *= ratio;
        }
    }

    // Langkah 2: Hitung paginasi (2-pass agar `Page X of Y` akurat)
    let table_start_top_mm = 40.0;
    let row_height_mm = 10.0;
    let max_bottom_top_mm = A4_HEIGHT_MM - 45.0; // margin bawah 45mm untuk area TTD
    let total_entries = rows.len() + 1; // +1 untuk baris TOTAL

    let mut page_slices: Vec<(usize, usize, bool)> = Vec::new();
    let mut cur_y_top = table_start_top_mm;
    let mut start_idx = 0usize;

    for idx in 0..total_entries {
        if cur_y_top + row_height_mm > max_bottom_top_mm && idx > start_idx {
            page_slices.push((start_idx, idx, false));
            start_idx = idx;
            cur_y_top = table_start_top_mm;
        }
        cur_y_top += row_height_mm;
    }
    page_slices.push((start_idx, total_entries, true));
    let total_pages = page_slices.len().max(1);

    let dt_string = Local::now().format("%d/%m/%Y %H:%M:%S").to_string();
    let (doc, first_page, first_layer) = PdfDocument::new(
        "RELEASE DOCUMENT",
        Mm(A4_WIDTH_MM),
        Mm(A4_HEIGHT_MM),
        "Layer 1",
    );

    let font_regular = doc.add_builtin_font(BuiltinFont::Helvetica)?;
    let font_bold = doc.add_builtin_font(BuiltinFont::HelveticaBold)?;
    let font_italic = doc.add_builtin_font(BuiltinFont::HelveticaOblique)?;

    for (page_idx, (s_idx, e_idx, _)) in page_slices.iter().enumerate() {
        let layer = if page_idx == 0 {
            doc.get_page(first_page).get_layer(first_layer)
        } else {
            let (p, l) = doc.add_page(Mm(A4_WIDTH_MM), Mm(A4_HEIGHT_MM), "Layer 1");
            doc.get_page(p).get_layer(l)
        };

        // Header 1: Tanggal & Jam Cetak
        layer.use_text(
            format!("Printed on: {dt_string}"),
            8.0,
            Mm(MARGIN_LR_MM),
            Mm(y_from_top(10.0)),
            &font_italic,
        );

        // Header 2: Judul Dokumen
        draw_cell(
            &layer,
            MARGIN_LR_MM,
            y_from_top(15.0),
            printable_width,
            10.0,
            "RELEASE DOCUMENT",
            &font_bold,
            16.0,
            false,
            None,
            Align::Center,
        );

        // Header 3: Header Tabel (muncul di tiap halaman)
        let mut x = MARGIN_LR_MM;
        let header_top = y_from_top(30.0);
        for (col_idx, col) in columns.iter().enumerate() {
            let clean_header = col.replace('_', " ").to_uppercase();
            let w = col_widths[col_idx];
            draw_cell(
                &layer,
                x,
                header_top,
                w,
                10.0,
                &clean_header,
                &font_bold,
                10.0,
                true,
                Some(220.0 / 255.0),
                Align::Center,
            );
            x += w;
        }

        // Isi Data + Baris Total
        let mut y_top = table_start_top_mm;
        for row_idx in *s_idx..*e_idx {
            if row_idx < rows.len() {
                let row = &rows[row_idx];
                let mut rx = MARGIN_LR_MM;
                for (c_idx, w) in col_widths.iter().enumerate() {
                    let val = row.get(c_idx).map(String::as_str).unwrap_or("");
                    draw_cell(
                        &layer,
                        rx,
                        y_from_top(y_top),
                        *w,
                        row_height_mm,
                        val,
                        &font_regular,
                        9.0,
                        true,
                        None,
                        Align::Left,
                    );
                    rx += *w;
                }
            } else if columns.len() >= 2 {
                // Baris TOTAL (2 kolom terakhir kosong)
                let label_w: f32 = col_widths[..col_widths.len() - 2].iter().sum();
                draw_cell(
                    &layer,
                    MARGIN_LR_MM,
                    y_from_top(y_top),
                    label_w,
                    row_height_mm,
                    "TOTAL",
                    &font_bold,
                    10.0,
                    true,
                    None,
                    Align::Right,
                );
                let mut rx = MARGIN_LR_MM + label_w;
                for w in &col_widths[col_widths.len() - 2..] {
                    draw_cell(
                        &layer,
                        rx,
                        y_from_top(y_top),
                        *w,
                        row_height_mm,
                        "",
                        &font_bold,
                        10.0,
                        true,
                        None,
                        Align::Center,
                    );
                    rx += *w;
                }
            }
            y_top += row_height_mm;
        }

        // Footer: Area TTD (4 cm dari bawah)
        let w_ttd = printable_width / 4.0;
        let ttd_top_mm = A4_HEIGHT_MM - 40.0;
        let headers_ttd = ["LOADER", "DISPATCHER", "TRANSPORTER", "STORE"];
        for (i, h) in headers_ttd.iter().enumerate() {
            let tx = MARGIN_LR_MM + i as f32 * w_ttd;
            draw_cell(
                &layer,
                tx,
                y_from_top(ttd_top_mm),
                w_ttd,
                7.0,
                h,
                &font_bold,
                8.0,
                true,
                None,
                Align::Center,
            );
            draw_cell(
                &layer,
                tx,
                y_from_top(ttd_top_mm + 7.0),
                w_ttd,
                20.0,
                "",
                &font_regular,
                8.0,
                true,
                None,
                Align::Center,
            );
        }

        // Nomor Halaman
        draw_cell(
            &layer,
            MARGIN_LR_MM,
            y_from_top(A4_HEIGHT_MM - 11.0),
            printable_width,
            8.0,
            &format!("Page {} of {total_pages}", page_idx + 1),
            &font_italic,
            8.0,
            false,
            None,
            Align::Center,
        );
    }

    let mut buffer = BufWriter::new(Vec::new());
    doc.save(&mut buffer)?;
    Ok(buffer.into_inner()?)
}

/// Setara dengan `export_to_pdf(header_info, df_items)` di `reports_pdf.py`.
pub fn export_to_pdf(header_info: &TodHeaderInfo, items: &[TodItem]) -> Result<Vec<u8>> {
    let mut grouped: BTreeMap<String, Vec<&TodItem>> = BTreeMap::new();
    for item in items {
        grouped.entry(item.pack_id.clone()).or_default().push(item);
    }

    let print_date = Local::now().format("%d/%m/%Y %H:%M:%S").to_string();
    let printable_width = A4_WIDTH_MM - 2.0 * MARGIN_LR_MM;
    let total_pages = grouped.len().max(1);

    let (doc, first_page, first_layer) = PdfDocument::new(
        "TRANSFER OUT DOCUMENT",
        Mm(A4_WIDTH_MM),
        Mm(A4_HEIGHT_MM),
        "Layer 1",
    );

    let font_regular = doc.add_builtin_font(BuiltinFont::Helvetica)?;
    let font_bold = doc.add_builtin_font(BuiltinFont::HelveticaBold)?;
    let font_italic = doc.add_builtin_font(BuiltinFont::HelveticaOblique)?;

    for (page_idx, (tbx_no, group_items)) in grouped.iter().enumerate() {
        let layer = if page_idx == 0 {
            doc.get_page(first_page).get_layer(first_layer)
        } else {
            let (p, l) = doc.add_page(Mm(A4_WIDTH_MM), Mm(A4_HEIGHT_MM), "Layer 1");
            doc.get_page(p).get_layer(l)
        };

        // Judul
        draw_cell(
            &layer,
            MARGIN_LR_MM,
            y_from_top(10.0),
            printable_width,
            10.0,
            "TRANSFER OUT DOCUMENT",
            &font_bold,
            14.0,
            false,
            None,
            Align::Center,
        );

        // Baris 1: Document Number & From Store
        let created_at = format!("{} {}", header_info.date, header_info.time);
        let to_store = format!("{} - {}", header_info.cust_code, header_info.cust_name);
        let created_by = format!("{} / {}", header_info.user_id, header_info.user_name);

        let info_rows = [
            (
                "Document Number :",
                header_info.do_no.as_str(),
                "From Store :",
                "40 - DC MMART",
                false,
            ),
            (
                "Created At :",
                created_at.as_str(),
                "To Store :",
                to_store.as_str(),
                false,
            ),
            (
                "Created By :",
                created_by.as_str(),
                "TBX No :",
                tbx_no.as_str(),
                true,
            ),
        ];

        let mut y_top = 22.0;
        for (l1, v1, l2, v2, bold_v2) in info_rows {
            draw_cell(&layer, MARGIN_LR_MM, y_from_top(y_top), 35.0, 6.0, l1, &font_regular, 9.0, false, None, Align::Left);
            draw_cell(&layer, MARGIN_LR_MM + 35.0, y_from_top(y_top), 65.0, 6.0, v1, &font_regular, 9.0, false, None, Align::Left);
            draw_cell(&layer, MARGIN_LR_MM + 100.0, y_from_top(y_top), 25.0, 6.0, l2, &font_regular, 9.0, false, None, Align::Left);
            let f = if bold_v2 { &font_bold } else { &font_regular };
            draw_cell(&layer, MARGIN_LR_MM + 125.0, y_from_top(y_top), 65.0, 6.0, v2, f, 9.0, false, None, Align::Left);
            y_top += 6.0;
        }

        y_top += 5.0;

        // Header Tabel
        let col_specs = [
            (10.0, "No."),
            (25.0, "SKU"),
            (35.0, "Barcode"),
            (85.0, "Description"),
            (15.0, "Qty"),
        ];
        let mut x = MARGIN_LR_MM;
        for (w, title) in col_specs {
            draw_cell(
                &layer,
                x,
                y_from_top(y_top),
                w,
                8.0,
                title,
                &font_bold,
                8.0,
                true,
                Some(240.0 / 255.0),
                Align::Center,
            );
            x += w;
        }
        y_top += 8.0;

        // Isi Item
        let mut total_qty: i64 = 0;
        for (idx, item) in group_items.iter().enumerate() {
            let desc: String = item.name1.chars().take(45).collect();
            let qty_str = item.total_qty_loaded.to_string();
            let row_no = (idx + 1).to_string();

            let vals = [
                (10.0, row_no.as_str(), Align::Center),
                (25.0, item.prod_code.as_str(), Align::Center),
                (35.0, item.barcode.as_str(), Align::Center),
                (85.0, desc.as_str(), Align::Left),
                (15.0, qty_str.as_str(), Align::Center),
            ];
            let mut rx = MARGIN_LR_MM;
            for (w, val, align) in vals {
                draw_cell(
                    &layer,
                    rx,
                    y_from_top(y_top),
                    w,
                    7.0,
                    val,
                    &font_regular,
                    8.0,
                    true,
                    None,
                    align,
                );
                rx += w;
            }
            total_qty += item.total_qty_loaded;
            y_top += 7.0;
        }

        // Baris Total TBX
        draw_cell(
            &layer,
            MARGIN_LR_MM,
            y_from_top(y_top),
            155.0,
            8.0,
            &format!("TOTAL QTY TBX {tbx_no} :"),
            &font_bold,
            8.0,
            true,
            None,
            Align::Right,
        );
        draw_cell(
            &layer,
            MARGIN_LR_MM + 155.0,
            y_from_top(y_top),
            15.0,
            8.0,
            &total_qty.to_string(),
            &font_bold,
            8.0,
            true,
            None,
            Align::Center,
        );
        y_top += 16.0;

        // Tanda Tangan
        let sig_cols = [
            "PEMERIKSA (Checker)",
            "MENGETAHUI (Supervisor)",
            "PENGANTAR (Sopir)",
            "PENERIMA",
        ];
        for (i, title) in sig_cols.iter().enumerate() {
            let sx = MARGIN_LR_MM + i as f32 * 47.5;
            draw_cell(&layer, sx, y_from_top(y_top), 47.5, 5.0, title, &font_regular, 8.0, false, None, Align::Center);
            draw_cell(&layer, sx, y_from_top(y_top + 15.0), 47.5, 5.0, "(________________)", &font_regular, 8.0, false, None, Align::Center);
        }

        // Footer
        let footer_top = A4_HEIGHT_MM - 15.0;
        draw_cell(
            &layer,
            MARGIN_LR_MM,
            y_from_top(footer_top),
            printable_width / 2.0,
            10.0,
            &format!("Printed on: {print_date}"),
            &font_italic,
            7.0,
            false,
            None,
            Align::Left,
        );
        draw_cell(
            &layer,
            MARGIN_LR_MM + printable_width / 2.0,
            y_from_top(footer_top),
            printable_width / 2.0,
            10.0,
            &format!("Page {} of {total_pages}", page_idx + 1),
            &font_italic,
            7.0,
            false,
            None,
            Align::Right,
        );
    }

    let mut buffer = BufWriter::new(Vec::new());
    doc.save(&mut buffer)?;
    Ok(buffer.into_inner()?)
}
