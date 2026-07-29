import { useState } from "react";
import { todayIsoDate } from "@/lib/pool";
import { useStockStore } from "@/stores/stockStore";
import type { Holding } from "@/types";

export function HoldingFormModal({
  initial,
  defaults,
  lockCode = false,
  onClose,
  onSave,
}: {
  initial: Holding | null;
  defaults?: Partial<Holding>;
  lockCode?: boolean;
  onClose: () => void;
  onSave: (h: Holding) => void;
}) {
  const stocks = useStockStore((s) => s.stocks);
  const seed = initial ?? defaults;
  const codeLocked = !!initial || lockCode;

  const [code, setCode] = useState(seed?.code ?? "");
  const [name, setName] = useState(seed?.name ?? "");
  const [market, setMarket] = useState(seed?.market ?? "SH");
  const [sector, setSector] = useState(seed?.sector ?? "");
  const [cost, setCost] = useState(
    seed?.cost != null && Number.isFinite(seed.cost) ? String(seed.cost) : "",
  );
  const [qty, setQty] = useState(
    seed?.qty != null && Number.isFinite(seed.qty) ? String(seed.qty) : "",
  );
  const [buyDate, setBuyDate] = useState(seed?.buyDate ?? todayIsoDate());
  const [note, setNote] = useState(seed?.note ?? "");

  const resolve = () => {
    const found = stocks.find((s) => s.code === code.trim());
    if (found) {
      setName(found.name);
      setMarket(found.market);
      setSector(found.sector);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-end justify-center bg-black/60 p-4 sm:items-center"
      onClick={onClose}
      role="presentation"
    >
      <div
        className="max-h-[90dvh] w-full max-w-md overflow-y-auto rounded-2xl border border-white/10 bg-slate-900 p-4"
        onClick={(e) => e.stopPropagation()}
        role="dialog"
      >
        <h2 className="text-base font-medium">{initial ? "编辑持仓" : "登记持股"}</h2>
        <div className="mt-3 space-y-2">
          <label className="block text-[11px] text-slate-400">
            代码
            <div className="mt-1 flex gap-2">
              <input
                className="min-w-0 flex-1 rounded-xl border border-white/10 bg-slate-950 px-3 py-2 text-sm"
                value={code}
                disabled={codeLocked}
                onChange={(e) => setCode(e.target.value)}
                onBlur={resolve}
              />
              {!codeLocked && (
                <button
                  type="button"
                  className="rounded-xl border border-white/10 px-2 text-xs text-cyan-300"
                  onClick={resolve}
                >
                  解析
                </button>
              )}
            </div>
          </label>
          <label className="block text-[11px] text-slate-400">
            名称
            <input
              className="mt-1 w-full rounded-xl border border-white/10 bg-slate-950 px-3 py-2 text-sm"
              value={name}
              onChange={(e) => setName(e.target.value)}
            />
          </label>
          <div className="grid grid-cols-2 gap-2">
            <label className="block text-[11px] text-slate-400">
              成本
              <input
                type="number"
                step="0.01"
                className="mt-1 w-full rounded-xl border border-white/10 bg-slate-950 px-3 py-2 text-sm"
                value={cost}
                onChange={(e) => setCost(e.target.value)}
              />
            </label>
            <label className="block text-[11px] text-slate-400">
              数量
              <input
                type="number"
                className="mt-1 w-full rounded-xl border border-white/10 bg-slate-950 px-3 py-2 text-sm"
                value={qty}
                onChange={(e) => setQty(e.target.value)}
              />
            </label>
          </div>
          <label className="block text-[11px] text-slate-400">
            买入日
            <input
              type="date"
              className="mt-1 w-full rounded-xl border border-white/10 bg-slate-950 px-3 py-2 text-sm"
              value={buyDate}
              onChange={(e) => setBuyDate(e.target.value)}
            />
          </label>
          <label className="block text-[11px] text-slate-400">
            备注
            <input
              className="mt-1 w-full rounded-xl border border-white/10 bg-slate-950 px-3 py-2 text-sm"
              value={note}
              onChange={(e) => setNote(e.target.value)}
            />
          </label>
        </div>
        <div className="mt-4 flex justify-end gap-2">
          <button type="button" className="text-sm text-slate-400" onClick={onClose}>
            取消
          </button>
          <button
            type="button"
            className="rounded-xl bg-emerald-500/20 px-3 py-2 text-sm text-emerald-300"
            onClick={() => {
              const c = Number(cost);
              const q = Number(qty);
              if (!code.trim() || !Number.isFinite(c) || !Number.isFinite(q) || q <= 0) return;
              onSave({
                code: code.trim(),
                name: name.trim() || code.trim(),
                market: market || "SH",
                sector: sector || "",
                cost: c,
                qty: q,
                buyDate,
                note,
              });
            }}
          >
            保存
          </button>
        </div>
      </div>
    </div>
  );
}
