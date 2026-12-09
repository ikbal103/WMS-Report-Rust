use crate::api::login;
use leptos::prelude::*;
use leptos::task::spawn_local;

#[component]
pub fn LoginPage(on_success: Callback<()>) -> impl IntoView {
    let (username, set_username) = signal(String::new());
    let (password, set_password) = signal(String::new());
    let (loading, set_loading) = signal(false);
    let (error_msg, set_error_msg) = signal::<Option<String>>(None);

    let do_login = move || {
        let u = username.get();
        let p = password.get();
        if u.trim().is_empty() || p.is_empty() || loading.get() {
            set_error_msg.set(Some("Username dan password wajib diisi.".to_string()));
            return;
        }
        set_loading.set(true);
        set_error_msg.set(None);
        spawn_local(async move {
            match login(u, p).await {
                Ok(_) => {
                    on_success.run(());
                }
                Err(e) => set_error_msg.set(Some(e)),
            }
            set_loading.set(false);
        });
    };

    view! {
        <div class="login-wrapper">
            <div class="login-card">
                <h1 class="login-title">"🔐 WMS Monitoring System"</h1>
                <p class="login-subtitle">"Silakan login untuk mengakses laporan & pengaturan."</p>

                {move || error_msg.get().map(|err| view! {
                    <div class="alert alert-error">{err}</div>
                })}

                <div class="form-group">
                    <label class="field-label">"Username"</label>
                    <input
                        type="text"
                        class="wms-input"
                        placeholder="admin"
                        prop:value=move || username.get()
                        on:input=move |ev| set_username.set(event_target_value(&ev))
                    />
                </div>

                <div class="form-group">
                    <label class="field-label">"Password"</label>
                    <input
                        type="password"
                        class="wms-input"
                        placeholder="••••••••"
                        prop:value=move || password.get()
                        on:input=move |ev| set_password.set(event_target_value(&ev))
                        on:keydown=move |ev| {
                            if ev.key() == "Enter" {
                                do_login();
                            }
                        }
                    />
                </div>

                <button
                    class="wms-btn wms-btn-primary wms-btn-full"
                    disabled=move || loading.get()
                    on:click=move |_| do_login()
                >
                    {move || if loading.get() { "Memverifikasi..." } else { "Masuk" }}
                </button>

                <div class="login-hint">
                    "Akun awal default: "<code>"admin"</code>" / "<code>"admin123"</code>" (segera ubah setelah login)."
                </div>
            </div>
        </div>
    }
}
