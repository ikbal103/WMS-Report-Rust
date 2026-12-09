use crate::api::{
    admin_create_page, admin_delete_page, admin_list_pages, admin_list_sources, admin_preview_page,
    admin_update_page,
};
use crate::components::bootstrap_table::BootstrapTable;
use chrono::Local;
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::collections::BTreeMap;
use wms_shared::{
    DbSourceDto, PageParamConfigDto, ParamSelectOption, ParamType, PreviewStoredPageRequest,
    StoredPageDto, TableData, UpsertStoredPageRequest,
};

fn param_type_str(pt: &ParamType) -> &'static str {
    match pt {
        ParamType::Text => "text",
        ParamType::Number => "number",
        ParamType::Date => "date",
        ParamType::Select => "select",
        ParamType::Checkbox => "checkbox",
    }
}

fn parse_param_type(s: &str) -> ParamType {
    match s {
        "number" => ParamType::Number,
        "date" => ParamType::Date,
        "select" => ParamType::Select,
        "checkbox" => ParamType::Checkbox,
        _ => ParamType::Text,
    }
}

fn options_to_text(opts: &[ParamSelectOption]) -> String {
    opts.iter()
        .map(|o| {
            if o.value == o.label {
                o.value.clone()
            } else {
                format!("{}:{}", o.value, o.label)
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn sanitize_options_text(raw: &str) -> String {
    raw.chars()
        .filter(|c| !matches!(c, ',' | ':' | ';'))
        .collect()
}

fn sanitize_options_input(raw: &str) -> String {
    raw.chars()
        .filter(|c| !matches!(c, ',' | ':' | ';' | ' '))
        .collect()
}

fn parse_options_text(raw: &str) -> Vec<ParamSelectOption> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|item| {
            if let Some((v, l)) = item.split_once(':') {
                ParamSelectOption {
                    value: sanitize_options_text(v).trim().to_string(),
                    label: sanitize_options_text(l).trim().to_string(),
                }
            } else {
                let clean = sanitize_options_text(item);
                ParamSelectOption {
                    value: clean.clone(),
                    label: clean,
                }
            }
        })
        .collect()
}

/// Page Builder: tambah/edit halaman laporan via form input dan simpan ke database.
#[component]
pub fn AdminPagesPage(on_pages_changed: Callback<()>) -> impl IntoView {
    let (pages, set_pages) = signal::<Vec<StoredPageDto>>(Vec::new());
    let (sources, set_sources) = signal::<Vec<DbSourceDto>>(Vec::new());
    let (editing_id, set_editing_id) = signal::<Option<i64>>(None);

    let (folder_name, set_folder_name) = signal("modules".to_string());
    let (title, set_title) = signal(String::new());
    let (slug, set_slug) = signal(String::new());
    let (description, set_description) = signal(String::new());
    let (source_id, set_source_id) = signal::<Option<i64>>(None);
    let (query_sql, set_query_sql) = signal(String::new());
    let (params, set_params) = signal::<Vec<PageParamConfigDto>>(Vec::new());
    let (export_csv, set_export_csv) = signal(true);
    let (pivot_chart, set_pivot_chart) = signal(false);
    let (is_active, set_is_active) = signal(true);

    let (status_msg, set_status_msg) = signal::<Option<(bool, String)>>(None);
    let (preview_table, set_preview_table) = signal::<Option<TableData>>(None);
    let (preview_inputs, set_preview_inputs) = signal::<BTreeMap<String, String>>(BTreeMap::new());
    let (preview_expanded, set_preview_expanded) = signal(true);
    let (preview_show_all, set_preview_show_all) = signal(true);
    let (busy, set_busy) = signal(false);

    let reload = move || {
        spawn_local(async move {
            match admin_list_pages().await {
                Ok(list) => set_pages.set(list),
                Err(e) => set_status_msg.set(Some((false, e))),
            }
            if let Ok(slist) = admin_list_sources().await {
                if editing_id.get_untracked().is_none() && source_id.get_untracked().is_none() {
                    if let Some(first) = slist.first() {
                        set_source_id.set(Some(first.id));
                    }
                }
                set_sources.set(slist);
            }
        });
    };

    Effect::new(move |_| {
        reload();
    });

    let reset_form = move || {
        set_editing_id.set(None);
        set_folder_name.set("modules".to_string());
        set_title.set(String::new());
        set_slug.set(String::new());
        set_description.set(String::new());
        set_query_sql.set(String::new());
        set_params.set(Vec::new());
        set_export_csv.set(true);
        set_pivot_chart.set(false);
        set_is_active.set(true);
        set_preview_table.set(None);
        set_preview_inputs.set(BTreeMap::new());
        if let Some(first) = sources.get_untracked().first() {
            set_source_id.set(Some(first.id));
        }
    };

    let on_add_param = move |_| {
        set_params.update(|list| {
            let idx = list.len() + 1;
            list.push(PageParamConfigDto {
                name: format!("param_{idx}"),
                label: format!("Parameter {idx}"),
                param_type: ParamType::Text,
                default_value: String::new(),
                placeholder: String::new(),
                required: false,
                optional_sql: String::new(),
                in_list: false,
                options: Vec::new(),
            });
        });
    };

    let on_save = move |_| {
        if busy.get() {
            return;
        }
        set_busy.set(true);
        set_status_msg.set(None);
        let req = UpsertStoredPageRequest {
            folder_name: folder_name.get(),
            slug: slug.get(),
            title: title.get(),
            description: description.get(),
            source_id: source_id.get(),
            query_sql: query_sql.get(),
            params: params.get(),
            export_csv: export_csv.get(),
            pivot_chart: pivot_chart.get(),
            is_active: is_active.get(),
        };
        let eid = editing_id.get();
        spawn_local(async move {
            let res = match eid {
                Some(id) => admin_update_page(id, &req).await,
                None => admin_create_page(&req).await,
            };
            match res {
                Ok(saved) => {
                    set_status_msg.set(Some((
                        true,
                        format!(
                            "Halaman '{}' ({}/{}) tersimpan ke database.",
                            saved.title, saved.folder_name, saved.slug
                        ),
                    )));
                    reset_form();
                    reload();
                    on_pages_changed.run(());
                }
                Err(e) => set_status_msg.set(Some((false, e))),
            }
            set_busy.set(false);
        });
    };

    let on_preview = move |_| {
        if busy.get() {
            return;
        }
        set_busy.set(true);
        set_status_msg.set(None);
        set_preview_table.set(None);
        let p_list = params.get();
        let entered = preview_inputs.get();
        let today = Local::now().format("%Y-%m-%d").to_string();
        let mut defaults = BTreeMap::new();
        for p in &p_list {
            let chosen = entered
                .get(&p.name)
                .cloned()
                .unwrap_or_else(|| p.default_value.clone());
            let val = if p.param_type == ParamType::Date
                && chosen.trim().is_empty()
                && p.optional_sql.trim().is_empty()
            {
                today.clone()
            } else {
                chosen
            };
            defaults.insert(p.name.clone(), val);
        }
        let req = PreviewStoredPageRequest {
            source_id: source_id.get(),
            query_sql: query_sql.get(),
            params: p_list,
            input_values: defaults,
        };
        spawn_local(async move {
            match admin_preview_page(&req).await {
                Ok(resp) => {
                    set_status_msg.set(Some((
                        true,
                        format!("Test query berhasil ({} baris).", resp.row_count),
                    )));
                    set_preview_table.set(Some(resp.table));
                }
                Err(e) => set_status_msg.set(Some((false, e))),
            }
            set_busy.set(false);
        });
    };

    view! {
        <div class="page-container">
            <h1 class="page-title">"📝 Page Builder (Simpan ke Database)"</h1>

            {move || status_msg.get().map(|(ok, msg)| {
                let cls = if ok { "alert alert-success" } else { "alert alert-error" };
                view! { <div class=cls>{msg}</div> }
            })}

            <div class="card">
                <div class="toolbar-row">
                    <h2 class="section-title" style="margin:0;">
                        {move || if editing_id.get().is_some() { "✏️ Edit Halaman" } else { "➕ Buat Halaman Baru" }}
                    </h2>
                    {move || editing_id.get().is_some().then(|| view! {
                        <button class="wms-btn wms-btn-secondary" on:click=move |_| reset_form()>
                            "Batal Edit"
                        </button>
                    })}
                </div>

                <div class="grid-3" style="margin-top: 12px;">
                    <div class="form-group">
                        <label class="field-label">"Folder Menu"</label>
                        <input
                            type="text"
                            class="wms-input"
                            placeholder="modules / mobile-modules / oss / ..."
                            prop:value=move || folder_name.get()
                            on:input=move |ev| set_folder_name.set(event_target_value(&ev))
                        />
                        <div class="preset-row">
                            <button type="button" class="wms-btn-xs" on:click=move |_| set_folder_name.set("modules".to_string())>"modules"</button>
                            <button type="button" class="wms-btn-xs" on:click=move |_| set_folder_name.set("mobile-modules".to_string())>"mobile-modules"</button>
                            <button type="button" class="wms-btn-xs" on:click=move |_| set_folder_name.set("oss".to_string())>"oss"</button>
                        </div>
                    </div>

                    <div class="form-group">
                        <label class="field-label">"Judul Halaman (Title)"</label>
                        <input
                            type="text"
                            class="wms-input"
                            placeholder="Contoh: 📦 Cek DO Harian"
                            prop:value=move || title.get()
                            on:input=move |ev| set_title.set(event_target_value(&ev))
                        />
                    </div>

                    <div class="form-group">
                        <label class="field-label">"Slug URL (kosongkan untuk otomatis)"</label>
                        <input
                            type="text"
                            class="wms-input"
                            placeholder="cek-do-harian"
                            prop:value=move || slug.get()
                            on:input=move |ev| set_slug.set(event_target_value(&ev))
                        />
                    </div>

                    <div class="form-group">
                        <label class="field-label">"Database Source"</label>
                        <select
                            class="wms-select"
                            prop:value=move || source_id.get().map(|v| v.to_string()).unwrap_or_default()
                            on:change=move |ev| {
                                let v = event_target_value(&ev);
                                set_source_id.set(v.parse::<i64>().ok());
                            }
                        >
                            <option value="">"Default MSSQL (.env)"</option>
                            {move || sources.get().into_iter().map(|s| {
                                let label = format!("{} [{}]", s.name, s.db_type.as_str());
                                view! { <option value=s.id.to_string()>{label}</option> }
                            }).collect_view()}
                        </select>
                    </div>

                    <div class="form-group" style="grid-column: span 2;">
                        <label class="field-label">"Deskripsi (Opsional)"</label>
                        <input
                            type="text"
                            class="wms-input"
                            placeholder="Keterangan singkat di atas form pencarian"
                            prop:value=move || description.get()
                            on:input=move |ev| set_description.set(event_target_value(&ev))
                        />
                    </div>
                </div>

                <div class="btn-row" style="margin-bottom: 14px;">
                    <label class="checkbox-label">
                        <input type="checkbox" prop:checked=move || export_csv.get() on:change=move |ev| set_export_csv.set(event_target_checked(&ev)) />
                        <span>"Aktifkan Export CSV"</span>
                    </label>
                    <label class="checkbox-label">
                        <input type="checkbox" prop:checked=move || pivot_chart.get() on:change=move |ev| set_pivot_chart.set(event_target_checked(&ev)) />
                        <span>"Aktifkan Pivot Table & Grafik"</span>
                    </label>
                    <label class="checkbox-label">
                        <input type="checkbox" prop:checked=move || is_active.get() on:change=move |ev| set_is_active.set(event_target_checked(&ev)) />
                        <span>"Halaman Aktif"</span>
                    </label>
                </div>

                // Parameter Builder
                <div class="toolbar-row">
                    <h3 class="sub-heading" style="margin:0;">"Parameter Input (gunakan :nama_param atau {{nama_param}} di SQL)"</h3>
                    <button type="button" class="wms-btn wms-btn-secondary" on:click=on_add_param>
                        "+ Tambah Parameter"
                    </button>
                </div>

                <div class="param-list">
                    {move || params.get().into_iter().enumerate().map(|(idx, p)| {
                        let opts_str = options_to_text(&p.options);
                        view! {
                            <div class="param-card">
                                <div class="param-grid">
                                    <div class="form-group">
                                        <label class="field-label">"Nama (:param)"</label>
                                        <input
                                            type="text"
                                            class="wms-input"
                                            prop:value=p.name.clone()
                                            on:input=move |ev| {
                                                let v = event_target_value(&ev);
                                                set_params.update(|list| {
                                                    if let Some(item) = list.get_mut(idx) {
                                                        item.name = v;
                                                    }
                                                });
                                            }
                                        />
                                    </div>
                                    <div class="form-group">
                                        <label class="field-label">"Label UI"</label>
                                        <input
                                            type="text"
                                            class="wms-input"
                                            prop:value=p.label.clone()
                                            on:input=move |ev| {
                                                let v = event_target_value(&ev);
                                                set_params.update(|list| {
                                                    if let Some(item) = list.get_mut(idx) {
                                                        item.label = v;
                                                    }
                                                });
                                            }
                                        />
                                    </div>
                                    <div class="form-group">
                                        <label class="field-label">"Tipe"</label>
                                        <select
                                            class="wms-select"
                                            prop:value=param_type_str(&p.param_type)
                                            on:change=move |ev| {
                                                let pt = parse_param_type(&event_target_value(&ev));
                                                set_params.update(|list| {
                                                    if let Some(item) = list.get_mut(idx) {
                                                        item.param_type = pt;
                                                    }
                                                });
                                            }
                                        >
                                            <option value="text">"Text"</option>
                                            <option value="number">"Number"</option>
                                            <option value="date">"Date"</option>
                                            <option value="select">"Select (Dropdown)"</option>
                                            <option value="checkbox">"Checkbox"</option>
                                        </select>
                                    </div>
                                    <div class="form-group">
                                        <label class="field-label">"Nilai Default"</label>
                                        <input
                                            type=match p.param_type {
                                                ParamType::Date => "date",
                                                ParamType::Number => "number",
                                                _ => "text",
                                            }
                                            class="wms-input"
                                            placeholder=if p.param_type == ParamType::Date { "YYYY-MM-DD" } else { "" }
                                            prop:value=p.default_value.clone()
                                            on:input=move |ev| {
                                                let v = event_target_value(&ev);
                                                set_params.update(|list| {
                                                    if let Some(item) = list.get_mut(idx) {
                                                        item.default_value = v;
                                                    }
                                                });
                                            }
                                        />
                                    </div>
                                    <div class="form-group">
                                        <label class="field-label">"Optional SQL (untuk {{nama}})"</label>
                                        <input
                                            type="text"
                                            class="wms-input"
                                            placeholder="and prod_code = :sku"
                                            prop:value=p.optional_sql.clone()
                                            on:input=move |ev| {
                                                let v = event_target_value(&ev);
                                                set_params.update(|list| {
                                                    if let Some(item) = list.get_mut(idx) {
                                                        item.optional_sql = v;
                                                    }
                                                });
                                            }
                                        />
                                    </div>
                                    <div class="form-group">
                                        <label class="field-label">"Opsi Select (koma)"</label>
                                        <input
                                            type="text"
                                            class="wms-input"
                                            placeholder="40:DCMMART, ALL:Semua"
                                            title="Pemisah antar opsi pakai koma, pemisah nilai:label pakai titik dua. Karakter koma, titik dua, titik koma, dan spasi tidak diizinkan di dalam teks opsi."
                                            prop:value=opts_str
                                            on:input=move |ev| {
                                                // Karakter khusus ( , : ; dan spasi) disaring:
                                                // koma tetap sebagai pemisah opsi, titik dua sebagai
                                                // pemisah nilai:label, sisanya dibersihkan otomatis.
                                                let raw = event_target_value(&ev);
                                                let cleaned: String = raw
                                                    .chars()
                                                    .filter(|c| match c {
                                                        ',' | ':' => true,
                                                        ';' | ' ' => false,
                                                        _ => true,
                                                    })
                                                    .collect();
                                                let parsed = parse_options_text(&cleaned);
                                                set_params.update(|list| {
                                                    if let Some(item) = list.get_mut(idx) {
                                                        item.options = parsed;
                                                    }
                                                });
                                            }
                                            on:blur=move |ev| {
                                                // Sanitasi akhir: pastikan tidak ada spasi/special char
                                                // yang terselip di dalam tiap opsi.
                                                let v = event_target_value(&ev);
                                                let clean = options_to_text(&parse_options_text(&sanitize_options_input(&v)));
                                                set_params.update(|list| {
                                                    if let Some(item) = list.get_mut(idx) {
                                                        item.options = parse_options_text(&clean);
                                                    }
                                                });
                                            }
                                        />
                                        <div class="field-hint">
                                            "Koma = pemisah opsi, titik dua = pemisah nilai:label. Special karakter (koma/spasi/;/) di dalam opsi tidak diizinkan."
                                        </div>
                                    </div>
                                </div>
                                <div class="toolbar-row" style="margin-bottom:0;">
                                    <div class="btn-row">
                                        <label class="checkbox-label">
                                            <input
                                                type="checkbox"
                                                prop:checked=p.required
                                                on:change=move |ev| {
                                                    let c = event_target_checked(&ev);
                                                    set_params.update(|list| {
                                                        if let Some(item) = list.get_mut(idx) {
                                                            item.required = c;
                                                        }
                                                    });
                                                }
                                            />
                                            <span>"Wajib diisi"</span>
                                        </label>
                                        <label class="checkbox-label">
                                            <input
                                                type="checkbox"
                                                prop:checked=p.in_list
                                                on:change=move |ev| {
                                                    let c = event_target_checked(&ev);
                                                    set_params.update(|list| {
                                                        if let Some(item) = list.get_mut(idx) {
                                                            item.in_list = c;
                                                        }
                                                    });
                                                }
                                            />
                                            <span>"Multi-value IN (...)"</span>
                                        </label>
                                    </div>
                                    <button
                                        type="button"
                                        class="wms-btn-sm wms-btn-danger"
                                        on:click=move |_| {
                                            set_params.update(|list| {
                                                if idx < list.len() {
                                                    list.remove(idx);
                                                }
                                            });
                                        }
                                    >
                                        "Hapus Parameter"
                                    </button>
                                </div>
                            </div>
                        }
                    }).collect_view()}
                </div>

                <div class="form-group" style="margin-top: 14px;">
                    <label class="field-label">"Query SQL / Endpoint REST API"</label>
                    <textarea
                        class="wms-textarea code-editor"
                        rows="10"
                        placeholder="select top 100 * from inv_prod_whs with(nolock) where whs_code = :wh_code"
                        prop:value=move || query_sql.get()
                        on:input=move |ev| set_query_sql.set(event_target_value(&ev))
                    ></textarea>
                </div>

                // Preview tampilan Filter Parameter Pencarian (sama seperti halaman hasil)
                <div class="expander" style="margin-top: 14px;">
                    <button
                        type="button"
                        class="expander-header"
                        on:click=move |_| set_preview_expanded.update(|v| *v = !*v)
                    >
                        <span>"🔍 Filter Parameter Pencarian"</span>
                        <span>{move || if preview_expanded.get() { "▲" } else { "▼" }}</span>
                    </button>

                    {
                        let on_preview_btn = on_preview.clone();
                        move || preview_expanded.get().then(|| {
                            let p_render = params.get();
                            let on_preview_click = on_preview_btn.clone();
                            view! {
                                <div class="expander-body">
                                    {(!p_render.is_empty()).then(|| view! {
                                        // Lebar kolom filter dibuat dinamis (auto-fit)
                                        <div class="grid-filter-auto">
                                            {p_render.into_iter().map(|p| {
                                                let pname_val = p.name.clone();
                                                let pname_set = p.name.clone();
                                                let def_val = p.default_value.clone();
                                                let lbl = if p.label.trim().is_empty() { p.name.clone() } else { p.label.clone() };
                                                match p.param_type {
                                                    ParamType::Checkbox => view! {
                                                        <div class="form-group" style="display:flex; align-items:flex-end; padding-bottom: 8px;">
                                                            <label class="checkbox-label">
                                                                <input
                                                                    type="checkbox"
                                                                    prop:checked=move || {
                                                                        let v = preview_inputs.get().get(&pname_val).cloned().unwrap_or_else(|| def_val.clone());
                                                                        v == "true" || v == "1"
                                                                    }
                                                                    on:change=move |ev| {
                                                                        let c = event_target_checked(&ev);
                                                                        set_preview_inputs.update(|m| {
                                                                            m.insert(pname_set.clone(), if c { "true" } else { "false" }.to_string());
                                                                        });
                                                                    }
                                                                />
                                                                <span>{lbl}</span>
                                                            </label>
                                                        </div>
                                                    }.into_any(),
                                                    ParamType::Select => {
                                                        let opts = p.options.clone();
                                                        view! {
                                                            <div class="form-group">
                                                                <label class="field-label">{lbl}</label>
                                                                <select
                                                                    class="wms-select"
                                                                    prop:value=move || preview_inputs.get().get(&pname_val).cloned().unwrap_or_else(|| def_val.clone())
                                                                    on:change=move |ev| {
                                                                        let v = event_target_value(&ev);
                                                                        set_preview_inputs.update(|m| {
                                                                            m.insert(pname_set.clone(), v);
                                                                        });
                                                                    }
                                                                >
                                                                    {opts.into_iter().map(|o| view! {
                                                                        <option value=o.value>{o.label}</option>
                                                                    }).collect_view()}
                                                                </select>
                                                            </div>
                                                        }.into_any()
                                                    }
                                                    ParamType::Number | ParamType::Date | ParamType::Text => {
                                                        let itype = match p.param_type {
                                                            ParamType::Number => "number",
                                                            ParamType::Date => "date",
                                                            _ => "text",
                                                        };
                                                        view! {
                                                            <div class="form-group">
                                                                <label class="field-label">{lbl}</label>
                                                                <input
                                                                    type=itype
                                                                    class="wms-input"
                                                                    placeholder=p.placeholder.clone()
                                                                    prop:value=move || preview_inputs.get().get(&pname_val).cloned().unwrap_or_else(|| def_val.clone())
                                                                    on:input=move |ev| {
                                                                        let v = event_target_value(&ev);
                                                                        set_preview_inputs.update(|m| {
                                                                            m.insert(pname_set.clone(), v);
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
                                                prop:checked=move || preview_show_all.get()
                                                on:change=move |ev| set_preview_show_all.set(event_target_checked(&ev))
                                            />
                                            <span>"Tampilkan Semua Data (Tanpa Limit)"</span>
                                        </label>

                                        <button
                                            type="button"
                                            class="wms-btn wms-btn-primary wms-btn-full"
                                            disabled=move || busy.get()
                                            on:click=on_preview_click
                                        >
                                            {move || if busy.get() { "Memproses Query..." } else { "🚀 Search" }}
                                        </button>
                                    </div>
                                </div>
                            }
                        })
                    }
                </div>

                <div class="btn-row">
                    <button class="wms-btn wms-btn-primary" disabled=move || busy.get() on:click=on_save>
                        "💾 Simpan Halaman ke Database"
                    </button>
                </div>

                {move || preview_table.get().map(|tbl| view! {
                    <div style="margin-top: 16px;">
                        <h3 class="sub-heading">"Preview Hasil Query:"</h3>
                        <BootstrapTable table=tbl />
                    </div>
                })}
            </div>

            <div class="card">
                <h2 class="section-title">"Daftar Halaman Tersimpan di Database"</h2>
                <div class="table-container">
                    <table class="wms-table">
                        <thead>
                            <tr>
                                <th>"ID"</th>
                                <th>"Folder"</th>
                                <th>"Judul"</th>
                                <th>"Slug"</th>
                                <th>"Database Source"</th>
                                <th>"Parameter"</th>
                                <th>"Pivot/Chart"</th>
                                <th>"Status"</th>
                                <th>"Aksi"</th>
                            </tr>
                        </thead>
                        <tbody>
                            {move || pages.get().into_iter().map(|pg| {
                                let pg_edit = pg.clone();
                                let pid_del = pg.id;
                                let pnames = pg.params.iter().map(|p| p.name.clone()).collect::<Vec<_>>().join(", ");
                                let src_lbl = if pg.source_name.is_empty() {
                                    "Default MSSQL (.env)".to_string()
                                } else {
                                    pg.source_name.clone()
                                };
                                view! {
                                    <tr>
                                        <td>{pg.id}</td>
                                        <td><code>{pg.folder_name}</code></td>
                                        <td><strong>{pg.title}</strong></td>
                                        <td><code>{pg.slug}</code></td>
                                        <td>{src_lbl}</td>
                                        <td>{pnames}</td>
                                        <td>{if pg.pivot_chart { "✅" } else { "-" }}</td>
                                        <td>{if pg.is_active { "✅ Aktif" } else { "⛔ Nonaktif" }}</td>
                                        <td class="actions-cell">
                                            <button
                                                class="wms-btn-sm wms-btn-secondary"
                                                on:click=move |_| {
                                                    set_editing_id.set(Some(pg_edit.id));
                                                    set_folder_name.set(pg_edit.folder_name.clone());
                                                    set_title.set(pg_edit.title.clone());
                                                    set_slug.set(pg_edit.slug.clone());
                                                    set_description.set(pg_edit.description.clone());
                                                    set_source_id.set(pg_edit.source_id);
                                                    set_query_sql.set(pg_edit.query_sql.clone());
                                                    set_params.set(pg_edit.params.clone());
                                                    set_export_csv.set(pg_edit.export_csv);
                                                    set_pivot_chart.set(pg_edit.pivot_chart);
                                                    set_is_active.set(pg_edit.is_active);
                                                    set_preview_table.set(None);
                                                }
                                            >"Edit"</button>
                                            <button
                                                class="wms-btn-sm wms-btn-danger"
                                                on:click=move |_| {
                                                    spawn_local(async move {
                                                        match admin_delete_page(pid_del).await {
                                                            Ok(_) => {
                                                                set_status_msg.set(Some((true, "Halaman dihapus.".to_string())));
                                                                reload();
                                                                on_pages_changed.run(());
                                                            }
                                                            Err(e) => set_status_msg.set(Some((false, e))),
                                                        }
                                                    });
                                                }
                                            >"Hapus"</button>
                                        </td>
                                    </tr>
                                }
                            }).collect_view()}
                        </tbody>
                    </table>
                </div>
            </div>
        </div>
    }
}
