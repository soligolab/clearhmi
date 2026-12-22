// The browser keys before 2.29 keep their value under the new name (step B4 of
// the rename, plan docs/plans/2026-12-20-rinomina-clearhmi.md).
import { beforeEach, describe, expect, it } from "vitest";
import { adoptOldKeys, newKeyName } from "@/chiaviBrowser";

// The keys the IDE writes (`git grep '"hmi[.:]' editor/src`, 21-12-2026). Keys
// with a variable part are here with one example of that part.
const KEYS = [
  "aggiornamento.esitoChiuso", "aggiornamento.ignorata", "ai.symbolConversation.p1", "apri.giri", "auth",
  "canvas.guides.home", "canvas.showRulers", "chatPanel.open", "chat.risorse", "container.dataPath",
  "container.host", "container.port", "container.user", "deploy.wp630.local", "deploy.alSalvataggio",
  "devdeploy.host", "devdeploy.port", "devdeploy.remoteDir", "devdeploy.user", "editore.id",
  "editorPreviewLang", "git.forkSegreti", "ide.aggiornamento.esitoChiuso", "ide.aggiornamento.partito",
  "ide.barraStato", "ide.disposizione", "ide.misuraIcone", "ide.soberColors", "ide.style",
  "ide.vscode.sinistra", "install.dataPath", "install.host", "install.port", "install.user",
  "leftPanelWidth", "loginNotice", "logPanel.open", "objprops.text", "pair", "pannelli.simboli",
  "pannello.ultimi", "projectLang", "projectLock.tab", "rightPanelWidth", "runtimeBaseUrl",
  "runtime.connected", "runtime.targetPass", "runtime.targetUrl", "runtime.targetUser", "saved-devices",
  "scorciatoie", "simboli.larghezza.proprieta", "simboli.larghezza.strati", "simboli.staccato",
  "tags.liveValueMode", "theme", "uiLang", "welcome.list", "welcome.ordine", "welcome.raggruppa",
].map((k) => "." + k).concat([":autoRotate", ":autoRotateIntervalS"]);

describe("browser keys with the name before 2.29", () => {
  beforeEach(() => localStorage.clear());

  it.each(KEYS)("hmi%s gets the value of sws%s", (rest) => {
    localStorage.setItem("sws" + rest, "before");
    expect(adoptOldKeys(localStorage)).toBe(1);
    expect(localStorage.getItem("hmi" + rest)).toBe("before");
    // The old key stays: a 2.28 IDE in the same browser still reads it.
    expect(localStorage.getItem("sws" + rest)).toBe("before");
  });

  it("a key with the new name wins over the old one", () => {
    localStorage.setItem("sws.theme", "light");
    localStorage.setItem("hmi.theme", "dark");
    expect(adoptOldKeys(localStorage)).toBe(0);
    expect(localStorage.getItem("hmi.theme")).toBe("dark");
  });

  it("other keys are left alone", () => {
    localStorage.setItem("swsx", "a");
    localStorage.setItem("other.sws.theme", "b");
    expect(adoptOldKeys(localStorage)).toBe(0);
    expect(localStorage.length).toBe(2);
  });

  it("the second run copies nothing", () => {
    localStorage.setItem("sws.auth", "t");
    adoptOldKeys(localStorage);
    expect(adoptOldKeys(localStorage)).toBe(0);
  });

  it("works on sessionStorage too", () => {
    sessionStorage.setItem("sws.projectLock.tab", "x");
    expect(adoptOldKeys(sessionStorage)).toBe(1);
    expect(sessionStorage.getItem("hmi.projectLock.tab")).toBe("x");
    sessionStorage.clear();
  });

  it("the new name of a key", () => {
    expect(newKeyName("sws.saved-devices")).toBe("hmi.saved-devices");
    expect(newKeyName("sws:autoRotate")).toBe("hmi:autoRotate");
    expect(newKeyName("hmi.theme")).toBeNull();
    expect(newKeyName("swsx")).toBeNull();
  });
});
