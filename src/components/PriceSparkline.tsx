import { cn } from "@/lib/utils";

type Props = {
  prices: number[];
  className?: string;
  /** 显式涨跌色；缺省按首末价差推断 */
  up?: boolean;
};

/** 列表行用轻量 SVG 价格小曲线 */
export function PriceSparkline({ prices, className, up }: Props) {
  if (prices.length < 2) {
    return (
      <div
        className={cn("h-8 w-16 shrink-0 rounded bg-white/[0.03]", className)}
        aria-hidden
      />
    );
  }

  const min = Math.min(...prices);
  const max = Math.max(...prices);
  const span = max - min || 1;
  const w = 64;
  const h = 32;
  const pad = 1;

  const points = prices
    .map((p, i) => {
      const x = pad + (i / (prices.length - 1)) * (w - pad * 2);
      const y = pad + (1 - (p - min) / span) * (h - pad * 2);
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");

  const rising = up ?? prices[prices.length - 1]! >= prices[0]!;
  const stroke = rising ? "#fb7185" : "#34d399"; // rose-400 / emerald-400

  return (
    <svg
      viewBox={`0 0 ${w} ${h}`}
      className={cn("h-8 w-16 shrink-0", className)}
      aria-hidden
    >
      <polyline
        fill="none"
        stroke={stroke}
        strokeWidth={1.5}
        strokeLinejoin="round"
        strokeLinecap="round"
        points={points}
      />
    </svg>
  );
}
