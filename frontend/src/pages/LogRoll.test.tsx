import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { todayLocal } from "../components/RollForm";
import { type MockApi, installMockApi, reply } from "../test/mockApi";
import { answer, renderApp } from "../test/render";
import { LogRoll } from "./LogRoll";

const ref = (id: string, name: string, extra: object = {}) => ({ id, name, archived_at: null, ...extra });
const year = new Date().getFullYear();
const triX = { id: "film1", name: "Tri-X", type: "bw", box_iso: 400 };
const inFm2 = {
  id: "l1", camera: { id: "cam1", name: "Nikon FM2" }, film: triX, format: { id: "f35", name: "35mm" },
  ei: 1600, loaded_on: `${year}-12-12`, finished_on: null, source: "bulk", counts_against_stock: true,
  notes: "gig", stops_vs_box: "+2",
};

let api: MockApi;
beforeEach(() => {
  localStorage.clear();
  api = installMockApi({
    refs: {
      cameras: [ref("cam1", "Nikon FM2"), ref("cam2", "Leica M3")],
      lenses: [ref("len1", "50mm f/1.8"), ref("len2", "35mm f/2")],
      films: [ref("film1", "Tri-X", { type: "bw", box_iso: 400 })],
      formats: [ref("f35", "35mm"), ref("f120", "120")],
      developers: [ref("dev1", "HC-110")],
      filters: [],
    },
    // the last roll was in another format, which must not replace the loaded roll's
    lastRolls: { cam1: { id: "old", lenses: [{ id: "len2", name: "35mm f/2" }], format: { id: "f120", name: "120" } } },
    loaded: [inFm2],
    handler: (url, method, body) => {
      if (url === "/api/rolls" && method === "POST") return reply({ id: "r1", ...body }, 201);
      return url === "/api/stock" || url.startsWith("/api/dev-times") ? reply([]) : undefined;
    },
  });
  localStorage.setItem(
    "darkroom.setup",
    JSON.stringify({ camera_id: "cam2", lens_ids: ["len1"], format_id: "f120", developer_id: "dev1" }),
  );
});
afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const posts = () => api.calls.filter((c) => c.method === "POST" && c.url === "/api/rolls");
const form = () => within(screen.getByRole("form", { name: "Log a roll" }));

async function show() {
  const app = renderApp(<LogRoll />);
  await screen.findByRole("button", { name: "Develop" });
  // the form's lists have arrived
  await form().findByRole("option", { name: "Nikon FM2" });
  await form().findByRole("option", { name: "35mm f/2" });
  return app;
}

it("Develop fills the log form", async () => {
  const { user } = await show();
  await user.click(screen.getByRole("button", { name: "Develop" }));

  await waitFor(() => expect(form().getByLabelText("Lens")).toHaveValue("len2"));
  await waitFor(() => expect(form().getByLabelText("Camera")).toHaveValue("cam1"));
  expect(form().getByLabelText("Film")).toHaveValue("film1");
  expect(form().getByLabelText("Format")).toHaveValue("f35");
  expect(form().getByLabelText("EI")).toHaveValue("1600");
  expect(form().getByText("Pushed 2 stops")).toBeInTheDocument();
  expect(form().getByLabelText("Source")).toHaveValue("bulk");
  expect(form().getByLabelText("Notes")).toHaveValue("gig");
  expect(form().getByLabelText("Developer")).toHaveValue("dev1");
  expect(form().getByLabelText("Developed on")).toHaveValue(todayLocal());
  expect(screen.getByRole("heading", { name: "Log a roll" })).toHaveFocus();
});

it("does not offer another camera's lens when the loaded one has no earlier roll", async () => {
  api.lastRolls = {};
  const { user } = await show();
  await user.click(screen.getByRole("button", { name: "Develop" }));
  await waitFor(() => expect(api.calls.some((c) => c.url === "/api/cameras/cam1/last-roll")).toBe(true));
  await act(async () => {});
  expect(form().getByLabelText("Lens")).toHaveValue("");
});

it("saving sends the loaded roll and clears the link", async () => {
  const { user } = await show();
  await user.click(screen.getByRole("button", { name: "Develop" }));
  await waitFor(() => expect(form().getByLabelText("Lens")).toHaveValue("len2"));
  api.loaded = [];
  await user.click(form().getByRole("button", { name: "Log roll" }));
  await screen.findByText("Roll logged.");
  expect(posts()[0].body).toMatchObject({
    loaded_roll_id: "l1", camera_id: "cam1", film_id: "film1", format_id: "f35", ei: 1600, lens_ids: ["len2"],
  });
  // the camera is empty again without a reload
  expect(await screen.findByText("No film loaded.")).toBeInTheDocument();

  await user.selectOptions(form().getByLabelText("Film"), "film1");
  await user.click(form().getByRole("button", { name: "Log roll" }));
  await waitFor(() => expect(posts()).toHaveLength(2));
  expect(posts()[1].body).toMatchObject({ loaded_roll_id: null });
});

it("asks before replacing a half-typed entry", async () => {
  const { user } = await show();
  await user.type(form().getByLabelText("Subject"), "harbour");
  await user.click(screen.getByRole("button", { name: "Develop" }));
  expect(screen.getByRole("alertdialog", { name: "Replace the entry you have started?" })).toBeInTheDocument();
  await answer(user, "Cancel");
  expect(form().getByLabelText("Subject")).toHaveValue("harbour");
  expect(form().getByLabelText("Film")).toHaveValue("");

  await user.click(screen.getByRole("button", { name: "Develop" }));
  await answer(user, "Replace");
  // On to the form, not back to the button that was pressed.
  await new Promise((r) => setTimeout(r, 50)); // a closing dialog gives the focus back a little later
  expect(screen.getByRole("heading", { name: "Log a roll" })).toHaveFocus();
  expect(form().getByLabelText("Subject")).toHaveValue("");
  expect(form().getByLabelText("Film")).toHaveValue("film1");
});

it("does not ask when nothing has been typed", async () => {
  const { user } = await show();
  await user.click(screen.getByRole("button", { name: "Develop" }));
  expect(form().getByLabelText("Film")).toHaveValue("film1");
  expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
});
