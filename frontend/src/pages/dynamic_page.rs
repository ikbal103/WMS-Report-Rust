use crate::api::{download_table_csv, execute_dynamic_page, fetch_dynamic_page_schema};
use crate::components::chart::{ChartType, SvgChart};
use crate::components::data_table::DataTable;
use crate::components::pivot::{compute_pivot_table, AggFunc};
use chrono::Local;
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::collections::BTreeMap;
use wms_shared::{DynamicPageSchema, ParamType, TableData};

/// Komponen universal untuk seluruh halaman dinamis berbasis `.toml` (`pages/<folder>/*.toml`).
#[component]
pub fn DynamicReportPage(folder: String, slug: String) -> impl IntoView {
    let (schema, set_schema) = signal::<Option<DynamicPageSchema>>(None);
    let (schema_error, set_schema_error) = signal::<Option<String>>(None);
    let (param_values, set_param_values) = signal::<BTreeMap<String, String>>(BTreeMap::new());

    let (loading, set_loading) = signal(false);
    let (has_searched, set_has_searched) = signal(false);
    let (filter_expanded, set_filter_expanded) = signal(true);
    let (show_all, set_show_all) = signal(true);
    let (page, set_page) = signal(1usize);
    let page_limit = 100usize;
    let (result, set_result) = signal::<Option<TableData>>(None);
    let (exec_error, set_exec_error) = signal::<Option<String>>(None);

    // Tabs (hanya dipakai jika `pivot_chart = true` pada TOML)
    let (active_tab, set_active_tab) = signal(0usize);
    let (pivot_index_cols, set_pivot_index_cols) = signal::<Vec<String>>(Vec::new());
    let (pivot_value_cols, set_pivot_value_cols) = signal::<Vec<String>>(Vec::new());
    let (pivot_col_cols, set_pivot_col_cols) = signal::<Vec<String>>(Vec::new());
    let (pivot_agg_map, set_pivot_agg_map) = signal::<BTreeMap<String, AggFunc>>(BTreeMap::new());
    let (pivot_cache, set_pivot_cache) = signal::<Option<TableData>>(None);
    let (chart_type, set_chart_type) = signal(ChartType::Bar);
    let (chart_x_col, set_chart_x_col) = signal(String::new());
    let (chart_y_cols, set_chart_y_cols) = signal::<Vec<String>>(Vec::new());

    // Muat skema setiap kali komponen dibuat untuk `(folder, slug)`
    let folder_load = folder.clone();
    let slug_load = slug.clone();
    Effect::new(move |_| {
        let f = folder_load.clone();
        let s = slug_load.clone();
        set_schema.set(None);
        set_schema_error.set(None);
        set_result.set(None);
        set_exec_error.set(None);
        set_has_searched.set(false);
        set_page.set(1);
        set_active_tab.set(0);

        spawn_local(async move {
            match fetch_dynamic_page_schema(&f, &s).await {
                Ok(sc) => {
                    let mut defaults = BTreeMap::new();
                    for p in &sc.params {
                        defaults.insert(p.name.clone(), p.default_value.clone());
                    }
                    set_param_values.set(defaults);
                    set_schema.set(Some(sc));
                }
                Err(e) => set_schema_error.set(Some(e)),
            }
        });
    });

    // Hitung ulang pivot saat konfigurasi berubah
    Effect::new(move |_| {
        let Some(tbl) = result.get() else {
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

        match compute_pivot_table(&tbl, &idx, &cols, &val_aggs) {
            Ok(piv) => {
                if let Some(first_col) = piv.columns.first() {
                    set_chart_x_col.set(first_col.clone());
                }
                set_chart_y_cols.set(Vec::new());
                set_pivot_cache.set(Some(piv));
            }
            Err(_) => set_pivot_cache.set(None),
        }
    });

    let folder_exec = folder.clone();
    let slug_exec = slug.clone();
    let on_search = move |_| {
        if loading.get() {
            return;
        }
        set_loading.set(true);
        set_has_searched.set(true);
        set_page.set(1);
        set_exec_error.set(None);
        let f = folder_exec.clone();
        let s = slug_exec.clone();
        let vals = param_values.get();

        spawn_local(async move {
            match execute_dynamic_page(&f, &s, vals).await {
                Ok(resp) => {
                    if let Some(first_col) = resp.table.columns.first() {
                        set_pivot_index_cols.set(vec![first_col.clone()]);
                    } else {
                        set_pivot_index_cols.set(Vec::new());
                    }
                    set_pivot_value_cols.set(Vec::new());
                    set_pivot_col_cols.set(Vec::new());
                    set_pivot_cache.set(None);
                    set_result.set(Some(resp.table));
                }
                Err(e) => set_exec_error.set(Some(e)),
            }
            set_loading.set(false);
        });
    };

    view! {
        <div class="page-container">
            {move || schema_error.get().map(|err| view! {
                <div class="alert alert-error">{format!("Gagal memuat halaman: {err}")}</div>
            })}

            {move || match schema.get() {
                None => {
                    if schema_error.get().is_none() {
                        view! { <div class="alert alert-info">"Memuat konfigurasi halaman..."</div> }.into_any()
                    } else {
                        view! { <div></div> }.into_any()
                    }
                }
                Some(sc) => {
                    let page_title = sc.title.clone();
                    let page_desc = sc.description.clone();
                    let export_csv = sc.export_csv;
                    let pivot_chart = sc.pivot_chart;
                    let slug_csv = sc.slug.clone();
                    let params = sc.params.clone();

                    view! {
                        <h1 class="page-title">{page_title}</h1>
                        {(!page_desc.trim().is_empty()).then(|| view! {
                            <p class="caption" style="color: var(--text-muted); margin-bottom: 14px;">{page_desc}</p>
                        })}

                        <div class="expander">
                            <button
                                class="expander-header"
                                on:click=move |_| set_filter_expanded.update(|v| *v = !*v)
                            >
                                <span>"🔍 Filter Parameter Pencarian"</span>
                                <span>{move || if filter_expanded.get() { "▲" } else { "▼" }}</span>
                            </button>

                            {
                                let on_search_btn = on_search.clone();
                                move || filter_expanded.get().then(|| {
                                    let params_render = params.clone();
                                    let on_search_click = on_search_btn.clone();
                                    view! {
                                        <div class="expander-body">
                                            {(!params_render.is_empty()).then(|| view! {
                                                <div class="grid-3">
                                                    {params_render.into_iter().map(|p| {
                                                        let pname_val = p.name.clone();
                                                        let pname_set = p.name.clone();
                                                        let label = p.label.clone();
                                                        let placeholder = p.placeholder.clone();
                                                        match p.param_type {
                                                            ParamType::Checkbox => {
                                                                view! {
                                                                    <div class="form-group" style="display:flex; align-items:flex-end; padding-bottom: 8px;">
                                                                        <label class="checkbox-label">
                                                                            <input
                                                                                type="checkbox"
                                                                                prop:checked=move || {
                                                                                    let v = param_values.get().get(&pname_val).cloned().unwrap_or_default();
                                                                                    v == "true" || v == "1"
                                                                                }
                                                                                on:change=move |ev| {
                                                                                    let checked = event_target_checked(&ev);
                                                                                    set_param_values.update(|m| {
                                                                                        m.insert(pname_set.clone(), if checked { "true" } else { "false" }.to_string());
                                                                                    });
                                                                                }
                                                                            />
                                                                            <span>{label}</span>
                                                                        </label>
                                                                    </div>
                                                                }.into_any()
                                                            }
                                                            ParamType::Select => {
                                                                let opts = p.options.clone();
                                                                view! {
                                                                    <div class="form-group">
                                                                        <label class="field-label">{label}</label>
                                                                        <select
                                                                            class="wms-select"
                                                                            prop:value=move || param_values.get().get(&pname_val).cloned().unwrap_or_default()
                                                                            on:change=move |ev| {
                                                                                let val = event_target_value(&ev);
                                                                                set_param_values.update(|m| {
                                                                                    m.insert(pname_set.clone(), val);
                                                                                });
                                                                            }
                                                                        >
                                                                            {opts.into_iter().map(|o| {
                                                                                view! { <option value=o.value>{o.label}</option> }
                                                                            }).collect_view()}
                                                                        </select>
                                                                    </div>
                                                                }.into_any()
                                                            }
                                                            ParamType::Number | ParamType::Date | ParamType::Text => {
                                                                let input_type = match p.param_type {
                                                                    ParamType::Number => "number",
                                                                    ParamType::Date => "date",
                                                                    _ => "text",
                                                                };
                                                                view! {
                                                                    <div class="form-group">
                                                                        <label class="field-label">{label}</label>
                                                                        <input
                                                                            type=input_type
                                                                            class="wms-input"
                                                                            placeholder=placeholder
                                                                            prop:value=move || param_values.get().get(&pname_val).cloned().unwrap_or_default()
                                                                            on:input=move |ev| {
                                                                                let val = event_target_value(&ev);
                                                                                set_param_values.update(|m| {
                                                                                    m.insert(pname_set.clone(), val);
                                                                                });
                                                                            }
                                                                        />
                                                                    </div>
                                                                }.into_any()
                                                            }
                                                        }
                                                    }).collect_view()}
                                                </div>
                                                <hr class="divider" />
                                            })}

                                            <div class="grid-filter-actions">
                                                <label class="checkbox-label">
                                                    <input
                                                        type="checkbox"
                                                        prop:checked=move || show_all.get()
                                                        on:change=move |ev| {
                                                            set_show_all.set(event_target_checked(&ev));
                                                            set_page.set(1);
                                                        }
                                                    />
                                                    <span>"Tampilkan Semua Data (Tanpa Limit)"</span>
                                                </label>

                                                <button
                                                    class="wms-btn wms-btn-primary wms-btn-full"
                                                    disabled=move || loading.get()
                                                    on:click=on_search_click
                                                >
                                                    {move || if loading.get() { "Memproses Data..." } else { "🚀 Search" }}
                                                </button>
                                            </div>
                                        </div>
                                    }
                                })
                            }
                        </div>

                        {move || exec_error.get().map(|err| view! {
                            <div class="alert alert-error">{err}</div>
                        })}

                        {move || {
                            if !has_searched.get() && result.get().is_none() {
                                if loading.get() {
                                    return view! { <div class="alert alert-info">"Memproses Data..."</div> }.into_any();
                                }
                                return view! {
                                    <div class="alert alert-info">"💡 Silakan sesuaikan parameter di atas dan klik Search untuk memuat data."</div>
                                }.into_any();
                            }

                            let Some(tbl) = result.get() else {
                                if loading.get() {
                                    return view! { <div class="alert alert-info">"Memproses Data..."</div> }.into_any();
                                }
                                return view! { <div></div> }.into_any();
                            };

                            if tbl.is_empty() {
                                return view! { <div class="alert alert-warning">"Data tidak ditemukan."</div> }.into_any();
                            }

                            let count = tbl.len();
                            let all_cols = tbl.columns.clone();
                            let slug_csv_inner = slug_csv.clone();
                            let total_pages = count.div_ceil(page_limit).max(1);

                            let paged_table = move || {
                                if show_all.get() {
                                    tbl.clone()
                                } else {
                                    let cur = page.get().clamp(1, total_pages);
                                    let start = (cur - 1) * page_limit;
                                    let end = (start + page_limit).min(tbl.rows.len());
                                    TableData {
                                        columns: tbl.columns.clone(),
                                        rows: tbl.rows[start..end].to_vec(),
                                    }
                                }
                            };

                            if !pivot_chart {
                                let tbl_csv = result.get().unwrap();
                                return view! {
                                    <div class="toolbar-row" style="margin-top: 16px;">
                                        <div class="toolbar-info">
                                            {move || if show_all.get() {
                                                view! { <span><strong>"Total Data: "</strong><code>{count}</code>" baris"</span> }.into_any()
                                            } else {
                                                view! { <span><strong>"Total Data: "</strong><code>{count}</code>" | Halaman "<strong>{page.get().clamp(1, total_pages)}</strong>" dari "<strong>{total_pages}</strong></span> }.into_any()
                                            }}
                                        </div>
                                        {export_csv.then(|| view! {
                                            <button
                                                class="wms-btn wms-btn-secondary"
                                                on:click=move |_| {
                                                    let ts = Local::now().format("%Y%m%d_%H%M%S");
                                                    let fname = format!("{slug_csv_inner}_export_{ts}.csv");
                                                    download_table_csv(&tbl_csv, &fname);
                                                }
                                            >
                                                "📥 Export CSV"
                                            </button>
                                        })}
                                    </div>
                                    {move || view! { <DataTable table=paged_table() /> }}
                                    {move || (!show_all.get() && total_pages > 1).then(|| view! {
                                        <hr class="divider" />
                                        <div class="pagination-row">
                                            <button
                                                class="wms-btn wms-btn-secondary"
                                                disabled=move || page.get() <= 1
                                                on:click=move |_| set_page.update(|p| *p = p.saturating_sub(1).max(1))
                                            >"⬅️ Sebelumnya"</button>
                                            <input
                                                type="number"
                                                class="wms-input page-jump-input"
                                                min="1"
                                                max=total_pages
                                                prop:value=move || page.get().to_string()
                                                on:change=move |ev| {
                                                    if let Ok(p) = event_target_value(&ev).parse::<usize>() {
                                                        set_page.set(p.clamp(1, total_pages));
                                                    }
                                                }
                                            />
                                            <button
                                                class="wms-btn wms-btn-secondary"
                                                disabled=move || page.get() >= total_pages
                                                on:click=move |_| set_page.update(|p| *p = (*p + 1).min(total_pages))
                                            >"Berikutnya ➡️"</button>
                                        </div>
                                    })}
                                }.into_any();
                            }

                            view! {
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

                                {
                                    let tbl_base = result.get().unwrap();
                                    let slug_csv_tab = slug_csv_inner.clone();
                                    move || (active_tab.get() == 0).then(|| {
                                        let tbl_csv = tbl_base.clone();
                                        let tbl_for_page = tbl_base.clone();
                                        let fname_prefix = slug_csv_tab.clone();
                                        view! {
                                            <div class="tab-panel">
                                                <div class="toolbar-row">
                                                    <div class="toolbar-info">
                                                        {move || if show_all.get() {
                                                            view! { <span><strong>"Total Data: "</strong><code>{count}</code>" baris"</span> }.into_any()
                                                        } else {
                                                            view! { <span><strong>"Total Data: "</strong><code>{count}</code>" | Halaman "<strong>{page.get().clamp(1, total_pages)}</strong>" dari "<strong>{total_pages}</strong></span> }.into_any()
                                                        }}
                                                    </div>
                                                    {export_csv.then(|| view! {
                                                        <button
                                                            class="wms-btn wms-btn-secondary"
                                                            on:click=move |_| {
                                                                let ts = Local::now().format("%Y%m%d_%H%M%S");
                                                                let fname = format!("{fname_prefix}_export_{ts}.csv");
                                                                download_table_csv(&tbl_csv, &fname);
                                                            }
                                                        >
                                                            "📥 Export CSV"
                                                        </button>
                                                    })}
                                                </div>
                                                {move || {
                                                    let display_tbl = if show_all.get() {
                                                        tbl_for_page.clone()
                                                    } else {
                                                        let cur = page.get().clamp(1, total_pages);
                                                        let start = (cur - 1) * page_limit;
                                                        let end = (start + page_limit).min(tbl_for_page.rows.len());
                                                        TableData {
                                                            columns: tbl_for_page.columns.clone(),
                                                            rows: tbl_for_page.rows[start..end].to_vec(),
                                                        }
                                                    };
                                                    view! { <DataTable table=display_tbl /> }
                                                }}
                                                {move || (!show_all.get() && total_pages > 1).then(|| view! {
                                                    <hr class="divider" />
                                                    <div class="pagination-row">
                                                        <button
                                                            class="wms-btn wms-btn-secondary"
                                                            disabled=move || page.get() <= 1
                                                            on:click=move |_| set_page.update(|p| *p = p.saturating_sub(1).max(1))
                                                        >"⬅️ Sebelumnya"</button>
                                                        <input
                                                            type="number"
                                                            class="wms-input page-jump-input"
                                                            min="1"
                                                            max=total_pages
                                                            prop:value=move || page.get().to_string()
                                                            on:change=move |ev| {
                                                                if let Ok(p) = event_target_value(&ev).parse::<usize>() {
                                                                    set_page.set(p.clamp(1, total_pages));
                                                                }
                                                            }
                                                        />
                                                        <button
                                                            class="wms-btn wms-btn-secondary"
                                                            disabled=move || page.get() >= total_pages
                                                            on:click=move |_| set_page.update(|p| *p = (*p + 1).min(total_pages))
                                                        >"Berikutnya ➡️"</button>
                                                    </div>
                                                })}
                                            </div>
                                        }
                                    })
                                }

                                {
                                    let cols_for_pivot = all_cols.clone();
                                    move || (active_tab.get() == 1).then(|| {
                                        let cols_a = cols_for_pivot.clone();
                                        let cols_b = cols_for_pivot.clone();
                                        let cols_c = cols_for_pivot.clone();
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
                                                                                        if !list.contains(&c_toggle) { list.push(c_toggle.clone()); }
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
                                                                                        if !list.contains(&c_toggle) { list.push(c_toggle.clone()); }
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
                                                                                        if !list.contains(&c_toggle) { list.push(c_toggle.clone()); }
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
                                                                                    set_pivot_agg_map.update(|m| { m.insert(vc_set.clone(), func); });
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
                                                                                            if !ys.contains(&c_toggle) { ys.push(c_toggle.clone()); }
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
                    }.into_any()
                }
            }}
        </div>
    }
}
