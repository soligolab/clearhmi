// A project made from a template must open as saved (08-12-2026). The load
// writes the missing defaults into each object (`normalizzaOggetti`) and then
// says, rightly, that the pages differ from the disk. So the templates must
// already carry them: 468 objects in 18 templates did not.
import { execFileSync } from "node:child_process";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { normalizzaOggetti } from "../src/store/normalizzaOggetti";
import type { SynopticObject } from "../src/types";

const templates = resolve(__dirname, "../../examples/templates");
// The editor has no YAML reader: python3 reads, as the check_*.sh guards do.
const READ = `
import glob, json, os, sys, yaml
os.chdir(sys.argv[1])
files = glob.glob('*/synoptics/*.yaml') + glob.glob('*/cornici/*.yaml')
print(json.dumps({f: yaml.safe_load(open(f)) for f in sorted(files)}, default=str))
`;

describe("the pages of the templates", () => {
  it("need no change when the editor loads them", () => {
    const pages: Record<string, { objects?: SynopticObject[] }> = JSON.parse(
      execFileSync("python3", ["-c", READ, templates], { maxBuffer: 32 * 1024 * 1024 }).toString(),
    );
    expect(Object.keys(pages).length).toBeGreaterThan(50);
    const changed: string[] = [];
    for (const [file, page] of Object.entries(pages)) {
      const objects = page.objects ?? [];
      const out = normalizzaOggetti(objects);
      if (out === objects) continue;
      out.forEach((o, i) => { if (o !== objects[i]) changed.push(`${file}: ${o.id}`); });
    }
    // To fix: write into the file the values the editor would add on Save.
    expect(changed).toEqual([]);
    // 30 s, not the default 5 s: the test starts a Python process that reads
    // every page of the templates. In the full run on a loaded machine it
    // went over 5 s two times on 2026-12-15, and a red that is not a defect
    // hides a red that is.
  }, 30_000);
});
