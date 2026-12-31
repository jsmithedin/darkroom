import { beforeEach, describe, expect, it } from "vitest";
import type { Roll } from "../api/rolls";
import { applyCameraDefaults, loadSetup, saveSetup } from "./setup";
import { pushPull, stopsVsBox } from "./stops";

describe("stops", () => {
  it.each([
    [400, 400, "At box speed"],
    [800, 400, "Pushed 1 stop"],
    [100, 400, "Pulled 2 stops"],
    [3200, 400, "Pushed 3 stops"],
    [250, 400, "Pulled 0.7 stops"],
    [402, 400, "At box speed"],
    [398, 400, "At box speed"],
  ])("EI %d on box %d is %s", (ei, box, shown) => {
    expect(pushPull(stopsVsBox(ei, box)!)).toBe(shown);
  });

  it("is null for unusable input", () => {
    expect(stopsVsBox(0, 400)).toBeNull();
    expect(stopsVsBox(400, 0)).toBeNull();
    expect(stopsVsBox(Number.NaN, 400)).toBeNull();
  });
});

describe("setup", () => {
  beforeEach(() => localStorage.clear());

  it("round-trips and tolerates junk", () => {
    expect(loadSetup()).toBeNull();
    const s = { camera_id: "a", lens_ids: ["b", "e"], format_id: "c", developer_id: "d" };
    saveSetup(s);
    expect(loadSetup()).toEqual(s);
    // A setup saved before several lenses were allowed still loads.
    localStorage.setItem("darkroom.setup", JSON.stringify({ camera_id: "a", lens_id: "b" }));
    expect(loadSetup()?.lens_ids).toEqual(["b"]);
    localStorage.setItem("darkroom.setup", "{not json");
    expect(loadSetup()).toBeNull();
  });

  it("applyCameraDefaults uses the last roll, and leaves the draft when there is none", () => {
    const last = { lenses: [], format: { id: "f35", name: "35mm" } } as unknown as Roll;
    expect(applyCameraDefaults({ lens_ids: ["x"], format_id: "y" }, last)).toMatchObject({
      lens_ids: [],
      format_id: "f35",
    });
    const zooms = {
      lenses: [{ id: "a", name: "A" }, { id: "b", name: "B" }],
      format: { id: "f35", name: "35mm" },
    } as unknown as Roll;
    expect(applyCameraDefaults({}, zooms).lens_ids).toEqual(["a", "b"]);
    const draft = { lens_ids: ["x"], format_id: "y" };
    expect(applyCameraDefaults(draft, null)).toBe(draft);
  });
});
