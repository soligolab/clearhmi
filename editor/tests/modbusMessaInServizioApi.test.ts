// The commissioning route (17-12-2026, plan
// docs/plans/2026-12-17-moduli-modbus-setup-e-messa-in-servizio.md, phase 4):
// the client sends the recipe to the runtime that sees the field, and a
// refusal before the wire comes back translated.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "@/i18n";
import { api, erroreTradotto } from "@/api/client";
import { useAppStore } from "@/store";
import type { ModbusMessaInServizioRequest } from "@/types";

const chiamate: { url: string; body: unknown }[] = [];
let risposta: () => Response;

const json = (status: number, v: unknown) =>
  new Response(JSON.stringify(v), { status, headers: { "Content-Type": "application/json" } });

beforeEach(() => {
  chiamate.length = 0;
  risposta = () => json(200, { completed: true, steps: [] });
  vi.stubGlobal("fetch", vi.fn(async (url: string, init?: RequestInit) => {
    chiamate.push({ url: String(url), body: init?.body ? JSON.parse(String(init.body)) : undefined });
    return risposta();
  }));
});

afterEach(async () => {
  vi.unstubAllGlobals();
  useAppStore.setState({ remoteConnected: false, remoteUrl: null });
  await i18n.changeLanguage("it");
});

const seriale = { baud_rate: 9600, parity: "N", data_bits: 8, stop_bits: 1 };
const req: ModbusMessaInServizioRequest = {
  source: { kind: "modbus_rtu", id: "linea", device: "/dev/ttyCOM2" },
  dispositivo: "analizzatore",
  timeout_ms: 1000,
  ricetta: {
    modo: "dip_1_0",
    attuale: { unit_id: 1, seriale },
    seriale_del_bus: true,
    identita: { nome: "id_macchina", indirizzo: 0, area: "holding", valore: 7 },
    scritture: [
      { nome: "indirizzo_modbus", indirizzo: 2, valore: 5 },
      { nome: "baudrate", indirizzo: 4, valore: 3 },
      { nome: "parita", indirizzo: 5, valore: 0 },
    ],
    salva: [{ nome: "comando", indirizzo: 251, valore: 49600 }],
    effetto: "riaccensione",
    nuovo: { unit_id: 5, seriale },
  },
};

describe("api.modbusMessaInServizio", () => {
  it("sends the recipe to this machine without a panel, and to the panel when linked", async () => {
    risposta = () => json(200, {
      completed: true,
      steps: [{ step: "identity", nome: "id_macchina", indirizzo: 0, outcome: "done", value: 7 }],
    });
    const r = await api.modbusMessaInServizio(req);
    expect(r.completed).toBe(true);
    expect(r.steps?.[0]).toMatchObject({ step: "identity", outcome: "done", value: 7 });
    useAppStore.setState({ remoteConnected: true, remoteUrl: "https://sws/dev/plx800" });
    await api.modbusMessaInServizio(req);
    expect(chiamate.map((c) => c.url)).toEqual([
      "/api/sources/modbus/messa-in-servizio",
      "/api/remote/sources/modbus/messa-in-servizio",
    ]);
    expect(chiamate[0].body).toEqual(req);
  });

  it("shows a refusal before the wire in the user's language", async () => {
    risposta = () => json(409, { code: "modbus_address_conflict", nome: "contatore", unit: 1, message: "x" });
    await expect(api.modbusMessaInServizio(req)).rejects.toThrow(/«contatore» all'indirizzo 1/);
    risposta = () => json(409, { code: "modbus_port_busy", device: "/dev/ttyCOM2" });
    await expect(api.modbusMessaInServizio(req)).rejects.toThrow(/\/dev\/ttyCOM2/);
  });
});

describe("the refusal codes of the commissioning", () => {
  const codici = [
    { code: "modbus_address_conflict", nome: "contatore", unit: 1 },
    { code: "modbus_port_busy", device: "/dev/ttyCOM2" },
    { code: "modbus_recipe_invalid", message: "the recipe writes nothing" },
  ];

  it.each(["it", "en"])("has a sentence in %s with every value", async (lingua) => {
    await i18n.changeLanguage(lingua);
    for (const c of codici) {
      const m = erroreTradotto(JSON.stringify(c));
      expect(m, c.code).not.toBeNull();
      expect(m, c.code).not.toMatch(/\{\{/);
      for (const [k, v] of Object.entries(c)) {
        if (k !== "code") expect(m, `${c.code}.${k}`).toContain(String(v));
      }
    }
  });
});
