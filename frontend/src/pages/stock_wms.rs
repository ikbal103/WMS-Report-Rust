use crate::api::search_stock_wms;
use crate::components::data_table::DataTable;
use leptos::prelude::*;
use leptos::task::spawn_local;
use wms_shared::TableData;

/// Setara `modules/Stock WMS.py`.
#[component]
pub fn StockWmsPage() -> impl IntoView {
    let (sku, set_sku) = signal(String::new());
    let (wh_code, set_wh_code) = signal("40".to_string());
    let (loading, set_loading) = signal(false);
    let (result, set_result) = signal::<Option<TableData>>(None);
    let (error_msg, set_error_msg) = signal::<Option<String>>(None);

    let on_search = move |_| {
        let wh = wh_code.get();
        let sk = sku.get();
        if (wh.trim().is_empty() && sk.trim().is_empty()) || loading.get() {
            return;
        }
        set_loading.set(true);
        set_error_msg.set(None);
        spawn_local(async move {
            match search_stock_wms(wh, sk).await {
                Ok(tbl) => set_result.set(Some(tbl)),
                Err(e) => set_error_msg.set(Some(e)),
            }
            set_loading.set(false);
        });
    };

    view! {
        <div class="page-container">
            <h1 class="page-title">"📊 Stock WMS"</h1>

            <div class="form-group">
                <label class="field-label">"SKU"</label>
                <input
                    type="text"
                    class="wms-input"
                    prop:value=move || sku.get()
                    on:input=move |ev| set_sku.set(event_target_value(&ev))
                />
            </div>

            <div class="form-group">
                <label class="field-label">"WHS CODE"</label>
                <input
                    type="text"
                    class="wms-input"
                    prop:value=move || wh_code.get()
                    on:input=move |ev| set_wh_code.set(event_target_value(&ev))
                />
            </div>

            <button
                class="wms-btn wms-btn-primary wms-btn-full"
                disabled=move || loading.get()
                on:click=on_search
            >
                {move || if loading.get() { "Memproses..." } else { "Search" }}
            </button>

            {move || error_msg.get().map(|err| view! {
                <div class="alert alert-error">{err}</div>
            })}

            {move || result.get().map(|tbl| {
                if tbl.is_empty() {
                    view! { <div class="alert alert-warning">"Data tidak ditemukan."</div> }.into_any()
                } else {
                    view! { <DataTable table=tbl /> }.into_any()
                }
            })}
        </div>
    }
}
