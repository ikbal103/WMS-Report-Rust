use crate::api::{download_table_csv, fetch_master_whs, fetch_stock_detail};
use crate::components::chart::{ChartType, SvgChart};
use crate::components::data_table::DataTable;
use crate::components::pivot::{compute_pivot_table, AggFunc};
use chrono::Local;
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::collections::BTreeMap;
use wms_shared::{StockDetailRequest, StockDetailResponse, TableData, WhsOption};

/// Setara `oss/Stock Detail.py` (Filter, Data Tabel + Export CSV + Pagination, Pivot Table, Grafik).
#[component]
pub fn StockDetailPage() -> impl IntoView {
    let menu_id = "Stock Detail";

    // Filter state
    let (sku, set_sku) = signal("%".to_string());
    let (whscode, set_whscode) = signal("40".to_string());
    let (loccode, set_loccode) = signal("%".to_string());
    let (show_all, set_show_all) = signal(true);
    let (filter_expanded, set_filter_expanded) = signal(true);

    // Master WHS options
    let (whs_options, set_whs_options) = signal::<Vec<WhsOption>>(vec![WhsOption {
        code: "ALL".to_string(),
        label: "ALL".to_string(),
    }]);
    let (is_whs_fallback, set_is_whs_fallback) = signal(false);

    // Query & pagination state
    let (page, set_page) = signal(1usize);
    let limit = 100usize;
    let (loading, set_loading) = signal(false);
    let (has_searched, set_has_searched) = signal(false);
    let (api_response, set_api_response) = signal::<Option<StockDetailResponse>>(None);
    let (error_msg, set_error_msg) = signal::<Option<String>>(None);

    // Tabs: 0 = Data Tabel, 1 = Pivot Table, 2 = Chart / Grafik
    let (active_tab, set_active_tab) = signal(0usize);

    // Pivot configuration state
    let (pivot_index_cols, set_pivot_index_cols) = signal::<Vec<String>>(Vec::new());
    let (pivot_value_cols, set_pivot_value_cols) = signal::<Vec<String>>(Vec::new());
    let (pivot_col_cols, set_pivot_col_cols) = signal::<Vec<String>>(Vec::new());
    let (pivot_agg_map, set_pivot_agg_map) = signal::<BTreeMap<String, AggFunc>>(BTreeMap::new());
    let (pivot_cache, set_pivot_cache) = signal::<Option<TableData>>(None);

    // Chart configuration state
    let (chart_type, set_chart_type) = signal(ChartType::Bar);
    let (chart_x_col, set_chart_x_col) = signal(String::new());
    let (chart_y_cols, set_chart_y_cols) = signal::<Vec<String>>(Vec::new());

    // Muat opsi Master WHS saat mount
    Effect::new(move |_| {
        spawn_local(async move {
            if let Ok(res) = fetch_master_whs().await {
                if !res.options.is_empty() {
                    let has_40 = res.options.iter().any(|o| o.code == "40");
                    if !has_40 {
                        if let Some(first) = res.options.first() {
                            set_whscode.set(first.code.clone());
                        }
                    }
                    set_whs_options.set(res.options);
                }
                set_is_whs_fallback.set(res.is_fallback);
            }
        });
    });

    let run_fetch = move |target_page: usize| {
        set_loading.set(true);
        set_has_searched.set(true);
        set_error_msg.set(None);
        let req = StockDetailRequest {
            whscode: whscode.get(),
            prodcode: sku.get(),
            loccode: loccode.get(),
            show_all: show_all.get(),
            page: target_page,
            limit,
        };
        spawn_local(async move {
            match fetch_stock_detail(req).await {
                Ok(resp) => {
                    if let Some(err) = &resp.error {
                        set_error_msg.set(Some(err.clone()));
                    }
                    // Reset default index pivot ke kolom pertama jika ada
                    if let Some(first_col) = resp.table.columns.first() {
                        set_pivot_index_cols.set(vec![first_col.clone()]);
                    } else {
                        set_pivot_index_cols.set(Vec::new());
                    }
                    set_pivot_value_cols.set(Vec::new());
                    set_pivot_col_cols.set(Vec::new());
                    set_pivot_cache.set(None);
                    set_api_response.set(Some(resp));
                }
                Err(e) => {
                    set_error_msg.set(Some(e));
                }
            }
            set_loading.set(false);
        });
    };

    // Hitung ulang pivot setiap kali konfigurasi atau data berubah
    Effect::new(move |_| {
        let Some(resp) = api_response.get() else {
            set_pivot_cache.set(None);
            return;
        };
        let idx = pivot_index_cols.get();
        let vals = pivot_value_cols.get();
        let cols = pivot_col_cols.get();
        let aggs = pivot_agg_map.get();

        if idx.is_empty() || vals.is_empty() {
            set_pivot_cache.set(None);
            return;
        }

        let val_aggs: Vec<(String, AggFunc)> = vals
            .iter()
            .map(|v| (v.clone(), aggs.get(v).copied().unwrap_or(AggFunc::Sum)))
            .collect();

        match compute_pivot_table(&resp.table, &idx, &cols, &val_aggs) {
            Ok(piv) => {
                if let Some(first_col) = piv.columns.first() {
                    set_chart_x_col.set(first_col.clone());
                }
                set_chart_y_cols.set(Vec::new());
                set_pivot_cache.set(Some(piv));
            }
            Err(_) => {
                set_pivot_cache.set(None);
            }
        }
    });

    view! {
        <div class="page-container">
            <h1 class="page-title">{menu_id}</h1>

            // 2. Expander Filter Parameter Pencarian
            <div class="expander">
                <button
                    class="expander-header"
                    on:click=move |_| set_filter_expanded.update(|v| *v = !*v)
                >
                    <span>"🔍 Filter Parameter Pencarian"</span>
                    <span>{move || if filter_expanded.get() { "▲" } else { "▼" }}</span>
                </button>

                {move || filter_expanded.get().then(|| view! {
                    <div class="expander-body">
                        <div class="grid-3">
                            <div class="form-group">
                                <label class="field-label">"SKU / Product Code"</label>
                                <input
                                    type="text"
                                    class="wms-input"
                                    prop:value=move || sku.get()
                                    on:input=move |ev| set_sku.set(event_target_value(&ev))
                                />
                            </div>

                            <div class="form-group">
                                <label class="field-label">"Warehouse Code"</label>
                                <select
                                    class="wms-select"
                                    prop:value=move || whscode.get()
                                    on:change=move |ev| set_whscode.set(event_target_value(&ev))
                                >
                                    {move || whs_options.get().into_iter().map(|opt| {
                                        let code = opt.code.clone();
                                        let label = opt.label.clone();
                                        let selected = code == whscode.get();
                                        view! {
                                            <option value=code selected=selected>{label}</option>
                                        }
                                    }).collect_view()}
                                </select>
                                {move || is_whs_fallback.get().then(|| view! {
                                    <div class="caption">"⚠️ Gagal memuat master WHS dari API, menggunakan opsi default."</div>
                                })}
                            </div>

                            <div class="form-group">
                                <label class="field-label">"Location"</label>
                                <input
                                    type="text"
                                    class="wms-input"
                                    prop:value=move || loccode.get()
                                    on:input=move |ev| set_loccode.set(event_target_value(&ev))
                                />
                            </div>
                        </div>

                        <hr class="divider" />

                        <div class="grid-filter-actions">
                            <label class="checkbox-label">
                                <input
                                    type="checkbox"
                                    prop:checked=move || show_all.get()
                                    on:change=move |ev| set_show_all.set(event_target_checked(&ev))
                                />
                                <span>"Tampilkan Semua Data (Tanpa Limit)"</span>
                            </label>

                            <button
                                class="wms-btn wms-btn-primary wms-btn-full"
                                disabled=move || loading.get()
                                on:click=move |_| {
                                    set_page.set(1);
                                    run_fetch(1);
                                }
                            >
                                {move || if loading.get() { "Memproses Data..." } else { "🚀 Search" }}
                            </button>
                        </div>
                    </div>
                })}
            </div>

            {move || error_msg.get().map(|err| view! {
                <div class="alert alert-error">{err}</div>
            })}

            {move || {
                if !has_searched.get() || api_response.get().is_none() {
                    if loading.get() {
                        return view! { <div class="alert alert-info">"Memproses Data..."</div> }.into_any();
                    }
                    return view! {
                        <div class="alert alert-info">"💡 Silakan sesuaikan parameter di atas dan klik Search untuk memuat data."</div>
                    }.into_any();
                }

                let resp = api_response.get().unwrap();
                if resp.table.is_empty() {
                    return view! { <div class="alert alert-warning">"Data tidak ditemukan."</div> }.into_any();
                }

                let all_cols = resp.table.columns.clone();
                let total_rows = resp.total_rows;
                let total_pages = resp.total_pages.max(1);
                let current_page = resp.current_page.max(1);
                let base_table = resp.table.clone();

                view! {
                    // Tab Headers
                    <div class="tabs-bar">
                        <button
                            class=move || if active_tab.get() == 0 { "tab-btn active" } else { "tab-btn" }
                            on:click=move |_| set_active_tab.set(0)
                        >"📋 Data Tabel"</button>
                        <button
                            class=move || if active_tab.get() == 1 { "tab-btn active" } else { "tab-btn" }
                            on:click=move |_| set_active_tab.set(1)
                        >"🔄 Pivot Table"</button>
                        <button
                            class=move || if active_tab.get() == 2 { "tab-btn active" } else { "tab-btn" }
                            on:click=move |_| set_active_tab.set(2)
                        >"📈 Chart / Grafik"</button>
                    </div>

                    // TAB 1: DATA TABEL + EXPORT + PAGINATION
                    {
                        let base_table = base_table.clone();
                        move || {
                            (active_tab.get() == 0).then(|| {
                                let tbl_csv = base_table.clone();
                                let tbl_view = base_table.clone();
                                view! {
                                    <div class="tab-panel">
                                        <div class="toolbar-row">
                                            <div class="toolbar-info">
                                                {if show_all.get() {
                                                    view! { <span><strong>"Total Data: "</strong><code>{total_rows}</code>" baris"</span> }.into_any()
                                                } else {
                                                    view! { <span><strong>"Total Data: "</strong><code>{total_rows}</code>" | Halaman "<strong>{current_page}</strong>" dari "<strong>{total_pages}</strong></span> }.into_any()
                                                }}
                                            </div>
                                            <button
                                                class="wms-btn wms-btn-secondary"
                                                on:click=move |_| {
                                                    let ts = Local::now().format("%Y%m%d_%H%M%S");
                                                    let fname = format!("{menu_id}_export_{ts}.csv");
                                                    download_table_csv(&tbl_csv, &fname);
                                                }
                                            >
                                                "📥 Export CSV"
                                            </button>
                                        </div>

                                        <DataTable table=tbl_view />

                                        {(!show_all.get() && total_pages > 1).then(|| view! {
                                            <hr class="divider" />
                                            <div class="pagination-row">
                                                <button
                                                    class="wms-btn wms-btn-secondary"
                                                    disabled=move || page.get() <= 1 || loading.get()
                                                    on:click=move |_| {
                                                        let next = page.get().saturating_sub(1).max(1);
                                                        set_page.set(next);
                                                        run_fetch(next);
                                                    }
                                                >"⬅️ Sebelumnya"</button>

                                                <input
                                                    type="number"
                                                    class="wms-input page-jump-input"
                                                    min="1"
                                                    max=total_pages
                                                    prop:value=move || page.get().to_string()
                                                    on:change=move |ev| {
                                                        if let Ok(p) = event_target_value(&ev).parse::<usize>() {
                                                            let clamped = p.clamp(1, total_pages);
                                                            if clamped != page.get() {
                                                                set_page.set(clamped);
                                                                run_fetch(clamped);
                                                            }
                                                        }
                                                    }
                                                />

                                                <button
                                                    class="wms-btn wms-btn-secondary"
                                                    disabled=move || page.get() >= total_pages || loading.get()
                                                    on:click=move |_| {
                                                        let next = (page.get() + 1).min(total_pages);
                                                        set_page.set(next);
                                                        run_fetch(next);
                                                    }
                                                >"Berikutnya ➡️"</button>
                                            </div>
                                        })}
                                    </div>
                                }
                            })
                        }
                    }

                    // TAB 2: PIVOT TABLE ENGINE
                    {
                        let all_cols = all_cols.clone();
                        move || {
                            (active_tab.get() == 1).then(|| {
                                let cols_a = all_cols.clone();
                                let cols_b = all_cols.clone();
                                let cols_c = all_cols.clone();
                                view! {
                                    <div class="tab-panel">
                                        <h2 class="section-title">"⚙️ Konfigurasi Pivot Table"</h2>
                                        <div class="grid-2">
                                            <div>
                                                <label class="field-label">"Kolom Baris (Index)"</label>
                                                <div class="chip-group">
                                                    {cols_a.into_iter().map(|c| {
                                                        let c_check = c.clone();
                                                        let c_toggle = c.clone();
                                                        view! {
                                                            <label class="chip-option">
                                                                <input
                                                                    type="checkbox"
                                                                    prop:checked=move || pivot_index_cols.get().contains(&c_check)
                                                                    on:change=move |ev| {
                                                                        let checked = event_target_checked(&ev);
                                                                        set_pivot_index_cols.update(|list| {
                                                                            if checked {
                                                                                if !list.contains(&c_toggle) {
                                                                                    list.push(c_toggle.clone());
                                                                                }
                                                                            } else {
                                                                                list.retain(|x| x != &c_toggle);
                                                                            }
                                                                        });
                                                                    }
                                                                />
                                                                <span>{c}</span>
                                                            </label>
                                                        }
                                                    }).collect_view()}
                                                </div>

                                                <label class="field-label" style="margin-top: 12px;">"Kolom Nilai (Values)"</label>
                                                <div class="chip-group">
                                                    {cols_b.into_iter().map(|c| {
                                                        let c_check = c.clone();
                                                        let c_toggle = c.clone();
                                                        view! {
                                                            <label class="chip-option">
                                                                <input
                                                                    type="checkbox"
                                                                    prop:checked=move || pivot_value_cols.get().contains(&c_check)
                                                                    on:change=move |ev| {
                                                                        let checked = event_target_checked(&ev);
                                                                        set_pivot_value_cols.update(|list| {
                                                                            if checked {
                                                                                if !list.contains(&c_toggle) {
                                                                                    list.push(c_toggle.clone());
                                                                                }
                                                                            } else {
                                                                                list.retain(|x| x != &c_toggle);
                                                                            }
                                                                        });
                                                                    }
                                                                />
                                                                <span>{c}</span>
                                                            </label>
                                                        }
                                                    }).collect_view()}
                                                </div>
                                            </div>

                                            <div>
                                                <label class="field-label">"Kolom Header (Columns)"</label>
                                                <div class="chip-group">
                                                    {cols_c.into_iter().map(|c| {
                                                        let c_check = c.clone();
                                                        let c_toggle = c.clone();
                                                        view! {
                                                            <label class="chip-option">
                                                                <input
                                                                    type="checkbox"
                                                                    prop:checked=move || pivot_col_cols.get().contains(&c_check)
                                                                    on:change=move |ev| {
                                                                        let checked = event_target_checked(&ev);
                                                                        set_pivot_col_cols.update(|list| {
                                                                            if checked {
                                                                                if !list.contains(&c_toggle) {
                                                                                    list.push(c_toggle.clone());
                                                                                }
                                                                            } else {
                                                                                list.retain(|x| x != &c_toggle);
                                                                            }
                                                                        });
                                                                    }
                                                                />
                                                                <span>{c}</span>
                                                            </label>
                                                        }
                                                    }).collect_view()}
                                                </div>
                                            </div>
                                        </div>

                                        {move || {
                                            let vcols = pivot_value_cols.get();
                                            (!vcols.is_empty()).then(|| view! {
                                                <div style="margin-top: 14px;">
                                                    <h4 class="sub-heading">"Dynamic Aggregation Function:"</h4>
                                                    <div class="agg-grid">
                                                        {vcols.into_iter().map(|vc| {
                                                            let vc_get = vc.clone();
                                                            let vc_set = vc.clone();
                                                            view! {
                                                                <div class="form-group">
                                                                    <label class="field-label">{vc.clone()}</label>
                                                                    <select
                                                                        class="wms-select"
                                                                        prop:value=move || pivot_agg_map.get().get(&vc_get).copied().unwrap_or(AggFunc::Sum).label().to_string()
                                                                        on:change=move |ev| {
                                                                            let func = AggFunc::from_label(&event_target_value(&ev));
                                                                            set_pivot_agg_map.update(|m| {
                                                                                m.insert(vc_set.clone(), func);
                                                                            });
                                                                        }
                                                                    >
                                                                        {AggFunc::all().iter().map(|af| {
                                                                            let lbl = af.label();
                                                                            view! { <option value=lbl>{lbl}</option> }
                                                                        }).collect_view()}
                                                                    </select>
                                                                </div>
                                                            }
                                                        }).collect_view()}
                                                    </div>
                                                </div>
                                            })
                                        }}

                                        <hr class="divider" />

                                        {move || match pivot_cache.get() {
                                            Some(piv) => view! { <DataTable table=piv /> }.into_any(),
                                            None => view! {
                                                <div class="alert alert-info">"⚠️ Silakan pilih minimal 1 kolom Index dan 1 kolom Values."</div>
                                            }.into_any(),
                                        }}
                                    </div>
                                }
                            })
                        }
                    }

                    // TAB 3: DYNAMIC CHART ENGINE
                    {move || (active_tab.get() == 2).then(|| view! {
                        <div class="tab-panel">
                            <h2 class="section-title">"📈 Konfigurasi Grafik"</h2>
                            {move || match pivot_cache.get() {
                                Some(piv) if !piv.is_empty() => {
                                    let pcols = piv.columns.clone();
                                    let piv_for_chart = piv.clone();
                                    view! {
                                        <div class="form-group">
                                            <label class="field-label">"Jenis Grafik"</label>
                                            <select
                                                class="wms-select"
                                                on:change=move |ev| set_chart_type.set(ChartType::from_label(&event_target_value(&ev)))
                                            >
                                                <option value="Bar Chart">"Bar Chart"</option>
                                                <option value="Line Chart">"Line Chart"</option>
                                                <option value="Area Chart">"Area Chart"</option>
                                            </select>
                                        </div>

                                        <div class="grid-2">
                                            <div class="form-group">
                                                <label class="field-label">"Sumbu X"</label>
                                                <select
                                                    class="wms-select"
                                                    prop:value=move || chart_x_col.get()
                                                    on:change=move |ev| {
                                                        let val = event_target_value(&ev);
                                                        set_chart_x_col.set(val.clone());
                                                        set_chart_y_cols.update(|ys| ys.retain(|y| y != &val));
                                                    }
                                                >
                                                    {pcols.iter().map(|c| {
                                                        view! { <option value=c.clone()>{c.clone()}</option> }
                                                    }).collect_view()}
                                                </select>
                                            </div>

                                            <div class="form-group">
                                                <label class="field-label">"Sumbu Y (Nilai)"</label>
                                                <div class="chip-group">
                                                    {pcols.into_iter().filter(|c| c != &chart_x_col.get()).map(|c| {
                                                        let c_check = c.clone();
                                                        let c_toggle = c.clone();
                                                        view! {
                                                            <label class="chip-option">
                                                                <input
                                                                    type="checkbox"
                                                                    prop:checked=move || chart_y_cols.get().contains(&c_check)
                                                                    on:change=move |ev| {
                                                                        let checked = event_target_checked(&ev);
                                                                        set_chart_y_cols.update(|ys| {
                                                                            if checked {
                                                                                if !ys.contains(&c_toggle) {
                                                                                    ys.push(c_toggle.clone());
                                                                                }
                                                                            } else {
                                                                                ys.retain(|x| x != &c_toggle);
                                                                            }
                                                                        });
                                                                    }
                                                                />
                                                                <span>{c}</span>
                                                            </label>
                                                        }
                                                    }).collect_view()}
                                                </div>
                                            </div>
                                        </div>

                                        <hr class="divider" />

                                        {move || {
                                            let x = chart_x_col.get();
                                            let ys = chart_y_cols.get();
                                            if !x.is_empty() && !ys.is_empty() {
                                                view! {
                                                    <SvgChart
                                                        table=piv_for_chart.clone()
                                                        chart_type=chart_type.get()
                                                        x_col=x
                                                        y_cols=ys
                                                    />
                                                }.into_any()
                                            } else {
                                                view! {
                                                    <div class="alert alert-warning">"⚠️ Silakan pilih Sumbu X dan minimal 1 Sumbu Y."</div>
                                                }.into_any()
                                            }
                                        }}
                                    }.into_any()
                                }
                                _ => view! {
                                    <div class="alert alert-info">"ℹ️ Buat konfigurasi di tab 🔄 Pivot Table terlebih dahulu."</div>
                                }.into_any(),
                            }}
                        </div>
                    })}
                }.into_any()
            }}
        </div>
    }
}
