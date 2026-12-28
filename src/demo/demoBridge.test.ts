import { beforeEach, describe, expect, it } from "vitest";

import { createDemoBridge, resetDemoSession } from "./demoBridge";

const bridge = createDemoBridge();

describe("browser demo bridge", () => {
  beforeEach(() => resetDemoSession());

  it("serves the synthetic 0.9.1 snapshot through the same bridge contract", async () => {
    const snapshot = await bridge.loadSettings("");
    expect(snapshot.install.version).toBe("0.9.1");
    expect(snapshot.changedCount).toBe(16);
    expect(snapshot.hdr.hudPaperWhite).toBe(120);
    expect(snapshot.hdr.scenePaperWhite).toBe(203);
    expect(snapshot.hdr.blackFloor).toBe(0);
    expect(bridge.mode).toBe("demo");
  });

  it("applies and normalizes demo edits like the native snapshot model", async () => {
    const first = await bridge.loadSettings("");
    const second = await bridge.applySettings({
      root: first.install.root,
      expectedRevision: first.revision,
      changes: [{ path: ["overrides", "LARP_HDR_PAPER_WHITE"], value: 135 }],
    });
    expect(second.revision).not.toBe(first.revision);
    expect(second.hdr.hudPaperWhite).toBe(135);
    expect(second.hdr.scenePaperWhite).toBe(203);
    expect(second.hdr.blackFloor).toBe(0);
    expect(second.changedCount).toBe(first.changedCount);
  });

  it("rejects a stale demo revision", async () => {
    const first = await bridge.loadSettings("");
    await bridge.applySettings({
      root: first.install.root,
      expectedRevision: first.revision,
      changes: [{ path: ["overrides", "LARP_HDR_PAPER_WHITE"], value: 130 }],
    });
    await expect(
      bridge.applySettings({
        root: first.install.root,
        expectedRevision: first.revision,
        changes: [{ path: ["overrides", "LARP_HDR_PAPER_WHITE"], value: 140 }],
      }),
    ).rejects.toMatchObject({ code: "staleRevision" });
  });

  it("removes the three startup overrides through the dedicated action", async () => {
    const first = await bridge.loadSettings("");
    const next = await bridge.resetHdrOverrides({
      root: first.install.root,
      expectedRevision: first.revision,
    });
    expect(next.hdr.hudPaperWhite).toBe(150);
    expect(next.hdr.scenePaperWhite).toBe(203);
    expect(next.hdr.blackFloor).toBe(0);
    expect(next.changedCount).toBe(first.changedCount - 1);
  });

  it("refuses profile mutations instead of faking a verified change in the browser demo", async () => {
    const first = await bridge.loadSettings("");
    await expect(
      bridge.applyBuiltinProfile({
        root: first.install.root,
        expectedRevision: first.revision,
        profileId: "series_x",
      }),
    ).rejects.toMatchObject({ code: "previewOnly" });
    await expect(bridge.pickProfileFile()).rejects.toMatchObject({ code: "previewOnly" });
    await expect(bridge.saveProfileExport(first.install.root)).rejects.toMatchObject({
      code: "previewOnly",
    });
    await expect(
      bridge.applyImportedProfile({
        root: first.install.root,
        expectedRevision: first.revision,
        contents: "[meta]\nname = 'bogus'\n",
      }),
    ).rejects.toMatchObject({ code: "previewOnly" });
    expect((await bridge.loadSettings("")).baseline.presetId).toBe("ps5_pro");
  });
});
