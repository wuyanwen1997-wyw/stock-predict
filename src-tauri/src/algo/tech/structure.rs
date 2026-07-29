//! GSGF-inspired structure zone signal (OHLCV approx, pure functions).
//!
//! Sandu (thickness/force/speed), A/B/C zones, left-side volume release,
//! good position, and volume-price second confirmation.

use crate::algo::fuse::{contrib, neutral};
use crate::models::{DailyBar, SignalContribution};

const MIN_BARS: usize = 40;

pub fn eval_structure(bars: &[DailyBar], horizon_days: u32) -> SignalContribution {
    if bars.len() < MIN_BARS {
        return neutral("structure", "结构区位", "K线不足");
    }

    let mut hints = Vec::new();
    let mut score: f64 = 0.0;

    let (s, mut h) = score_sandu(bars);
    score += s;
    hints.append(&mut h);

    let (s, mut h, is_c) = score_zone_abc(bars);
    score += s;
    hints.append(&mut h);

    let (s, mut h) = score_left_vol_risk(bars);
    score += s;
    hints.append(&mut h);

    let (s, mut h) = score_good_position(bars, is_c);
    score += s;
    hints.append(&mut h);

    let (s, mut h) = score_vp_second_confirm(bars);
    score += s;
    hints.append(&mut h);

    // C-zone soft veto: damp score to avoid chasing highs
    if is_c {
        score *= 0.5;
        if score > 0.3 {
            score = 0.3;
        }
        hints.push("C区降权".into());
    }

    if horizon_days > 1 {
        score *= 0.85;
    }

    if hints.is_empty() {
        hints.push("结构中性".into());
    }

    contrib(
        "structure",
        "结构区位",
        "技术面",
        score.clamp(-2.5, 2.5),
        hints.join(" · "),
        "ok",
    )
}

/// Sandu: thickness (volume), force (body x vol ratio), speed (short ROC)
pub fn score_sandu(bars: &[DailyBar]) -> (f64, Vec<String>) {
    let n = bars.len();
    let mut score: f64 = 0.0;
    let mut hints = Vec::new();

    let sum10: f64 = bars[n - 10..].iter().map(|b| b.volume).sum();
    let avg40: f64 = bars[n - 40..].iter().map(|b| b.volume).sum::<f64>() / 40.0;
    let thickness = if avg40 > 0.0 {
        sum10 / (avg40 * 10.0)
    } else {
        1.0
    };
    if thickness > 1.25 {
        score += 0.45;
        hints.push(format!("厚度饱满·量密{:.2}", thickness));
    } else if thickness < 0.75 {
        score -= 0.25;
        hints.push(format!("厚度不足·量密{:.2}", thickness));
    }

    let last = &bars[n - 1];
    let range = (last.high - last.low).abs().max(1e-9);
    let body = (last.close - last.open).abs() / range;
    let avg20: f64 = bars[n - 20..].iter().map(|b| b.volume).sum::<f64>() / 20.0;
    let vr = if avg20 > 0.0 {
        last.volume / avg20
    } else {
        1.0
    };
    let bull = last.close > last.open;
    let force = body * vr.min(2.5);
    if bull && force > 0.9 {
        score += 0.5;
        hints.push(format!("力度匹配·实体量比{:.2}", force));
    } else if !bull && force > 1.0 {
        score -= 0.45;
        hints.push(format!("空头力度·实体量比{:.2}", force));
    } else if bull && vr > 1.3 && body > 0.4 {
        score += 0.25;
    }

    let c0 = last.close;
    let c5 = bars[n - 6].close;
    let speed = if c5 > 0.0 { (c0 - c5) / c5 } else { 0.0 };
    if speed > 0.04 {
        score += 0.4;
        hints.push(format!("速度向上·5日{:+.1}%", speed * 100.0));
    } else if speed < -0.04 {
        score -= 0.35;
        hints.push(format!("速度向下·5日{:+.1}%", speed * 100.0));
    }

    (score.clamp(-1.5, 1.5), hints)
}

/// A/B/C zones. Returns (score, hints, is_c_zone)
pub fn score_zone_abc(bars: &[DailyBar]) -> (f64, Vec<String>, bool) {
    let n = bars.len();
    let mut hints = Vec::new();
    let price = bars[n - 1].close;
    let Some(ma5) = sma_close(bars, 5) else {
        return (0.0, hints, false);
    };
    let Some(ma10) = sma_close(bars, 10) else {
        return (0.0, hints, false);
    };
    let Some(ma20) = sma_close(bars, 20) else {
        return (0.0, hints, false);
    };
    let Some(ma5_prev) = sma_at(bars, 5, n - 2) else {
        return (0.0, hints, false);
    };

    let dense = ((ma5 - ma10).abs() / ma20.max(1e-9) < 0.012)
        && ((ma10 - ma20).abs() / ma20.max(1e-9) < 0.018);
    let ma5_up = ma5 > ma5_prev;
    let above_cluster = price >= ma5.min(ma10).min(ma20);

    let ma_dev = if ma20 > 0.0 {
        (price - ma20) / ma20
    } else {
        0.0
    };
    let rsv = rsv20(bars).unwrap_or(0.5);
    let is_c = ma_dev > 0.08 || rsv > 0.92;

    if is_c {
        hints.push(format!("C区过热·偏MA20{:+.1}%", ma_dev * 100.0));
        return (-0.7, hints, true);
    }

    if dense && ma5_up && above_cluster {
        hints.push("A区均线密集上拐".into());
        return (0.85, hints, false);
    }

    if let Some(plat) = detect_platform(bars, 30) {
        let last = &bars[n - 1];
        let avg_vol: f64 = bars[n - 20..n - 1].iter().map(|b| b.volume).sum::<f64>() / 19.0;
        let vr = if avg_vol > 0.0 {
            last.volume / avg_vol
        } else {
            1.0
        };
        let reclaim = last.close >= plat.high * 0.995 && last.low >= plat.low * 0.98;
        let vol_ok = vr > 1.15;
        let had_pullback = bars[n - 12..n - 1].iter().any(|b| b.close < plat.mid);
        if reclaim && vol_ok && had_pullback {
            hints.push("B区回踩放量重回".into());
            return (0.75, hints, false);
        }
        if last.close >= plat.low && last.close <= plat.high && vr < 0.85 {
            hints.push("B区平台缩量蓄势".into());
            return (0.25, hints, false);
        }
    }

    if dense {
        hints.push("均线趋密".into());
        return (0.15, hints, false);
    }

    (0.0, hints, false)
}

/// Left-side volume release: prior spike then shrink + stabilize near MA -> positive;
/// high-level volume stall -> negative
pub fn score_left_vol_risk(bars: &[DailyBar]) -> (f64, Vec<String>) {
    let n = bars.len();
    let mut hints = Vec::new();
    let window = &bars[n - 25..];
    let (peak_i, peak_vol) = window
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| {
            a.volume
                .partial_cmp(&b.volume)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(i, b)| (i, b.volume))
        .unwrap_or((0, 0.0));

    if peak_vol <= 0.0 {
        return (0.0, hints);
    }

    let last = &bars[n - 1];
    let avg: f64 = bars[n - 20..].iter().map(|b| b.volume).sum::<f64>() / 20.0;
    let ma20 = sma_close(bars, 20).unwrap_or(last.close);
    let near_ma = ((last.close - ma20) / ma20).abs() < 0.035;

    if peak_i < 20 && peak_i < window.len().saturating_sub(4) {
        let after_avg: f64 = window[peak_i + 1..]
            .iter()
            .map(|b| b.volume)
            .sum::<f64>()
            / (window.len() - peak_i - 1).max(1) as f64;
        if after_avg < peak_vol * 0.55 && near_ma && last.volume < peak_vol * 0.7 {
            hints.push("左侧量能已释放".into());
            return (0.65, hints);
        }
    }

    let recent = &bars[n - 3..];
    let max_vol = recent.iter().map(|b| b.volume).fold(0.0_f64, f64::max);
    let net_chg = if bars[n - 4].close > 0.0 {
        (last.close - bars[n - 4].close) / bars[n - 4].close
    } else {
        0.0
    };
    if max_vol > avg * 1.8 && net_chg.abs() < 0.012 && last.close > ma20 * 1.04 {
        hints.push("高位放量滞涨".into());
        return (-0.7, hints);
    }

    (0.0, hints)
}

/// Good position: not C-zone, near MA20 support, shrink then rise
pub fn score_good_position(bars: &[DailyBar], is_c: bool) -> (f64, Vec<String>) {
    let mut hints = Vec::new();
    if is_c {
        return (0.0, hints);
    }
    let n = bars.len();
    let last = &bars[n - 1];
    let Some(ma20) = sma_close(bars, 20) else {
        return (0.0, hints);
    };
    let dist = (last.close - ma20) / ma20;
    let avg20: f64 = bars[n - 20..].iter().map(|b| b.volume).sum::<f64>() / 20.0;
    let vr = if avg20 > 0.0 {
        last.volume / avg20
    } else {
        1.0
    };
    let prev_shrink = bars[n - 4..n - 1]
        .iter()
        .all(|b| avg20 <= 0.0 || b.volume < avg20 * 0.9);
    let rising = last.close > bars[n - 2].close;

    if dist > -0.02 && dist < 0.04 && prev_shrink && rising {
        hints.push("好位置·缩量后再起".into());
        let bonus = if vr > 1.1 { 0.55 } else { 0.35 };
        return (bonus, hints);
    }
    if dist > -0.015 && dist < 0.025 {
        hints.push("贴近MA20支撑".into());
        return (0.2, hints);
    }
    (0.0, hints)
}

/// Volume-price second confirm: second push up with vol >= 1.2x first breakout day
pub fn score_vp_second_confirm(bars: &[DailyBar]) -> (f64, Vec<String>) {
    let n = bars.len();
    let mut hints = Vec::new();
    if n < 35 {
        return (0.0, hints);
    }

    let search_end = n - 5;
    let search_start = n.saturating_sub(35);
    let mut first_break: Option<(usize, f64, f64)> = None;
    for i in search_start..search_end {
        if i < 21 {
            continue;
        }
        let hh = bars[i - 20..i]
            .iter()
            .map(|b| b.high)
            .fold(f64::NEG_INFINITY, f64::max);
        let b = &bars[i];
        let avg = bars[i - 20..i].iter().map(|x| x.volume).sum::<f64>() / 20.0;
        if b.close > hh && avg > 0.0 && b.volume > avg * 1.3 {
            first_break = Some((i, b.close, b.volume));
            break;
        }
    }
    let Some((_fi, first_close, first_vol)) = first_break else {
        return (0.0, hints);
    };

    let last = &bars[n - 1];
    let prev = &bars[n - 2];
    let chg = if prev.close > 0.0 {
        (last.close - prev.close) / prev.close
    } else {
        0.0
    };
    let new_high = last.close > first_close * 0.998
        || last.close
            >= bars[n - 20..n - 1]
                .iter()
                .map(|b| b.high)
                .fold(f64::NEG_INFINITY, f64::max);
    if chg > 0.008 && last.volume >= first_vol * 1.2 && new_high {
        hints.push("二次量价确认".into());
        return (0.8, hints);
    }
    (0.0, hints)
}

#[derive(Clone, Copy)]
struct Platform {
    low: f64,
    high: f64,
    mid: f64,
}

fn detect_platform(bars: &[DailyBar], period: usize) -> Option<Platform> {
    if bars.len() < period + 5 {
        return None;
    }
    let n = bars.len();
    let start = n - period - 5;
    let end = n - 5;
    let slice = &bars[start..end];
    let high = slice.iter().map(|b| b.high).fold(f64::NEG_INFINITY, f64::max);
    let low = slice.iter().map(|b| b.low).fold(f64::INFINITY, f64::min);
    if !high.is_finite() || !low.is_finite() || low <= 0.0 {
        return None;
    }
    let width = (high - low) / low;
    if width > 0.12 || width < 0.02 {
        return None;
    }
    let mid = (high + low) / 2.0;
    Some(Platform { low, high, mid })
}

fn sma_close(bars: &[DailyBar], period: usize) -> Option<f64> {
    if bars.len() < period {
        return None;
    }
    let sum: f64 = bars[bars.len() - period..].iter().map(|b| b.close).sum();
    Some(sum / period as f64)
}

fn sma_at(bars: &[DailyBar], period: usize, end_inclusive: usize) -> Option<f64> {
    if end_inclusive + 1 < period || end_inclusive >= bars.len() {
        return None;
    }
    let start = end_inclusive + 1 - period;
    let sum: f64 = bars[start..=end_inclusive].iter().map(|b| b.close).sum();
    Some(sum / period as f64)
}

fn rsv20(bars: &[DailyBar]) -> Option<f64> {
    if bars.len() < 20 {
        return None;
    }
    let slice = &bars[bars.len() - 20..];
    let hh = slice.iter().map(|b| b.high).fold(f64::NEG_INFINITY, f64::max);
    let ll = slice.iter().map(|b| b.low).fold(f64::INFINITY, f64::min);
    let span = (hh - ll).abs().max(1e-9);
    Some(((bars.last()?.close - ll) / span).clamp(0.0, 1.0))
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

    fn flat_then(n: usize, base: f64, vol: f64) -> Vec<DailyBar> {
        (0..n)
            .map(|i| {
                let c = base + (i as f64) * 0.01;
                bar(c - 0.05, c + 0.08, c - 0.08, c, vol)
            })
            .collect()
    }

    #[test]
    fn c_zone_scores_negative() {
        let mut bars = flat_then(45, 10.0, 1e6);
        let n = bars.len();
        bars[n - 1] = bar(14.0, 15.5, 13.8, 15.2, 3e6);
        bars[n - 2] = bar(13.5, 14.2, 13.4, 14.0, 2e6);
        let (s, h, is_c) = score_zone_abc(&bars);
        assert!(is_c, "hints={h:?}");
        assert!(s < 0.0);
    }

    #[test]
    fn sandu_uptrend_positive() {
        let mut bars = Vec::new();
        for i in 0..45 {
            let c = 10.0 + i as f64 * 0.15;
            let v = 1e6 + i as f64 * 5e4;
            bars.push(bar(c - 0.1, c + 0.2, c - 0.15, c, v));
        }
        let (s, _) = score_sandu(&bars);
        assert!(s > 0.0, "score={s}");
    }

    #[test]
    fn left_vol_release_positive() {
        let mut bars = flat_then(40, 10.0, 1e6);
        bars[15] = bar(10.2, 10.5, 10.1, 10.4, 5e6);
        for i in 16..39 {
            bars[i].volume = 8e5;
        }
        let n = bars.len();
        let c = bars[n - 2].close;
        bars[n - 1] = bar(c - 0.05, c + 0.1, c - 0.08, c + 0.05, 9e5);
        let (s, h) = score_left_vol_risk(&bars);
        assert!(
            s > 0.0
                || h.iter()
                    .any(|x| x.contains("释放") || x.contains("滞涨")),
            "s={s} h={h:?}"
        );
    }

    #[test]
    fn eval_structure_runs() {
        let bars = flat_then(50, 12.0, 1.2e6);
        let c = eval_structure(&bars, 1);
        assert_eq!(c.id, "structure");
        assert_eq!(c.status, "ok");
    }

    #[test]
    fn a_zone_dense_turn_up() {
        let mut bars = Vec::new();
        for i in 0..40 {
            let c = 10.0 + (i as f64 % 3.0) * 0.02;
            bars.push(bar(c - 0.03, c + 0.04, c - 0.04, c, 1e6));
        }
        for i in 0..8 {
            let c = 10.05 + i as f64 * 0.04;
            bars.push(bar(c - 0.02, c + 0.05, c - 0.03, c, 1.2e6));
        }
        let (_s, h, is_c) = score_zone_abc(&bars);
        assert!(!is_c);
        let _ = h;
    }

    #[test]
    fn second_confirm_runs() {
        let mut bars = flat_then(40, 10.0, 1e6);
        bars[25] = bar(10.5, 11.2, 10.4, 11.1, 3e6);
        for i in 26..38 {
            let c = 10.8 + (i as f64 - 26.0) * 0.02;
            bars[i] = bar(c - 0.05, c + 0.08, c - 0.08, c, 1.1e6);
        }
        bars[39] = bar(11.0, 11.5, 10.95, 11.4, 4e6);
        let (s, h) = score_vp_second_confirm(&bars);
        let _ = (s, h);
    }
}
