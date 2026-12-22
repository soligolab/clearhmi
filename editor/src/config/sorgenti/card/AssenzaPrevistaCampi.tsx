import { useTranslation } from "react-i18next";
import { S } from "@/config/comuni";
import { TagInput } from "@/components/TagInput";
import type { BusModbus } from "@/config/sorgenti/modbusDispositivi";
import {
  absenceMode, expectedAbsenceTag, windowProblem, withMode, type AbsenceMode,
} from "@/config/sorgenti/expectedAbsence";
import type { ExpectedAbsence } from "@/types";

const ETICHETTA = { fontSize: 11, color: "var(--brand-text-subtle, #64748b)", display: "block", marginBottom: 3 } as const;
const NOTA = { fontSize: 11, color: "var(--brand-text-subtle, #94a3b8)", lineHeight: 1.4 } as const;

/** The expected absence of a Modbus source, in the AVAILABILITY section
 *  (18-12-2026, plan `docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md`,
 *  phase P7).
 *
 *  One field, one place (editor rule 2): `expected_absence` is written only
 *  here. The «Active» switch of the card header is another field (`enabled`).
 *
 *  The modes are the decision 2 of the maintainer: never, a bool tag, or a
 *  daily window. «Tag or window» appears only for a block that already has
 *  both (written by hand): the card does not lose half of it. «Always at
 *  rest» is a constant true tag, not `00:00`–`23:59`, and the card says so. */
export function AssenzaPrevistaCampi<B extends BusModbus>({ bus, onChange }: { bus: B; onChange: (b: B) => void }) {
  const { t } = useTranslation();
  const a = bus.expected_absence;
  const modo = absenceMode(a);
  const set = (next: ExpectedAbsence | undefined) => onChange({ ...bus, expected_absence: next });
  const problema = modo === "window" || modo === "both" ? windowProblem(a) : undefined;

  return (
    <div data-testid={`assenza-${bus.id}`} style={{ marginTop: 10 }}>
      <div style={{ display: "grid", gridTemplateColumns: "220px 1fr", gap: 12, alignItems: "end" }}>
        <div>
          <label style={ETICHETTA} htmlFor={`assenza-modo-${bus.id}`}>{t("sorgenti.assenza.titolo")}</label>
          <select id={`assenza-modo-${bus.id}`} style={S.input} value={modo} data-testid={`assenza-modo-${bus.id}`}
            title={t("sorgenti.assenza.modoHint")}
            onChange={(e) => set(withMode(a, e.target.value as AbsenceMode))}>
            <option value="none">{t("sorgenti.assenza.modoMai")}</option>
            <option value="tag">{t("sorgenti.assenza.modoTag")}</option>
            <option value="window">{t("sorgenti.assenza.modoFascia")}</option>
            {modo === "both" && <option value="both">{t("sorgenti.assenza.modoEntrambi")}</option>}
          </select>
        </div>
        <span style={{ ...NOTA, paddingBottom: 6 }}>
          {modo === "none" ? t("sorgenti.assenza.notaMai") : t("sorgenti.assenza.nota", { tag: expectedAbsenceTag(bus.id) })}
        </span>
      </div>

      {(modo === "tag" || modo === "both") && (
        <div style={{ display: "grid", gridTemplateColumns: "1fr 220px", gap: 12, marginTop: 8 }}>
          <div data-testid={`assenza-tag-${bus.id}`} title={t("sorgenti.assenza.tagHint")}>
            <label style={ETICHETTA}>{t("sorgenti.assenza.tag")}</label>
            <TagInput value={a?.tag ?? ""} placeholder={t("cfg.swsTagIdPh")} style={S.input} tipoSuggerito="bool"
              onChange={(v) => set({ ...a, tag: v.trim() })} />
          </div>
          <div>
            <label style={ETICHETTA} htmlFor={`assenza-quando-${bus.id}`}>{t("sorgenti.assenza.quando")}</label>
            <select id={`assenza-quando-${bus.id}`} style={S.input} data-testid={`assenza-quando-${bus.id}`}
              value={a?.when === false ? "false" : "true"}
              // Absent = `true`, as in the runtime: the file says `when` only when it is false.
              onChange={(e) => set({ ...a, when: e.target.value === "false" ? false : undefined })}>
              <option value="true">{t("sorgenti.assenza.vero")}</option>
              <option value="false">{t("sorgenti.assenza.falso")}</option>
            </select>
          </div>
        </div>
      )}

      {(modo === "window" || modo === "both") && (
        <div style={{ display: "grid", gridTemplateColumns: "110px 110px 1fr", gap: 12, marginTop: 8, alignItems: "end" }}>
          <div>
            <label style={ETICHETTA} htmlFor={`assenza-dalle-${bus.id}`}>{t("sorgenti.assenza.dalle")}</label>
            <input id={`assenza-dalle-${bus.id}`} style={S.input} value={a?.from ?? ""} placeholder="HH:MM" spellCheck={false}
              data-testid={`assenza-dalle-${bus.id}`} onChange={(e) => set({ ...a, from: e.target.value })} />
          </div>
          <div>
            <label style={ETICHETTA} htmlFor={`assenza-alle-${bus.id}`}>{t("sorgenti.assenza.alle")}</label>
            <input id={`assenza-alle-${bus.id}`} style={S.input} value={a?.to ?? ""} placeholder="HH:MM" spellCheck={false}
              data-testid={`assenza-alle-${bus.id}`} onChange={(e) => set({ ...a, to: e.target.value })} />
          </div>
          <span style={{ ...NOTA, paddingBottom: 6 }}>{t("sorgenti.assenza.fasciaNota")}</span>
        </div>
      )}

      {problema && (
        <div role="alert" data-testid={`assenza-problema-${bus.id}`}
          style={{ fontSize: 12, color: "var(--brand-danger-soft, #fca5a5)", marginTop: 6 }}>
          {t(`sorgenti.assenza.problema.${problema}`)}
        </div>
      )}
    </div>
  );
}
