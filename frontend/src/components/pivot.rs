use crate::api::format_cell_value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use wms_shared::TableData;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AggFunc {
    Sum,
    Mean,
    Count,
    Nunique,
    Min,
    Max,
}

impl AggFunc {
    pub fn all() -> &'static [AggFunc] {
        &[
            AggFunc::Sum,
            AggFunc::Mean,
            AggFunc::Count,
            AggFunc::Nunique,
            AggFunc::Min,
            AggFunc::Max,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            AggFunc::Sum => "sum",
            AggFunc::Mean => "mean",
            AggFunc::Count => "count",
            AggFunc::Nunique => "nunique",
            AggFunc::Min => "min",
            AggFunc::Max => "max",
        }
    }

    pub fn from_label(s: &str) -> Self {
        match s {
            "mean" => AggFunc::Mean,
            "count" => AggFunc::Count,
            "nunique" => AggFunc::Nunique,
            "min" => AggFunc::Min,
            "max" => AggFunc::Max,
            _ => AggFunc::Sum,
        }
    }
}

fn value_as_f64(val: &serde_json::Value) -> Option<f64> {
    match val {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => s.trim().parse::<f64>().ok(),
        serde_json::Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}

fn aggregate_values(vals: &[&serde_json::Value], func: AggFunc) -> serde_json::Value {
    let non_null: Vec<&&serde_json::Value> = vals.iter().filter(|v| !v.is_null()).collect();
    if non_null.is_empty() {
        return serde_json::Value::from(0);
    }

    match func {
        AggFunc::Count => serde_json::Value::from(non_null.len() as i64),
        AggFunc::Nunique => {
            let uniq: BTreeSet<String> = non_null.iter().map(|v| format_cell_value(v)).collect();
            serde_json::Value::from(uniq.len() as i64)
        }
        AggFunc::Sum | AggFunc::Mean | AggFunc::Min | AggFunc::Max => {
            let nums: Vec<f64> = non_null.iter().filter_map(|v| value_as_f64(v)).collect();
            if nums.is_empty() {
                return serde_json::Value::from(0);
            }
            let res = match func {
                AggFunc::Sum => nums.iter().sum(),
                AggFunc::Mean => nums.iter().sum::<f64>() / nums.len() as f64,
                AggFunc::Min => nums.iter().cloned().fold(f64::INFINITY, f64::min),
                AggFunc::Max => nums.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
                _ => 0.0,
            };
            if (res.fract()).abs() < 1e-9 && res.abs() < (i64::MAX as f64) {
                serde_json::Value::from(res.round() as i64)
            } else {
                serde_json::Number::from_f64((res * 100.0).round() / 100.0)
                    .map(serde_json::Value::Number)
                    .unwrap_or_else(|| serde_json::Value::from(0))
            }
        }
    }
}

/// Mesin Pivot Table pure Rust (setara `pd.pivot_table(..., fill_value=0)`).
pub fn compute_pivot_table(
    source: &TableData,
    index_cols: &[String],
    column_cols: &[String],
    value_aggs: &[(String, AggFunc)],
) -> Result<TableData, String> {
    if index_cols.is_empty() || value_aggs.is_empty() {
        return Err("Pilih minimal 1 kolom Index dan 1 kolom Values.".to_string());
    }

    let col_idx_map: HashMap<&str, usize> = source
        .columns
        .iter()
        .enumerate()
        .map(|(i, c)| (c.as_str(), i))
        .collect();

    let idx_positions: Vec<usize> = index_cols
        .iter()
        .map(|c| {
            col_idx_map
                .get(c.as_str())
                .copied()
                .ok_or_else(|| format!("Kolom index '{c}' tidak ditemukan"))
        })
        .collect::<Result<_, _>>()?;

    let col_positions: Vec<usize> = column_cols
        .iter()
        .map(|c| {
            col_idx_map
                .get(c.as_str())
                .copied()
                .ok_or_else(|| format!("Kolom header '{c}' tidak ditemukan"))
        })
        .collect::<Result<_, _>>()?;

    let val_positions: Vec<(usize, &str, AggFunc)> = value_aggs
        .iter()
        .map(|(c, agg)| {
            col_idx_map
                .get(c.as_str())
                .copied()
                .map(|pos| (pos, c.as_str(), *agg))
                .ok_or_else(|| format!("Kolom value '{c}' tidak ditemukan"))
        })
        .collect::<Result<_, _>>()?;

    // Kumpulkan semua kombinasi header kolom unik & kelompokkan baris berdasarkan Index Key + Col Key
    let mut distinct_col_keys: BTreeSet<Vec<String>> = BTreeSet::new();
    type BucketMap<'a> = BTreeMap<Vec<String>, BTreeMap<Vec<String>, Vec<&'a Vec<serde_json::Value>>>>;
    let mut buckets: BucketMap<'_> = BTreeMap::new();

    for row in &source.rows {
        let idx_key: Vec<String> = idx_positions
            .iter()
            .map(|&p| row.get(p).map(format_cell_value).unwrap_or_default())
            .collect();
        let col_key: Vec<String> = col_positions
            .iter()
            .map(|&p| row.get(p).map(format_cell_value).unwrap_or_default())
            .collect();

        distinct_col_keys.insert(col_key.clone());
        buckets
            .entry(idx_key)
            .or_default()
            .entry(col_key)
            .or_default()
            .push(row);
    }

    let mut out_columns: Vec<String> = index_cols.to_vec();
    let col_keys_vec: Vec<Vec<String>> = distinct_col_keys.into_iter().collect();

    for (_, val_name, agg) in &val_positions {
        if col_positions.is_empty() {
            out_columns.push(format!("{}_{}", val_name, agg.label()));
        } else {
            for ck in &col_keys_vec {
                let ck_label = ck.join("_");
                out_columns.push(format!("{}_{}_{}", val_name, agg.label(), ck_label));
            }
        }
    }

    let mut out_rows: Vec<Vec<serde_json::Value>> = Vec::with_capacity(buckets.len());
    for (idx_key, col_map) in buckets {
        let mut out_row: Vec<serde_json::Value> = idx_key
            .into_iter()
            .map(serde_json::Value::String)
            .collect();

        for (val_pos, _, agg) in &val_positions {
            if col_positions.is_empty() {
                let empty_key = Vec::new();
                let cell_refs: Vec<&serde_json::Value> = col_map
                    .get(&empty_key)
                    .map(|rows_in_bucket| {
                        rows_in_bucket
                            .iter()
                            .filter_map(|r| r.get(*val_pos))
                            .collect()
                    })
                    .unwrap_or_default();
                out_row.push(aggregate_values(&cell_refs, *agg));
            } else {
                for ck in &col_keys_vec {
                    let cell_refs: Vec<&serde_json::Value> = col_map
                        .get(ck)
                        .map(|rows_in_bucket| {
                            rows_in_bucket
                                .iter()
                                .filter_map(|r| r.get(*val_pos))
                                .collect()
                        })
                        .unwrap_or_default();
                    out_row.push(aggregate_values(&cell_refs, *agg));
                }
            }
        }
        out_rows.push(out_row);
    }

    Ok(TableData {
        columns: out_columns,
        rows: out_rows,
    })
}
