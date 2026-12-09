use crate::api::{
    admin_create_role, admin_delete_role, admin_list_permission_pages, admin_list_roles,
    admin_update_role,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wms_shared::{PermissionPageOption, RoleDto, UpsertRoleRequest};

#[component]
pub fn AdminRolesPage() -> impl IntoView {
    let (roles, set_roles) = signal::<Vec<RoleDto>>(Vec::new());
    let (page_options, set_page_options) = signal::<Vec<PermissionPageOption>>(Vec::new());
    let (editing_id, set_editing_id) = signal::<Option<i64>>(None);

    let (name, set_name) = signal(String::new());
    let (description, set_description) = signal(String::new());
    let (is_admin, set_is_admin) = signal(false);
    let (can_manage_users, set_can_manage_users) = signal(false);
    let (can_manage_roles, set_can_manage_roles) = signal(false);
    let (can_manage_sources, set_can_manage_sources) = signal(false);
    let (can_manage_pages, set_can_manage_pages) = signal(false);
    let (allowed_pages, set_allowed_pages) = signal::<Vec<String>>(Vec::new());

    let (status_msg, set_status_msg) = signal::<Option<(bool, String)>>(None);
    let (busy, set_busy) = signal(false);

    let reload = move || {
        spawn_local(async move {
            match admin_list_roles().await {
                Ok(list) => set_roles.set(list),
                Err(e) => set_status_msg.set(Some((false, e))),
            }
            if let Ok(opts) = admin_list_permission_pages().await {
                set_page_options.set(opts);
            }
        });
    };

    Effect::new(move |_| {
        reload();
    });

    let reset_form = move || {
        set_editing_id.set(None);
        set_name.set(String::new());
        set_description.set(String::new());
        set_is_admin.set(false);
        set_can_manage_users.set(false);
        set_can_manage_roles.set(false);
        set_can_manage_sources.set(false);
        set_can_manage_pages.set(false);
        set_allowed_pages.set(Vec::new());
    };

    let on_save = move |_| {
        if busy.get() {
            return;
        }
        set_busy.set(true);
        set_status_msg.set(None);
        let req = UpsertRoleRequest {
            name: name.get(),
            description: description.get(),
            is_admin: is_admin.get(),
            can_manage_users: can_manage_users.get(),
            can_manage_roles: can_manage_roles.get(),
            can_manage_sources: can_manage_sources.get(),
            can_manage_pages: can_manage_pages.get(),
            allowed_pages: allowed_pages.get(),
        };
        let eid = editing_id.get();
        spawn_local(async move {
            let res = match eid {
                Some(id) => admin_update_role(id, &req).await,
                None => admin_create_role(&req).await,
            };
            match res {
                Ok(_) => {
                    set_status_msg.set(Some((true, "Role berhasil disimpan.".to_string())));
                    reset_form();
                    reload();
                }
                Err(e) => set_status_msg.set(Some((false, e))),
            }
            set_busy.set(false);
        });
    };

    view! {
        <div class="page-container">
            <h1 class="page-title">"🛡️ Role & Permission Management"</h1>

            {move || status_msg.get().map(|(ok, msg)| {
                let cls = if ok { "alert alert-success" } else { "alert alert-error" };
                view! { <div class=cls>{msg}</div> }
            })}

            <div class="card">
                <div class="toolbar-row">
                    <h2 class="section-title" style="margin:0;">
                        {move || if editing_id.get().is_some() { "✏️ Edit Role" } else { "➕ Tambah Role Baru" }}
                    </h2>
                    {move || editing_id.get().is_some().then(|| view! {
                        <button class="wms-btn wms-btn-secondary" on:click=move |_| reset_form()>
                            "Batal Edit"
                        </button>
                    })}
                </div>

                <div class="grid-2" style="margin-top: 12px;">
                    <div class="form-group">
                        <label class="field-label">"Nama Role"</label>
                        <input
                            type="text"
                            class="wms-input"
                            placeholder="Contoh: supervisor"
                            prop:value=move || name.get()
                            on:input=move |ev| set_name.set(event_target_value(&ev))
                        />
                    </div>
                    <div class="form-group">
                        <label class="field-label">"Deskripsi"</label>
                        <input
                            type="text"
                            class="wms-input"
                            prop:value=move || description.get()
                            on:input=move |ev| set_description.set(event_target_value(&ev))
                        />
                    </div>
                </div>

                <div class="form-group">
                    <label class="field-label">"Hak Akses Admin"</label>
                    <div class="chip-group">
                        <label class="chip-option">
                            <input type="checkbox" prop:checked=move || is_admin.get() on:change=move |ev| set_is_admin.set(event_target_checked(&ev)) />
                            <span>"Full Admin (Semua Akses)"</span>
                        </label>
                        <label class="chip-option">
                            <input type="checkbox" prop:checked=move || can_manage_pages.get() on:change=move |ev| set_can_manage_pages.set(event_target_checked(&ev)) />
                            <span>"Kelola Pages"</span>
                        </label>
                        <label class="chip-option">
                            <input type="checkbox" prop:checked=move || can_manage_sources.get() on:change=move |ev| set_can_manage_sources.set(event_target_checked(&ev)) />
                            <span>"Kelola DB Sources"</span>
                        </label>
                        <label class="chip-option">
                            <input type="checkbox" prop:checked=move || can_manage_users.get() on:change=move |ev| set_can_manage_users.set(event_target_checked(&ev)) />
                            <span>"Kelola Users"</span>
                        </label>
                        <label class="chip-option">
                            <input type="checkbox" prop:checked=move || can_manage_roles.get() on:change=move |ev| set_can_manage_roles.set(event_target_checked(&ev)) />
                            <span>"Kelola Roles"</span>
                        </label>
                    </div>
                </div>

                <div class="form-group">
                    <label class="field-label">"Halaman yang Diizinkan"</label>
                    <div class="chip-group">
                        <label class="chip-option">
                            <input
                                type="checkbox"
                                prop:checked=move || allowed_pages.get().iter().any(|p| p == "*")
                                on:change=move |ev| {
                                    let checked = event_target_checked(&ev);
                                    set_allowed_pages.update(|list| {
                                        if checked {
                                            if !list.iter().any(|p| p == "*") {
                                                list.push("*".to_string());
                                            }
                                        } else {
                                            list.retain(|p| p != "*");
                                        }
                                    });
                                }
                            />
                            <span><strong>"* (Semua Halaman)"</strong></span>
                        </label>

                        {move || page_options.get().into_iter().map(|opt| {
                            let k_check = opt.key.clone();
                            let k_toggle = opt.key.clone();
                            let lbl = format!("[{}] {}", opt.folder_name, opt.title);
                            view! {
                                <label class="chip-option">
                                    <input
                                        type="checkbox"
                                        prop:checked=move || allowed_pages.get().contains(&k_check)
                                        on:change=move |ev| {
                                            let checked = event_target_checked(&ev);
                                            set_allowed_pages.update(|list| {
                                                if checked {
                                                    if !list.contains(&k_toggle) {
                                                        list.push(k_toggle.clone());
                                                    }
                                                } else {
                                                    list.retain(|x| x != &k_toggle);
                                                }
                                            });
                                        }
                                    />
                                    <span>{lbl}</span>
                                </label>
                            }
                        }).collect_view()}
                    </div>
                </div>

                <button class="wms-btn wms-btn-primary" disabled=move || busy.get() on:click=on_save>
                    "💾 Simpan Role"
                </button>
            </div>

            <div class="card">
                <h2 class="section-title">"Daftar Role"</h2>
                <div class="table-container">
                    <table class="wms-table">
                        <thead>
                            <tr>
                                <th>"ID"</th>
                                <th>"Role"</th>
                                <th>"Deskripsi"</th>
                                <th>"Admin"</th>
                                <th>"Izin Halaman"</th>
                                <th>"Aksi"</th>
                            </tr>
                        </thead>
                        <tbody>
                            {move || roles.get().into_iter().map(|r| {
                                let r_edit = r.clone();
                                let rid_del = r.id;
                                let pages_str = r.allowed_pages.join(", ");
                                view! {
                                    <tr>
                                        <td>{r.id}</td>
                                        <td><strong>{r.name}</strong></td>
                                        <td>{r.description}</td>
                                        <td>{if r.is_admin { "✅ Full" } else { "-" }}</td>
                                        <td>{pages_str}</td>
                                        <td class="actions-cell">
                                            <button
                                                class="wms-btn-sm wms-btn-secondary"
                                                on:click=move |_| {
                                                    set_editing_id.set(Some(r_edit.id));
                                                    set_name.set(r_edit.name.clone());
                                                    set_description.set(r_edit.description.clone());
                                                    set_is_admin.set(r_edit.is_admin);
                                                    set_can_manage_users.set(r_edit.can_manage_users);
                                                    set_can_manage_roles.set(r_edit.can_manage_roles);
                                                    set_can_manage_sources.set(r_edit.can_manage_sources);
                                                    set_can_manage_pages.set(r_edit.can_manage_pages);
                                                    set_allowed_pages.set(r_edit.allowed_pages.clone());
                                                }
                                            >"Edit"</button>
                                            <button
                                                class="wms-btn-sm wms-btn-danger"
                                                on:click=move |_| {
                                                    spawn_local(async move {
                                                        match admin_delete_role(rid_del).await {
                                                            Ok(_) => {
                                                                set_status_msg.set(Some((true, "Role dihapus.".to_string())));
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
