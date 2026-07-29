//! Legacy vs Enhanced A/B 回测核（无 HTTP，fixtures 驱动）。

use crate::algo::alpha;
use crate::algo::backtest::{classify_change, pct, HitCounters};
use crate::algo::factor::{self, FactorStyle, ScoreMode};
use crate::algo::fuse::{fuse, EnsembleSignal};
use crate::algo::tech::{
    default_tech_source_specs, eval_factor, eval_mean_reversion, eval_momentum, eval_pattern,
    eval_structure, eval_volume,
};
use crate::models::{DailyBar, Stock};
use serde::Deserialize;

/// 上一轮 Enhanced 黄金底线（fixtures 实测）
pub const GOLD_ACTIONABLE: f64 = 56.4;
pub const GOLD_ALL_DAY: f64 = 55.7;
pub const GOLD_TOPK_HIT: f64 = 57.8;
pub const GOLD_TOPK_AVG_RET: f64 = 0.00167;

#[derive(Debug, Clone, Deserialize)]
pub struct FixtureSeries {
    pub code: String,
    pub name: String,
    pub market: String,
    pub sector: String,
    pub bars: Vec<DailyBar>,
}

impl FixtureSeries {
    pub fn stock(&self) -> Stock {
        Stock {
            code: self.code.clone(),
            name: self.name.clone(),
            market: self.market.clone(),
            sector: self.sector.clone(),
            price: self.bars.last().map(|b| b.close),
            change_pct: self.bars.last().and_then(|b| b.change_pct),
            is_hot: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BenchVariant {
    Legacy,
    Enhanced,
}

#[derive(Debug, Clone)]
pub struct DiagnoseMetrics {
    pub all_day_accuracy: f64,
    pub actionable_accuracy: f64,
    pub high_confidence_accuracy: f64,
    pub total_all: u32,
    pub total_act: u32,
    pub hits: HitCounters,
}

#[derive(Debug, Clone)]
pub struct ScreenMetrics {
    pub topk_next_up_hit: f64,
    pub topk_avg_ret: f64,
    pub days: u32,
    pub picks: u32,
}

#[derive(Debug, Clone)]
pub struct CompareReport {
    pub legacy_diagnose: DiagnoseMetrics,
    pub enhanced_diagnose: DiagnoseMetrics,
    pub legacy_screen: ScreenMetrics,
    pub enhanced_screen: ScreenMetrics,
    pub enhanced_by_style: Vec<(FactorStyle, DiagnoseMetrics)>,
}

impl CompareReport {
    pub fn print_stderr(&self) {
        eprintln!("=== algo A/B CompareReport ===");
        eprintln!(
            "diagnose Legacy   all_day={:.1}% actionable={:.1}% hc={:.1}% n={} act={}",
            self.legacy_diagnose.all_day_accuracy,
            self.legacy_diagnose.actionable_accuracy,
            self.legacy_diagnose.high_confidence_accuracy,
            self.legacy_diagnose.total_all,
            self.legacy_diagnose.total_act
        );
        eprintln!(
            "diagnose Enhanced all_day={:.1}% actionable={:.1}% hc={:.1}% n={} act={}",
            self.enhanced_diagnose.all_day_accuracy,
            self.enhanced_diagnose.actionable_accuracy,
            self.enhanced_diagnose.high_confidence_accuracy,
            self.enhanced_diagnose.total_all,
            self.enhanced_diagnose.total_act
        );
        for (style, m) in &self.enhanced_by_style {
            eprintln!(
                "  Enhanced {:?}: all_day={:.1}% actionable={:.1}% n={} act={}",
                style, m.all_day_accuracy, m.actionable_accuracy, m.total_all, m.total_act
            );
        }
        eprintln!(
            "screen Legacy   topk_hit={:.1}% avg_ret={:+.3}% days={} picks={}",
            self.legacy_screen.topk_next_up_hit,
            self.legacy_screen.topk_avg_ret * 100.0,
            self.legacy_screen.days,
            self.legacy_screen.picks
        );
        eprintln!(
            "screen Enhanced topk_hit={:.1}% avg_ret={:+.3}% days={} picks={}",
            self.enhanced_screen.topk_next_up_hit,
            self.enhanced_screen.topk_avg_ret * 100.0,
            self.enhanced_screen.days,
            self.enhanced_screen.picks
        );
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SourceWeight {
    pub id: &'static str,
    pub weight: f64,
}

fn legacy_weights() -> &'static [SourceWeight] {
    &[
        SourceWeight {
            id: "factor",
            weight: 40.0,
        },
        SourceWeight {
            id: "momentum",
            weight: 30.0,
        },
        SourceWeight {
            id: "volume",
            weight: 20.0,
        },
    ]
}

fn enhanced_weights() -> Vec<SourceWeight> {
    default_tech_source_specs()
        .iter()
        .filter(|(_, enabled, w)| *enabled && *w > 0.0)
        .map(|(id, _, w)| SourceWeight {
            id: *id,
            weight: *w,
        })
        .collect()
}

fn eval_tech_ensemble(
    stock: &Stock,
    window: &[DailyBar],
    horizon: u32,
    weights: &[SourceWeight],
) -> EnsembleSignal {
    let mut raw = Vec::new();
    for w in weights {
        if w.weight <= 0.0 {
            continue;
        }
        let c = match w.id {
            "factor" => eval_factor(stock, window, horizon),
            "momentum" => eval_momentum(stock, window, horizon),
            "mean_reversion" => eval_mean_reversion(window, horizon),
            "volume" => eval_volume(stock, window, horizon),
            "pattern" => eval_pattern(window, horizon),
            "structure" => eval_structure(window, horizon),
            _ => continue,
        };
        raw.push((w.weight, c));
    }
    if raw.is_empty() {
        raw.push((1.0, eval_factor(stock, window, horizon)));
    }
    fuse(raw)
}

/// 单序列 walk-forward 命中统计。
pub fn walk_forward_hits(
    series: &FixtureSeries,
    variant: BenchVariant,
    horizon: u32,
    lookback: usize,
) -> HitCounters {
    let stock = series.stock();
    let bars = &series.bars;
    let horizon = horizon.clamp(1, 5) as usize;
    let lookback = lookback.max(factor::MIN_BARS);
    let weights_owned: Vec<SourceWeight> = match variant {
        BenchVariant::Legacy => legacy_weights().to_vec(),
        BenchVariant::Enhanced => enhanced_weights(),
    };
    let weights = weights_owned.as_slice();
    let mode = match variant {
        BenchVariant::Legacy => ScoreMode::Legacy,
        BenchVariant::Enhanced => ScoreMode::Enhanced,
    };

    factor::with_score_mode(mode, || {
        let mut hits = HitCounters::default();
        if bars.len() < lookback + horizon + 1 {
            return hits;
        }
        for i in lookback..(bars.len() - horizon) {
            let window = &bars[i + 1 - lookback..=i];
            let px = bars[i].close;
            if px <= 0.0 {
                continue;
            }
            let signal = eval_tech_ensemble(&stock, window, horizon as u32, weights);
            let future = bars[i + horizon].close;
            let change_pct = (future - px) / px * 100.0;
            let actual = classify_change(change_pct);
            hits.observe(
                &signal.predicted,
                actual,
                signal.up_probability,
                signal.down_probability,
                signal.high_confidence,
            );
        }
        hits
    })
}

fn metrics_from_hits(hits: HitCounters) -> DiagnoseMetrics {
    DiagnoseMetrics {
        all_day_accuracy: pct(hits.correct_all, hits.total_all),
        actionable_accuracy: pct(hits.correct_act, hits.total_act),
        high_confidence_accuracy: pct(hits.hc_correct, hits.hc_total),
        total_all: hits.total_all,
        total_act: hits.total_act,
        hits,
    }
}

pub fn panel_diagnose_compare(panel: &[FixtureSeries]) -> (DiagnoseMetrics, DiagnoseMetrics) {
    let mut legacy = HitCounters::default();
    let mut enhanced = HitCounters::default();
    for s in panel {
        let l = walk_forward_hits(s, BenchVariant::Legacy, 1, 50);
        let e = walk_forward_hits(s, BenchVariant::Enhanced, 1, 50);
        merge_hits(&mut legacy, &l);
        merge_hits(&mut enhanced, &e);
    }
    (metrics_from_hits(legacy), metrics_from_hits(enhanced))
}

fn merge_hits(dst: &mut HitCounters, src: &HitCounters) {
    dst.correct_all += src.correct_all;
    dst.total_all += src.total_all;
    dst.correct_act += src.correct_act;
    dst.total_act += src.total_act;
    dst.up_hits += src.up_hits;
    dst.up_total += src.up_total;
    dst.down_hits += src.down_hits;
    dst.down_total += src.down_total;
    dst.up_hits_act += src.up_hits_act;
    dst.up_total_act += src.up_total_act;
    dst.down_hits_act += src.down_hits_act;
    dst.down_total_act += src.down_total_act;
    dst.hc_correct += src.hc_correct;
    dst.hc_total += src.hc_total;
}

#[derive(Clone)]
struct DayPick {
    up: f64,
    factor_score: f64,
    alpha_score: f64,
    rank_score: f64,
    next_ret: f64,
}

/// 截面选股：每个交易日对池内标的打分 → TopK，统计次日上涨命中与平均收益。
pub fn panel_screen_compare(panel: &[FixtureSeries], top_k: usize, lookback: usize) -> (ScreenMetrics, ScreenMetrics) {
    let lookback = lookback.max(factor::MIN_BARS);
    let min_len = panel.iter().map(|s| s.bars.len()).min().unwrap_or(0);
    if min_len < lookback + 2 || panel.len() < 2 {
        let empty = ScreenMetrics {
            topk_next_up_hit: 0.0,
            topk_avg_ret: 0.0,
            days: 0,
            picks: 0,
        };
        return (empty.clone(), empty);
    }

    let enh_w = enhanced_weights();
    let mut legacy_up = 0u32;
    let mut legacy_n = 0u32;
    let mut legacy_ret = 0.0;
    let mut enh_up = 0u32;
    let mut enh_n = 0u32;
    let mut enh_ret = 0.0;
    let mut days = 0u32;

    for i in lookback..(min_len - 1) {
        let mut legacy_picks = Vec::new();
        let mut enh_picks = Vec::new();
        for s in panel {
            let stock = s.stock();
            let window = &s.bars[i + 1 - lookback..=i];
            let px = s.bars[i].close;
            let nx = s.bars[i + 1].close;
            if px <= 0.0 {
                continue;
            }
            let next_ret = (nx - px) / px;
            let alpha_score = alpha::compute(window)
                .map(|a| a.to_score())
                .unwrap_or(0.0);

            let (leg_sig, leg_fac) = factor::with_score_mode(ScoreMode::Legacy, || {
                let sig = eval_tech_ensemble(&stock, window, 1, legacy_weights());
                let fac = factor::compute_styled_for_horizon(
                    window,
                    factor::style_for_stock(&stock),
                    1,
                )
                .map(|f| f.score)
                .unwrap_or(0.0);
                (sig, fac)
            });
            legacy_picks.push(DayPick {
                up: leg_sig.up_probability,
                factor_score: leg_fac,
                alpha_score,
                rank_score: leg_sig.up_probability,
                next_ret,
            });

            let (en_sig, en_fac) = factor::with_score_mode(ScoreMode::Enhanced, || {
                let sig = eval_tech_ensemble(&stock, window, 1, &enh_w);
                let fac = factor::compute_styled_for_horizon(
                    window,
                    factor::style_for_stock(&stock),
                    1,
                )
                .map(|f| f.score)
                .unwrap_or(0.0);
                (sig, fac)
            });
            enh_picks.push(DayPick {
                up: en_sig.up_probability,
                factor_score: en_fac,
                alpha_score,
                rank_score: 0.0,
                next_ret,
            });
        }

        if legacy_picks.len() < top_k.max(2) {
            continue;
        }
        days += 1;

        legacy_picks.sort_by(|a, b| {
            b.up.partial_cmp(&a.up)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    b.factor_score
                        .partial_cmp(&a.factor_score)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        });

        apply_rank_scores(&mut enh_picks);
        enh_picks.sort_by(|a, b| {
            b.rank_score
                .partial_cmp(&a.rank_score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        for p in legacy_picks.iter().take(top_k) {
            legacy_n += 1;
            legacy_ret += p.next_ret;
            if p.next_ret > 0.0 {
                legacy_up += 1;
            }
        }
        for p in enh_picks.iter().take(top_k) {
            enh_n += 1;
            enh_ret += p.next_ret;
            if p.next_ret > 0.0 {
                enh_up += 1;
            }
        }
    }

    let legacy = ScreenMetrics {
        topk_next_up_hit: pct(legacy_up, legacy_n),
        topk_avg_ret: if legacy_n == 0 {
            0.0
        } else {
            legacy_ret / legacy_n as f64
        },
        days,
        picks: legacy_n,
    };
    let enhanced = ScreenMetrics {
        topk_next_up_hit: pct(enh_up, enh_n),
        topk_avg_ret: if enh_n == 0 {
            0.0
        } else {
            enh_ret / enh_n as f64
        },
        days,
        picks: enh_n,
    };
    (legacy, enhanced)
}

fn apply_rank_scores(picks: &mut [DayPick]) {
    if picks.is_empty() {
        return;
    }
    if picks.len() == 1 {
        picks[0].rank_score = 0.0;
        return;
    }
    let ups: Vec<f64> = picks.iter().map(|p| p.up).collect();
    let facs: Vec<f64> = picks.iter().map(|p| p.factor_score).collect();
    let alphas: Vec<f64> = picks.iter().map(|p| p.alpha_score).collect();
    let z_up = zscores(&ups);
    let z_fac = zscores(&facs);
    let z_alpha = zscores(&alphas);
    for (i, p) in picks.iter_mut().enumerate() {
        p.rank_score = 0.45 * z_up[i] + 0.25 * z_fac[i] + 0.30 * z_alpha[i];
    }
}

fn zscores(xs: &[f64]) -> Vec<f64> {
    let n = xs.len() as f64;
    if n < 2.0 {
        return vec![0.0; xs.len()];
    }
    let mean = xs.iter().sum::<f64>() / n;
    let var = xs.iter().map(|x| {
        let d = x - mean;
        d * d
    }).sum::<f64>()
        / n;
    let std = var.sqrt();
    if std < 1e-12 {
        return vec![0.0; xs.len()];
    }
    xs.iter().map(|x| (x - mean) / std).collect()
}

pub fn load_builtin_panel() -> Vec<FixtureSeries> {
    const FILES: &[&str] = &[
        include_str!("fixtures/s01_trend_up.json"),
        include_str!("fixtures/s02_trend_down.json"),
        include_str!("fixtures/s03_choppy.json"),
        include_str!("fixtures/s04_fade.json"),
        include_str!("fixtures/s05_trend_up2.json"),
        include_str!("fixtures/s06_choppy2.json"),
        include_str!("fixtures/s07_trend_down2.json"),
        include_str!("fixtures/s08_fade2.json"),
        include_str!("fixtures/s09_theme_chip.json"),
        include_str!("fixtures/s10_theme_newenergy.json"),
    ];
    FILES
        .iter()
        .map(|s| serde_json::from_str(s).expect("fixture json"))
        .collect()
}

pub fn diagnose_by_style(panel: &[FixtureSeries]) -> Vec<(FactorStyle, DiagnoseMetrics)> {
    let mut map: std::collections::BTreeMap<u8, HitCounters> = std::collections::BTreeMap::new();
    for s in panel {
        let style = factor::style_for_stock(&s.stock());
        let key = match style {
            FactorStyle::Default => 0u8,
            FactorStyle::IndexEtf => 1u8,
        };
        let hits = walk_forward_hits(s, BenchVariant::Enhanced, 1, 50);
        let entry = map.entry(key).or_default();
        merge_hits(entry, &hits);
    }
    map.into_iter()
        .map(|(k, hits)| {
            let style = if k == 0 {
                FactorStyle::Default
            } else {
                FactorStyle::IndexEtf
            };
            (style, metrics_from_hits(hits))
        })
        .collect()
}

pub fn run_compare(panel: &[FixtureSeries]) -> CompareReport {
    let (legacy_diagnose, enhanced_diagnose) = panel_diagnose_compare(panel);
    let (legacy_screen, enhanced_screen) = panel_screen_compare(panel, 3, 50);
    let enhanced_by_style = diagnose_by_style(panel);
    CompareReport {
        legacy_diagnose,
        enhanced_diagnose,
        legacy_screen,
        enhanced_screen,
        enhanced_by_style,
    }
}

/// 门禁：全 panel Enhanced ≥ Legacy；原始 8 序列（排除主题 ETF）不低于黄金底线。
pub fn assert_enhanced_better(report: &CompareReport) -> Result<(), String> {
    report.print_stderr();
    check_vs_legacy(report)
}

/// 推荐入口：带 panel，以便在核心子集上校验黄金底线。
pub fn assert_enhanced_better_with_panel(panel: &[FixtureSeries]) -> Result<(), String> {
    let report = run_compare(panel);
    report.print_stderr();
    check_vs_legacy(&report)?;

    let core: Vec<FixtureSeries> = panel
        .iter()
        .filter(|s| !matches!(s.code.as_str(), "512760" | "516160"))
        .cloned()
        .collect();
    if core.len() < 6 {
        return Ok(());
    }
    let gold_report = run_compare(&core);
    eprintln!("--- gold subset (excl. theme ETF) ---");
    gold_report.print_stderr();
    let e = &gold_report.enhanced_diagnose;
    let es = &gold_report.enhanced_screen;
    if e.actionable_accuracy + 1e-9 < GOLD_ACTIONABLE {
        return Err(format!(
            "gold subset actionable {:.1} < gold {:.1}",
            e.actionable_accuracy, GOLD_ACTIONABLE
        ));
    }
    if e.all_day_accuracy + 1e-9 < GOLD_ALL_DAY {
        return Err(format!(
            "gold subset all_day {:.1} < gold {:.1}",
            e.all_day_accuracy, GOLD_ALL_DAY
        ));
    }
    let screen_gold_ok = es.topk_next_up_hit + 1e-9 >= GOLD_TOPK_HIT
        || es.topk_avg_ret + 1e-12 >= GOLD_TOPK_AVG_RET;
    if !screen_gold_ok {
        return Err(format!(
            "gold subset screen fail: hit={:.1} avg_ret={:.5}",
            es.topk_next_up_hit, es.topk_avg_ret
        ));
    }
    Ok(())
}

fn check_vs_legacy(report: &CompareReport) -> Result<(), String> {
    let l = &report.legacy_diagnose;
    let e = &report.enhanced_diagnose;
    let ls = &report.legacy_screen;
    let es = &report.enhanced_screen;

    if e.total_all < 30 {
        return Err(format!("样本过少 total_all={}", e.total_all));
    }
    let min_act = 30u32.max(l.total_act * 8 / 10);
    if e.total_act < min_act {
        return Err(format!(
            "Enhanced 出手过少 act={} < min_act={}（疑似刷准确率）",
            e.total_act, min_act
        ));
    }
    if e.actionable_accuracy + 1e-9 < l.actionable_accuracy {
        return Err(format!(
            "actionable_accuracy Enhanced {:.1} < Legacy {:.1}",
            e.actionable_accuracy, l.actionable_accuracy
        ));
    }
    if e.all_day_accuracy + 0.5 + 1e-9 < l.all_day_accuracy {
        return Err(format!(
            "all_day_accuracy Enhanced {:.1} 明显低于 Legacy {:.1}",
            e.all_day_accuracy, l.all_day_accuracy
        ));
    }

    let act_better = e.actionable_accuracy > l.actionable_accuracy + 1e-9;
    let day_better = e.all_day_accuracy > l.all_day_accuracy + 1e-9;
    let hit_better = es.topk_next_up_hit > ls.topk_next_up_hit + 1e-9;
    let ret_better = es.topk_avg_ret > ls.topk_avg_ret + 1e-12;
    // 扩展 panel 后截面波动略大，命中容差 1.0pp
    let hit_ok = es.topk_next_up_hit + 1.0 + 1e-9 >= ls.topk_next_up_hit;
    let ret_ok = es.topk_avg_ret + 1e-6 >= ls.topk_avg_ret;

    if act_better || day_better {
        if !hit_ok && !ret_ok {
            return Err("诊股更优但选股 TopK 命中与收益双双变差".into());
        }
        return Ok(());
    }
    if (hit_better && ret_ok) || (ret_better && hit_ok) {
        return Ok(());
    }
    Err(
        "Enhanced 未在诊股 actionable/all_day 或选股 TopK 上取得相对 Legacy 的优势".into(),
    )
}

/// 计算 panel 上各 Alpha 因子 vs 次日收益的 Spearman IC。
pub fn alpha_factor_ics(panel: &[FixtureSeries], lookback: usize) -> Vec<(String, f64, usize)> {
    use std::collections::HashMap;
    let lookback = lookback.max(factor::MIN_BARS);
    let mut samples: HashMap<String, (Vec<f64>, Vec<f64>)> = HashMap::new();
    for s in panel {
        let bars = &s.bars;
        if bars.len() < lookback + 2 {
            continue;
        }
        for i in lookback..(bars.len() - 1) {
            let window = &bars[i + 1 - lookback..=i];
            let Some(av) = alpha::compute(window) else {
                continue;
            };
            let px = bars[i].close;
            let nx = bars[i + 1].close;
            if px <= 0.0 {
                continue;
            }
            let ret = (nx - px) / px;
            for (name, &val) in av.names.iter().zip(av.values.iter()) {
                if !val.is_finite() {
                    continue;
                }
                let e = samples.entry((*name).to_string()).or_default();
                e.0.push(val);
                e.1.push(ret);
            }
        }
    }
    let mut out: Vec<(String, f64, usize)> = samples
        .into_iter()
        .map(|(k, (xs, ys))| {
            let n = xs.len();
            (k, spearman_ic(&xs, &ys), n)
        })
        .collect();
    out.sort_by(|a, b| b.1.abs().partial_cmp(&a.1.abs()).unwrap_or(std::cmp::Ordering::Equal));
    out
}

fn spearman_ic(xs: &[f64], ys: &[f64]) -> f64 {
    let n = xs.len();
    if n < 10 || ys.len() != n {
        return 0.0;
    }
    let rx = ranks(xs);
    let ry = ranks(ys);
    let mx = rx.iter().sum::<f64>() / n as f64;
    let my = ry.iter().sum::<f64>() / n as f64;
    let mut num = 0.0;
    let mut dx = 0.0;
    let mut dy = 0.0;
    for i in 0..n {
        let a = rx[i] - mx;
        let b = ry[i] - my;
        num += a * b;
        dx += a * a;
        dy += b * b;
    }
    let den = (dx * dy).sqrt();
    if den < 1e-12 {
        0.0
    } else {
        num / den
    }
}

fn ranks(xs: &[f64]) -> Vec<f64> {
    let n = xs.len();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&i, &j| xs[i].partial_cmp(&xs[j]).unwrap_or(std::cmp::Ordering::Equal));
    let mut r = vec![0.0; n];
    let mut i = 0;
    while i < n {
        let mut j = i;
        while j + 1 < n && (xs[order[j + 1]] - xs[order[i]]).abs() < 1e-15 {
            j += 1;
        }
        let avg = (i + j) as f64 / 2.0 + 1.0;
        for k in i..=j {
            r[order[k]] = avg;
        }
        i = j + 1;
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixtures_load() {
        let panel = load_builtin_panel();
        assert_eq!(panel.len(), 10);
        for s in &panel {
            assert!(s.bars.len() >= 120, "{} bars={}", s.code, s.bars.len());
        }
        // 主题 ETF 走 Default
        let chip = panel.iter().find(|s| s.code == "512760").expect("chip");
        assert_eq!(
            factor::style_for_stock(&chip.stock()),
            FactorStyle::Default
        );
        let idx = panel.iter().find(|s| s.code == "510300").expect("300");
        assert_eq!(
            factor::style_for_stock(&idx.stock()),
            FactorStyle::IndexEtf
        );
    }

    #[test]
    fn alpha_ic_weights_stable() {
        let panel = load_builtin_panel();
        let ics = alpha_factor_ics(&panel, 50);
        assert!(!ics.is_empty());
        for (name, ic, n) in &ics {
            assert!(*n > 100, "{name} n={n}");
            let expect = alpha::expected_ic_sign(name);
            let got = if *ic >= 0.0 { 1 } else { -1 };
            // 近零 IC 不强制符号
            if ic.abs() < 0.015 {
                continue;
            }
            assert_eq!(
                got, expect,
                "IC sign mismatch for {name}: ic={ic:.4} expect={expect}"
            );
        }
    }

    #[test]
    fn algo_ab_accuracy_enhanced_better() {
        let panel = load_builtin_panel();
        if let Err(e) = assert_enhanced_better_with_panel(&panel) {
            panic!("A/B gate failed: {e}");
        }
    }

    #[test]
    fn compare_report_prints() {
        let panel = load_builtin_panel();
        let report = run_compare(&panel);
        report.print_stderr();
        assert!(report.legacy_diagnose.total_all > 0);
        assert!(report.enhanced_diagnose.total_all > 0);
        assert!(!report.enhanced_by_style.is_empty());
    }

    #[test]
    fn cross_section_rank_single_ok() {
        let mut picks = vec![DayPick {
            up: 60.0,
            factor_score: 1.0,
            alpha_score: 0.5,
            rank_score: 0.0,
            next_ret: 0.01,
        }];
        apply_rank_scores(&mut picks);
        assert_eq!(picks[0].rank_score, 0.0);
    }
}
