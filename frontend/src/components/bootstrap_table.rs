//! Tabel interaktif ala Bootstrap Table: search global, sorting kolom,
//! filter dinamis per kolom, show/hide kolom, dan pagination.
//!
//! Fitur dijalankan oleh script JavaScript murni yang disuntikkan ke <head>
//! sekali saja, lalu dipanggil ulang setiap kali data tabel berubah — sehingga
//! tidak bentrok dengan reaktivitas Leptos (DOM hasil render Leptos tidak
//! dimanipulasi, hanya dibaca lalu toolbar/pager disisipkan sebagai elemen baru).

use leptos::prelude::*;

/// Render kolom + baris `TableData` menjadi markup `<table>` biasa.
fn table_html(columns: &[String], rows: &[Vec<serde_json::Value>]) -> String {
    let mut html = String::from("<table class=\"wms-table\"><thead><tr>");
    for col in columns {
        html.push_str("<th>");
        html.push_str(&escape_html(col));
        html.push_str("</th>");
    }
    html.push_str("</tr></thead><tbody>");
    for row in rows {
        html.push_str("<tr>");
        for cell in row {
            let is_num = cell.is_number();
            let text = crate::api::format_cell_value(cell);
            if is_num {
                html.push_str("<td class=\"num-cell\">");
            } else {
                html.push_str("<td>");
            }
            html.push_str(&escape_html(&text));
            html.push_str("</td>");
        }
        html.push_str("</tr>");
    }
    html.push_str("</tbody></table>");
    html
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Sisipkan script Bootstrap Table (sekali) lalu aktifkan pada container `wrapper_id`.
fn enhance(wrapper_id: &str) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(doc) = window.document() else {
        return;
    };
    const SCRIPT_ID: &str = "wms-bootstrap-table-js";
    if doc.get_element_by_id(SCRIPT_ID).is_none() {
        if let Ok(script) = doc.create_element("script") {
            let _ = script.set_attribute("id", SCRIPT_ID);
            script.set_text_content(Some(BOOTSTRAP_TABLE_JS));
            if let Some(head) = doc.head() {
                let _ = head.append_child(&script);
            }
        }
    }
    let js = format!(
        "window.wmsBootstrapTable && window.wmsBootstrapTable.enhance('{}');",
        wrapper_id
    );
    let _ = window.eval(&js);
}

/// Komponen tabel setara Bootstrap Table (search, sort, filter dinamis, pagination).
#[component]
pub fn BootstrapTable(
    table: TableData,
    /// Id unik wrapper tabel (default: `wms-bootstrap-table`)
    #[prop(optional, into)]
    id: String,
) -> impl IntoView {
    let id = if id.is_empty() {
        "wms-bootstrap-table".to_string()
    } else {
        id
    };
    let html = table_html(&table.columns, &table.rows);
    let wrapper_id = id.clone();

    // Pasang/refresh fitur JS setelah DOM ter-render (setelah mount dan setiap data berubah).
    Effect::new(move |_| {
        enhance(&wrapper_id);
    });

    view! {
        <div class="bt-wrapper" id=id>
            <div class="bt-toolbar"></div>
            <div class="table-container">
                <RawHtml html=html />
            </div>
            <div class="bt-footer"></div>
        </div>
    }
}

const BOOTSTRAP_TABLE_JS: &str = r#"
(function () {
  'use strict';
  if (window.wmsBootstrapTable) { return; }

  var SORT_NONE = 0, SORT_ASC = 1, SORT_DESC = 2;
  var DEFAULT_PAGE_SIZE = 10;
  var instances = {};

  function norm(s) { return (s == null ? '' : String(s)).toLowerCase(); }
  function cellText(td) { return td ? (td.textContent || '').trim() : ''; }
  function toNum(txt) {
    if (txt === '') { return NaN; }
    var v = Number(String(txt).replace(/,/g, '.'));
    return isNaN(v) ? NaN : v;
  }
  function el(tag, cls, text) {
    var e = document.createElement(tag);
    if (cls) { e.className = cls; }
    if (text != null) { e.textContent = text; }
    return e;
  }
  function btn(label, onClick, title) {
    var b = el('button', 'bt-btn');
    b.type = 'button';
    b.textContent = label;
    if (title) { b.title = title; }
    if (onClick) { b.addEventListener('click', onClick); }
    return b;
  }

  function Inst(wrapperId) {
    this.wrapper = document.getElementById(wrapperId);
    this.table = this.wrapper.querySelector('table');
    this.toolbar = this.wrapper.querySelector('.bt-toolbar');
    this.footer = this.wrapper.querySelector('.bt-footer');
    this.search = '';
    this.colFilters = [];
    this.sortCol = -1;
    this.sortDir = SORT_NONE;
    this.page = 1;
    this.pageSize = DEFAULT_PAGE_SIZE;
    this.showAll = false;
    this.hiddenCols = [];
    this.filterVisible = true;
    this.collect();
    this.buildHead();
    this.buildToolbar();
    this.apply();
  }

  Inst.prototype.collect = function () {
    var tbody = this.table.tBodies[0];
    this.allRows = tbody ? Array.prototype.slice.call(tbody.querySelectorAll('tr')) : [];
    this.nCols = this.table.querySelectorAll('thead th').length;
    this.allRows.forEach(function (tr) {
      var texts = [];
      Array.prototype.forEach.call(tr.cells, function (td) { texts.push(cellText(td)); });
      tr._cells = texts;
      tr._flat = norm(texts.join(' | '));
    });
  };

  Inst.prototype.buildHead = function () {
    var inst = this;
    var thead = this.table.tHead;
    var mainRow = thead.rows[0];
    this.mainCells = Array.prototype.slice.call(mainRow.cells);

    this.mainCells.forEach(function (th, ci) {
      th.classList.add('bt-th');
      th.title = 'Klik untuk sorting';
      var icon = th.querySelector('.bt-sort-icon');
      if (!icon) {
        icon = el('span', 'bt-sort-icon', '\u2195');
        th.appendChild(icon);
      }
      th._icon = icon;
      th.addEventListener('click', function () {
        if (inst.sortCol !== ci) { inst.sortCol = ci; inst.sortDir = SORT_ASC; }
        else if (inst.sortDir === SORT_ASC) { inst.sortDir = SORT_DESC; }
        else if (inst.sortDir === SORT_DESC) { inst.sortCol = -1; inst.sortDir = SORT_NONE; }
        else { inst.sortCol = ci; inst.sortDir = SORT_ASC; }
        inst.apply();
      });
    });

    /* baris filter dinamis per kolom */
    var frow = thead.querySelector('tr.bt-head-filter');
    if (frow) { frow.parentNode.removeChild(frow); }
    frow = el('tr', 'bt-head-filter');
    this.mainCells.forEach(function (th, ci) {
      var fTh = el('th', 'bt-filter-cell');
      fTh.style.width = th.offsetWidth ? (th.offsetWidth + 'px') : '';
      var uniq = [], seen = {}, allNumeric = true, hasBool = false, sampleCount = 0;
      inst.allRows.forEach(function (r) {
        var t = r._cells[ci] || '';
        if (t === '') { return; }
        sampleCount++;
        if (isNaN(toNum(t))) { allNumeric = false; }
        if (/^(true|false)$/i.test(t)) { hasBool = true; }
        if (!seen[t]) { seen[t] = true; uniq.push(t); }
      });
      if (sampleCount === 0) { allNumeric = false; }

      if (allNumeric && !hasBool) {
        var wrap = el('div', 'bt-num-filter');
        var minI = el('input', 'bt-input bt-num-min'); minI.type = 'number'; minI.step = 'any'; minI.placeholder = 'min';
        var sep = el('span', 'bt-num-sep', '\u2013');
        var maxI = el('input', 'bt-input bt-num-max'); maxI.type = 'number'; maxI.step = 'any'; maxI.placeholder = 'max';
        wrap.appendChild(minI); wrap.appendChild(sep); wrap.appendChild(maxI);
        fTh.appendChild(wrap);
        var onNum = function () {
          inst.colFilters[ci] = { kind: 'range', min: minI.value, max: maxI.value };
          inst.page = 1; inst.apply();
        };
        minI.addEventListener('input', onNum);
        maxI.addEventListener('input', onNum);
      } else if (uniq.length > 0 && uniq.length <= 40) {
        var sel = el('select', 'bt-input bt-col-select');
        var optAll = el('option', '', '(Semua)'); optAll.value = '';
        sel.appendChild(optAll);
        uniq.sort(function (a, b) { return a.localeCompare(b, undefined, { numeric: true }); });
        uniq.forEach(function (v) { var o = el('option', '', v); o.value = v; sel.appendChild(o); });
        fTh.appendChild(sel);
        sel.addEventListener('change', function () {
          inst.colFilters[ci] = { kind: 'equals', value: sel.value };
          inst.page = 1; inst.apply();
        });
      } else {
        var inp = el('input', 'bt-input bt-col-text');
        inp.type = 'text';
        inp.placeholder = 'filter...';
        fTh.appendChild(inp);
        inp.addEventListener('input', function () {
          inst.colFilters[ci] = { kind: 'contains', value: inp.value };
          inst.page = 1; inst.apply();
        });
      }
      frow.appendChild(fTh);
    });
    this.filterRow = frow;
    thead.appendChild(frow);
    this.syncFilterWidths();
  };

  /* lebar kolom filter dibuat dinamis mengikuti lebar kolom header/data */
  Inst.prototype.syncFilterWidths = function () {
    var self = this;
    var sync = function () {
      if (!self.filterRow) { return; }
      Array.prototype.forEach.call(self.mainCells, function (th, ci) {
        var fTh = self.filterRow.cells[ci];
        if (fTh) { fTh.style.width = th.getBoundingClientRect().width + 'px'; }
      });
    };
    sync();
    if (this._resizeHandler) { window.removeEventListener('resize', this._resizeHandler); }
    this._resizeHandler = sync;
    window.addEventListener('resize', sync);
  };

  Inst.prototype.rowMatches = function (tr) {
    if (this.search && tr._flat.indexOf(this.search) === -1) { return false; }
    for (var ci = 0; ci < this.nCols; ci++) {
      var f = this.colFilters[ci];
      if (!f) { continue; }
      var txt = tr._cells[ci] || '';
      if (f.kind === 'contains') {
        if (f.value && norm(txt).indexOf(norm(f.value)) === -1) { return false; }
      } else if (f.kind === 'equals') {
        if (f.value && txt !== f.value) { return false; }
      } else if (f.kind === 'range') {
        var n = toNum(txt);
        if (isNaN(n)) { return false; }
        if (f.min !== '' && f.min != null && n < Number(f.min)) { return false; }
        if (f.max !== '' && f.max != null && n > Number(f.max)) { return false; }
      }
    }
    return true;
  };

  Inst.prototype.compareRows = function (a, b) {
    var av = a._cells[this.sortCol] || '', bv = b._cells[this.sortCol] || '';
    var an = toNum(av), bn = toNum(bv);
    var res;
    if (!isNaN(an) && !isNaN(bn)) { res = an - bn; }
    else { res = String(av).localeCompare(String(bv), undefined, { numeric: true, sensitivity: 'base' }); }
    return this.sortDir === SORT_DESC ? -res : res;
  };

  Inst.prototype.apply = function () {
    var self = this;
    var filtered = this.allRows.filter(function (tr) { return self.rowMatches(tr); });
    if (this.sortCol >= 0 && this.sortDir !== SORT_NONE) {
      filtered = filtered.slice().sort(function (a, b) { return self.compareRows(a, b); });
    }

    this.mainCells.forEach(function (th, ci) {
      var icon = th._icon;
      if (!icon) { return; }
      if (ci === self.sortCol && self.sortDir === SORT_ASC) { icon.textContent = '\u25B2'; th.classList.add('bt-sorted'); }
      else if (ci === self.sortCol && self.sortDir === SORT_DESC) { icon.textContent = '\u25BC'; th.classList.add('bt-sorted'); }
      else { icon.textContent = '\u2195'; th.classList.remove('bt-sorted'); }
    });

    var total = filtered.length;
    var pageSize = this.showAll ? Math.max(1, total) : this.pageSize;
    var totalPages = Math.max(1, Math.ceil(total / pageSize));
    if (this.page > totalPages) { this.page = totalPages; }
    if (this.page < 1) { this.page = 1; }
    var start = (this.page - 1) * pageSize;
    var visible = this.showAll ? filtered : filtered.slice(start, start + pageSize);

    var tbody = this.table.tBodies[0];
    var frag = document.createDocumentFragment();
    visible.forEach(function (tr) { frag.appendChild(tr); });
    tbody.innerHTML = '';
    if (visible.length === 0) {
      var trE = el('tr', 'bt-empty-row');
      var tdE = el('td', 'bt-empty-cell', 'Tidak ada data yang cocok.');
      tdE.colSpan = Math.max(1, this.nCols - this.hiddenCols.length);
      trE.appendChild(tdE);
      tbody.appendChild(trE);
    } else {
      tbody.appendChild(frag);
    }

    this.updateColumnsVisibility();
    this.updateFooter(total, totalPages);
    this.updatePager(total, totalPages);
    this.syncFilterWidths();
  };

  Inst.prototype.updateColumnsVisibility = function () {
    var hidden = this.hiddenCols;
    var rows = this.table.querySelectorAll('tr');
    Array.prototype.forEach.call(rows, function (tr) {
      if (tr.classList.contains('bt-empty-row')) { return; }
      Array.prototype.forEach.call(tr.children, function (cell, ci) {
        cell.style.display = hidden.indexOf(ci) !== -1 ? 'none' : '';
      });
    });
    if (this.filterRow) {
      Array.prototype.forEach.call(this.filterRow.cells, function (cell, ci) {
        cell.style.display = hidden.indexOf(ci) !== -1 ? 'none' : '';
      });
    }
  };

  Inst.prototype.updateFooter = function (total, totalPages) {
    if (!this.footer) { return; }
    var pageSize = this.showAll ? Math.max(1, total) : this.pageSize;
    var from = total === 0 ? 0 : (this.page - 1) * pageSize + 1;
    var to = Math.min(total, (this.page - 1) * pageSize + pageSize);
    this.footer.textContent = 'Menampilkan ' + from + '-' + to + ' dari ' + total + ' baris'
      + (total !== this.allRows.length ? ' (difilter dari ' + this.allRows.length + ')' : '')
      + ' \u2022 Halaman ' + this.page + '/' + totalPages;
  };

  Inst.prototype.updatePager = function (total, totalPages) {
    if (!this.toolbar) { return; }
    var old = this.toolbar.querySelector('.bt-pager');
    if (old) { old.parentNode.removeChild(old); }
    if (total === 0) { return; }
    var self = this;
    var wrap = el('div', 'bt-pager');
    wrap.appendChild(btn('\u00AB', function () { self.page = 1; self.apply(); }, 'Halaman pertama'));
    wrap.appendChild(btn('\u2039', function () { if (self.page > 1) { self.page--; self.apply(); } }, 'Sebelumnya'));

    var info = el('span', 'bt-pager-info');
    info.appendChild(document.createTextNode('Halaman '));
    var jump = el('input', 'bt-input bt-jump');
    jump.type = 'number'; jump.min = '1'; jump.max = String(totalPages); jump.value = String(this.page);
    jump.addEventListener('change', function () {
      var p = parseInt(jump.value, 10);
      if (!isNaN(p)) { self.page = Math.min(Math.max(1, p), totalPages); self.apply(); }
    });
    info.appendChild(jump);
    info.appendChild(document.createTextNode(' / ' + totalPages));
    wrap.appendChild(info);

    wrap.appendChild(btn('\u203A', function () { if (self.page < totalPages) { self.page++; self.apply(); } }, 'Berikutnya'));
    wrap.appendChild(btn('\u00BB', function () { self.page = totalPages; self.apply(); }, 'Halaman terakhir'));

    var sizeSel = el('select', 'bt-input bt-page-size');
    [10, 25, 50, 100].forEach(function (n) {
      var o = el('option', '', n + ' / halaman'); o.value = String(n);
      if (n === self.pageSize && !self.showAll) { o.selected = true; }
      sizeSel.appendChild(o);
    });
    var oAll = el('option', '', 'Semua'); oAll.value = 'all';
    if (this.showAll) { oAll.selected = true; }
    sizeSel.appendChild(oAll);
    sizeSel.addEventListener('change', function () {
      if (sizeSel.value === 'all') { self.showAll = true; }
      else { self.showAll = false; self.pageSize = parseInt(sizeSel.value, 10) || DEFAULT_PAGE_SIZE; }
      self.page = 1; self.apply();
    });
    wrap.appendChild(sizeSel);

    this.toolbar.appendChild(wrap);
  };

  Inst.prototype.buildToolbar = function () {
    if (!this.toolbar) { return; }
    var existing = this.toolbar.querySelector('.bt-search');
    if (existing) { return; }
    var self = this;

    var searchWrap = el('div', 'bt-search');
    searchWrap.appendChild(el('span', 'bt-search-icon', '\uD83D\uDD0D'));
    var input = el('input', 'bt-input');
    input.type = 'search';
    input.placeholder = 'Cari data...';
    input.addEventListener('input', function () {
      self.search = norm(input.value);
      self.page = 1;
      self.apply();
    });
    searchWrap.appendChild(input);
    this.toolbar.appendChild(searchWrap);

    var right = el('div', 'bt-tools');

    var colBtn = btn('\u2630 Kolom', function () {
      var panel = right.querySelector('.bt-cols-panel');
      if (panel) { panel.parentNode.removeChild(panel); return; }
      panel = el('div', 'bt-cols-panel');
      self.mainCells.forEach(function (th, ci) {
        var lbl = el('label', 'bt-cols-item');
        var cb = el('input');
        cb.type = 'checkbox';
        cb.checked = self.hiddenCols.indexOf(ci) === -1;
        cb.addEventListener('change', function () {
          var idx = self.hiddenCols.indexOf(ci);
          if (!cb.checked && idx === -1) { self.hiddenCols.push(ci); }
          if (cb.checked && idx !== -1) { self.hiddenCols.splice(idx, 1); }
          self.apply();
        });
        lbl.appendChild(cb);
        lbl.appendChild(document.createTextNode(' ' + (th.textContent || '').replace('\u2195', '').replace('\u25B2', '').replace('\u25BC', '').trim()));
        panel.appendChild(lbl);
      });
      right.appendChild(panel);
    });

    var filterBtn = btn('\u2315 Filter', function () {
      self.filterVisible = !self.filterVisible;
      if (self.filterRow) { self.filterRow.style.display = self.filterVisible ? '' : 'none'; }
      filterBtn.classList.toggle('bt-btn-off', !self.filterVisible);
    });

    var resetBtn = btn('\u21BA Reset', function () {
      self.search = '';
      self.colFilters = [];
      self.sortCol = -1;
      self.sortDir = SORT_NONE;
      self.page = 1;
      self.showAll = false;
      self.pageSize = DEFAULT_PAGE_SIZE;
      self.hiddenCols = [];
      var s = self.toolbar.querySelector('.bt-search input');
      if (s) { s.value = ''; }
      self.buildHead();
      self.apply();
    });

    right.appendChild(colBtn);
    right.appendChild(filterBtn);
    right.appendChild(resetBtn);
    this.toolbar.appendChild(right);
  };

  function enhance(wrapperId) {
    var wrapper = document.getElementById(wrapperId);
    if (!wrapper || !wrapper.querySelector('table')) { return; }
    var prev = instances[wrapperId];
    if (prev && prev._resizeHandler) { window.removeEventListener('resize', prev._resizeHandler); }
    instances[wrapperId] = new Inst(wrapperId);
  }

  window.wmsBootstrapTable = { enhance: enhance };
})();
"#;
