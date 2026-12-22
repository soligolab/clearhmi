// The brand's default theme (`default_theme` in brand.json, 20-12-2026):
// ClearHMI starts dark for a user who has not chosen a theme yet.
import { afterEach, describe, expect, it, vi } from "vitest";
import { loadBranding } from "@/branding";
import { getStoredMode } from "@/theme";

function serveBrand(brand: Record<string, unknown>) {
  vi.stubGlobal("fetch", vi.fn(async (url: string) => {
    const body = url.endsWith("active.json") ? { brand: "prova" } : { id: "prova", name: "Prova", ...brand };
    return new Response(JSON.stringify(body), { status: 200 });
  }));
}

afterEach(() => {
  vi.unstubAllGlobals();
  localStorage.clear();
});

describe("the brand's default theme", () => {
  it("applies when the user has no saved choice", async () => {
    serveBrand({ default_theme: "dark" });
    const brand = await loadBranding();
    expect(brand.defaultTheme).toBe("dark");
    expect(getStoredMode()).toBe("dark");
  });

  it("does not override the user's saved choice", async () => {
    serveBrand({ default_theme: "dark" });
    await loadBranding();
    localStorage.setItem("hmi.theme", "light");
    expect(getStoredMode()).toBe("light");
  });

  it("follows the operating system when the brand has none, or an unknown value", async () => {
    serveBrand({});
    await loadBranding();
    expect(getStoredMode()).toBe("system");
    serveBrand({ default_theme: "viola" });
    expect((await loadBranding()).defaultTheme).toBeNull();
    expect(getStoredMode()).toBe("system");
  });
});
