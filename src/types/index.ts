export interface Stock {
  code: string;
  name: string;
  market: string;
  sector: string;
  price?: number;
  change_pct?: number;
  is_hot?: boolean;
}

/** 批量报价（与 Rust StockQuote 对齐） */
export interface StockQuote {
  price?: number;
  change_pct?: number;
  change_amt?: number;
  open?: number;
  high?: number;
  low?: number;
  prev_close?: number;
  volume?: number;
  turnover?: number;
}

export interface StocksPayload {
  stocks: Stock[];
  hot_stocks: Stock[];
  /** 人气榜或部分行情失败时的可读告警 */
  warning?: string;
}

/** K 线主图 B/S（MACD 金叉/死叉，与融合预测无关） */
export type BsMarkerKind = "buy" | "sell";

export interface BsMarker {
  date: string;
  kind: BsMarkerKind;
}

export interface AnalysisResult {
  prediction: PredictionResult;
  klines: DailyBar[];
  backtest: BacktestResult;
  /** MACD 金叉/死叉等主图 B/S；缺省空数组 */
  bs_markers?: BsMarker[];
}

export interface DailyBar {
  /** 日/周/月：YYYY-MM-DD；分钟：YYYY-MM-DD HH:MM */
  date: string;
  open: number;
  close: number;
  high: number;
  low: number;
  volume: number;
  change_pct?: number;
}

/** K 线周期：日 / 周 / 月 / 分钟 */
export type KlinePeriod =
  | "day"
  | "week"
  | "month"
  | "min1"
  | "min5"
  | "min15"
  | "min30"
  | "min60";

export interface BacktestRecord {
  date: string;
  predict_date: string;
  close_price: number;
  next_close: number;
  change_pct: number;
  predicted: string;
  actual: string;
  up_probability: number;
  down_probability: number;
  confidence: number;
  high_confidence: boolean;
  correct: boolean;
}

export interface BacktestResult {
  stock: Stock;
  algorithm: string;
  total_samples: number;
  direction_accuracy: number;
  actionable_accuracy: number;
  all_day_accuracy?: number;
  actionable_samples?: number;
  selective_mode?: boolean;
  up_hit_rate: number;
  down_hit_rate: number;
  up_hit_rate_actionable?: number;
  down_hit_rate_actionable?: number;
  up_samples?: number;
  down_samples?: number;
  up_samples_actionable?: number;
  down_samples_actionable?: number;
  high_confidence_samples: number;
  high_confidence_accuracy: number;
  high_confidence_threshold: number;
  flat_threshold_pct: number;
  lookback_days: number;
  /** 预测跨度：1=次日，2–5=多日累计 */
  horizon_days?: number;
  summary: string;
  records: BacktestRecord[];
}

export interface PricePoint {
  time: string;
  price: number;
  volume: number;
}

export interface ScenarioForecast {
  label: string;
  open_price: number;
  close_price: number;
  high_price: number;
  low_price: number;
  change_pct: number;
  path: PricePoint[];
}

export interface SignalContribution {
  id: string;
  name: string;
  category: string;
  up_probability: number;
  down_probability: number;
  confidence: number;
  weight: number;
  weight_normalized: number;
  note: string;
  status: string;
}

export interface StrategySourceInfo {
  id: string;
  name: string;
  category: string;
  description: string;
  backtestable: boolean;
  available: boolean;
}

export interface StrategySourceConfig {
  id: string;
  enabled: boolean;
  weight: number;
}

export interface StrategyCompose {
  sources: StrategySourceConfig[];
  lookback_days: number;
}

export interface PredictionResult {
  stock: Stock;
  predict_date: string;
  current_price: number;
  up_probability: number;
  down_probability: number;
  flat_probability: number;
  confidence: number;
  predicted: string;
  high_confidence: boolean;
  high_confidence_threshold: number;
  algorithm: string;
  high_open: ScenarioForecast;
  low_open: ScenarioForecast;
  summary: string;
  signals?: SignalContribution[];
  /** 预测跨度：1=次日，2–5=多日累计 */
  horizon_days?: number;
}

export interface AlgorithmInfo {
  id: string;
  name: string;
  description: string;
  enabled: boolean;
}

export type ScreenUniverse = "hot" | "watchlist" | "seed" | "mixed";

export interface ScreenFilters {
  exclude_st: boolean;
  min_price?: number | null;
  min_change_pct?: number | null;
  max_change_pct?: number | null;
  main_board_only: boolean;
  /** 排除接近涨停 */
  exclude_near_limit_up?: boolean;
}

export interface ScreenRequest {
  universe: ScreenUniverse;
  watchlist: Stock[];
  filters: ScreenFilters;
  compose?: StrategyCompose;
  horizon_days: number;
  lookback_days: number;
  top_n: number;
  concurrency: number;
}

export interface ScreenHit {
  stock: Stock;
  up_probability: number;
  down_probability: number;
  confidence: number;
  direction: string;
  factor_score: number;
  /** Alpha158 综合分（截面用） */
  alpha_score?: number;
  /** 截面标准化排序分 */
  rank_score?: number;
  hints: string[];
  error?: string;
}

export interface ScreenProgressEvent {
  done: number;
  total: number;
  code: string;
}

/** 盯盘预警条件 */
export type AlertCondition =
  | { kind: "price_above"; value: number }
  | { kind: "price_below"; value: number }
  | { kind: "change_pct_above"; value: number }
  | { kind: "change_pct_below"; value: number };

export interface MonitorRule {
  id: string;
  code: string;
  name: string;
  enabled: boolean;
  condition: AlertCondition;
  cooldown_sec: number;
  max_per_day: number;
  created_at: string;
}

export interface MonitorAlert {
  id: string;
  rule_id: string;
  code: string;
  name: string;
  message: string;
  price?: number;
  change_pct?: number;
  fired_at: string;
}

export interface MonitorQuoteEvent {
  code: string;
  price?: number;
  changePct?: number;
}

export interface ScreenResult {
  hits: ScreenHit[];
  universe_size: number;
  filtered_size: number;
  scored_size: number;
  failed_size: number;
  elapsed_ms: number;
  summary: string;
  timed_out?: boolean;
}

/** 股票池分组（schema v2） */
export interface PoolGroup {
  id: string;
  name: string;
  sortOrder: number;
  kind: string;
}

/** 池内标的 */
export interface PoolItem {
  code: string;
  groupId: string;
  name: string;
  market: string;
  sector: string;
  sortOrder: number;
  extraJson: string;
}

/** 本地持仓（schema v3）；现价/浮盈不入用户库 */
export interface Holding {
  code: string;
  name: string;
  market: string;
  sector: string;
  cost: number;
  qty: number;
  buyDate: string;
  note: string;
}

/** 复盘笔记 */
export interface JournalEntry {
  id: string;
  date: string;
  code?: string | null;
  body: string;
  extraJson: string;
}

/** K 线窗格密度 */
export type ChartDensity = "compact" | "standard" | "full";
