import { describe, expect, it } from "vitest";
import { containerDeployPayload, effectiveDataPath, type ContainerDeployInput } from "../src/containerDeploy";

const base: ContainerDeployInput = {
  source: "registry",
  imageTarball: "sws-runtime-2026.7.0-aarch64-image.tar.gz",
  imageRef: "",
  cleanInstall: false,
  host: "10.0.1.105",
  port: 22,
  user: "user",
  password: "segreta",
  remoteDir: "/tmp/sws-deploy",
  dataPath: "/data/user/hmi",
};

describe("containerDeployPayload", () => {
  // Dal registry l'archivio non c'entra: mandarlo lo stesso lascerebbe nel
  // payload un'informazione che contraddice la scelta dell'utente.
  it("dal registry non manda l'archivio", () => {
    const p = containerDeployPayload(base);
    expect(p.image_source).toBe("registry");
    expect(p.image_tarball).toBe("");
    expect(p.image_ref).toBe("");
  });

  it("dal registry manda il riferimento quando c'è, ripulito dagli spazi", () => {
    const p = containerDeployPayload({ ...base, imageRef: "  ghcr.io/soligolab/sws-runtime:2026.7.0-arm64 " });
    expect(p.image_ref).toBe("ghcr.io/soligolab/sws-runtime:2026.7.0-arm64");
  });

  it("da archivio manda l'archivio e non il riferimento", () => {
    const p = containerDeployPayload({ ...base, source: "archive", imageRef: "reg:tag" });
    expect(p.image_source).toBe("archive");
    expect(p.image_tarball).toBe("sws-runtime-2026.7.0-aarch64-image.tar.gz");
    expect(p.image_ref).toBe("");
  });

  // L'azzeramento non deve poter partire per inerzia: viaggia solo se chiesto.
  it("clean_install viaggia esattamente com'è", () => {
    expect(containerDeployPayload(base).clean_install).toBe(false);
    expect(containerDeployPayload({ ...base, cleanInstall: true }).clean_install).toBe(true);
  });
});

describe("effectiveDataPath", () => {
  // Il testo di conferma deve poter dire QUALE cartella sparisce, anche quando
  // l'utente non ha scritto niente e decide l'installer.
  it("ricade sul default dell'installer quando il campo è vuoto", () => {
    expect(effectiveDataPath("")).toBe("/data/user/hmi");
    expect(effectiveDataPath("   ")).toBe("/data/user/hmi");
  });

  it("rispetta un percorso scelto", () => {
    expect(effectiveDataPath("/opt/hmi-data")).toBe("/opt/hmi-data");
  });
});

describe("OpenPLC nel payload (30-10-2026)", () => {
  it("è spento se nessuno lo chiede, e viaggia se chiesto", () => {
    expect(containerDeployPayload(base).con_openplc).toBe(false);
    expect(containerDeployPayload({ ...base, conOpenplc: true }).con_openplc).toBe(true);
  });
});
