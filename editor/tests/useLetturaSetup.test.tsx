/** I due hook della «Configurazione del modulo» (17-12-2026, piano
 *  2026-12-17-moduli-modbus-setup-e-messa-in-servizio, fase 1): la lettura
 *  del setup dal modulo e la voce intera del catalogo. */
import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { modbusTestRead, voceCatalogo } = vi.hoisted(() => ({
  modbusTestRead: vi.fn(),
  voceCatalogo: vi.fn(),
}));
vi.mock("@/api/client", async () => {
  const actual = await vi.importActual<typeof import("@/api/client")>("@/api/client");
  return { ...actual, api: { ...actual.api, modbusTestRead, voceCatalogo } };
});

import { useLetturaSetup } from "../src/config/sorgenti/useLetturaSetup";
import { useVoceCatalogo } from "../src/config/sorgenti/useVoceCatalogo";
import type { ModbusTestReadResponse, RegistroCatalogo, VoceCatalogo } from "../src/types";

const parametri = [{ nome: "tipo", indirizzo: 2021, accesso: "rw", gruppo: "configurazione" }] as RegistroCatalogo[];
const bus = { kind: "modbus_rtu", id: "linea" };

/** A promise resolved from the test. */
function rinviata<T>() {
  let risolvi!: (v: T) => void;
  const p = new Promise<T>((r) => { risolvi = r; });
  return { p, risolvi };
}

describe("useLetturaSetup", () => {
  beforeEach(() => modbusTestRead.mockReset());

  it("una risposta tardiva dell'unit id di prima non vince su quella nuova", async () => {
    const prima = rinviata<ModbusTestReadResponse>();
    const seconda = rinviata<ModbusTestReadResponse>();
    modbusTestRead.mockReturnValueOnce(prima.p).mockReturnValueOnce(seconda.p);
    const { result, rerender } = renderHook(({ unit }) => useLetturaSetup(bus, { unit_id: unit }, parametri), {
      initialProps: { unit: 1 },
    });
    expect(result.current.inCorso).toBe(true);
    rerender({ unit: 2 });
    expect(modbusTestRead).toHaveBeenCalledTimes(2);
    expect(modbusTestRead.mock.calls[1][0].unit_id).toBe(2);
    await act(async () => { seconda.risolvi({ rows: [{ value: 22 }] }); });
    await act(async () => { prima.risolvi({ rows: [{ value: 11 }] }); });
    expect(result.current.letti).toEqual([{ value: 22 }]);
    expect(result.current.inCorso).toBe(false);
  });

  it("senza parametri non legge", async () => {
    renderHook(() => useLetturaSetup(bus, { unit_id: 1 }, []));
    await new Promise((r) => setTimeout(r, 10));
    expect(modbusTestRead).not.toHaveBeenCalled();
  });
});

describe("useVoceCatalogo", () => {
  beforeEach(() => voceCatalogo.mockReset());

  it("chiede l'id senza versione, e non mostra la voce del modello di prima", async () => {
    const b = rinviata<VoceCatalogo>();
    voceCatalogo
      .mockResolvedValueOnce({ id: "pixsys/a", registri: [] })
      .mockReturnValueOnce(b.p);
    const { result, rerender } = renderHook(({ m }: { m: string | undefined }) => useVoceCatalogo(m), {
      initialProps: { m: "pixsys/a@1" as string | undefined },
    });
    await waitFor(() => expect(result.current?.id).toBe("pixsys/a"));
    expect(voceCatalogo).toHaveBeenCalledWith("pixsys/a");
    rerender({ m: "pixsys/b@2" });
    expect(result.current, "la voce di pixsys/a non resta su pixsys/b").toBeNull();
    await act(async () => { b.risolvi({ id: "pixsys/b", registri: [] } as unknown as VoceCatalogo); });
    expect(result.current?.id).toBe("pixsys/b");
    rerender({ m: undefined });
    expect(result.current).toBeNull();
  });
});
