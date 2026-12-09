use crate::api::{
    admin_create_source, admin_delete_source, admin_list_sources, admin_test_source_by_id,
    admin_test_source_inline, admin_update_source,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wms_shared::{DbSourceDto, DbSourceType, TestDbSourceResponse, UpsertDbSourceRequest};

#[component]
pub fn AdminSourcesPage() -> impl IntoView {
    let (sources, set_sources) = signal::<Vec<DbSourceDto>>(Vec::new());
    let (editing_id, set_editing_id) = signal::<Option<i64>>(None);

    let (name, set_name) = signal(String::new());
    let (db_type, set_db_type) = signal(DbSourceType::Mssql);
    let (host, set_host) = signal(String::new());
    let (port, set_port) = signal("1433".to_string());
    let (database_name, set_database_name) = signal(String::new());
    let (username, set_username) = signal(String::new());
    let (password, set_password) = signal(String::new());
    let (extra_options, set_extra_options) = signal("{\"encrypt\":\"off\"}".to_string());
    let (is_active, set_is_active) = signal(true);

    let (status_msg, set_status_msg) = signal::<Option<(bool, String)>>(None);
    let (test_result, set_test_result) = signal::<Option<TestDbSourceResponse>>(None);
    let (busy, set_busy) = signal(false);

    let reload = move || {
        spawn_local(async move {
            match admin_list_sources().await {
                Ok(list) => set_sources.set(list),
                Err(e) => set_status_msg.set(Some((false, e))),
            }
        });
    };

    Effect::new(move |_| {
        reload();
    });

    let reset_form = move || {
        set_editing_id.set(None);
        set_name.set(String::new());
        set_db_type.set(DbSourceType::Mssql);
        set_host.set(String::new());
        set_port.set("1433".to_string());
        set_database_name.set(String::new());
        set_username.set(String::new());
        set_password.set(String::new());
        set_extra_options.set("{\"encrypt\":\"off\"}".to_string());
        set_is_active.set(true);
        set_test_result.set(None);
    };

    let build_req = move || UpsertDbSourceRequest {
        name: name.get(),
        db_type: db_type.get(),
        host: host.get(),
        port: port.get().trim().parse::<i64>().unwrap_or(0),
        database_name: database_name.get(),
        username: username.get(),
        password: password.get(),
        extra_options: extra_options.get(),
        is_active: is_active.get(),
    };

    let on_save = move |_| {
        if busy.get() {
            return;
        }
        set_busy.set(true);
        set_status_msg.set(None);
        let req = build_req();
        let eid = editing_id.get();
        spawn_local(async move {
            let res = match eid {
                Some(id) => admin_update_source(id, &req).await,
                None => admin_create_source(&req).await,
            };
            match res {
                Ok(_) => {
                    set_status_msg.set(Some((true, "Database source berhasil disimpan.".to_string())));
                    reset_form();
                    reload();
                }
                Err(e) => set_status_msg.set(Some((false, e))),
            }
            set_busy.set(false);
        });
    };

    let on_test_form = move |_| {
        if busy.get() {
            return;
        }
        set_busy.set(true);
        set_test_result.set(None);
        let eid = editing_id.get();
        let req = build_req();
        spawn_local(async move {
            let res = if let Some(id) = eid {
                if req.password.is_empty() {
                    admin_test_source_by_id(id).await
                } else {
                    admin_test_source_inline(&req).await
                }
            } else {
                admin_test_source_inline(&req).await
            };
            match res {
                Ok(tr) => set_test_result.set(Some(tr)),
                Err(e) => set_status_msg.set(Some((false, e))),
            }
            set_busy.set(false);
        });
    };

    view! {
        <div class="page-container">
            <h1 class="page-title">"🗄️ Database Sources & Connections"</h1>

            {move || status_msg.get().map(|(ok, msg)| {
                let cls = if ok { "alert alert-success" } else { "alert alert-error" };
                view! { <div class=cls>{msg}</div> }
            })}

            {move || test_result.get().map(|tr| {
                let cls = if tr.ok { "alert alert-success" } else { "alert alert-error" };
                view! {
                    <div class=cls>
                        {format!("{} ({} ms)", tr.message, tr.latency_ms)}
                    </div>
                }
            })}

            <div class="card">
                <div class="toolbar-row">
                    <h2 class="section-title" style="margin:0;">
                        {move || if editing_id.get().is_some() { "✏️ Edit Database Source" } else { "➕ Tambah Database Source" }}
                    </h2>
                    {move || editing_id.get().is_some().then(|| view! {
                        <button class="wms-btn wms-btn-secondary" on:click=move |_| reset_form()>
                            "Batal Edit"
                        </button>
                    })}
                </div>

                <div class="grid-3" style="margin-top: 12px;">
                    <div class="form-group">
                        <label class="field-label">"Nama Source"</label>
                        <input
                            type="text"
                            class="wms-input"
                            placeholder="Contoh: WMS Production MSSQL"
                            prop:value=move || name.get()
                            on:input=move |ev| set_name.set(event_target_value(&ev))
                        />
                    </div>

                    <div class="form-group">
                        <label class="field-label">"Tipe Database"</label>
                        <select
                            class="wms-select"
                            prop:value=move || db_type.get().as_str().to_string()
                            on:change=move |ev| {
                                let t = DbSourceType::from_str_lossy(&event_target_value(&ev));
                                let default_port = match t {
                                    DbSourceType::Mssql => "1433",
                                    DbSourceType::Postgres => "5432",
                                    DbSourceType::Oracle => "1521",
                                    DbSourceType::RestApi => "8000",
                                    DbSourceType::Sqlite => "0",
                                };
                                set_port.set(default_port.to_string());
                                set_db_type.set(t);
                            }
                        >
                            <option value="mssql">"MSSQL (SQL Server)"</option>
                            <option value="postgres">"PostgreSQL"</option>
                            <option value="sqlite">"SQLite (File)"</option>
                            <option value="rest_api">"REST API (HTTP JSON)"</option>
                            <option value="oracle">"Oracle (Opsional)"</option>
                        </select>
                    </div>

                    <div class="form-group">
                        <label class="field-label">"Host / URL"</label>
                        <input
                            type="text"
                            class="wms-input"
                            placeholder="192.168.1.10 atau http://..."
                            prop:value=move || host.get()
                            on:input=move |ev| set_host.set(event_target_value(&ev))
                        />
                    </div>

                    <div class="form-group">
                        <label class="field-label">"Port"</label>
                        <input
                            type="number"
                            class="wms-input"
                            prop:value=move || port.get()
                            on:input=move |ev| set_port.set(event_target_value(&ev))
                        />
                    </div>

                    <div class="form-group">
                        <label class="field-label">"Database Name / Path SQLite"</label>
                        <input
                            type="text"
                            class="wms-input"
                            placeholder="Nama DB atau path .db"
                            prop:value=move || database_name.get()
                            on:input=move |ev| set_database_name.set(event_target_value(&ev))
                        />
                    </div>

                    <div class="form-group">
                        <label class="field-label">"Username"</label>
                        <input
                            type="text"
                            class="wms-input"
                            prop:value=move || username.get()
                            on:input=move |ev| set_username.set(event_target_value(&ev))
                        />
                    </div>

                    <div class="form-group">
                        <label class="field-label">"Password (kosongkan saat edit jika tetap)"</label>
                        <input
                            type="password"
                            class="wms-input"
                            prop:value=move || password.get()
                            on:input=move |ev| set_password.set(event_target_value(&ev))
                        />
                    </div>

                    <div class="form-group">
                        <label class="field-label">"Extra Options (JSON)"</label>
                        <input
                            type="text"
                            class="wms-input"
                            placeholder="{\"encrypt\":\"off\"} atau {\"api_key\":\"...\"}"
                            prop:value=move || extra_options.get()
                            on:input=move |ev| set_extra_options.set(event_target_value(&ev))
                        />
                    </div>

                    <div class="form-group" style="display:flex; align-items:flex-end; padding-bottom: 8px;">
                        <label class="checkbox-label">
                            <input
                                type="checkbox"
                                prop:checked=move || is_active.get()
                                on:change=move |ev| set_is_active.set(event_target_checked(&ev))
                            />
                            <span>"Source Aktif"</span>
                        </label>
                    </div>
                </div>

                <div class="btn-row">
                    <button class="wms-btn wms-btn-secondary" disabled=move || busy.get() on:click=on_test_form>
                        "🔌 Test Connection"
                    </button>
                    <button class="wms-btn wms-btn-primary" disabled=move || busy.get() on:click=on_save>
                        "💾 Simpan Source"
                    </button>
                </div>
            </div>

            <div class="card">
                <h2 class="section-title">"Daftar Database Sources Tersimpan"</h2>
                <div class="table-container">
                    <table class="wms-table">
                        <thead>
                            <tr>
                                <th>"ID"</th>
                                <th>"Nama"</th>
                                <th>"Tipe"</th>
                                <th>"Host / URL"</th>
                                <th>"Port"</th>
                                <th>"Database"</th>
                                <th>"User"</th>
                                <th>"Status"</th>
                                <th>"Aksi"</th>
                            </tr>
                        </thead>
                        <tbody>
                            {move || sources.get().into_iter().map(|s| {
                                let s_edit = s.clone();
                                let sid_test = s.id;
                                let sid_del = s.id;
                                view! {
                                    <tr>
                                        <td>{s.id}</td>
                                        <td><strong>{s.name}</strong></td>
                                        <td><code>{s.db_type.as_str()}</code></td>
                                        <td>{s.host}</td>
                                        <td>{s.port}</td>
                                        <td>{s.database_name}</td>
                                        <td>{s.username}</td>
                                        <td>{if s.is_active { "✅ Aktif" } else { "⛔ Nonaktif" }}</td>
                                        <td class="actions-cell">
                                            <button
                                                class="wms-btn-sm wms-btn-secondary"
                                                on:click=move |_| {
                                                    set_test_result.set(None);
                                                    spawn_local(async move {
                                                        match admin_test_source_by_id(sid_test).await {
                                                            Ok(tr) => set_test_result.set(Some(tr)),
                                                            Err(e) => set_status_msg.set(Some((false, e))),
                                                        }
                                                    });
                                                }
                                            >"Test"</button>
                                            <button
                                                class="wms-btn-sm wms-btn-secondary"
                                                on:click=move |_| {
                                                    set_editing_id.set(Some(s_edit.id));
                                                    set_name.set(s_edit.name.clone());
                                                    set_db_type.set(s_edit.db_type.clone());
                                                    set_host.set(s_edit.host.clone());
                                                    set_port.set(s_edit.port.to_string());
                                                    set_database_name.set(s_edit.database_name.clone());
                                                    set_username.set(s_edit.username.clone());
                                                    set_password.set(String::new());
                                                    set_extra_options.set(s_edit.extra_options.clone());
                                                    set_is_active.set(s_edit.is_active);
                                                }
                                            >"Edit"</button>
                                            <button
                                                class="wms-btn-sm wms-btn-danger"
                                                on:click=move |_| {
                                                    spawn_local(async move {
                                                        match admin_delete_source(sid_del).await {
                                                            Ok(_) => {
                                                                set_status_msg.set(Some((true, "Source dihapus.".to_string())));
                                                                reload();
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
