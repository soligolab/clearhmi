/** I nomi di pagina della tabella lingue (02-11-2026, il template degli slider):
 *  l'albero e le linguette mostravano «{{t0072}}». */
import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import "../src/i18n";
import { useAppStore } from "../src/store";
import { PageTabs } from "../src/editor/PageTabs";
import { DialogoRisoluzione } from "../src/scala/DialogoRisoluzione";

describe("il nome di una pagina tradotta", () => {
  it("le linguette lo mostrano nella lingua d'anteprima", () => {
    useAppStore.setState({
      editorPreviewLang: "en",
      project: { languages: { default: "it", langs: ["it", "en"], entries: [{ key: "t0072", values: { it: "Stili", en: "Styles" } }] } } as never,
      pages: [{ id: "p1", name: "{{t0072}}", objects: [] }, { id: "p2", name: "Seconda", objects: [] }] as never,
      currentPageId: "p1",
    });
    render(<PageTabs />);
    expect(screen.getByText("Styles")).toBeTruthy();
    expect(screen.getByText("Seconda")).toBeTruthy();
    expect(screen.queryByText("{{t0072}}")).toBeNull();
  });

  // 04-12-2026: la finestra «Risoluzione» (scalare il progetto) elencava le
  // pagine del validatore come «{{t0002}}» (WP630, 1920×1080).
  it("la finestra «Risoluzione» lo mostra nell'elenco delle pagine", () => {
    useAppStore.setState({
      editorPreviewLang: "en",
      project: { languages: { default: "en", langs: ["en", "it"], entries: [{ key: "t0002", values: { en: "Points and segments", it: "Punti e tratti" } }] } } as never,
      pages: [{ id: "v_p2", name: "{{t0002}}", width: 1280, height: 800, objects: [] }] as never,
      currentPageId: "v_p2",
    });
    render(<DialogoRisoluzione onClose={() => {}} />);
    expect(screen.getByText("Points and segments")).toBeTruthy();
    expect(screen.queryByText("{{t0002}}")).toBeNull();
  });
});
