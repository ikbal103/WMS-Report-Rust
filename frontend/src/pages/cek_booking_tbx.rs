use crate::api::search_tbx;
use crate::components::data_table::DataTable;
use leptos::prelude::*;
use leptos::task::spawn_local;
use wms_shared::TableData;

/// Setara `mobile-modules/Cek Booking No By TBX.py`.
#[component]
pub fn CekBookingTbxPage() -> impl IntoView {
    let (pack_input, set_pack_input) = signal("TBX0402602012635".to_string());
    let (loading, set_loading) = signal(false);
    let (result, set_result) = signal::<Option<TableData>>(None);
    let (error_msg, set_error_msg) = signal::<Option<String>>(None);

    let on_search = move |_| {
        let pack = pack_input.get();
        if pack.trim().is_empty() || loading.get() {
            return;
        }
        set_loading.set(true);
        set_error_msg.set(None);
        spawn_local(async move {
            match search_tbx(pack).await {
                Ok(tbl) => set_result.set(Some(tbl)),
                Err(e) => set_error_msg.set(Some(e)),
            }
            set_loading.set(false);
        });
    };

    view! {
        <div class="page-container">
            <h1 class="page-title">"Check TBX Detail"</h1>

            <div class="form-group">
                <label class="field-label">"Masukkan ToteBox No"</label>
                <input
                    type="text"
                    class="wms-input"
                    prop:value=move || pack_input.get()
                    on:input=move |ev| set_pack_input.set(event_target_value(&ev))
                />
            </div>

            <button
                class="wms-btn wms-btn-primary wms-btn-full"
                disabled=move || loading.get()
                on:click=on_search
            >
                {move || if loading.get() { "Searching ..." } else { "Search" }}
            </button>

            {move || error_msg.get().map(|err| view! {
                <div class="alert alert-error">{err}</div>
            })}

            {move || result.get().map(|tbl| {
                if tbl.is_empty() {
                    view! { <div class="alert alert-warning">"Data tidak ditemukan."</div> }.into_any()
                } else {
                    view! {
                        <div class="alert alert-success">"Informasi ditemukan"</div>
                        <DataTable table=tbl />
                    }.into_any()
                }
            })}
        </div>
    }
}
