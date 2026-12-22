/** The third-party notices (17-12-2026): `public/THIRD-PARTY-NOTICES.txt`
 *  travels in `dist/` to every installation, and the account menu links it
 *  above the build signature. The file starts with a UTF-8 BOM: the server
 *  sends `text/plain` with no charset, and the BOM makes browsers read the
 *  accents right (the Rust tests in `router.rs` prove the served bytes). */
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { describe, it, expect, vi, beforeEach } from "vitest";

const fns = vi.hoisted(() => ({
  whoami: vi.fn(),
  mieAziende: vi.fn(),
  getSystemStatus: vi.fn(),
  statoAccount: vi.fn(),
  logout: vi.fn(),
}));

vi.mock("@/api/client", async () => {
  const actual = await vi.importActual<typeof import("../src/api/client")>("../src/api/client");
  return { ...actual, api: { ...actual.api, ...fns } };
});

import i18n from "../src/i18n/index";
import { BarraIdentita } from "../src/components/BarraIdentita";

const NOTICES = resolve(__dirname, "../public/THIRD-PARTY-NOTICES.txt");

beforeEach(() => {
  for (const f of Object.values(fns)) f.mockReset();
  fns.whoami.mockResolvedValue({});
  fns.mieAziende.mockResolvedValue([]);
  fns.getSystemStatus.mockRejectedValue(new Error("no"));
  fns.statoAccount.mockResolvedValue({ chiudibile: false });
  fns.logout.mockResolvedValue(undefined);
});

describe("third-party licences", () => {
  it("the file is in public/, with a UTF-8 BOM and the Italian header", () => {
    const bytes = readFileSync(NOTICES);
    expect([...bytes.subarray(0, 3)]).toEqual([0xef, 0xbb, 0xbf]);
    const text = new TextDecoder("utf-8", { ignoreBOM: true }).decode(bytes.subarray(3));
    expect(text.startsWith("ClearHMI — Licenze dei componenti di terze parti")).toBe(true);
  });

  it("the account menu opens it in a new tab, above the build signature", async () => {
    render(<BarraIdentita onCambiaPassword={() => {}} />);
    await waitFor(() => expect(fns.statoAccount).toHaveBeenCalled());
    fireEvent.click(screen.getByTitle(i18n.t("welcome.barraMenu")));

    const link = screen.getByRole("menuitem", { name: i18n.t("welcome.barraLicenze") }) as HTMLAnchorElement;
    expect(link.tagName).toBe("A");
    expect(link.getAttribute("href")).toBe("/THIRD-PARTY-NOTICES.txt");
    expect(link.target).toBe("_blank");
    expect(link.rel).toContain("noopener");

    const firma = screen.getByTitle(i18n.t("welcome.barraBuildTitolo"));
    expect(link.compareDocumentPosition(firma) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    const esci = screen.getByRole("menuitem", { name: i18n.t("welcome.barraEsci") });
    expect(esci.compareDocumentPosition(link) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("the console has the same entry", async () => {
    render(<BarraIdentita onCambiaPassword={() => {}} dove="console" />);
    fireEvent.click(screen.getByTitle(i18n.t("welcome.barraMenu")));
    expect(screen.getByRole("menuitem", { name: i18n.t("welcome.barraLicenze") })).toBeTruthy();
  });

  it("the key has its Italian and English text", () => {
    expect(i18n.getFixedT("it")("welcome.barraLicenze")).toBe("Licenze di terze parti");
    expect(i18n.getFixedT("en")("welcome.barraLicenze")).toBe("Third-party licences");
  });
});
