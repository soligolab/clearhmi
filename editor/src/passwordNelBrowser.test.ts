import { describe, expect, it, beforeEach } from "vitest";
import { dimenticaPasswordLegacy } from "./passwordNelBrowser";

describe("dimenticaPasswordLegacy", () => {
  beforeEach(() => localStorage.clear());

  it("toglie la password del runtime e lascia URL e utente", () => {
    localStorage.setItem("hmi.runtime.targetUrl", "https://wp630:8444");
    localStorage.setItem("hmi.runtime.targetUser", "user");
    localStorage.setItem("hmi.runtime.targetPass", "123456");
    expect(dimenticaPasswordLegacy()).toBe(1);
    expect(localStorage.getItem("hmi.runtime.targetPass")).toBeNull();
    expect(localStorage.getItem("hmi.runtime.targetUrl")).toBe("https://wp630:8444");
    expect(localStorage.getItem("hmi.runtime.targetUser")).toBe("user");
  });

  it("dai dispositivi registrati toglie solo il campo pass", () => {
    localStorage.setItem("hmi.saved-devices", JSON.stringify([
      { label: "PLC-01", url: "https://a:8444", user: "admin", pass: "segreta" },
      { label: "PLC-02", url: "https://b:8444", user: "admin" },
    ]));
    expect(dimenticaPasswordLegacy()).toBe(1);
    expect(JSON.parse(localStorage.getItem("hmi.saved-devices")!)).toEqual([
      { label: "PLC-01", url: "https://a:8444", user: "admin" },
      { label: "PLC-02", url: "https://b:8444", user: "admin" },
    ]);
  });

  it("toglie tutte le chiavi sws.deploy.<host>, anche se sono più di una", () => {
    localStorage.setItem("hmi.deploy.wp630.local", JSON.stringify({ user: "root", password: "x" }));
    localStorage.setItem("hmi.deploy.plx800.local", JSON.stringify({ user: "root", password: "y" }));
    localStorage.setItem("hmi.deploy.terzo", "z");
    localStorage.setItem("hmi.altro", "resta");
    expect(dimenticaPasswordLegacy()).toBe(3);
    expect(localStorage.length).toBe(1);
    expect(localStorage.getItem("hmi.altro")).toBe("resta");
  });

  it("è idempotente e non tocca ciò che non è JSON", () => {
    localStorage.setItem("hmi.saved-devices", "non-json");
    expect(dimenticaPasswordLegacy()).toBe(0);
    expect(dimenticaPasswordLegacy()).toBe(0);
    expect(localStorage.getItem("hmi.saved-devices")).toBe("non-json");
  });
});
