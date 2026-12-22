import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { api } from "@/api/client";
import { S } from "@/config/comuni";
import { useAppStore } from "@/store";
import type { LogicLabSource } from "@/types";
import {
  collega,
  figliDi,
  idProposto,
  nomeVisibile,
  troppoGrande,
  type NodoAssoluto,
  type NodoPlc,
  type RispostaSimboli,
} from "./discovery";
import { FONT_IDE_MONO } from "@/ui/fontIde";

// The discovery window of a LogicLab source (phase 2a, session 3, 01-12-2026):
// the tree of the variables of the PLC, from the connected device (or this
// machine) or from a PLC.sym.xml of the PC; check boxes; «Link» creates tags,
// types and rows. After a download in LogicLab it shows the linked symbols
// that no longer exist.

const MAX_VALORI = 400;

function valoreTesto(v: unknown, nodo: NodoPlc): string {
  if (v === undefined) return "";
  // A date of the PLC: ms UTC, shown in the time of this browser.
  if (nodo.sws === "datetime" && typeof v === "number") return new Date(v).toLocaleString();
  if (typeof v === "object") return JSON.stringify(v).slice(0, 60);
  return String(v);
}

export function DiscoveryLogicLab({
  source,
  onChange,
  onClose,
}: {
  source: LogicLabSource;
  onChange: (s: LogicLabSource) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const remoteConnected = useAppStore((s) => s.remoteConnected);
  const [risposta, setRisposta] = useState<RispostaSimboli | null>(null);
  const [errore, setErrore] = useState<string | null>(null);
  const [carico, setCarico] = useState(false);
  const [aperti, setAperti] = useState<Set<string>>(new Set());
  const [scelti, setScelti] = useState<Map<string, { nodo: NodoPlc; id: string }>>(new Map());

  const [cerca, setCerca] = useState("");
  const [sistema, setSistema] = useState(false);
  const [esito, setEsito] = useState<string | null>(null);
  const [xml, setXml] = useState<string | null>(null);

  const collegati = useMemo(
    () => new Set(source.points.map((p) => p.symbol.trim().toLowerCase())),
    [source.points],
  );

  const chiedi = async (corpo: Record<string, unknown>) => {
    const body = { socket: source.socket, check: source.points.map((p) => p.symbol), ...corpo };
    return remoteConnected && !("xml" in corpo)
      ? api.remoteLogiclabSymbols(body)
      : api.logiclabSymbols(body);
  };

  /** The paths whose value the window shows: the visible scalars. */
  const daLeggere = (r: RispostaSimboli, aperti: Set<string>): string[] => {
    const out: string[] = [];
    const visita = (n: NodoAssoluto) => {
      if (out.length >= MAX_VALORI) return;
      if (n.nodo.kind === "scalar" || n.nodo.kind === "enum") out.push(n.path);
      if (aperti.has(n.path)) figliDi(n.path, n.nodo).figli.forEach(visita);
    };
    r.tree.filter((n) => sistema || !n.system).forEach((n) => visita({ path: n.rel, nodo: n }));
    return out;
  };

  const carica = async (daFile: string | null) => {
    setCarico(true);
    setErrore(null);
    try {
      const r = await chiedi(daFile ? { xml: daFile } : {});
      setRisposta(r);
      if (!daFile && r.source === "plugin") {
        const v = await chiedi({ values: daLeggere(r, aperti) });
        setRisposta(v);
      }
    } catch (e) {
      setErrore(e instanceof Error ? e.message : String(e));
    } finally {
      setCarico(false);
    }
  };

  useEffect(() => {
    void carica(null);
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  const aggiornaValori = async () => {
    if (!risposta || xml) return;
    try {
      setRisposta(await chiedi({ values: daLeggere(risposta, aperti) }));
    } catch (e) {
      setErrore(e instanceof Error ? e.message : String(e));
    }
  };

  /** The programs of the locals (`main`): the proposed id leaves them out. */
  const programmi = useMemo(
    () => new Set((risposta?.tree ?? []).filter((n) => n.group && n.rel.startsWith(`${n.group}.`)).map((n) => n.group!)),
    [risposta],
  );

  const idEsistenti = useMemo(() => {
    const s = new Set((useAppStore.getState().project?.tags ?? []).map((x) => x.id));
    for (const v of scelti.values()) s.add(v.id);
    return s;
  }, [scelti]);

  const alterna = (n: NodoAssoluto) => {
    setScelti((prev) => {
      const m = new Map(prev);
      if (m.has(n.path)) m.delete(n.path);
      else m.set(n.path, { nodo: n.nodo, id: idProposto(source.id, n.path, idEsistenti, programmi.has(n.path.split(".")[0]) ? n.path.split(".")[0] : undefined) });
      return m;
    });
  };

  const filtro = cerca.trim().toLowerCase();
  const radici = (risposta?.tree ?? [])
    .filter((n) => sistema || !n.system)
    .filter((n) => !filtro || n.rel.toLowerCase().includes(filtro));
  // The roots by group: the globals of each LogicLab group, then the locals
  // of each program under the name of the program.
  const gruppi: { titolo: string; nodi: NodoPlc[] }[] = [];
  for (const n of radici) {
    const locale = !!n.group && n.rel.startsWith(`${n.group}.`);
    const titolo = locale ? t("logiclab.groupProgram", { name: n.group }) : t("logiclab.groupGlobal", { name: n.group ?? "" });
    const g = gruppi.find((x) => x.titolo === titolo);
    if (g) g.nodi.push(n);
    else gruppi.push({ titolo, nodi: [n] });
  }

  const riga = (n: NodoAssoluto, livello: number): React.ReactNode => {
    const { figli, altri } = figliDi(n.path, n.nodo);
    const apribile = figli.length > 0;
    const aperto = aperti.has(n.path);
    const gia = collegati.has(n.path.toLowerCase());
    const valore = risposta?.values[n.path];
    const etichetta =
      n.nodo.labels && typeof valore === "number" ? n.nodo.labels[String(valore)] : undefined;
    return (
      <div key={n.path}>
        <div
          data-testid="llx-node"
          style={{ display: "flex", alignItems: "center", gap: 6, padding: "2px 0", paddingLeft: livello * 16, fontSize: 12 }}
        >
          <button
            style={{ ...S.btnXs, visibility: apribile ? "visible" : "hidden", width: 22 }}
            onClick={() =>
              setAperti((p) => {
                const s = new Set(p);
                if (s.has(n.path)) s.delete(n.path);
                else s.add(n.path);
                // The values of what opens: read now, not at the next «Refresh».
                if (risposta && !xml) {
                  chiedi({ values: daLeggere(risposta, s) }).then(setRisposta, () => undefined);
                }
                return s;
              })
            }
          >
            {aperto ? "▾" : "▸"}
          </button>
          <input
            type="checkbox"
            checked={scelti.has(n.path)}
            disabled={gia || !!troppoGrande(n.nodo)}
            title={troppoGrande(n.nodo) ? t("logiclab.tooBig") : undefined}
            onChange={() => alterna(n)}
          />
          <span style={{ fontFamily: FONT_IDE_MONO, minWidth: 180 }}>{livello === 0 ? nomeVisibile(n.nodo) : n.nodo.name}</span>
          <span style={{ color: "var(--brand-text-subtle, #64748b)", minWidth: 160 }}>{n.nodo.iec}</span>
          <span style={{ fontFamily: FONT_IDE_MONO, color: "var(--brand-text-muted, #94a3b8)" }}>
            {etichetta ? `${etichetta} (${valore})` : valoreTesto(valore, n.nodo)}
          </span>
          {gia && <span style={{ color: "var(--brand-success, #22c55e)", fontSize: 11 }}>{t("logiclab.linked")}</span>}
          {!gia && troppoGrande(n.nodo) && (
            <span style={{ color: "var(--brand-warning, #f59e0b)", fontSize: 11 }}>{t("logiclab.tooBigShort")}</span>
          )}
        </div>
        {aperto && figli.map((f) => riga(f, livello + 1))}
        {aperto && altri > 0 && (
          <div style={{ paddingLeft: (livello + 1) * 16 + 28, fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>
            {t("logiclab.more", { n: altri })}
          </div>
        )}
      </div>
    );
  };

  const eseguiCollega = async () => {
    const lista = [...scelti.entries()].map(([path, v]) => ({ path, ...v }));
    if (lista.length === 0) return;
    const doppi = lista.filter((x, i) => lista.findIndex((y) => y.id === x.id) !== i);
    const progetto = useAppStore.getState().project;
    const esistenti = new Set((progetto?.tags ?? []).map((x) => x.id));
    const presi = lista.filter((x) => esistenti.has(x.id));
    if (doppi.length || presi.length) {
      setErrore(t("logiclab.idExists", { ids: [...doppi, ...presi].map((x) => x.id).join(", ") }));
      return;
    }
    try {
      const c = collega(lista, progetto?.types ?? []);
      // The types first: a tag that uses one needs it on the server.
      if (c.types.length) {
        const tipi = [...(useAppStore.getState().project?.types ?? []), ...c.types];
        await api.updateTypes(tipi);
        useAppStore.getState().updateProjectTypes(tipi);
      }
      const tags = [...(useAppStore.getState().project?.tags ?? []), ...c.tags];
      await api.updateTags(tags);
      useAppStore.getState().updateProjectTags(tags);
      onChange({ ...source, points: [...source.points, ...c.points] });
      setScelti(new Map());
      setEsito(t("logiclab.linkDone", { n: c.tags.length, types: c.types.length }));
    } catch (e) {
      setErrore(e instanceof Error ? e.message : String(e));
    }
  };

  const mancanti = risposta?.missing ?? [];

  return (
    <div
      role="dialog"
      style={{ position: "fixed", inset: 0, background: "rgba(0,0,0,.55)", zIndex: 1000, display: "flex", alignItems: "center", justifyContent: "center" }}
    >
      <div style={{ ...S.card, width: "min(1100px, 96vw)", height: "min(820px, 92vh)", display: "flex", flexDirection: "column" }}>
        <div style={{ display: "flex", alignItems: "center", gap: 10, padding: "12px 16px", borderBottom: "1px solid var(--brand-border, #1e293b)" }}>
          <strong style={{ flex: 1 }}>{t("logiclab.browseTitle", { id: source.id })}</strong>
          {risposta && (
            <span style={{ fontSize: 11, color: "var(--brand-text-subtle, #64748b)" }}>
              {risposta.source === "file" ? t("logiclab.fromFile") : t("logiclab.plcState", { state: risposta.plc ?? "?" })}
              {" · "}
              CodeId {risposta.code_id}
            </span>
          )}
          <label style={{ ...S.btn("ghost"), cursor: "pointer" }}>
            {t("logiclab.loadFile")}
            <input
              type="file"
              accept=".xml"
              style={{ display: "none" }}
              onChange={async (e) => {
                const f = e.target.files?.[0];
                if (!f) return;
                const testo = await f.text();
                setXml(testo);
                await carica(testo);
              }}
            />
          </label>
          <button style={S.btn("ghost")} onClick={() => { setXml(null); void carica(null); }}>{t("logiclab.fromPlc")}</button>
          <button style={S.btn("ghost")} disabled={!!xml || !risposta} onClick={() => void aggiornaValori()}>{t("logiclab.refresh")}</button>
          <button style={S.btn("ghost")} onClick={onClose}>{t("common.close")}</button>
        </div>
        <div style={{ display: "flex", gap: 12, padding: "8px 16px", alignItems: "center" }}>
          <input style={{ ...S.input, width: 280 }} placeholder={t("logiclab.search")} value={cerca} onChange={(e) => setCerca(e.target.value)} />
          <label style={{ fontSize: 12, display: "flex", gap: 6, alignItems: "center" }}>
            <input type="checkbox" checked={sistema} onChange={(e) => setSistema(e.target.checked)} />
            {t("logiclab.showSystem")}
          </label>
        </div>
        {errore && <div style={{ padding: "0 16px 8px", color: "var(--brand-danger-soft, #f87171)", fontSize: 12 }}>{errore}</div>}
        {esito && <div style={{ padding: "0 16px 8px", color: "var(--brand-success, #22c55e)", fontSize: 12 }}>{esito}</div>}
        {mancanti.length > 0 && (
          <div style={{ padding: "0 16px 8px", fontSize: 12 }} data-testid="llx-missing">
            <span style={{ color: "var(--brand-warning, #f59e0b)" }}>{t("logiclab.missing", { n: mancanti.length })}</span>{" "}
            <span style={{ fontFamily: FONT_IDE_MONO }}>{mancanti.join(", ")}</span>{" "}
            <button
              style={S.btnXs}
              onClick={() => onChange({ ...source, points: source.points.filter((p) => !mancanti.includes(p.symbol)) })}
            >
              {t("logiclab.removeMissing")}
            </button>
          </div>
        )}
        <div style={{ flex: 1, overflow: "auto", padding: "0 16px" }}>
          {carico && <div style={{ fontSize: 12 }}>{t("logiclab.loading")}</div>}
          {gruppi.map((g) => (
            <div key={g.titolo}>
              <div style={{ fontSize: 11, fontWeight: 700, letterSpacing: 0.4, color: "var(--brand-text-subtle, #64748b)", margin: "10px 0 2px" }}>
                {g.titolo}
              </div>
              {g.nodi.map((n) => riga({ path: n.rel, nodo: n }, 0))}
            </div>
          ))}
        </div>
        <div style={{ borderTop: "1px solid var(--brand-border, #1e293b)", padding: "8px 16px", maxHeight: 200, overflow: "auto" }}>
          {scelti.size === 0 ? (
            <span style={{ fontSize: 12, color: "var(--brand-text-subtle, #64748b)" }}>{t("logiclab.noneSelected")}</span>
          ) : (
            [...scelti.entries()].map(([path, v]) => (
              <div key={path} style={{ display: "flex", gap: 8, alignItems: "center", marginBottom: 4, fontSize: 12 }}>
                <span style={{ fontFamily: FONT_IDE_MONO, minWidth: 220 }}>{path}</span>
                <span>→</span>
                <input
                  style={{ ...S.inputSm, width: 260, fontFamily: FONT_IDE_MONO }}
                  value={v.id}
                  spellCheck={false}
                  onChange={(e) => setScelti((p) => new Map(p).set(path, { ...v, id: e.target.value.trim() }))}
                />
                <span style={{ color: "var(--brand-text-subtle, #64748b)" }}>{v.nodo.iec}</span>
              </div>
            ))
          )}
          <div style={{ display: "flex", justifyContent: "flex-end" }}>
            <button style={S.btn("primary")} disabled={scelti.size === 0} onClick={() => void eseguiCollega()}>
              {t("logiclab.link", { n: scelti.size })}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
