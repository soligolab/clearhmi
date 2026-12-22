import { describe, expect, it } from "vitest";
import type { Azienda } from "@/api/client";
import { waitingSignUps } from "./WaitingSignUps";

const company = (nome: string, personale: boolean, stato: string) =>
  ({ nome, personale, stato }) as unknown as Azienda;

describe("waitingSignUps", () => {
  it("keeps only the sign-ups with no answer yet", () => {
    const all = [
      company("a@b.it", true, "in_prova"),
      company("c@d.it", true, "approvata"),
      company("e@f.it", true, "sospesa"),
      company("Pixsys", false, "in_prova"),
    ];
    expect(waitingSignUps(all).map((a) => a.nome)).toEqual(["a@b.it"]);
  });
});
