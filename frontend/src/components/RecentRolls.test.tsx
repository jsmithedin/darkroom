import { screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { type MockApi, installMockApi, reply } from "../test/mockApi";
import { renderApp } from "../test/render";
import { RecentRolls } from "./RecentRolls";

const roll = {
  id: "r1",
  dev_date: "2026-11-01",
  camera: { id: "cam1", name: "Nikon FM2" },
  lenses: [],
  format: { id: "f35", name: "35mm" },
  film: { id: "film1", name: "Tri-X", type: "bw", box_iso: 400 },
  ei: 800,
  developer: { id: "dev1", name: "HC-110" },
  dev_time_min: 9.5,
  filter: null,
  subject: "Harbour",
  notes: null,
  source: "factory",
  counts_against_stock: true,
  stops_vs_box: "+1",
};

let api: MockApi;
beforeEach(() => {
  api = installMockApi({ rolls: [roll] });
});
afterEach(() => vi.unstubAllGlobals());

function renderRecent() {
  return renderApp(<RecentRolls />).user;
}

it("lists recent rolls with their derived stops", async () => {
  renderRecent();
  expect(await screen.findByText("Tri-X")).toBeInTheDocument();
  expect(screen.getByText(/EI 800 \(\+1 stops\)/)).toBeInTheDocument();
  expect(screen.getByText("Harbour").tagName).toBe("STRONG");
});

it("headlines a roll with no subject by its film, once", async () => {
  api = installMockApi({ rolls: [{ ...roll, subject: null, stops_vs_box: "0" }] });
  renderRecent();
  expect((await screen.findByText("Tri-X")).tagName).toBe("STRONG");
  expect(screen.queryByText(/stops/)).not.toBeInTheDocument();
});

it("deleting asks for confirmation first", async () => {
  const user = renderRecent();
  await screen.findByText("Tri-X");
  await user.click(screen.getByRole("button", { name: "Edit" }));

  const confirm = vi.spyOn(window, "confirm").mockReturnValue(false);
  await user.click(screen.getByRole("button", { name: "Delete" }));
  expect(confirm).toHaveBeenCalledOnce();
  expect(api.calls.some((c) => c.method === "DELETE")).toBe(false);

  confirm.mockReturnValue(true);
  await user.click(screen.getByRole("button", { name: "Delete" }));
  await waitFor(() => expect(api.calls.some((c) => c.method === "DELETE")).toBe(true));
  await waitFor(() => expect(screen.queryByText("Tri-X")).not.toBeInTheDocument());
  confirm.mockRestore();
});

it("pages past 200 rolls with offset, keeping the earlier cards", async () => {
  const many = Array.from({ length: 230 }, (_, i) => ({ ...roll, id: `r${i}`, subject: `roll ${i}` }));
  api.handler = (url, method) => {
    if (method !== "GET" || !url.startsWith("/api/rolls?")) return undefined;
    const query = new URLSearchParams(url.split("?")[1]);
    const limit = Number(query.get("limit"));
    const offset = Number(query.get("offset") ?? 0);
    if (limit > 200) return reply({ detail: "Input should be less than or equal to 200" }, 422);
    return reply({ items: many.slice(offset, offset + limit), total: many.length, limit, offset });
  };
  const user = renderRecent();
  await screen.findByText("roll 0");
  for (let shown = 20; shown < 230; shown += 20) {
    await user.click(screen.getByRole("button", { name: `Show more (${230 - shown} older)` }));
    expect(screen.getByText("roll 0")).toBeInTheDocument();
    await screen.findByText(`roll ${shown}`);
  }
  expect(screen.getByText("roll 229")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /show more/i })).not.toBeInTheDocument();
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
}, 30000);
