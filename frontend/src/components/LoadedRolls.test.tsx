import { screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { type MockApi, installMockApi, reply } from "../test/mockApi";
import { renderApp } from "../test/render";
import { LoadedRolls } from "./LoadedRolls";
import { todayLocal } from "./RollForm";

const ref = (id: string, name: string, extra: object = {}) => ({ id, name, archived_at: null, ...extra });
const triX = { id: "film1", name: "Tri-X", type: "bw", box_iso: 400 };
const panF = { id: "film2", name: "Pan F", type: "bw", box_iso: 50 };
const f35 = { id: "f35", name: "35mm" };
const f120 = { id: "f120", name: "120" };
const year = 2026;

const inFm2 = {
  id: "l1", camera: { id: "cam1", name: "Nikon FM2" }, film: triX, format: f35, ei: 1600,
  loaded_on: `${year}-12-12`, finished_on: null, source: "factory", counts_against_stock: true,
  notes: null, stops_vs_box: "+2",
};
const inBronica = {
  ...inFm2, id: "l2", camera: { id: "cam2", name: "Bronica SQ-A" }, film: panF, format: f120,
  ei: 50, stops_vs_box: "0",
};
const waiting = {
  ...inFm2, id: "l3", film: panF, ei: 50, stops_vs_box: "0", loaded_on: `${year}-11-01`,
  finished_on: `${year}-12-03`, counts_against_stock: false, notes: "expired",
};

let api: MockApi;
beforeEach(() => {
  // After the days the rolls were loaded, whatever the real date.
  vi.useFakeTimers({ toFake: ["Date"], now: new Date(`${year}-12-28T12:00:00`) });
  api = installMockApi({
    refs: {
      cameras: [ref("cam1", "Nikon FM2"), ref("cam2", "Bronica SQ-A"), ref("cam3", "Leica M3")],
      films: [ref("film1", "Tri-X", { type: "bw", box_iso: 400 }), ref("film2", "Pan F", { type: "bw", box_iso: 50 })],
      formats: [ref("f35", "35mm"), ref("f120", "120")],
    },
    lastRolls: {
      cam2: { id: "old", lenses: [], format: f120 },
      cam3: { id: "old3", lenses: [], format: f35 },
    },
    loaded: [inFm2, inBronica, waiting],
    handler: (url, method, body) => {
      if (url === "/api/stock") return reply([]);
      if (url.startsWith("/api/loaded-rolls") && method === "POST") return reply({ id: "new", ...body }, 201);
      if (url.startsWith("/api/loaded-rolls") && method === "PATCH") return reply({ ...inFm2, ...body });
      if (url.startsWith("/api/loaded-rolls") && method === "DELETE") return reply(null, 204);
      return undefined;
    },
  });
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const sent = (method: string) => api.calls.filter((c) => c.method === method);

async function show() {
  const { user } = renderApp(<LoadedRolls />);
  await screen.findByRole("button", { name: "Load a camera" });
  return user;
}

async function openLoad() {
  const user = await show();
  await user.click(screen.getByRole("button", { name: "Load a camera" }));
  const sheet = within(await screen.findByRole("dialog", { name: "Load a camera" }));
  await sheet.findByRole("option", { name: "Leica M3" });
  await sheet.findByRole("option", { name: "Tri-X" });
  await sheet.findByRole("option", { name: "120" });
  return { user, sheet };
}

async function openEdit(list: string, camera: string) {
  const user = await show();
  const item = within(await screen.findByRole("list", { name: list }))
    .getAllByRole("listitem")
    .find((li) => li.textContent?.includes(camera))!;
  await user.click(within(item).getByRole("button", { name: "Edit" }));
  return { user, sheet: within(await screen.findByRole("dialog", { name: "Edit loaded roll" })) };
}

it("lists rolls in cameras and waiting separately", async () => {
  await show();
  const cameras = within(await screen.findByRole("list", { name: "In cameras" })).getAllByRole("listitem");
  expect(cameras).toHaveLength(2);
  expect(cameras[0]).toHaveTextContent("Nikon FM2");
  expect(cameras[0]).toHaveTextContent("Tri-X, 35mm, EI 1600 (+2 stops)");
  expect(cameras[0]).toHaveTextContent("Loaded 12 December");
  expect(within(cameras[0]).getByRole("button", { name: "Finished" })).toBeInTheDocument();

  const [rest] = within(screen.getByRole("list", { name: "Waiting to be developed" })).getAllByRole("listitem");
  expect(rest).toHaveTextContent("Pan F, 35mm, EI 50");
  expect(rest).toHaveTextContent("Finished 3 December, not from stock");
  expect(rest).toHaveTextContent("expired");
  expect(within(rest).queryByRole("button", { name: "Finished" })).not.toBeInTheDocument();
});

it("says so when nothing is loaded", async () => {
  api.loaded = [];
  await show();
  expect(await screen.findByText("No film loaded.")).toBeInTheDocument();
  expect(screen.queryByText("Waiting to be developed")).not.toBeInTheDocument();
});

it("loads a camera", async () => {
  const { user, sheet } = await openLoad();
  await user.selectOptions(sheet.getByLabelText("Camera"), "Leica M3");
  await waitFor(() => expect(sheet.getByLabelText("Format")).toHaveValue("f35"));
  await user.selectOptions(sheet.getByLabelText("Film"), "Tri-X");
  expect(sheet.getByLabelText("EI")).toHaveValue("400");
  await user.click(sheet.getByRole("button", { name: "Load camera" }));

  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(sent("POST")[0].body).toEqual({
    camera_id: "cam3", film_id: "film1", format_id: "f35", ei: 400, loaded_on: todayLocal(),
    source: "factory", counts_against_stock: true, keep_current: false, notes: null,
  });
});

it("rejects an EI that is not a number, without calling the API", async () => {
  const { user, sheet } = await openLoad();
  await user.selectOptions(sheet.getByLabelText("Camera"), "Leica M3");
  await waitFor(() => expect(sheet.getByLabelText("Format")).toHaveValue("f35"));
  await user.selectOptions(sheet.getByLabelText("Film"), "Tri-X");
  await user.clear(sheet.getByLabelText("EI"));
  await user.type(sheet.getByLabelText("EI"), "fast");
  await user.click(sheet.getByRole("button", { name: "Load camera" }));
  expect(await sheet.findByRole("alert")).toHaveTextContent("EI must be a positive number");
  expect(sent("POST")).toEqual([]);
});

it("offers to keep the roll already in the camera", async () => {
  const { user, sheet } = await openLoad();
  await user.selectOptions(sheet.getByLabelText("Camera"), "Leica M3");
  expect(sheet.queryByRole("checkbox", { name: /in use too/ })).not.toBeInTheDocument();

  await user.selectOptions(sheet.getByLabelText("Camera"), "Bronica SQ-A");
  const keep = sheet.getByRole("checkbox", { name: "Keep the Pan F in use too (it's in another back)" });
  expect(keep).not.toBeChecked();
  await user.click(keep);
  await waitFor(() => expect(sheet.getByLabelText("Format")).toHaveValue("f120"));
  await user.selectOptions(sheet.getByLabelText("Film"), "Tri-X");
  await user.click(sheet.getByRole("button", { name: "Load camera" }));
  await waitFor(() => expect(sent("POST")[0]?.body).toMatchObject({ camera_id: "cam2", keep_current: true }));
});

it("forgets the kept roll when another camera is chosen", async () => {
  const { user, sheet } = await openLoad();
  await user.selectOptions(sheet.getByLabelText("Camera"), "Bronica SQ-A");
  await user.click(sheet.getByRole("checkbox", { name: /in use too/ }));
  await user.selectOptions(sheet.getByLabelText("Camera"), "Nikon FM2");
  expect(sheet.getByRole("checkbox", { name: "Keep the Tri-X in use too (it's in another back)" })).not.toBeChecked();
});

it("film already loaded can skip stock", async () => {
  const { user, sheet } = await openLoad();
  await user.selectOptions(sheet.getByLabelText("Camera"), "Leica M3");
  await waitFor(() => expect(sheet.getByLabelText("Format")).toHaveValue("f35"));
  await user.selectOptions(sheet.getByLabelText("Film"), "Tri-X");
  await user.click(sheet.getByText("Take from stock"));
  await user.click(sheet.getByRole("button", { name: "Load camera" }));
  await waitFor(() => expect(sent("POST")[0]?.body).toMatchObject({ counts_against_stock: false }));
});

it("a refused load offers a purchase", async () => {
  const usual = api.handler!;
  api.handler = (url, method, body) =>
    method === "POST"
      ? reply({ detail: "No Tri-X 35mm in stock.", code: "insufficient_stock", film_id: "film1", format_id: "f35" }, 409)
      : usual(url, method, body);
  const { user, sheet } = await openLoad();
  await user.selectOptions(sheet.getByLabelText("Camera"), "Leica M3");
  await waitFor(() => expect(sheet.getByLabelText("Format")).toHaveValue("f35"));
  await user.selectOptions(sheet.getByLabelText("Film"), "Tri-X");
  await user.click(sheet.getByRole("button", { name: "Load camera" }));
  expect(await sheet.findByRole("link", { name: "Record a purchase" })).toBeInTheDocument();
});

it("finishes a roll", async () => {
  const user = await show();
  const list = within(await screen.findByRole("list", { name: "In cameras" }));
  await user.click(list.getAllByRole("button", { name: "Finished" })[0]);
  await waitFor(() => expect(sent("PATCH")).toHaveLength(1));
  expect(sent("PATCH")[0]).toMatchObject({ url: "/api/loaded-rolls/l1", body: { finished_on: todayLocal() } });
});

it("edits a loaded roll", async () => {
  const { user, sheet } = await openEdit("In cameras", "Nikon FM2");
  expect(sheet.queryByRole("checkbox", { name: /in use too/ })).not.toBeInTheDocument();
  expect(sheet.queryByLabelText("Finished on")).not.toBeInTheDocument();
  await user.clear(sheet.getByLabelText("EI"));
  await user.type(sheet.getByLabelText("EI"), "800");
  await user.click(sheet.getByRole("button", { name: "Save changes" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(sent("PATCH")[0].body).toEqual({
    camera_id: "cam1", film_id: "film1", format_id: "f35", ei: 800, loaded_on: `${year}-12-12`,
    source: "factory", counts_against_stock: true, notes: null,
  });
});

it("edits a waiting roll and puts it back in the camera", async () => {
  const { user, sheet } = await openEdit("Waiting to be developed", "Nikon FM2");
  expect(sheet.getByLabelText("Finished on")).toHaveValue(`${year}-12-03`);
  await user.clear(sheet.getByLabelText("Notes"));
  await user.type(sheet.getByLabelText("Notes"), "half shot");
  await user.click(sheet.getByRole("button", { name: "Put back in the camera" }));
  // what was changed in the sheet is saved with it
  await waitFor(() => expect(sent("PATCH")[0]?.body).toMatchObject({ finished_on: null, notes: "half shot", ei: 50 }));
});

it("correcting the film keeps the EI the roll was loaded at", async () => {
  const { user, sheet } = await openEdit("In cameras", "Nikon FM2");
  await user.selectOptions(sheet.getByLabelText("Film"), "film2");
  expect(sheet.getByLabelText("EI")).toHaveValue("1600");
});

it("correcting the film of a roll at box speed follows the new box speed", async () => {
  const { user, sheet } = await openEdit("Waiting to be developed", "Nikon FM2");
  await user.selectOptions(sheet.getByLabelText("Film"), "film1");
  expect(sheet.getByLabelText("EI")).toHaveValue("400");
});

it("explains when to leave stock alone", async () => {
  const user = await show();
  await user.click(screen.getByRole("button", { name: "Load a camera" }));
  expect(
    screen.getByText("Untick this only if your stock count already leaves this roll out, such as after a recount."),
  ).toBeInTheDocument();
});

it.each([
  ["Put back in stock", "restock"],
  ["Wasted", "wasted"],
])("removing asks where the film went: %s", async (button, outcome) => {
  const { user, sheet } = await openEdit("In cameras", "Nikon FM2");
  await user.click(sheet.getByRole("button", { name: "Remove" }));
  expect(sent("DELETE")).toEqual([]);
  await user.click(sheet.getByRole("button", { name: button }));
  await waitFor(() => expect(sent("DELETE")[0]?.url).toBe(`/api/loaded-rolls/l1?outcome=${outcome}`));
});

it("removing can be called off", async () => {
  const { user, sheet } = await openEdit("In cameras", "Nikon FM2");
  await user.click(sheet.getByRole("button", { name: "Remove" }));
  await user.click(sheet.getByRole("button", { name: "Cancel" }));
  expect(sent("DELETE")).toEqual([]);
  expect(sheet.getByRole("button", { name: "Save changes" })).toBeInTheDocument();
});

it("a roll that never came from stock is only removed", async () => {
  const { user, sheet } = await openEdit("Waiting to be developed", "Nikon FM2");
  await user.click(sheet.getByRole("button", { name: "Remove" }));
  expect(sheet.queryByRole("button", { name: "Put back in stock" })).not.toBeInTheDocument();
  await user.click(sheet.getByRole("button", { name: "Remove roll" }));
  await waitFor(() => expect(sent("DELETE")[0]?.url).toBe("/api/loaded-rolls/l3?outcome=restock"));
});
