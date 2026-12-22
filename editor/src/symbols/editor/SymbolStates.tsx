// The states of a symbol the assistant proposes (T5, plan
// docs/archive/2026-12-01-assistente-pipe-e-foglie.md, phase A2 point 4): off,
// on and, for a part that moves by fraction, half. The person sees how the
// drawing behaves before «Apply». The IDE draws them with the renderer of the
// canvas and the test values of the «Try» tab: no model, no cost.

import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { api } from "@/api/client";
import type { DescrizioneSimbolo } from "@/types";
import { predefinito } from "@/coloriPredefiniti";
import { SimboloLibSvg } from "@/symbols/lib/SimboloLib";
import { useManifestoLib } from "@/symbols/lib/libreria";
import type { SimboloLib } from "@/symbols/lib/manifest";
import { useStileProgetto } from "@/symbols/stileProgetto";
import { inputs } from "./model";
import { proposalStates, tryPartValues } from "./tryValues";

export function SymbolStates({ symbol, prefix }: { symbol: DescrizioneSimbolo; prefix: string }) {
  const { t } = useTranslation();
  const manifesto = useManifestoLib();
  const projectStyle = useStileProgetto();
  const [compiled, setCompiled] = useState<{ svg: string; voce: SimboloLib } | null>(null);

  useEffect(() => {
    let live = true;
    api.compilaSimboli([symbol]).then(([e]) => {
      if (live && e?.ok && e.svg && e.voce) setCompiled({ svg: e.svg, voce: e.voce });
    }).catch(() => { /* the card keeps the drawing as it is */ });
    return () => { live = false; };
  }, [symbol]);

  // A symbol with no live part and no body state has one state only.
  const ins = inputs(symbol);
  if (!compiled || !manifesto || ins.length === 0) return null;
  const hasBody = ins.some((i) => i.kind === "state");
  const { w, h } = symbol;
  return (
    <div data-testid="chat-symbol-states" style={{ display: "flex", gap: 6, marginBottom: 8 }}>
      {proposalStates(symbol).map(({ key, s }) => (
        <figure key={key} data-testid={`chat-symbol-state-${key}`} style={{ flex: 1, margin: 0, textAlign: "center", minWidth: 0 }}>
          <svg viewBox={`0 0 ${w} ${h}`} style={{ width: "100%", height: 64 }} preserveAspectRatio="xMidYMid meet">
            <SimboloLibSvg sim={compiled.voce} svg={compiled.svg} manifesto={manifesto} prefisso={`${prefix}-${key}`}
              x={0} y={0} w={w} h={h}
              valori={{
                corpo: hasBody ? predefinito("symbol", s.state === "off" ? "state_off_color" : "state_on_color") ?? null : null,
                livello: s.level, gira: false, periodoS: 2, parti: tryPartValues(symbol, compiled.voce, s),
              }}
              progetto={projectStyle} />
          </svg>
          <figcaption style={{ fontSize: 10, color: "var(--brand-text-subtle, #64748b)" }}>
            {t(`chat.symbolState.${key}`)}
          </figcaption>
        </figure>
      ))}
    </div>
  );
}
