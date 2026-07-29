//! 技术面单源信号：bars → 得分/结论（再经 fuse 成概率）。

mod structure;

use crate::algo::bs_markers::{self, macd_cross_on_last};
use crate::algo::factor::{self, FactorStyle};
use crate::algo::fuse::{contrib, neutral};
use crate::models::{BsMarkerKind, DailyBar, SignalContribution, Stock};

pub use structure::eval_structure;

/// 选股 / 诊股默认 / bench Enhanced 对齐的技术源：`(id, enabled, weight)`
pub fn default_tech_source_specs() -> &'static [(&'static str, bool, f64)] {
    &[
        ("factor", true, 33.0),
        ("momentum", true, 22.0),
        ("mean_reversion", false, 15.0),
        ("volume", true, 12.0),
        ("pattern", true, 12.0),
        ("structure", true, 12.0),
    ]
}

pub fn eval_factor(stock: &Stock, bars: &[DailyBar], horizon_days: u32) -> SignalContribution {
    let style = factor::style_for_stock(stock);
    match factor::compute_styled_for_horizon(bars, style, horizon_days) {
        Some(f) => {
            let note = if f.hints.is_empty() {
                format!("综合得分 {:+.2}", f.score)
            } else {
                f.hints.join("，")
            };
            contrib("factor", "技术多因子", "技术面", f.score, note, "ok")
        }
        None => neutral("factor", "技术多因子", "K线不足"),
    }
}

pub fn eval_momentum(stock: &Stock, bars: &[DailyBar], horizon_days: u32) -> SignalContribution {
    if bars.len() < 15 {
        return neutral("momentum", "趋势动量", "K线不足");
    }
    let n = bars.len();
    let c0 = bars[n - 1].close;
    let c1 = bars[n.saturating_sub(2)].close;
    let c3 = bars[n.saturating_sub(4)].close;
    let c5 = bars[n.saturating_sub(6)].close;
    let c10 = bars[n.saturating_sub(11)].close;
    if c1 <= 0.0 || c3 <= 0.0 || c5 <= 0.0 || c10 <= 0.0 {
        return neutral("momentum", "趋势动量", "价格异常");
    }
    let m1 = (c0 - c1) / c1;
    let m3 = (c0 - c3) / c3;
    let m5 = (c0 - c5) / c5;
    let m10 = (c0 - c10) / c10;
    let h = horizon_days.clamp(1, 5) as usize;
    let ch = bars[n.saturating_sub(h + 1)].close;
    let mh = if ch > 0.0 { (c0 - ch) / ch } else { m5 };

    let (score, note) = if h <= 1 {
        if factor::style_for_stock(stock) == FactorStyle::IndexEtf {
            let score = if m3.abs() < 0.008 {
                0.0
            } else {
                (m3 * 12.0).clamp(-1.0, 1.0)
            };
            (
                score,
                format!("宽基互补·3日动量 {:+.1}%（不重复隔日反向）", m3 * 100.0),
            )
        } else {
            (
                (m5 * 12.0 + m10 * 6.0).clamp(-2.5, 2.5),
                format!(
                    "1日 {:+.1}% / 5日 {:+.1}% / 10日 {:+.1}%",
                    m1 * 100.0,
                    m5 * 100.0,
                    m10 * 100.0
                ),
            )
        }
    } else {
        let score = (mh * 14.0 + m10 * 5.0).clamp(-2.5, 2.5);
        (
            score,
            format!("{h}日动量 {:+.1}% / 10日 {:+.1}%", mh * 100.0, m10 * 100.0),
        )
    };
    contrib("momentum", "趋势动量", "技术面", score, note, "ok")
}

pub fn eval_mean_reversion(bars: &[DailyBar], horizon_days: u32) -> SignalContribution {
    if bars.len() < 25 {
        return neutral("mean_reversion", "均值回归", "K线不足");
    }
    let factors = match factor::compute(bars) {
        Some(f) => f,
        None => return neutral("mean_reversion", "均值回归", "指标不足"),
    };
    let price = bars.last().map(|b| b.close).unwrap_or(0.0);
    let dev = if factors.ma20 > 0.0 {
        (price - factors.ma20) / factors.ma20
    } else {
        0.0
    };
    let mut score = (-dev * 15.0).clamp(-2.5, 2.5);
    if factors.rsi14 > 70.0 {
        score -= 0.6;
    } else if factors.rsi14 < 30.0 {
        score += 0.6;
    }
    if horizon_days > 1 {
        score *= 0.35;
    }
    contrib(
        "mean_reversion",
        "均值回归",
        "技术面",
        score.clamp(-2.5, 2.5),
        format!("相对MA20 {:+.1}% · RSI {:.0}", dev * 100.0, factors.rsi14),
        "ok",
    )
}

pub fn eval_volume(stock: &Stock, bars: &[DailyBar], horizon_days: u32) -> SignalContribution {
    if bars.len() < 20 {
        return neutral("volume", "量价确认", "K线不足");
    }
    let n = bars.len();
    let today = &bars[n - 1];
    let prev = &bars[n - 2];
    let avg_vol: f64 = bars[n - 20..].iter().map(|b| b.volume).sum::<f64>() / 20.0;
    let vr = if avg_vol > 0.0 {
        today.volume / avg_vol
    } else {
        1.0
    };
    let chg = if prev.close > 0.0 {
        (today.close - prev.close) / prev.close
    } else {
        0.0
    };

    let index = factor::style_for_stock(stock) == FactorStyle::IndexEtf;
    let (score, note) = if horizon_days > 1 {
        if vr > 1.4 && chg > 0.005 {
            (0.9, format!("放量确认上涨 · 量比 {:.1}", vr))
        } else if vr > 1.4 && chg < -0.005 {
            (-0.9, format!("放量确认下跌 · 量比 {:.1}", vr))
        } else if vr < 0.7 {
            (0.1 * chg.signum(), format!("缩量整理 · 量比 {:.1}", vr))
        } else {
            (chg * 6.0, format!("量能中性 · 量比 {:.1}", vr))
        }
    } else if index {
        if vr > 1.4 && chg > 0.005 {
            (-0.6, format!("放量追涨慎用 · 量比 {:.1}", vr))
        } else if vr > 1.4 && chg < -0.005 {
            (0.5, format!("放量下跌或钝化 · 量比 {:.1}", vr))
        } else if vr < 0.7 {
            (0.15 * (-chg.signum()), format!("缩量 · 量比 {:.1}", vr))
        } else {
            (-chg * 5.0, format!("量能中性偏反向 · 量比 {:.1}", vr))
        }
    } else if vr > 1.4 && chg > 0.005 {
        (1.2, format!("放量上涨 · 量比 {:.1}", vr))
    } else if vr > 1.4 && chg < -0.005 {
        (-1.2, format!("放量下跌 · 量比 {:.1}", vr))
    } else if vr < 0.7 {
        (-0.2 * chg.signum(), format!("缩量整理 · 量比 {:.1}", vr))
    } else {
        (chg * 8.0, format!("量能中性 · 量比 {:.1}", vr))
    };
    contrib(
        "volume",
        "量价确认",
        "技术面",
        score.clamp(-2.5, 2.5),
        note,
        "ok",
    )
}

/// Sequoia 风格形态：MA 金叉/死叉、MACD 交叉、放量突破近高/低。
pub fn eval_pattern(bars: &[DailyBar], horizon_days: u32) -> SignalContribution {
    if bars.len() < 25 {
        return neutral("pattern", "技术形态", "K线不足");
    }
    let n = bars.len();
    let mut score: f64 = 0.0;
    let mut notes = Vec::new();

    // MA5 / MA20 金叉死叉（末两日）
    let ma5_now = sma_at(bars, 5, n - 1);
    let ma20_now = sma_at(bars, 20, n - 1);
    let ma5_prev = sma_at(bars, 5, n - 2);
    let ma20_prev = sma_at(bars, 20, n - 2);
    if let (Some(a0), Some(b0), Some(a1), Some(b1)) = (ma5_prev, ma20_prev, ma5_now, ma20_now) {
        if a0 <= b0 && a1 > b1 {
            score += 1.0;
            notes.push("MA5上穿MA20".into());
        } else if a0 >= b0 && a1 < b1 {
            score -= 1.0;
            notes.push("MA5下穿MA20".into());
        } else if a1 > b1 {
            score += 0.25;
        } else if a1 < b1 {
            score -= 0.25;
        }
    }

    // MACD 当日交叉（与 bs_markers 同一定义）
    match macd_cross_on_last(bars) {
        Some(BsMarkerKind::Buy) => {
            score += 1.1;
            notes.push("MACD金叉".into());
        }
        Some(BsMarkerKind::Sell) => {
            score -= 1.1;
            notes.push("MACD死叉".into());
        }
        None => {
            let _ = bs_markers::MIN_BARS;
        }
    }

    // 放量突破近 20 日高/低
    if n >= 21 {
        let today = &bars[n - 1];
        let window = &bars[n - 21..n - 1];
        let hh = window.iter().map(|b| b.high).fold(f64::NEG_INFINITY, f64::max);
        let ll = window.iter().map(|b| b.low).fold(f64::INFINITY, f64::min);
        let avg_vol: f64 = window.iter().map(|b| b.volume).sum::<f64>() / 20.0;
        let vr = if avg_vol > 0.0 {
            today.volume / avg_vol
        } else {
            1.0
        };
        if vr > 1.5 && today.close > hh && hh.is_finite() {
            score += 0.9;
            notes.push(format!("放量突破20日高 · 量比{:.1}", vr));
        } else if vr > 1.5 && today.close < ll && ll.is_finite() {
            score -= 0.9;
            notes.push(format!("放量跌破20日低 · 量比{:.1}", vr));
        }
    }

    if horizon_days > 1 {
        score *= 0.85;
    }

    if notes.is_empty() {
        notes.push("形态中性".into());
    }
    contrib(
        "pattern",
        "技术形态",
        "技术面",
        score.clamp(-2.5, 2.5),
        notes.join(" · "),
        "ok",
    )
}

fn sma_at(bars: &[DailyBar], period: usize, end_inclusive: usize) -> Option<f64> {
    if end_inclusive + 1 < period || end_inclusive >= bars.len() {
        return None;
    }
    let start = end_inclusive + 1 - period;
    let sum: f64 = bars[start..=end_inclusive].iter().map(|b| b.close).sum();
    Some(sum / period as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::DailyBar;

    fn bar(close: f64, vol: f64) -> DailyBar {
        DailyBar {
            date: "2024-01-01".into(),
            open: close,
            high: close * 1.01,
            low: close * 0.99,
            close,
            volume: vol,
            change_pct: None,
        }
    }

    #[test]
    fn pattern_detects_ma_golden_cross() {
        // 长跌后急涨，制造 MA5 上穿 MA20
        let mut closes = Vec::new();
        for i in 0..25 {
            closes.push(120.0 - i as f64 * 1.5);
        }
        for i in 0..10 {
            closes.push(82.5 + i as f64 * 3.0);
        }
        let bars: Vec<_> = closes
            .iter()
            .enumerate()
            .map(|(i, &c)| {
                let mut b = bar(c, 1_000_000.0);
                b.date = format!("2024-01-{:02}", (i % 28) + 1);
                b
            })
            .collect();
        let c = eval_pattern(&bars, 1);
        assert_eq!(c.status, "ok");
        assert!(
            c.note.contains("MA5") || c.up_probability != 50.0,
            "note={}",
            c.note
        );
    }
}
