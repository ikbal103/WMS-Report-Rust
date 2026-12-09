use crate::api::{
    admin_create_user, admin_delete_user, admin_list_roles, admin_list_users, admin_update_user,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wms_shared::{RoleDto, UpsertUserRequest, UserDto};

#[component]
pub fn AdminUsersPage() -> impl IntoView {
    let (users, set_users) = signal::<Vec<UserDto>>(Vec::new());
    let (roles, set_roles) = signal::<Vec<RoleDto>>(Vec::new());
    let (editing_id, set_editing_id) = signal::<Option<i64>>(None);

    let (username, set_username) = signal(String::new());
    let (full_name, set_full_name) = signal(String::new());
    let (password, set_password) = signal(String::new());
    let (role_id, set_role_id) = signal(1i64);
    let (is_active, set_is_active) = signal(true);

    let (status_msg, set_status_msg) = signal::<Option<(bool, String)>>(None);
    let (busy, set_busy) = signal(false);

    let reload = move || {
        spawn_local(async move {
            match admin_list_users().await {
                Ok(list) => set_users.set(list),
                Err(e) => set_status_msg.set(Some((false, e))),
            }
            if let Ok(rlist) = admin_list_roles().await {
                if editing_id.get_untracked().is_none() {
                    if let Some(first) = rlist.first() {
                        set_role_id.set(first.id);
                    }
                }
                set_roles.set(rlist);
            }
        });
    };

    Effect::new(move |_| {
        reload();
    });

    let reset_form = move || {
        set_editing_id.set(None);
        set_username.set(String::new());
        set_full_name.set(String::new());
        set_password.set(String::new());
        set_is_active.set(true);
        if let Some(first) = roles.get_untracked().first() {
            set_role_id.set(first.id);
        }
    };

    let on_save = move |_| {
        if busy.get() {
            return;
        }
        set_busy.set(true);
        set_status_msg.set(None);
        let req = UpsertUserRequest {
            username: username.get(),
            full_name: full_name.get(),
            password: password.get(),
            role_id: role_id.get(),
            is_active: is_active.get(),
        };
        let eid = editing_id.get();
        spawn_local(async move {
            let res = match eid {
                Some(id) => admin_update_user(id, &req).await,
                None => admin_create_user(&req).await,
            };
            match res {
                Ok(_) => {
                    set_status_msg.set(Some((true, "User berhasil disimpan.".to_string())));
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
            <h1 class="page-title">"👥 User Management"</h1>

            {move || status_msg.get().map(|(ok, msg)| {
                let cls = if ok { "alert alert-success" } else { "alert alert-error" };
                view! { <div class=cls>{msg}</div> }
            })}

            <div class="card">
                <div class="toolbar-row">
                    <h2 class="section-title" style="margin:0;">
                        {move || if editing_id.get().is_some() { "✏️ Edit User" } else { "➕ Tambah User Baru" }}
                    </h2>
                    {move || editing_id.get().is_some().then(|| view! {
                        <button class="wms-btn wms-btn-secondary" on:click=move |_| reset_form()>
                            "Batal Edit"
                        </button>
                    })}
                </div>

                <div class="grid-3" style="margin-top: 12px;">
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
                        <label class="field-label">"Nama Lengkap"</label>
                        <input
                            type="text"
                            class="wms-input"
                            prop:value=move || full_name.get()
                            on:input=move |ev| set_full_name.set(event_target_value(&ev))
                        />
                    </div>
                    <div class="form-group">
                        <label class="field-label">"Role"</label>
                        <select
                            class="wms-select"
                            prop:value=move || role_id.get().to_string()
                            on:change=move |ev| {
                                if let Ok(id) = event_target_value(&ev).parse::<i64>() {
                                    set_role_id.set(id);
                                }
                            }
                        >
                            {move || roles.get().into_iter().map(|r| {
                                view! { <option value=r.id.to_string()>{r.name}</option> }
                            }).collect_view()}
                        </select>
                    </div>
                    <div class="form-group">
                        <label class="field-label">
                            {move || if editing_id.get().is_some() { "Password Baru (kosongkan jika tetap)" } else { "Password" }}
                        </label>
                        <input
                            type="password"
                            class="wms-input"
                            prop:value=move || password.get()
                            on:input=move |ev| set_password.set(event_target_value(&ev))
                        />
                    </div>
                    <div class="form-group" style="display:flex; align-items:flex-end; padding-bottom: 8px;">
                        <label class="checkbox-label">
                            <input
                                type="checkbox"
                                prop:checked=move || is_active.get()
                                on:change=move |ev| set_is_active.set(event_target_checked(&ev))
                            />
                            <span>"Akun Aktif"</span>
                        </label>
                    </div>
                </div>

                <button class="wms-btn wms-btn-primary" disabled=move || busy.get() on:click=on_save>
                    "💾 Simpan User"
                </button>
            </div>

            <div class="card">
                <h2 class="section-title">"Daftar User"</h2>
                <div class="table-container">
                    <table class="wms-table">
                        <thead>
                            <tr>
                                <th>"ID"</th>
                                <th>"Username"</th>
                                <th>"Nama Lengkap"</th>
                                <th>"Role"</th>
                                <th>"Status"</th>
                                <th>"Dibuat"</th>
                                <th>"Aksi"</th>
                            </tr>
                        </thead>
                        <tbody>
                            {move || users.get().into_iter().map(|u| {
                                let u_edit = u.clone();
                                let uid_del = u.id;
                                view! {
                                    <tr>
                                        <td>{u.id}</td>
                                        <td><strong>{u.username}</strong></td>
                                        <td>{u.full_name}</td>
                                        <td><code>{u.role_name}</code></td>
                                        <td>{if u.is_active { "✅ Aktif" } else { "⛔ Nonaktif" }}</td>
                                        <td>{u.created_at}</td>
                                        <td class="actions-cell">
                                            <button
                                                class="wms-btn-sm wms-btn-secondary"
                                                on:click=move |_| {
                                                    set_editing_id.set(Some(u_edit.id));
                                                    set_username.set(u_edit.username.clone());
                                                    set_full_name.set(u_edit.full_name.clone());
                                                    set_role_id.set(u_edit.role_id);
                                                    set_password.set(String::new());
                                                    set_is_active.set(u_edit.is_active);
                                                }
                                            >"Edit"</button>
                                            <button
                                                class="wms-btn-sm wms-btn-danger"
                                                on:click=move |_| {
                                                    spawn_local(async move {
                                                        match admin_delete_user(uid_del).await {
                                                            Ok(_) => {
                                                                set_status_msg.set(Some((true, "User dihapus.".to_string())));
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
