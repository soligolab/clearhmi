/** The expected absence in the IDE (18-12-2026, plan
 *  docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md, phase P7): the
 *  «at rest» state with its own text and a moon, the fields in the
 *  AVAILABILITY section of the Modbus cards, the prepared alarm with the
 *  inhibition, and «Add the inhibition» on an alarm that exists. */
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { useState } from "react";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "../src/i18n";

const { statoSorgenti } = vi.hoisted(() => ({ statoSorgenti: vi.fn().mockResolvedValue({}) }));
vi.mock("@/api/client", async () => {
  const actual = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return { ...actual, api: { ...actual.api, statoSorgenti } };
});

import {
  COLORI_STATO, ERRORE_RIPOSO, coloreStato, motivoStato, statoComplessivo,
} from "../src/config/sorgenti/statoSorgenti";
import { PallinoStato } from "../src/config/sorgenti/DispositiviModbus";
import { PastigliaStato } from "../src/config/sorgenti/card/PastigliaStato";
import { allarmeDisponibilita, senzaInibizione, tagDefAssenza } from "../src/config/sorgenti/disponibilita";
import { absenceMode, parseHhmm, windowProblem, withMode } from "../src/config/sorgenti/expectedAbsence";
import { AssenzaPrevistaCampi } from "../src/config/sorgenti/card/AssenzaPrevistaCampi";
import { DisponibilitaSezione } from "../src/config/sorgenti/card/DisponibilitaSezione";
import { ModbusSourceCard } from "../src/config/sorgenti/ModbusSourceCard";
import { ModbusRtuSourceCard } from "../src/config/sorgenti/ModbusRtuSourceCard";
import { AlarmsTab } from "../src/config/schede/AlarmsTab";
import { useAppStore } from "../src/store";
import type { AlarmDef, ModbusRtuSource, ModbusTcpSource, StatoCollegamento } from "../src/types";

beforeAll(async () => { await i18n.changeLanguage("it"); });

const riposo: StatoCollegamento = { stato: "expected_absence", errore: ERRORE_RIPOSO, da_ms: 1 };

const inv = (extra: Partial<ModbusTcpSource> = {}): ModbusTcpSource => ({
  kind: "modbus_tcp", id: "inv", host: "10.0.0.5", port: 8899, poll_interval_ms: 5000,
  devices: [{ unit_id: 1, registers: [] }], ...extra,
} as ModbusTcpSource);

describe("the «at rest» state", () => {
  it("has its own colour key, grey like «not active»", () => {
    expect(coloreStato(riposo)).toBe("riposo");
    expect(COLORI_STATO.riposo).toBe(COLORI_STATO.spento);
    expect(coloreStato({ stato: "mai_connesso", da_ms: 0 })).toBe("spento");
  });

  it("hides the reason the runtime writes for older IDEs, keeps the IDE one", () => {
    expect(motivoStato(riposo)).toBeUndefined();
    expect(motivoStato({ ...riposo, errore: "2, 3" })).toBe("2, 3");
  });

  it("the reason is the twin of the Rust constant", () => {
    // If the two differ, the pill says «at rest — assenza prevista» twice.
    const rust = readFileSync(resolve(__dirname, "../../runtime/crates/hmi-core/src/stato_sorgenti.rs"), "utf8");
    expect(rust).toContain(`pub const ERRORE_RIPOSO: &str = "${ERRORE_RIPOSO}";`);
  });

  it("a bus at rest by itself (a direct TCP refused at night) is at rest", () => {
    const bus = { ...riposo, dispositivi: { "1": riposo } };
    expect(statoComplessivo(bus)).toBe(bus);
    expect(coloreStato(statoComplessivo(bus))).toBe("riposo");
    expect(motivoStato(statoComplessivo(bus))).toBeUndefined();
  });

  it("a live gateway with the devices at rest is at rest, not green", () => {
    const s = { stato: "ok" as const, da_ms: 5, dispositivi: { "1": { ...riposo, da_ms: 9 } } };
    const c = statoComplessivo(s);
    expect(coloreStato(c)).toBe("riposo");
    expect(c?.da_ms).toBe(9);
    expect(motivoStato(c)).toBeUndefined();
    // Only a part at rest: their names in the reason.
    const parte = statoComplessivo({ ...s, dispositivi: { "1": riposo, "2": { stato: "ok", da_ms: 1 } } });
    expect(coloreStato(parte)).toBe("riposo");
    expect(motivoStato(parte)).toBe("1");
    // A device that does not answer outside the rest is still an error.
    const muto = statoComplessivo({ ...s, dispositivi: { "1": riposo, "2": { stato: "non_risponde", da_ms: 1 } } });
    expect(coloreStato(muto)).toBe("parziale");
  });

  it("the dot is a moon, with its own text", () => {
    render(<PallinoStato stato={riposo} testid="pallino" />);
    const p = screen.getByTestId("pallino");
    expect(p.dataset.stato).toBe("riposo");
    expect(p.title).toBe(i18n.t("cfg.modbusStato.riposo"));
    expect(p.title).not.toBe(i18n.t("cfg.modbusStato.spento"));
    expect(p.querySelector("[data-symbol='moon']")).not.toBeNull();
    render(<PallinoStato stato={undefined} testid="spento" />);
    expect(screen.getByTestId("spento").querySelector("[data-symbol='moon']")).toBeNull();
  });

  it("the pill says «at rest», with the moon, and differs from «not active»", async () => {
    render(<PastigliaStato id="inv" stato={riposo} testid="pastiglia" />);
    const p = screen.getByTestId("pastiglia");
    expect(p.dataset.stato).toBe("riposo");
    expect(p.textContent).toBe("a riposo (assenza prevista)");
    expect(p.textContent).not.toBe(i18n.t("sorgenti.stato.nonAttiva"));
    expect(p.title).toBe(p.textContent);
    expect(p.querySelector("[data-symbol='moon']")).not.toBeNull();
    await i18n.changeLanguage("en");
    render(<PastigliaStato id="inv" stato={riposo} testid="pastiglia-en" />);
    expect(screen.getByTestId("pastiglia-en").textContent).toBe("at rest (expected absence)");
    await i18n.changeLanguage("it");
  });
});

describe("the pure helpers of the card", () => {
  it("the mode follows the block", () => {
    expect(absenceMode(undefined)).toBe("none");
    expect(absenceMode({ tag: "" })).toBe("tag");
    expect(absenceMode({})).toBe("tag");
    expect(absenceMode({ from: "", to: "" })).toBe("window");
    expect(absenceMode({ tag: "notte", from: "22:00", to: "06:00" })).toBe("both");
  });

  it("a mode keeps what was written for it, and drops the rest", () => {
    const a = { tag: "notte", when: false, from: "22:00", to: "06:00" };
    expect(withMode(a, "none")).toBeUndefined();
    expect(withMode(a, "tag")).toEqual({ tag: "notte", when: false });
    expect(withMode(a, "window")).toEqual({ from: "22:00", to: "06:00" });
    expect(withMode(undefined, "tag")).toEqual({ tag: "" });
    expect(withMode(undefined, "window")).toEqual({ from: "", to: "" });
  });

  it("the times, as the runtime reads them", () => {
    expect(parseHhmm("07:30")).toBe(450);
    expect(parseHhmm(" 7:30 ")).toBe(450);
    expect(parseHhmm("23:59")).toBe(1439);
    for (const bad of ["25:00", "7:5", "", "12:60", "ab:cd", "123:00"]) expect(parseHhmm(bad), bad).toBeUndefined();
  });

  it("the problems of the window, as the validator says them", () => {
    expect(windowProblem({ from: "25:00", to: "06:00" })).toBe("badTime");
    expect(windowProblem({ from: "22:00", to: "" })).toBe("oneEnd");
    expect(windowProblem({ from: "06:00", to: "06:00" })).toBe("empty");
    expect(windowProblem({ from: "00:00", to: "23:59" })).toBe("oneMinuteOut");
    expect(windowProblem({ from: "22:00", to: "06:00" })).toBeUndefined();
    expect(windowProblem({ from: "", to: "" }), "not written yet").toBeUndefined();
  });
});

describe("the prepared alarm", () => {
  it("without the absence, as before", () => {
    const a = allarmeDisponibilita("inv", "giù");
    expect(a.inhibit_tag).toBeUndefined();
    expect(a.on_delay_s).toBe(60);
  });

  it("with the absence, inhibited on <source>.expected_absence", () => {
    const a = allarmeDisponibilita("inv", "giù", true);
    expect(a.tag).toBe("inv.disponibile");
    expect(a.inhibit_tag).toBe("inv.expected_absence");
    expect(a.inhibit_condition).toBeUndefined();
    expect(tagDefAssenza("inv", "d")).toEqual({ id: "inv.expected_absence", description: "d", data_type: "bool" });
  });

  it("an alarm without inhibition is offered one; one with another inhibition is not", () => {
    expect(senzaInibizione(undefined)).toBe(false);
    expect(senzaInibizione(allarmeDisponibilita("inv", "giù"))).toBe(true);
    expect(senzaInibizione({ ...allarmeDisponibilita("inv", "giù"), inhibit_tag: " " })).toBe(true);
    expect(senzaInibizione({ ...allarmeDisponibilita("inv", "giù"), inhibit_tag: "manutenzione" })).toBe(false);
  });
});

/** A card that keeps its source in a state, as the Protocols tab does. */
function Ospite({ iniziale, visto }: { iniziale: ModbusTcpSource; visto: (s: ModbusTcpSource) => void }) {
  const [s, setS] = useState(iniziale);
  return <AssenzaPrevistaCampi bus={s} onChange={(n) => { setS(n); visto(n); }} />;
}

describe("the fields in the card", () => {
  beforeEach(() => {
    useAppStore.setState({
      tagInAttesa: [], project: { meta: { name: "p", version: "1" }, tags: [], sources: [inv()], alarms: [], functions: [] },
    } as never);
  });

  it("never by default; the tag mode writes the tag and «when»", () => {
    const visto = vi.fn();
    render(<Ospite iniziale={inv()} visto={visto} />);
    const modo = screen.getByTestId("assenza-modo-inv") as HTMLSelectElement;
    expect(modo.value).toBe("none");
    // «Tag or window» is not offered for a new block.
    expect([...modo.options].map((o) => o.value)).toEqual(["none", "tag", "window"]);
    fireEvent.change(modo, { target: { value: "tag" } });
    expect(visto).toHaveBeenLastCalledWith(expect.objectContaining({ expected_absence: { tag: "" } }));
    const campo = screen.getByTestId("assenza-tag-inv").querySelector("input")!;
    fireEvent.change(campo, { target: { value: "banco.moduli_attesi " } });
    expect(visto.mock.lastCall?.[0].expected_absence).toEqual({ tag: "banco.moduli_attesi" });
    fireEvent.change(screen.getByTestId("assenza-quando-inv"), { target: { value: "false" } });
    expect(visto.mock.lastCall?.[0].expected_absence).toEqual({ tag: "banco.moduli_attesi", when: false });
    fireEvent.change(screen.getByTestId("assenza-quando-inv"), { target: { value: "true" } });
    expect(visto.mock.lastCall?.[0].expected_absence.when).toBeUndefined();
    fireEvent.change(modo, { target: { value: "none" } });
    expect(visto.mock.lastCall?.[0].expected_absence).toBeUndefined();
  });

  it("the window mode writes «from» and «to», and says a wrong time", () => {
    const visto = vi.fn();
    render(<Ospite iniziale={inv({ expected_absence: { from: "", to: "" } })} visto={visto} />);
    expect(screen.queryByTestId("assenza-problema-inv")).toBeNull();
    fireEvent.change(screen.getByTestId("assenza-dalle-inv"), { target: { value: "25:00" } });
    fireEvent.change(screen.getByTestId("assenza-alle-inv"), { target: { value: "06:00" } });
    expect(visto.mock.lastCall?.[0].expected_absence).toEqual({ from: "25:00", to: "06:00" });
    expect(screen.getByTestId("assenza-problema-inv").textContent).toBe(i18n.t("sorgenti.assenza.problema.badTime"));
    fireEvent.change(screen.getByTestId("assenza-dalle-inv"), { target: { value: "22:00" } });
    expect(screen.queryByTestId("assenza-problema-inv")).toBeNull();
  });

  it("a block with both keeps both", () => {
    render(<Ospite iniziale={inv({ expected_absence: { tag: "notte", from: "22:00", to: "06:00" } })} visto={vi.fn()} />);
    expect((screen.getByTestId("assenza-modo-inv") as HTMLSelectElement).value).toBe("both");
    expect(screen.getByTestId("assenza-tag-inv")).toBeTruthy();
    expect(screen.getByTestId("assenza-dalle-inv")).toBeTruthy();
  });

  it("the Modbus TCP card has them in the AVAILABILITY section, once", () => {
    render(<ModbusSourceCard source={inv()} onChange={vi.fn()} onDelete={vi.fn()} onCreateTag={vi.fn()} />);
    const sezione = screen.getByTestId("disponibilita-inv");
    expect(sezione.querySelector("[data-testid='assenza-modo-inv']")).not.toBeNull();
    expect(screen.getAllByTestId("assenza-modo-inv")).toHaveLength(1);
  });

  it("the Modbus RTU card too", () => {
    const rtu = {
      kind: "modbus_rtu", id: "linea", device: "/dev/ttyS1", baud_rate: 9600, parity: "N", data_bits: 8, stop_bits: 1,
      poll_interval_ms: 1000, devices: [{ unit_id: 1, registers: [] }], expected_absence: { from: "22:00", to: "06:00" },
    } as ModbusRtuSource;
    render(<ModbusRtuSourceCard source={rtu} onChange={vi.fn()} onDelete={vi.fn()} />);
    expect((screen.getByTestId("assenza-modo-linea") as HTMLSelectElement).value).toBe("window");
    expect((screen.getByTestId("assenza-dalle-linea") as HTMLInputElement).value).toBe("22:00");
  });
});

describe("from the AVAILABILITY section to the Alarms tab", () => {
  const progetto = (alarms: AlarmDef[], src = inv({ expected_absence: { tag: "notte" } })) => ({
    meta: { name: "p", version: "1" }, tags: [], sources: [src], alarms, functions: [],
  });

  beforeEach(() => {
    Element.prototype.scrollIntoView = () => {};
    useAppStore.setState({
      tagInAttesa: [], allarmeInAttesa: null, inibizioneInAttesa: null, configTab: "protocols", configFocus: null,
      remoteConnected: false, pendingSections: {}, project: progetto([]),
    } as never);
  });

  it("with the absence, the prepared alarm has the inhibition and both tags wait for the Save", () => {
    const src = inv({ expected_absence: { tag: "notte" } });
    render(<DisponibilitaSezione src={src} />);
    fireEvent.click(screen.getByTestId("disponibilita-crea-inv"));
    const s = useAppStore.getState();
    expect(s.tagInAttesa.map((t) => t.id).sort()).toEqual(["inv.disponibile", "inv.expected_absence"]);
    expect(s.allarmeInAttesa?.inhibit_tag).toBe("inv.expected_absence");
  });

  it("without the absence, no inhibition and no extra tag", () => {
    render(<DisponibilitaSezione src={inv()} />);
    fireEvent.click(screen.getByTestId("disponibilita-crea-inv"));
    const s = useAppStore.getState();
    expect(s.tagInAttesa.map((t) => t.id)).toEqual(["inv.disponibile"]);
    expect(s.allarmeInAttesa?.inhibit_tag).toBeUndefined();
  });

  it("an alarm that exists without inhibition gets «Add the inhibition»", () => {
    const esistente = { ...allarmeDisponibilita("inv", "giù"), id: "inv_giu" };
    useAppStore.setState({ project: progetto([esistente]) } as never);
    render(<DisponibilitaSezione src={inv({ expected_absence: { tag: "notte" } })} />);
    fireEvent.click(screen.getByTestId("disponibilita-inibizione-inv"));
    const s = useAppStore.getState();
    expect(s.inibizioneInAttesa).toEqual({ allarme: "inv_giu", tag: "inv.expected_absence" });
    expect(s.configTab).toBe("alarms");
    expect(s.configFocus).toBe("inv_giu");
    // Nothing written in the project from outside the Alarms tab.
    expect(s.project?.alarms?.[0].inhibit_tag).toBeUndefined();
  });

  it("no button without the absence, or with an inhibition already there", () => {
    const esistente = { ...allarmeDisponibilita("inv", "giù"), id: "inv_giu" };
    useAppStore.setState({ project: progetto([esistente]) } as never);
    const { unmount } = render(<DisponibilitaSezione src={inv()} />);
    expect(screen.queryByTestId("disponibilita-inibizione-inv")).toBeNull();
    unmount();
    useAppStore.setState({ project: progetto([{ ...esistente, inhibit_tag: "manutenzione" }]) } as never);
    render(<DisponibilitaSezione src={inv({ expected_absence: { tag: "notte" } })} />);
    expect(screen.queryByTestId("disponibilita-inibizione-inv")).toBeNull();
  });

  it("the Alarms tab puts the inhibition in its draft, once", async () => {
    const esistente = { ...allarmeDisponibilita("inv", "giù"), id: "inv_giu" };
    useAppStore.setState({
      project: progetto([esistente]), configTab: "alarms",
      inibizioneInAttesa: { allarme: "inv_giu", tag: "inv.expected_absence" },
    } as never);
    const { container } = render(<AlarmsTab />);
    await waitFor(() => expect(useAppStore.getState().inibizioneInAttesa).toBeNull());
    expect(useAppStore.getState().pendingSections["alarms"]).toBeTruthy();
    expect([...container.querySelectorAll("input")].some((i) => i.value === "inv.expected_absence")).toBe(true);
    expect(useAppStore.getState().project?.alarms?.[0].inhibit_tag, "only the draft").toBeUndefined();
  });

  it("an inhibition chosen in the draft stays", async () => {
    const esistente = { ...allarmeDisponibilita("inv", "giù"), id: "inv_giu", inhibit_tag: "manutenzione" };
    useAppStore.setState({
      project: progetto([esistente]), configTab: "alarms",
      inibizioneInAttesa: { allarme: "inv_giu", tag: "inv.expected_absence" },
    } as never);
    const { container } = render(<AlarmsTab />);
    await waitFor(() => expect(useAppStore.getState().inibizioneInAttesa).toBeNull());
    expect([...container.querySelectorAll("input")].some((i) => i.value === "manutenzione")).toBe(true);
    expect(useAppStore.getState().pendingSections["alarms"], "nothing to save").toBeFalsy();
  });

  it("an alarm that is not in the draft any more: nothing changes", async () => {
    const esistente = { ...allarmeDisponibilita("inv", "giù"), id: "inv_giu" };
    useAppStore.setState({
      project: progetto([esistente]), configTab: "alarms",
      inibizioneInAttesa: { allarme: "altro", tag: "inv.expected_absence" },
    } as never);
    const { container } = render(<AlarmsTab />);
    await waitFor(() => expect(useAppStore.getState().inibizioneInAttesa).toBeNull());
    expect([...container.querySelectorAll("input")].some((i) => i.value === "inv.expected_absence")).toBe(false);
    expect(useAppStore.getState().pendingSections["alarms"], "nothing to save").toBeFalsy();
  });
});
