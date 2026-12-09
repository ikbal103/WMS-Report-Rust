use crate::admin_routes::{api_error, current_user_opt, require_page_access, require_user};
use crate::database::{get_connection, tiberius_rows_to_table};
use crate::dynamic_pages::{
    execute_resolved_dynamic_page, merge_route_groups, resolve_dynamic_page,
};
use crate::portal_db::user_can_access_page;
use crate::reports_pdf::{create_pdf_rtd, export_to_pdf};
use axum::{
    extract::{ConnectInfo, Path, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use std::collections::BTreeMap;
use std::env;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tiberius::Query;
use tokio::sync::RwLock;
use tracing::info;
use wms_shared::{
    json_objects_to_table, BootstrapResponse, DynamicExecuteRequest, DynamicExecuteResponse,
    MasterWhsResponse, PageInfo, PageKind, PageLogRequest, PdfRtdRequest, PdfTodRequest,
    RouteGroup, StockCardRequest, StockDetailRequest, StockDetailResponse, StockWmsRequest,
    TableData, TbxSearchRequest, WhsOption,
};

const MASTER_WHS_TTL: Duration = Duration::from_secs(300);

#[derive(Clone)]
pub struct CachedWhs {
    pub fetched_at: Instant,
    pub response: MasterWhsResponse,
}

#[derive(Clone)]
pub struct AppState {
    pub http_client: reqwest::Client,
    pub whs_cache: Arc<RwLock<Option<CachedWhs>>>,
}

impl AppState {
    pub fn new() -> Self {
        let http_client = reqwest::Client::builder()
            .build()
            .expect("Gagal membuat reqwest client");
        Self {
            http_client,
            whs_cache: Arc::new(RwLock::new(None)),
        }
    }
}


fn extract_client_ip(headers: &HeaderMap, addr: SocketAddr) -> String {
    if let Some(xff) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
        if let Some(first) = xff.split(',').next().map(str::trim) {
            if !first.is_empty() {
                return first.to_string();
            }
        }
    }
    if let Some(ra) = headers.get("remote-addr").and_then(|v| v.to_str().ok()) {
        if !ra.trim().is_empty() {
            return ra.trim().to_string();
        }
    }
    addr.ip().to_string()
}

/// `GET /api/bootstrap` — deteksi desktop vs mobile via User-Agent, cek session user, & filter rute sesuai Role.
pub async fn bootstrap(headers: HeaderMap) -> Json<BootstrapResponse> {
    let user_agent = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let ua_lower = user_agent.to_lowercase();
    let is_mobile = ["mobile", "android", "iphone", "ipad"]
        .iter()
        .any(|kw| ua_lower.contains(kw));

    let Some(user) = current_user_opt(&headers) else {
        return Json(BootstrapResponse {
            is_mobile,
            user_agent,
            user: None,
            groups: Vec::new(),
        });
    };

    let main_folder = if is_mobile {
        "mobile-modules"
    } else {
        "modules"
    };

    let main_pages = if is_mobile {
        vec![PageInfo {
            slug: "cek-booking-tbx".to_string(),
            title: "Cek Booking No By Tbx".to_string(),
            file_name: "Cek Booking No By TBX.rs".to_string(),
            kind: PageKind::BuiltIn,
        }]
    } else {
        vec![
            PageInfo {
                slug: "stock-card".to_string(),
                title: "Stock Card".to_string(),
                file_name: "Stock Card.rs".to_string(),
                kind: PageKind::BuiltIn,
            },
            PageInfo {
                slug: "stock-wms".to_string(),
                title: "Stock Wms".to_string(),
                file_name: "Stock WMS.rs".to_string(),
                kind: PageKind::BuiltIn,
            },
        ]
    };

    let mut groups = vec![
        RouteGroup {
            folder_name: main_folder.to_string(),
            url_path: "".to_string(),
            title: "WMS Navigation".to_string(),
            is_default: true,
            pages: main_pages,
        },
        RouteGroup {
            folder_name: "oss".to_string(),
            url_path: "oss".to_string(),
            title: "Oss Navigation".to_string(),
            is_default: false,
            pages: vec![PageInfo {
                slug: "stock-detail".to_string(),
                title: "Stock Detail".to_string(),
                file_name: "Stock Detail.rs".to_string(),
                kind: PageKind::BuiltIn,
            }],
        },
    ];

    groups = merge_route_groups(groups)
        .into_iter()
        .filter_map(|mut g| {
            g.pages
                .retain(|p| user_can_access_page(&user, &g.folder_name, &p.slug));
            if g.pages.is_empty() {
                None
            } else {
                Some(g)
            }
        })
        .collect();

    // Tambahkan grup Admin sesuai permission role
    let mut admin_pages = Vec::new();
    if user.is_admin || user.can_manage_pages {
        admin_pages.push(PageInfo {
            slug: "admin-pages".to_string(),
            title: "📝 Page Builder".to_string(),
            file_name: "admin_pages.rs".to_string(),
            kind: PageKind::BuiltIn,
        });
    }
    if user.is_admin || user.can_manage_sources {
        admin_pages.push(PageInfo {
            slug: "admin-sources".to_string(),
            title: "🗄️ Database Sources".to_string(),
            file_name: "admin_sources.rs".to_string(),
            kind: PageKind::BuiltIn,
        });
    }
    if user.is_admin || user.can_manage_users {
        admin_pages.push(PageInfo {
            slug: "admin-users".to_string(),
            title: "👥 User Management".to_string(),
            file_name: "admin_users.rs".to_string(),
            kind: PageKind::BuiltIn,
        });
    }
    if user.is_admin || user.can_manage_roles {
        admin_pages.push(PageInfo {
            slug: "admin-roles".to_string(),
            title: "🛡️ Role Management".to_string(),
            file_name: "admin_roles.rs".to_string(),
            kind: PageKind::BuiltIn,
        });
    }
    if !admin_pages.is_empty() {
        groups.push(RouteGroup {
            folder_name: "admin".to_string(),
            url_path: "admin".to_string(),
            title: "⚙️ System Admin".to_string(),
            is_default: groups.is_empty(),
            pages: admin_pages,
        });
    }

    Json(BootstrapResponse {
        is_mobile,
        user_agent,
        user: Some(user),
        groups,
    })
}

/// `GET /api/dynamic-page/:folder/:slug` — mengambil skema form & opsi parameter (DB atau `.toml`).
pub async fn get_dynamic_page_schema(
    headers: HeaderMap,
    Path((folder, slug)): Path<(String, String)>,
) -> Response {
    if let Err(r) = require_page_access(&headers, &folder, &slug) {
        return r;
    }
    match resolve_dynamic_page(&folder, &slug) {
        Ok(page) => Json(page.to_schema()).into_response(),
        Err(e) => api_error(StatusCode::NOT_FOUND, e.to_string()),
    }
}

/// `POST /api/dynamic-page/:folder/:slug` — mengeksekusi query (DB atau `.toml`) dengan parameter terikat aman.
pub async fn execute_dynamic_page_handler(
    State(state): State<AppState>,
    Path((folder, slug)): Path<(String, String)>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<DynamicExecuteRequest>,
) -> Response {
    if let Err(r) = require_page_access(&headers, &folder, &slug) {
        return r;
    }
    let page = match resolve_dynamic_page(&folder, &slug) {
        Ok(p) => p,
        Err(e) => return api_error(StatusCode::NOT_FOUND, e.to_string()),
    };

    let started = Instant::now();
    match execute_resolved_dynamic_page(&page, &req.params, &state.http_client).await {
        Ok(table) => {
            let ip = extract_client_ip(&headers, addr);
            info!(
                "[WMS LOG] IP: {} | Folder: {} | Page: {} | Load Time: {:.4} seconds",
                ip,
                folder,
                page.log_name(),
                started.elapsed().as_secs_f64()
            );
            let row_count = table.len();
            Json(DynamicExecuteResponse { table, row_count }).into_response()
        }
        Err(e) => api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

/// `POST /api/log-page` — logging akses halaman sesuai format `[WMS LOG]` di `app.py`.
pub async fn log_page(
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<PageLogRequest>,
) -> StatusCode {
    let ip = extract_client_ip(&headers, addr);
    info!(
        "[WMS LOG] IP: {} | Folder: {} | Page: {} | Load Time: {:.4} seconds",
        ip, req.folder_name, req.page_name, req.duration_secs
    );
    StatusCode::NO_CONTENT
}

/// `POST /api/tbx` — setara `mobile-modules/Cek Booking No By TBX.py`.
pub async fn search_tbx(
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<TbxSearchRequest>,
) -> Response {
    if let Err(r) = require_page_access(&headers, "mobile-modules", "cek-booking-tbx") {
        return r;
    }
    let pack_id = req.pack_id.trim().to_string();
    if pack_id.is_empty() {
        return Json(TableData::default()).into_response();
    }

    let started = Instant::now();
    let mut client = match get_connection().await {
        Ok(c) => c,
        Err(e) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };

    let sql = r#"
        select 
            mda.vehicle_no,
            mda.booking_no,
            l.load_no
        from load_line_d lld
        join mmart_dock_assignment mda
            on lld.load_id = mda.load_id
            and lld.whs_code = mda.whs_code
        join [load] l
            on lld.load_id = l.id
            and lld.whs_code = l.whs_code
        where pack_id = @P1
        group by mda.vehicle_no,
            mda.booking_no,
            l.load_no
    "#;

    let mut query = Query::new(sql);
    query.bind(pack_id);

    let result = match query.query(&mut client).await {
        Ok(stream) => match stream.into_first_result().await {
            Ok(rows) => tiberius_rows_to_table(rows),
            Err(e) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        },
        Err(e) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };

    let ip = extract_client_ip(&headers, addr);
    info!(
        "[WMS LOG] IP: {} | Folder: mobile-modules | Page: Cek Booking No By TBX | Load Time: {:.4} seconds",
        ip,
        started.elapsed().as_secs_f64()
    );

    Json(result).into_response()
}

/// `POST /api/stock-card` — setara `modules/Stock Card.py`.
pub async fn search_stock_card(
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<StockCardRequest>,
) -> Response {
    if let Err(r) = require_page_access(&headers, "modules", "stock-card") {
        return r;
    }
    let wh_code = req.wh_code.trim().to_string();
    let sku = req.sku.trim().to_string();

    if wh_code.is_empty() && sku.is_empty() {
        return Json(TableData::default()).into_response();
    }

    let started = Instant::now();
    let mut client = match get_connection().await {
        Ok(c) => c,
        Err(e) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };

    let sql = r#"
with all_transactions as (
    select 
        cast(g.closed_date as date) trx_date,
        g.closed_date trx_time,
        'ASN-'+a.po_no + iif(a.remarks2 is null,'','-'+a.remarks2) doc_number,
        gld.whs_code,
        gld.owner_code,
        gld.prod_code,
        sum(gld.qty_received) as qty_received,
        0 as qty_shipped,
        0 as qty_adj
    from grn g with(nolock)
    join grn_line_d gld with(nolock)
        on g.grn_no = gld.grn_no 
        and g.whs_code = gld.whs_code 
        and g.owner_code = gld.owner_code
    join asn a with(nolock)
        on g.asn_no = a.asn_no 
        and g.whs_code = a.whs_code 
    where cast(g.closed_date as date) >= (
        select cast(max(wscp.updated_date) as date)
        from wm_stock_count_prod wscp with(nolock)
        join wm_stock_count_job wscj with(nolock) on wscp.job_id = wscj.job_id
        where wscp.prod_code = @P2 and wscj.status_code = 3 and wscp.whs_code = @P1
    )
    and g.whs_code = @P1
    and gld.prod_code = @P2
    group by cast(g.closed_date as date), g.closed_date, a.po_no, a.remarks2, gld.whs_code, gld.owner_code, gld.prod_code
    union all
    select 
        cast(g.closed_date as date) trx_date,
        g.closed_date trx_time,
        'ASN-'+g.asn_no doc_number,
        gld.whs_code,
        gld.owner_code,
        gld.prod_code,
        sum(gld.qty_received) as qty_received,
        0 as qty_shipped,
        0 as qty_adj
    from arch_grn g with(nolock)
    join arch_grn_line_d gld with(nolock)
        on g.grn_no = gld.grn_no 
        and g.whs_code = gld.whs_code 
        and g.owner_code = gld.owner_code
    where cast(g.closed_date as date) >= (
        select cast(max(wscp.updated_date) as date)
        from wm_stock_count_prod wscp with(nolock)
        join wm_stock_count_job wscj with(nolock) on wscp.job_id = wscj.job_id
        where wscp.prod_code = @P2 and wscj.status_code = 3 and wscp.whs_code = @P1
    )
    and g.whs_code = @P1
    and gld.prod_code = @P2
    group by cast(g.closed_date as date), g.closed_date, g.asn_no, gld.whs_code, gld.owner_code, gld.prod_code
    union all
    select 
        cast(d.cfm_ship_date as date) trx_date,
        d.cfm_ship_date trx_time,
        'DO-'+concat(d.cust_code, '-', d.order_ref) doc_no,
        d.whs_code,
        d.owner_code,
        dld.prod_code,
        0 as qty_received,
        sum(dld.qty_shipped) as qty_shipped,
        0 as qty_adj
    from do d with(nolock)
    join do_line_d dld with(nolock)
        on d.do_no = dld.do_no 
        and d.whs_code = dld.whs_code 
        and d.owner_code = dld.owner_code 
    where d.whs_code = @P1
    and cast(d.cfm_ship_date as date) >= (
        select cast(max(wscp.updated_date) as date)
        from wm_stock_count_prod wscp with(nolock)
        join wm_stock_count_job wscj with(nolock) on wscp.job_id = wscj.job_id
        where wscp.prod_code = @P2 and wscj.status_code = 3 and wscp.whs_code = @P1
    )
    and dld.prod_code = @P2
    group by concat(d.cust_code, '-', d.order_ref), cast(d.cfm_ship_date as date), d.cfm_ship_date, d.whs_code, d.owner_code, dld.prod_code 
    union all
    select 
        cast(d.cfm_ship_date as date) trx_date,
        d.cfm_ship_date trx_time,
        'DO-'+concat(d.cust_code, '-', d.order_ref),
        d.whs_code,
        d.owner_code,
        dld.prod_code,
        0 as qty_received,
        sum(dld.qty_shipped) as qty_shipped,
        0 as qty_adj
    from arch_do d with(nolock)
    join arch_do_line_d dld with(nolock)
        on d.do_no = dld.do_no 
        and d.whs_code = dld.whs_code 
        and d.owner_code = dld.owner_code 
    where d.whs_code = @P1
    and cast(d.cfm_ship_date as date) >= (
        select cast(max(wscp.updated_date) as date)
        from wm_stock_count_prod wscp with(nolock)
        join wm_stock_count_job wscj with(nolock) on wscp.job_id = wscj.job_id
        where wscp.prod_code = @P2 and wscj.status_code = 3 and wscp.whs_code = @P1
    )
    and dld.prod_code = @P2
    group by concat(d.cust_code, '-', d.order_ref), cast(d.cfm_ship_date as date), d.cfm_ship_date, d.whs_code, d.owner_code, dld.prod_code 
    union all
    select 
        cast(a.adjust_date as date) trx_date,
        a.adjust_date trx_time,
        'ADJ-'+A.adjust_id document_no,
        a.whs_code,
        a.owner_code,
        ad.prod_code,
        0 as qty_received,
        0 as qty_shipped,
        sum(ad.var_qty) as qty_adj
    from adjust a with(nolock)
    join adjust_d ad with(nolock)
        on a.adjust_id = ad.adjust_id 
    where a.trans_code IN ('AJ-ADJ','STK-ADJ')
    and cast(a.adjust_date as date) >= (
        select cast(max(wscp.updated_date) as date)
        from wm_stock_count_prod wscp with(nolock)
        join wm_stock_count_job wscj with(nolock) on wscp.job_id = wscj.job_id
        where wscp.prod_code = @P2 and wscj.status_code = 3 and wscp.whs_code = @P1
    )
    and a.whs_code = @P1
    and a.adjustment_type = 'A'
    and a.status_code = '3'
    and ad.status_code = '3'
    and ad.prod_code = @P2
    group by A.adjust_id, cast(a.adjust_date as date), a.adjust_date, a.whs_code, a.owner_code, ad.prod_code
), daily_summary as (
    select 
        trx_date,
        trx_time,
        doc_number,
        whs_code,
        owner_code,
        prod_code,
        sum(qty_received) as total_received,
        sum(qty_shipped) as total_shipped,
        sum(qty_adj) as total_adj,
        sum(qty_received - qty_shipped + qty_adj) as net_delta
    from all_transactions
    group by doc_number, trx_date, trx_time, whs_code, owner_code, prod_code
), stock_today as (
    select 
        cast(getdate() as date) stock_date,
        ipw.whs_code,
        ipw.owner_code,
        ipw.prod_code,
        ipw.qty_on_hand
    from inv_prod_whs ipw with(nolock)
    where ipw.whs_code = @P1
    and prod_code = @P2
), date_range as (
    select cast(max(wscp.updated_date) as date) trx_date
    from wm_stock_count_prod wscp with(nolock)
    join wm_stock_count_job wscj with(nolock) on wscp.job_id = wscj.job_id
    where wscp.prod_code = @P2 and wscj.status_code = 3 and wscp.whs_code = @P1
    union all
    select dateadd(day, 1, trx_date)
    from date_range
    where trx_date < cast(getdate() as date)
), date_dimension as (
    select d.trx_date, st.whs_code, st.owner_code, st.prod_code, st.qty_on_hand
    from date_range d
    cross join stock_today st
)
select 
    dd.trx_date,
    s.doc_number,
    s.trx_time,
    dd.whs_code,
    dd.owner_code,
    dd.prod_code,
    dd.qty_on_hand - coalesce(sum(s.net_delta) over (
        partition by dd.whs_code, dd.owner_code, dd.prod_code 
        order by dd.trx_date desc
        rows between unbounded preceding and current row
    ), 0) as qty_opening,
    coalesce(s.total_received, 0) qty_received,
    coalesce(s.total_shipped, 0) qty_shipped,
    coalesce(s.total_adj, 0) qty_adj,
    dd.qty_on_hand - coalesce(sum(s.net_delta) over (
        partition by dd.whs_code, dd.owner_code, dd.prod_code 
        order by dd.trx_date desc
        rows between unbounded preceding and 1 preceding
    ), 0) as qty_closing
from date_dimension dd
left join daily_summary s with(nolock)
    on dd.trx_date = s.trx_date 
    and dd.whs_code = s.whs_code 
    and dd.owner_code = s.owner_code 
    and dd.prod_code = s.prod_code
order by dd.prod_code, dd.trx_date desc
option (maxrecursion 0);
    "#;

    let mut query = Query::new(sql);
    query.bind(wh_code);
    query.bind(sku);

    let result = match query.query(&mut client).await {
        Ok(stream) => match stream.into_first_result().await {
            Ok(rows) => tiberius_rows_to_table(rows),
            Err(e) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        },
        Err(e) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };

    let ip = extract_client_ip(&headers, addr);
    info!(
        "[WMS LOG] IP: {} | Folder: modules | Page: Stock Card | Load Time: {:.4} seconds",
        ip,
        started.elapsed().as_secs_f64()
    );

    Json(result).into_response()
}

/// Mem-parse input SKU (mendukung `75259191`, `'75259191'`, atau `75259191, 75259192`).
fn parse_sku_list(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(|s| s.trim().trim_matches('\'').trim_matches('"').trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// `POST /api/stock-wms` — setara `modules/Stock WMS.py`.
pub async fn search_stock_wms(
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<StockWmsRequest>,
) -> Response {
    if let Err(r) = require_page_access(&headers, "modules", "stock-wms") {
        return r;
    }
    let wh_code = req.wh_code.trim().to_string();
    let skus = parse_sku_list(&req.sku);

    if wh_code.is_empty() && skus.is_empty() {
        return Json(TableData::default()).into_response();
    }

    let started = Instant::now();
    let mut client = match get_connection().await {
        Ok(c) => c,
        Err(e) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };

    let sku_filter_clause = if skus.is_empty() {
        String::new()
    } else {
        let placeholders: Vec<String> = (2..=skus.len() + 1).map(|i| format!("@P{i}")).collect();
        format!(" and ipd.prod_code in ({})", placeholders.join(", "))
    };

    let sql = format!(
        r#"
with iv as (
    select 
        ipd.loc_code,
        ipd.whs_code,
        ipd.owner_code,
        ipd.prod_code,
        p.name1 prod_name,
        l.loc_type loc_type_1,
        case when DATEDIFF(DAY, GETDATE(), DATEADD(day, (REPLACE(p.min_days_to_ship,'D','')*-1), ipd.expiry_date)) < 0 and l.loc_type not in ('PTL','SD') then 'EX' else upper(l.loc_type) end loc_type,
        ipd.qty_on_hand+ipd.qty_allocated+ipd.qty_on_pick+ipd.qty_on_transfer+ipd.qty_on_repl+ipd.qty_on_putaway+ipd.qty_on_adj_out+ipd.qty_on_adj_in qty_oh,
        case 
            when dateadd(DAY,-CAST(REPLACE(p.min_days_to_ship,'D','') AS INT),ipd.expiry_date) <= cast(getdate() as date) then 0 
            when ppl.loc_code is null and upper(l.loc_type) in ('STORAGE','PL') then ipd.qty_on_hand+ipd.qty_allocated+ipd.qty_on_pick+ipd.qty_on_transfer+ipd.qty_on_repl+ipd.qty_on_putaway+ipd.qty_on_adj_out+ipd.qty_on_adj_in
            when ppl.loc_code is not null and ppl.active = 1 and ppl.repl_active = 1 and pz.picking_zone = pplz.pick_zone_code then ipd.qty_on_hand+ipd.qty_allocated+ipd.qty_on_pick+ipd.qty_on_transfer+ipd.qty_on_repl+ipd.qty_on_putaway+ipd.qty_on_adj_out+ipd.qty_on_adj_in
            else 0
        end qty_av
    from inv_pack_d ipd with(nolock)
    join loc l with(nolock)
        on ipd.loc_code = l.loc_code 
        and ipd.whs_code = l.whs_code 
    join prod p with(nolock)
        on p.prod_code = ipd.prod_code 
    join picking_zone pz with(nolock)
        on l.picking_zone = pz.picking_zone 
    left join prod_pick_loc ppl with(nolock)
        on ipd.loc_code = ppl.loc_code 
        and ipd.prod_code = ppl.prod_code 
        and ipd.whs_code = ppl.whs_code 
        and ipd.owner_code = ppl.owner_code 
        and 1 = ppl.active
    left join prod_pick_loc_zone pplz with(nolock)
        on ppl.id = pplz.prod_pick_loc_id 
        and l.picking_zone = pplz.pick_zone_code 
    where ipd.whs_code = @P1
    {sku_filter_clause}
)
select 
    case when pz.description is not null then pz.description 
        when iv.loc_code = 'RCV DOCK' then 'Receiving Dock'
        else 'No Stock Available' end picking_zone,
    pg.name prod_group_name,
    spg.name prod_sub_group_name,
    pc.name prod_cat_name,
    pc2.description prod_class_name,
    iv.prod_code SKU,
    ppl.loc_code pickface,
    iv.prod_name 'SKU NAME',
    sum(case when upper(iv.loc_type) = 'PL' then qty_oh else 0 end) 'SOH PICK FACE',
    sum(case when upper(iv.loc_type) = 'STORAGE' then qty_oh else 0 end) 'SOH STORAGE',
    sum(case when upper(iv.loc_type) IN ('RD','RDC') then qty_oh else 0 end) 'SOH RECEIVING DOCK',
    sum(case when upper(iv.loc_type) in ('UP','SP') then qty_oh else 0 end) 'SOH CANCEL PICK',
    sum(case when upper(iv.loc_type) in ('PTL','SD') then qty_oh else 0 end) 'SOH PICK -> SHIP DOCK',
    sum(case when upper(iv.loc_type) in ('VRT') then qty_oh else 0 end) 'SOH VIRTUAL',
    sum(case when upper(iv.loc_type) in ('OVR','FTR') then qty_oh else 0 end) 'SOH FTR',
    sum(case when upper(iv.loc_type) in ('EX') then qty_oh else 0 end) 'SOH EXPIRED',
    sum(case 
        when upper(iv.loc_type) = 'PL' then 0
        when upper(iv.loc_type) = 'STORAGE' then 0
        when upper(iv.loc_type) IN ('RD','RDC') then 0
        when upper(iv.loc_type) in ('UP','SP') then 0
        when upper(iv.loc_type) in ('PTL','SD') then 0
        when upper(iv.loc_type) IN ('VRT') then 0
        when upper(iv.loc_type) IN ('OVR','FTR') then 0
        when upper(iv.loc_type) IN ('EX') then 0
        else qty_oh
    end) 'SOH OTHER',
    sum(case when upper(iv.loc_type) = 'PL' then qty_av else 0 end) 'SAV PICKFACE',
    sum(case when upper(iv.loc_type) = 'STORAGE' then qty_av else 0 end) 'SAV STORAGE',
    sum(qty_oh) 'SOH TOTAL',
    sum(qty_av) 'SAV TOTAL'
from iv
join prod p with(nolock)
    on iv.prod_code = p.prod_code
    and 'MMART' = p.owner_code
join prod_group pg with(nolock)
    on p.prod_group = pg.prod_group
join sub_prod_group spg with(nolock)
    on p.prod_group = spg.prod_group 
    and p.prod_sub_group = spg.sub_prod_group 
join prod_cat pc with(nolock)
    on p.prod_cat = pc.prod_cat
join prod_class pc2 with(nolock)
    on p.prod_class = pc2.prod_class
left join loc l with(nolock)
    on iv.loc_code = l.loc_code 
    and iv.whs_code = l.whs_code 
left join prod_pick_loc ppl with(nolock)
    on iv.prod_code = ppl.prod_code 
    and iv.whs_code = ppl.whs_code 
    and iv.owner_code = ppl.owner_code 
    and 1 = ppl.active
left join loc l2 with(nolock)
    on case when ppl.loc_code is not null then ppl.loc_code
        when lower(l.loc_type) = 'storage' then iv.loc_code
        when iv.loc_code = 'RCV DOCK' then 'RD'
        else null
    end = l2.loc_code 
    and iv.whs_code = l2.whs_code 
left join picking_zone pz with(nolock)
    on l2.picking_zone = pz.picking_zone 
group by case when pz.description is not null then pz.description 
        when iv.loc_code = 'RCV DOCK' then 'Receiving Dock'
        else 'No Stock Available' end,
    pg.name,
    spg.name,
    pc.name,
    pc2.description,
    iv.prod_code,
    ppl.loc_code,
    iv.prod_name
        "#
    );

    let mut query = Query::new(sql);
    query.bind(wh_code);
    for sku in skus {
        query.bind(sku);
    }

    let result = match query.query(&mut client).await {
        Ok(stream) => match stream.into_first_result().await {
            Ok(rows) => tiberius_rows_to_table(rows),
            Err(e) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        },
        Err(e) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };

    let ip = extract_client_ip(&headers, addr);
    info!(
        "[WMS LOG] IP: {} | Folder: modules | Page: Stock WMS | Load Time: {:.4} seconds",
        ip,
        started.elapsed().as_secs_f64()
    );

    Json(result).into_response()
}

fn json_val_to_string(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Null => String::new(),
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// `GET /api/master-whs` — setara `fetch_master_whs()` dengan cache TTL 300 detik.
pub async fn fetch_master_whs(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    if let Err(r) = require_page_access(&headers, "oss", "stock-detail") {
        return r;
    }
    {
        let guard = state.whs_cache.read().await;
        if let Some(cached) = &*guard {
            if cached.fetched_at.elapsed() < MASTER_WHS_TTL {
                return Json(cached.response.clone()).into_response();
            }
        }
    }

    let api_master_whs = env::var("API_BASE_URL")
        .unwrap_or_else(|_| "http://192.168.168.40:8000/api/v1/rpt_master_whs".to_string());
    let url = api_master_whs.trim_end_matches('/').to_string();
    let api_key = env::var("API_KEY").unwrap_or_default();

    let mut whs_map: BTreeMap<String, String> = BTreeMap::new();

    if let Ok(resp) = state
        .http_client
        .get(&url)
        .header("X-API-KEY", api_key)
        .timeout(Duration::from_secs(15))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(res_json) = resp.json::<serde_json::Value>().await {
                let empty = Vec::new();
                let data_list = if let Some(arr) = res_json.as_array() {
                    arr
                } else {
                    res_json
                        .get("data")
                        .and_then(|d| d.as_array())
                        .unwrap_or(&empty)
                };

                for item in data_list {
                    if let Some(obj) = item.as_object() {
                        let mut lower = BTreeMap::new();
                        for (k, v) in obj {
                            lower.insert(k.to_lowercase(), v);
                        }
                        let code_val = lower
                            .get("whs_code")
                            .copied()
                            .or_else(|| obj.values().next());
                        let name_val = lower.get("name").copied();

                        if let Some(cv) = code_val {
                            let code_str = json_val_to_string(cv).trim().to_string();
                            if !code_str.is_empty() {
                                let name_str = name_val
                                    .map(json_val_to_string)
                                    .unwrap_or_default()
                                    .trim()
                                    .to_string();
                                let label = if name_str.is_empty() {
                                    code_str.clone()
                                } else {
                                    name_str
                                };
                                whs_map.insert(code_str, label);
                            }
                        }
                    } else if !item.is_null() {
                        let code_str = json_val_to_string(item).trim().to_string();
                        if !code_str.is_empty() {
                            whs_map.insert(code_str.clone(), code_str);
                        }
                    }
                }
            }
        }
    }

    let response = if !whs_map.is_empty() {
        let mut options: Vec<WhsOption> = whs_map
            .into_iter()
            .map(|(code, label)| WhsOption { code, label })
            .collect();
        options.push(WhsOption {
            code: "ALL".to_string(),
            label: "ALL".to_string(),
        });
        MasterWhsResponse {
            options,
            is_fallback: false,
        }
    } else {
        MasterWhsResponse {
            options: vec![WhsOption {
                code: "ALL".to_string(),
                label: "ALL".to_string(),
            }],
            is_fallback: true,
        }
    };

    let mut guard = state.whs_cache.write().await;
    *guard = Some(CachedWhs {
        fetched_at: Instant::now(),
        response: response.clone(),
    });

    Json(response).into_response()
}

/// `POST /api/stock-detail` — setara `fetch_data()` di `oss/Stock Detail.py`.
pub async fn fetch_stock_detail(
    State(state): State<AppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<StockDetailRequest>,
) -> Response {
    if let Err(r) = require_page_access(&headers, "oss", "stock-detail") {
        return r;
    }
    let started = Instant::now();
    let api_version = env::var("OSS_API_VERSION").unwrap_or_else(|_| "C".to_string());
    let srv_data = if api_version == "C" {
        env::var("API_URL_V2")
            .unwrap_or_else(|_| "http://192.168.168.40:8000/api/v2/combined".to_string())
    } else {
        env::var("API_URL_V1").unwrap_or_else(|_| "http://192.168.168.40:8000/api/v1".to_string())
    };
    let end_point_data = "rpt_stock_detail";
    let url = format!("{}/{}", srv_data.trim_end_matches('/'), end_point_data);
    let api_key = env::var("API_KEY").unwrap_or_default();

    let mut params: Vec<(&str, String)> = vec![
        (
            "whscode",
            if req.whscode == "ALL" {
                String::new()
            } else {
                req.whscode.clone()
            },
        ),
        (
            "prodcode",
            if req.prodcode.trim().is_empty() {
                "%".to_string()
            } else {
                req.prodcode.trim().to_string()
            },
        ),
        (
            "loccode",
            if req.loccode.trim().is_empty() {
                "%".to_string()
            } else {
                req.loccode.trim().to_string()
            },
        ),
    ];

    if !req.show_all {
        let limit = req.limit.max(1);
        let offset = req.page.saturating_sub(1) * limit;
        params.push(("limit", limit.to_string()));
        params.push(("offset", offset.to_string()));
    }

    let response = match state
        .http_client
        .get(&url)
        .header("X-API-KEY", api_key)
        .query(&params)
        .timeout(Duration::from_secs(60))
        .send()
        .await
    {
        Ok(resp) => {
            let status = resp.status();
            if status.is_success() {
                match resp.json::<serde_json::Value>().await {
                    Ok(res_json) => {
                        if let Some(arr) = res_json.as_array() {
                            let table = json_objects_to_table(arr);
                            let total_rows = table.len();
                            StockDetailResponse {
                                table,
                                total_rows,
                                total_pages: 1,
                                current_page: 1,
                                error: None,
                            }
                        } else {
                            let data_arr = res_json
                                .get("data")
                                .and_then(|v| v.as_array())
                                .cloned()
                                .unwrap_or_default();
                            let table = json_objects_to_table(&data_arr);
                            let total_rows = res_json
                                .get("total_rows")
                                .and_then(|v| v.as_u64())
                                .map(|v| v as usize)
                                .unwrap_or_else(|| table.len());
                            let total_pages = res_json
                                .get("total_pages")
                                .and_then(|v| v.as_u64())
                                .map(|v| v as usize)
                                .unwrap_or(1);
                            let current_page = res_json
                                .get("current_page")
                                .and_then(|v| v.as_u64())
                                .map(|v| v as usize)
                                .unwrap_or(req.page.max(1));
                            StockDetailResponse {
                                table,
                                total_rows,
                                total_pages,
                                current_page,
                                error: None,
                            }
                        }
                    }
                    Err(e) => StockDetailResponse {
                        table: TableData::default(),
                        total_rows: 0,
                        total_pages: 1,
                        current_page: 1,
                        error: Some(format!("Gagal parsing JSON dari API: {e}")),
                    },
                }
            } else {
                let body = resp.text().await.unwrap_or_default();
                StockDetailResponse {
                    table: TableData::default(),
                    total_rows: 0,
                    total_pages: 1,
                    current_page: 1,
                    error: Some(format!(
                        "Gagal mengambil data. Status Code: {status} - {body}"
                    )),
                }
            }
        }
        Err(e) => StockDetailResponse {
            table: TableData::default(),
            total_rows: 0,
            total_pages: 1,
            current_page: 1,
            error: Some(format!("Terjadi kesalahan koneksi ke API: {e}")),
        },
    };

    let ip = extract_client_ip(&headers, addr);
    info!(
        "[WMS LOG] IP: {} | Folder: oss | Page: Stock Detail | Load Time: {:.4} seconds",
        ip,
        started.elapsed().as_secs_f64()
    );

    Json(response).into_response()
}

/// `POST /api/pdf/rtd` — setara `create_pdf_rtd(df)`.
pub async fn generate_pdf_rtd(headers: HeaderMap, Json(req): Json<PdfRtdRequest>) -> Response {
    if let Err(r) = require_user(&headers) {
        return r;
    }
    match create_pdf_rtd(&req.columns, &req.rows) {
        Ok(bytes) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/pdf"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=\"release_document.pdf\"",
                ),
            ],
            bytes,
        )
            .into_response(),
        Err(e) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Gagal membuat PDF RTD: {e}"),
        ),
    }
}

/// `POST /api/pdf/tod` — setara `export_to_pdf(header_info, df_items)`.
pub async fn generate_pdf_tod(headers: HeaderMap, Json(req): Json<PdfTodRequest>) -> Response {
    if let Err(r) = require_user(&headers) {
        return r;
    }
    match export_to_pdf(&req.header_info, &req.items) {
        Ok(bytes) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/pdf"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=\"transfer_out_document.pdf\"",
                ),
            ],
            bytes,
        )
            .into_response(),
        Err(e) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Gagal membuat PDF TOD: {e}"),
        ),
    }
}
