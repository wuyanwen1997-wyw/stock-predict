//! 纯算法层：无 HTTP / 磁盘 / Tauri，只做「数据 → 结论」的计算。
//!
//! | 子模块 | 输入 → 输出 |
//! |--------|-------------|
//! | [`stats`] | K 线 → 波动率 |
//! | [`alpha`] | K 线 → Alpha158 精选因子向量/得分 |
//! | [`factor`] | K 线 → 技术多因子得分（Legacy/Enhanced） |
//! | [`tech`] | K 线 → 动量/均值回归/量价/形态信号 |
//! | [`fuse`] | 多源贡献 → 融合概率 / 门控 |
//! | [`sentiment`] | 标题(+档案) → 消息情绪分 |
//! | [`capital`] | 资金流归档 → 方向强度 |
//! | [`backtest`] | 预测 vs 实际 → 命中统计口径 |
//! | [`bs_markers`] | K 线 → MACD 金叉/死叉 B/S（主图叠加，非融合） |
//! | [`bench`] | Legacy vs Enhanced A/B 回测（fixtures，无 IO） |
//!
//! 领域编排（`strategy` / `predictor` / `backtest` / `capital_flow`）负责 IO 与用例；
//! 行情 HTTP 在 `ashare`。详见 `docs/algo/`。

pub mod alpha;
pub mod backtest;
pub mod bench;
pub mod bs_markers;
pub mod capital;
pub mod factor;
pub mod fuse;
pub mod sentiment;
pub mod stats;
pub mod tech;

pub use backtest::{classify_change, pct, round2, HitCounters, ACTIONABLE_LEAD};
pub use bs_markers::{compute_macd_bs, filter_markers_by_dates, macd_cross_on_last};
pub use capital::{evaluate_as_of, CapitalFlowArchive, CapitalFlowSignal};
pub use factor::{
    clamp_lookback, compute, compute_styled, compute_styled_for_horizon, score_mode, set_score_mode,
    style_for_stock, take_lookback, with_score_mode, FactorSnapshot, FactorStyle, ScoreMode,
    MIN_BARS,
};
pub use fuse::{
    contrib, contrib_soft, fuse, neutral, probs_from_score, probs_from_score_soft,
    reconcile_index_factor_capital, reconcile_index_factor_message, reconcile_index_momentum,
    reconcile_multiday_noise, EnsembleSignal,
};
pub use sentiment::{
    classify, profile_for, score_titles, score_titles_dated, MessageKind, MessageProfile,
};
pub use stats::calc_volatility;
pub use tech::{
    default_tech_source_specs, eval_factor, eval_mean_reversion, eval_momentum, eval_pattern,
    eval_structure, eval_volume,
};
