use crate::api::format_cell_value;
use leptos::prelude::*;
use wms_shared::TableData;

/// Komponen tabel data generik (setara `st.dataframe(..., use_container_width=True, hide_index=True)`).
#[component]
pub fn DataTable(table: TableData) -> impl IntoView {
    let columns = table.columns;
    let rows = table.rows;

    view! {
        <div class="table-container">
            <table class="wms-table">
                <thead>
                    <tr>
                        {columns
                            .into_iter()
                            .map(|col| view! { <th>{col}</th> })
                            .collect_view()}
                    </tr>
                </thead>
                <tbody>
                    {rows
                        .into_iter()
                        .map(|row| {
                            view! {
                                <tr>
                                    {row.into_iter()
                                        .map(|cell| {
                                            let is_num = cell.is_number();
                                            let text = format_cell_value(&cell);
                                            let cls = if is_num { "num-cell" } else { "" };
                                            view! { <td class=cls>{text}</td> }
                                        })
                                        .collect_view()}
                                </tr>
                            }
                        })
                        .collect_view()}
                </tbody>
            </table>
        </div>
    }
}
