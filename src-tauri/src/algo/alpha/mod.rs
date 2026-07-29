//! Qlib Alpha158 风格 OHLCV 因子子集（纯函数，无 IO）。
//!
//! 公式对齐 Microsoft Qlib Alpha158 中仅依赖 open/high/low/close/volume 的项；
//! 无 VWAP 时用典型价 `(H+L+C)/3` 作 `tp_proxy`。

use crate::models::DailyBar;

#[derive(Debug, Clone)]
pub struct AlphaVector {
    pub names: Vec<&'static str>,
    pub values: Vec<f64>,
}

impl AlphaVector {
    /// 将因子压成 `[-2.5, 2.5]` 综合分（方向已按预测涨跌符号对齐）。
    pub fn to_score(&self) -> f64 {
        if self.values.is_empty() {
            return 0.0;
        }
        let mut acc = 0.0;
        let mut wsum = 0.0;
        for (name, &v) in self.names.iter().zip(self.values.iter()) {
            if !v.is_finite() {
                continue;
            }
            let (signed, w) = signed_weight(name, v);
            acc += signed * w;
            wsum += w;
        }
        if wsum <= 1e-12 {
            return 0.0;
        }
        (acc / wsum * 2.5).clamp(-2.5, 2.5)
    }
}

/// 计算 Alpha158 精选子集；K 线不足 30 根时返回 `None`。
pub fn compute(bars: &[DailyBar]) -> Option<AlphaVector> {
    if bars.len() < 30 {
        return None;
    }
    let n = bars.len();
    let last = bars.last()?;
    let close = last.close;
    if close <= 0.0 {
        return None;
    }
    let open = last.open;
    let high = last.high;
    let low = last.low;
    let volume = last.volume.max(0.0);
    let hl_range = (high - low).abs().max(1e-9);

    // —— K 线结构（单日）——
    let kmid = (close - open) / hl_range;
    let klen = hl_range / close;
    let kup = (high - close.max(open)) / hl_range;
    let klow = (close.min(open) - low) / hl_range;
    let ksft = (2.0 * close - high - low) / hl_range;

    let mut names = vec!["KMID", "KLEN", "KUP", "KLOW", "KSFT"];
    let mut values = vec![kmid, klen, kup, klow, ksft];

    // —— 趋势 ROC / MA 比 ——
    for w in [5usize, 10, 20] {
        if let Some(roc) = roc(bars, w) {
            names.push(match w {
                5 => "ROC_5",
                10 => "ROC_10",
                _ => "ROC_20",
            });
            values.push(roc);
        }
        if let Some(ma) = sma_close(bars, w) {
            if ma > 0.0 {
                names.push(match w {
                    5 => "MA_CLOSE_5",
                    10 => "MA_CLOSE_10",
                    _ => "MA_CLOSE_20",
                });
                // close/ma - 1：价格相对均线（正=强势）
                values.push(close / ma - 1.0);
            }
        }
    }

    // —— 波动 STD / RSV ——
    for w in [5usize, 20] {
        if let Some(s) = std_close(bars, w) {
            names.push(if w == 5 { "STD_5" } else { "STD_20" });
            values.push(s / close);
        }
    }
    for w in [10usize, 20] {
        if let Some(r) = rsv(bars, w) {
            names.push(if w == 10 { "RSV_10" } else { "RSV_20" });
            values.push(r);
        }
    }

    // —— 价量 ——
    if let Some(c) = corr_close_volume(bars, 10) {
        names.push("CORR_CV_10");
        values.push(c);
    }
    if let Some(vma) = sma_volume(bars, 5) {
        if vma > 0.0 {
            names.push("VMA_5_RATIO");
            values.push(volume / vma - 1.0);
        }
    }
    if let Some(cntd) = cntd(bars, 20) {
        names.push("CNTD_20");
        values.push(cntd);
    }

    // 典型价相对 close（tp_proxy，无 VWAP）
    let tp = (high + low + close) / 3.0;
    names.push("TP_PROXY");
    values.push(tp / close - 1.0);

    let _ = n;
    Some(AlphaVector { names, values })
}

fn signed_weight(name: &str, v: f64) -> (f64, f64) {
    // 权重冻结自 fixtures panel 上因子 vs 次日收益的 Spearman |IC|
    // （lookback=50，见 algo::bench::alpha_factor_ics）；符号：正=看涨。
    // IC 为负的因子在此取反后再加权。
    let (signed, w) = match name {
        "CNTD_20" => (v.clamp(-1.0, 1.0), 1.48),
        "MA_CLOSE_20" => (v.clamp(-0.08, 0.08) * 10.0, 1.39),
        "ROC_20" => (v.clamp(-0.18, 0.18) * 5.0, 1.38),
        "RSV_20" => ((v - 0.5) * 2.0, 1.35),
        "RSV_10" => ((v - 0.5) * 2.0, 1.23),
        "ROC_10" => (v.clamp(-0.12, 0.12) * 8.0, 1.23),
        "MA_CLOSE_10" => (v.clamp(-0.08, 0.08) * 10.0, 1.19),
        "MA_CLOSE_5" => (v.clamp(-0.08, 0.08) * 10.0, 1.12),
        "ROC_5" => (v.clamp(-0.08, 0.08) * 12.0, 1.07),
        // IC≈-0.06：典型价偏高偏空
        "TP_PROXY" => ((-v).clamp(-0.02, 0.02) * 20.0, 0.61),
        "KSFT" => (v.clamp(-1.0, 1.0), 0.55),
        "CORR_CV_10" => (v.clamp(-1.0, 1.0) * 0.5, 0.42),
        "KLOW" => (v.clamp(-1.0, 1.0), 0.41),
        "KMID" => (v.clamp(-1.0, 1.0), 0.37),
        "STD_20" => ((-v).clamp(-0.05, 0.05) * 8.0, 0.27),
        "KUP" => ((-v).clamp(-1.0, 1.0), 0.18),
        // IC≈-0.01：放量追价略偏空
        "VMA_5_RATIO" => ((-v).clamp(-1.0, 1.0) * 0.4, 0.13),
        "KLEN" => (v.clamp(-0.5, 0.5), 0.09),
        "STD_5" => ((-v).clamp(-0.05, 0.05) * 8.0, 0.03),
        _ => (v.clamp(-1.0, 1.0), 0.10),
    };
    (signed, w)
}

/// fixtures 上冻结的 IC 符号期望（供回归：正=因子与次日收益同向）。
pub fn expected_ic_sign(name: &str) -> i8 {
    match name {
        "TP_PROXY" | "STD_20" | "STD_5" | "KUP" | "VMA_5_RATIO" => -1,
        _ => 1,
    }
}

fn roc(bars: &[DailyBar], period: usize) -> Option<f64> {
    if bars.len() <= period {
        return None;
    }
    let curr = bars.last()?.close;
    let prev = bars[bars.len() - 1 - period].close;
    if prev <= 0.0 {
        return None;
    }
    Some((curr - prev) / prev)
}

fn sma_close(bars: &[DailyBar], period: usize) -> Option<f64> {
    if bars.len() < period {
        return None;
    }
    let sum: f64 = bars[bars.len() - period..].iter().map(|b| b.close).sum();
    Some(sum / period as f64)
}

fn sma_volume(bars: &[DailyBar], period: usize) -> Option<f64> {
    if bars.len() < period {
        return None;
    }
    let sum: f64 = bars[bars.len() - period..].iter().map(|b| b.volume).sum();
    Some(sum / period as f64)
}

fn std_close(bars: &[DailyBar], period: usize) -> Option<f64> {
    if bars.len() < period {
        return None;
    }
    let slice = &bars[bars.len() - period..];
    let mean = slice.iter().map(|b| b.close).sum::<f64>() / period as f64;
    let var = slice
        .iter()
        .map(|b| {
            let d = b.close - mean;
            d * d
        })
        .sum::<f64>()
        / period as f64;
    Some(var.sqrt())
}

/// RSV = (close - llv) / (hhv - llv)
fn rsv(bars: &[DailyBar], period: usize) -> Option<f64> {
    if bars.len() < period {
        return None;
    }
    let slice = &bars[bars.len() - period..];
    let hhv = slice.iter().map(|b| b.high).fold(f64::NEG_INFINITY, f64::max);
    let llv = slice.iter().map(|b| b.low).fold(f64::INFINITY, f64::min);
    let span = (hhv - llv).abs().max(1e-9);
    let close = bars.last()?.close;
    Some(((close - llv) / span).clamp(0.0, 1.0))
}

fn corr_close_volume(bars: &[DailyBar], period: usize) -> Option<f64> {
    if bars.len() < period {
        return None;
    }
    let slice = &bars[bars.len() - period..];
    let xs: Vec<f64> = slice.iter().map(|b| b.close).collect();
    let ys: Vec<f64> = slice.iter().map(|b| b.volume).collect();
    let mx = xs.iter().sum::<f64>() / period as f64;
    let my = ys.iter().sum::<f64>() / period as f64;
    let mut num = 0.0;
    let mut dx2 = 0.0;
    let mut dy2 = 0.0;
    for i in 0..period {
        let dx = xs[i] - mx;
        let dy = ys[i] - my;
        num += dx * dy;
        dx2 += dx * dx;
        dy2 += dy * dy;
    }
    let den = (dx2 * dy2).sqrt();
    if den < 1e-12 {
        return Some(0.0);
    }
    Some((num / den).clamp(-1.0, 1.0))
}

/// 近 period 日上涨天数占比 − 下跌天数占比 ∈ [-1, 1]
fn cntd(bars: &[DailyBar], period: usize) -> Option<f64> {
    if bars.len() < period + 1 {
        return None;
    }
    let start = bars.len() - period;
    let mut up = 0.0;
    let mut down = 0.0;
    for i in start..bars.len() {
        let chg = bars[i].close - bars[i - 1].close;
        if chg > 0.0 {
            up += 1.0;
        } else if chg < 0.0 {
            down += 1.0;
        }
    }
    let t = period as f64;
    Some((up - down) / t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(o: f64, h: f64, l: f64, c: f64, v: f64) -> DailyBar {
        DailyBar {
            date: "2024-01-01".into(),
            open: o,
            high: h,
            low: l,
            close: c,
            volume: v,
            change_pct: None,
        }
    }

    #[test]
    fn uptrend_alpha_score_positive() {
        let bars: Vec<DailyBar> = (0..40)
            .map(|i| {
                let c = 100.0 + i as f64 * 0.8;
                bar(c - 0.3, c + 0.5, c - 0.6, c, 1_000_000.0 + i as f64 * 5_000.0)
            })
            .collect();
        let a = compute(&bars).expect("alpha");
        assert!(a.values.len() >= 10);
        assert!(a.to_score() > 0.0, "score={}", a.to_score());
    }

    #[test]
    fn downtrend_alpha_score_negative() {
        let bars: Vec<DailyBar> = (0..40)
            .map(|i| {
                let c = 130.0 - i as f64 * 0.8;
                bar(c + 0.3, c + 0.6, c - 0.5, c, 1_000_000.0)
            })
            .collect();
        let a = compute(&bars).expect("alpha");
        assert!(a.to_score() < 0.0, "score={}", a.to_score());
    }

    #[test]
    fn kmid_formula() {
        let mut bars: Vec<DailyBar> = (0..35).map(|_| bar(10.0, 11.0, 9.0, 10.0, 1e6)).collect();
        // 最后一根：开10 高12 低8 收11 → KMID=(11-10)/(12-8)=0.25
        *bars.last_mut().unwrap() = bar(10.0, 12.0, 8.0, 11.0, 1e6);
        let a = compute(&bars).expect("alpha");
        let idx = a.names.iter().position(|n| *n == "KMID").unwrap();
        assert!((a.values[idx] - 0.25).abs() < 1e-9);
    }
}
