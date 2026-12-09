use crate::api::format_cell_value;
use leptos::prelude::*;
use wms_shared::TableData;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartType {
    Bar,
    Line,
    Area,
}

impl ChartType {
    pub fn from_label(s: &str) -> Self {
        match s {
            "Line Chart" => ChartType::Line,
            "Area Chart" => ChartType::Area,
            _ => ChartType::Bar,
        }
    }
}

const PALETTE: [&str; 6] = [
    "#2563eb", "#16a34a", "#ea580c", "#9333ea", "#dc2626", "#0891b2",
];

fn val_to_f64(v: &serde_json::Value) -> f64 {
    match v {
        serde_json::Value::Number(n) => n.as_f64().unwrap_or(0.0),
        serde_json::Value::String(s) => s.trim().parse::<f64>().unwrap_or(0.0),
        _ => 0.0,
    }
}

/// Komponen Grafik SVG Pure Rust (Bar Chart, Line Chart, Area Chart).
#[component]
pub fn SvgChart(
    table: TableData,
    chart_type: ChartType,
    x_col: String,
    y_cols: Vec<String>,
) -> impl IntoView {
    let Some(x_idx) = table.columns.iter().position(|c| c == &x_col) else {
        return view! { <div class="alert alert-warning">"Kolom Sumbu X tidak valid."</div> }
            .into_any();
    };

    let y_indices: Vec<(String, usize)> = y_cols
        .iter()
        .filter_map(|yc| {
            table
                .columns
                .iter()
                .position(|c| c == yc)
                .map(|idx| (yc.clone(), idx))
        })
        .collect();

    if y_indices.is_empty() || table.rows.is_empty() {
        return view! { <div class="alert alert-warning">"Tidak ada data untuk digambar."</div> }
            .into_any();
    }

    // Batasi maksimum 40 kategori pada grafik agar SVG tetap terbaca rapi
    let max_points = 40usize;
    let slice_rows = &table.rows[..table.rows.len().min(max_points)];

    let categories: Vec<String> = slice_rows
        .iter()
        .map(|r| r.get(x_idx).map(format_cell_value).unwrap_or_default())
        .collect();

    let mut max_y: f64 = 0.0;
    for row in slice_rows {
        for (_, yi) in &y_indices {
            if let Some(cell) = row.get(*yi) {
                let v = val_to_f64(cell);
                if v > max_y {
                    max_y = v;
                }
            }
        }
    }
    if max_y <= 0.0 {
        max_y = 1.0;
    }

    let svg_w = 820.0_f64;
    let svg_h = 360.0_f64;
    let pad_l = 64.0_f64;
    let pad_r = 24.0_f64;
    let pad_t = 24.0_f64;
    let pad_b = 70.0_f64;
    let plot_w = svg_w - pad_l - pad_r;
    let plot_h = svg_h - pad_t - pad_b;
    let base_y = pad_t + plot_h;
    let n_cat = categories.len().max(1);
    let n_series = y_indices.len().max(1);

    let grid_ticks = (0..=4)
        .map(|t| {
            let ratio = t as f64 / 4.0;
            let y = base_y - ratio * plot_h;
            let val = max_y * ratio;
            let label = if max_y >= 10.0 {
                format!("{:.0}", val)
            } else {
                format!("{:.2}", val)
            };
            (y, label)
        })
        .collect::<Vec<_>>();

    view! {
        <div class="chart-wrapper">
            <div class="chart-legend">
                {y_indices
                    .iter()
                    .enumerate()
                    .map(|(s_idx, (name, _))| {
                        let color = PALETTE[s_idx % PALETTE.len()];
                        view! {
                            <span class="legend-item">
                                <span class="legend-swatch" style=format!("background:{color};")></span>
                                {name.clone()}
                            </span>
                        }
                    })
                    .collect_view()}
            </div>

            <svg
                viewBox=format!("0 0 {svg_w} {svg_h}")
                class="wms-svg-chart"
                role="img"
            >
                // Grid horizontal & label Y
                {grid_ticks
                    .into_iter()
                    .map(|(gy, glabel)| {
                        view! {
                            <g>
                                <line
                                    x1=pad_l
                                    y1=gy
                                    x2=svg_w - pad_r
                                    y2=gy
                                    stroke="#e2e8f0"
                                    stroke-width="1"
                                />
                                <text
                                    x=pad_l - 8.0
                                    y=gy + 4.0
                                    text-anchor="end"
                                    font-size="11"
                                    fill="#64748b"
                                >
                                    {glabel}
                                </text>
                            </g>
                        }
                    })
                    .collect_view()}

                // Garis sumbu X & label kategori
                <line
                    x1=pad_l
                    y1=base_y
                    x2=svg_w - pad_r
                    y2=base_y
                    stroke="#94a3b8"
                    stroke-width="1.2"
                />

                {categories
                    .iter()
                    .enumerate()
                    .map(|(c_idx, cat)| {
                        let step = plot_w / n_cat as f64;
                        let cx = pad_l + (c_idx as f64 + 0.5) * step;
                        let short: String = cat.chars().take(12).collect();
                        view! {
                            <text
                                x=cx
                                y=base_y + 18.0
                                text-anchor="middle"
                                font-size="10"
                                fill="#475569"
                                transform=format!("rotate(-25 {cx} {})", base_y + 18.0)
                            >
                                {short}
                            </text>
                        }
                    })
                    .collect_view()}

                // Seri Grafik
                {match chart_type {
                    ChartType::Bar => {
                        let group_w = plot_w / n_cat as f64;
                        let bar_w = ((group_w * 0.78) / n_series as f64).max(3.0);
                        let group_offset = (group_w - bar_w * n_series as f64) / 2.0;

                        slice_rows
                            .iter()
                            .enumerate()
                            .flat_map(|(c_idx, row)| {
                                let cat_label = categories[c_idx].clone();
                                y_indices.iter().enumerate().map(move |(s_idx, (sname, yi))| {
                                    let val = row.get(*yi).map(val_to_f64).unwrap_or(0.0).max(0.0);
                                    let h = (val / max_y) * plot_h;
                                    let x = pad_l + c_idx as f64 * group_w + group_offset + s_idx as f64 * bar_w;
                                    let y = base_y - h;
                                    let color = PALETTE[s_idx % PALETTE.len()];
                                    let tip = format!("{} | {}: {:.2}", cat_label, sname, val);
                                    view! {
                                        <rect x=x y=y width=bar_w height=h fill=color rx="2">
                                            <title>{tip}</title>
                                        </rect>
                                    }
                                })
                            })
                            .collect_view()
                            .into_any()
                    }
                    ChartType::Line | ChartType::Area => {
                        let step = plot_w / n_cat as f64;
                        y_indices
                            .iter()
                            .enumerate()
                            .map(|(s_idx, (sname, yi))| {
                                let color = PALETTE[s_idx % PALETTE.len()];
                                let coords: Vec<(f64, f64, f64, String)> = slice_rows
                                    .iter()
                                    .enumerate()
                                    .map(|(c_idx, row)| {
                                        let val = row.get(*yi).map(val_to_f64).unwrap_or(0.0).max(0.0);
                                        let x = pad_l + (c_idx as f64 + 0.5) * step;
                                        let y = base_y - (val / max_y) * plot_h;
                                        (x, y, val, categories[c_idx].clone())
                                    })
                                    .collect();

                                let poly_points = coords
                                    .iter()
                                    .map(|(x, y, _, _)| format!("{x:.1},{y:.1}"))
                                    .collect::<Vec<_>>()
                                    .join(" ");

                                let area_points = if let (Some(first), Some(last)) = (coords.first(), coords.last()) {
                                    format!(
                                        "{:.1},{base_y:.1} {} {:.1},{base_y:.1}",
                                        first.0, poly_points, last.0
                                    )
                                } else {
                                    String::new()
                                };

                                view! {
                                    <g>
                                        {(chart_type == ChartType::Area).then(|| view! {
                                            <polygon points=area_points fill=color fill-opacity="0.22" />
                                        })}
                                        <polyline
                                            fill="none"
                                            stroke=color
                                            stroke-width="2.4"
                                            points=poly_points
                                        />
                                        {coords
                                            .into_iter()
                                            .map(|(x, y, val, cat)| {
                                                let tip = format!("{cat} | {sname}: {val:.2}");
                                                view! {
                                                    <circle cx=x cy=y r="3.8" fill=color>
                                                        <title>{tip}</title>
                                                    </circle>
                                                }
                                            })
                                            .collect_view()}
                                    </g>
                                }
                            })
                            .collect_view()
                            .into_any()
                    }
                }}
            </svg>
        </div>
    }.into_any()
}
