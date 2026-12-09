use crate::api::{change_password, fetch_bootstrap, logout};
use crate::pages::{
    admin_pages::AdminPagesPage, admin_roles::AdminRolesPage, admin_sources::AdminSourcesPage,
    admin_users::AdminUsersPage, cek_booking_tbx::CekBookingTbxPage,
    dynamic_page::DynamicReportPage, login::LoginPage, stock_card::StockCardPage,
    stock_detail::StockDetailPage, stock_wms::StockWmsPage,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use wms_shared::{AuthUser, PageKind, RouteGroup};

fn current_url_slug() -> String {
    web_sys::window()
        .and_then(|w| w.location().pathname().ok())
        .map(|p| p.trim_matches('/').to_lowercase())
        .unwrap_or_default()
}

fn push_url_slug(slug: &str) {
    if let Some(window) = web_sys::window() {
        if let Ok(history) = window.history() {
            let target = if slug.is_empty() {
                "/".to_string()
            } else {
                format!("/{slug}")
            };
            let _ = history.push_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&target));
        }
    }
}

#[component]
pub fn App() -> impl IntoView {
    let (auth_loaded, set_auth_loaded) = signal(false);
    let (current_user, set_current_user) = signal::<Option<AuthUser>>(None);
    let (groups, set_groups) = signal::<Vec<RouteGroup>>(Vec::new());
    let (active_group_slug, set_active_group_slug) = signal(current_url_slug());
    let (active_page_slug, set_active_page_slug) = signal(String::new());
    let (boot_error, set_boot_error) = signal::<Option<String>>(None);
    let (sidebar_open, set_sidebar_open) = signal(true);

    // Ganti password panel
    let (show_pw_panel, set_show_pw_panel) = signal(false);
    let (cur_pw, set_cur_pw) = signal(String::new());
    let (new_pw, set_new_pw) = signal(String::new());
    let (pw_msg, set_pw_msg) = signal::<Option<(bool, String)>>(None);

    let load_bootstrap = move || {
        spawn_local(async move {
            match fetch_bootstrap().await {
                Ok(boot) => {
                    set_current_user.set(boot.user);
                    let cur_group = active_group_slug.get_untracked();
                    let cur_page = active_page_slug.get_untracked();

                    let selected_group = boot
                        .groups
                        .iter()
                        .find(|g| g.url_path == cur_group)
                        .or_else(|| boot.groups.iter().find(|g| g.is_default))
                        .or_else(|| boot.groups.first());

                    if let Some(g) = selected_group {
                        set_active_group_slug.set(g.url_path.clone());
                        let keep_page = g.pages.iter().any(|p| p.slug == cur_page);
                        if !keep_page {
                            if let Some(p) = g.pages.first() {
                                set_active_page_slug.set(p.slug.clone());
                            } else {
                                set_active_page_slug.set(String::new());
                            }
                        }
                    } else {
                        set_active_page_slug.set(String::new());
                    }
                    set_groups.set(boot.groups);
                    set_boot_error.set(None);
                }
                Err(e) => set_boot_error.set(Some(e)),
            }
            set_auth_loaded.set(true);
        });
    };

    Effect::new(move |_| {
        if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
            doc.set_title("WMS Monitoring System");
        }
        load_bootstrap();
    });

    let current_group = move || {
        let slug = active_group_slug.get();
        let all = groups.get();
        all.iter()
            .find(|g| g.url_path == slug)
            .or_else(|| all.iter().find(|g| g.is_default))
            .cloned()
    };

    let on_logout = move |_| {
        spawn_local(async move {
            let _ = logout().await;
            set_current_user.set(None);
            set_groups.set(Vec::new());
            set_active_page_slug.set(String::new());
            set_show_pw_panel.set(false);
        });
    };

    let on_change_pw = move |_| {
        let cp = cur_pw.get();
        let np = new_pw.get();
        spawn_local(async move {
            match change_password(cp, np).await {
                Ok(()) => {
                    set_pw_msg.set(Some((true, "Password berhasil diubah.".to_string())));
                    set_cur_pw.set(String::new());
                    set_new_pw.set(String::new());
                }
                Err(e) => set_pw_msg.set(Some((false, e))),
            }
        });
    };

    view! {
        {move || {
            if !auth_loaded.get() {
                return view! {
                    <div class="login-wrapper">
                        <div class="alert alert-info">"Memuat WMS Monitoring System..."</div>
                    </div>
                }.into_any();
            }

            let Some(user) = current_user.get() else {
                return view! {
                    <LoginPage on_success=Callback::new(move |_| load_bootstrap()) />
                }.into_any();
            };

            let user_display = if user.full_name.trim().is_empty() {
                user.username.clone()
            } else {
                user.full_name.clone()
            };
            let role_display = user.role_name.clone();

            view! {
                <div class="app-shell">
                    <aside class=move || if sidebar_open.get() { "sidebar" } else { "sidebar collapsed" }>
                        <div class="sidebar-top">
                            <h2 class="sidebar-title">
                                {move || current_group().map(|g| g.title).unwrap_or_else(|| "WMS Navigation".to_string())}
                            </h2>
                            <button
                                class="sidebar-toggle"
                                title="Toggle Sidebar"
                                on:click=move |_| set_sidebar_open.update(|v| *v = !*v)
                            >
                                {move || if sidebar_open.get() { "◀" } else { "▶" }}
                            </button>
                        </div>

                        {move || sidebar_open.get().then(|| view! {
                            <div class="sidebar-content">
                                <div class="user-badge">
                                    <div class="user-badge-name">{user_display.clone()}</div>
                                    <div class="user-badge-role">{format!("Role: {}", role_display)}</div>
                                    <div class="user-badge-actions">
                                        <button
                                            class="wms-btn-xs"
                                            on:click=move |_| {
                                                set_pw_msg.set(None);
                                                set_show_pw_panel.update(|v| *v = !*v);
                                            }
                                        >"🔑 Password"</button>
                                        <button class="wms-btn-xs wms-btn-danger-xs" on:click=on_logout>"🚪 Logout"</button>
                                    </div>
                                </div>

                                {move || show_pw_panel.get().then(|| view! {
                                    <div class="pw-box">
                                        <input
                                            type="password"
                                            class="wms-input"
                                            placeholder="Password lama"
                                            prop:value=move || cur_pw.get()
                                            on:input=move |ev| set_cur_pw.set(event_target_value(&ev))
                                        />
                                        <input
                                            type="password"
                                            class="wms-input"
                                            placeholder="Password baru"
                                            prop:value=move || new_pw.get()
                                            on:input=move |ev| set_new_pw.set(event_target_value(&ev))
                                        />
                                        <button class="wms-btn wms-btn-primary wms-btn-full" on:click=on_change_pw>
                                            "Simpan Password"
                                        </button>
                                        {move || pw_msg.get().map(|(ok, msg)| {
                                            let cls = if ok { "caption-ok" } else { "caption" };
                                            view! { <div class=cls>{msg}</div> }
                                        })}
                                    </div>
                                })}

                                <hr class="divider" />
                                <div class="nav-section-label">"Route Groups"</div>
                                <div class="route-list">
                                    {move || groups.get().into_iter().map(|g| {
                                        let g_slug = g.url_path.clone();
                                        let g_slug_cls = g.url_path.clone();
                                        let g_first_page = g.pages.first().map(|p| p.slug.clone()).unwrap_or_default();
                                        let route_label = if g.url_path.is_empty() {
                                            format!("/ ({})", g.folder_name)
                                        } else {
                                            format!("/{}", g.url_path)
                                        };
                                        view! {
                                            <button
                                                class=move || if active_group_slug.get() == g_slug_cls { "route-btn active" } else { "route-btn" }
                                                on:click=move |_| {
                                                    push_url_slug(&g_slug);
                                                    set_active_group_slug.set(g_slug.clone());
                                                    set_active_page_slug.set(g_first_page.clone());
                                                }
                                            >
                                                {route_label}
                                            </button>
                                        }
                                    }).collect_view()}
                                </div>

                                <hr class="divider" />
								
								<div class="nav-section-label">"Pilih Halaman"</div>
                                <div class="radio-list">
                                    {move || current_group().map(|g| {
                                        g.pages.into_iter().map(|pg| {
                                            let p_slug = pg.slug.clone();
                                            let p_slug_check = pg.slug.clone();
                                            let p_slug_radio = pg.slug.clone();
                                            let p_title = pg.title.clone();
                                            view! {
                                                <label class=move || if active_page_slug.get() == p_slug_check { "radio-item active" } else { "radio-item" }>
                                                    <input
                                                        type="radio"
                                                        name="wms_nav_page"
                                                        prop:checked=move || active_page_slug.get() == p_slug_radio
                                                        on:change=move |_| set_active_page_slug.set(p_slug.clone())
                                                    />
                                                    <span>{p_title}</span>
                                                </label>
                                            }
                                        }).collect_view()
                                    })}
                                </div>
                                
                            </div>
                        })}
                    </aside>

                    <main class="main-content">
                        {move || boot_error.get().map(|err| view! {
                            <div class="alert alert-error">{format!("Gagal memuat aplikasi: {err}")}</div>
                        })}

                        {move || {
                            let slug = active_page_slug.get();
                            if slug.is_empty() {
                                return view! {
                                    <div class="alert alert-warning">"Tidak ada halaman yang dapat diakses oleh role Anda."</div>
                                }.into_any();
                            }

                            let group = current_group();
                            let matched_page = group
                                .as_ref()
                                .and_then(|g| g.pages.iter().find(|p| p.slug == slug).cloned());

                            if let (Some(g), Some(pg)) = (group, matched_page) {
                                if pg.kind == PageKind::Dynamic {
                                    return view! {
                                        <DynamicReportPage folder=g.folder_name slug=pg.slug />
                                    }.into_any();
                                }
                            }

                            match slug.as_str() {
                                "cek-booking-tbx" => view! { <CekBookingTbxPage /> }.into_any(),
                                "stock-card" => view! { <StockCardPage /> }.into_any(),
                                "stock-wms" => view! { <StockWmsPage /> }.into_any(),
                                "stock-detail" => view! { <StockDetailPage /> }.into_any(),
                                "admin-pages" => view! {
                                    <AdminPagesPage on_pages_changed=Callback::new(move |_| load_bootstrap()) />
                                }.into_any(),
                                "admin-sources" => view! { <AdminSourcesPage /> }.into_any(),
                                "admin-users" => view! { <AdminUsersPage /> }.into_any(),
                                "admin-roles" => view! { <AdminRolesPage /> }.into_any(),
                                other => view! {
                                    <div class="alert alert-warning">{format!("Halaman '{other}' tidak ditemukan.")}</div>
                                }.into_any(),
                            }
                        }}
                    </main>
                </div>
            }.into_any()
        }}
    }
}
