import { screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { type MockApi, installMockApi, reply } from "../test/mockApi";
import { renderApp } from "../test/render";
import { Rolls } from "./Rolls";

const roll = (i: number) => ({
  id: `r${i}`,
  dev_date: i < 3 ? "2026-02-14" : "2026-01-01",
  camera: { id: "cam1", name: "Nikon FM2" },
  lenses: [],
  format: { id: "f35", name: "35mm" },
  film: { id: "film1", name: "Tri-X", type: "bw", box_iso: 400 },
  ei: 400,
  developer: { id: "dev1", name: "HC-110" },
  dev_time_min: null,
  filter: null,
  subject: `roll ${i}`,
  notes: null,
  source: "factory",
  counts_against_stock: true,
  stops_vs_box: "0",
});

let api: MockApi;

beforeEach(() => {
  api = installMockApi({
    refs: {
      cameras: [{ id: "cam1", name: "Nikon FM2", archived_at: "2026-01-01T00:00:00Z" }],
      films: [{ id: "film1", name: "Tri-X", archived_at: null }],
      developers: [{ id: "dev1", name: "HC-110", archived_at: null }],
    },
    handler: (url, method) => {
      if (method !== "GET" || !url.startsWith("/api/rolls?")) return undefined;
      const q = new URLSearchParams(url.split("?")[1]);
      const offset = Number(q.get("offset"));
      const total = q.get("q") === "nothing" ? 0 : 30;
      const items = Array.from({ length: total }, (_, i) => roll(i)).slice(offset, offset + 20);
      return reply({ items, total, limit: 20, offset });
    },
  });
});
afterEach(() => vi.unstubAllGlobals());

const lastQuery = () =>
  new URLSearchParams(api.calls.filter((c) => c.url.startsWith("/api/rolls?")).at(-1)!.url.split("?")[1]);

it("sends the filters from the address to the API", async () => {
  renderApp(<Rolls />, "/rolls?film=film1&source=bulk&from=2026-01-01&q=sea");
  await screen.findByText("roll 0");
  expect(Object.fromEntries(lastQuery())).toEqual({
    film: "film1",
    source: "bulk",
    from: "2026-01-01",
    q: "sea",
    limit: "20",
    offset: "0",
  });
  expect(screen.getByText("30 rolls")).toBeInTheDocument();
  expect(screen.getByLabelText("Search subject and notes")).toHaveValue("sea");
});

it("filters as you choose, pages back, and can offer archived gear", async () => {
  const { user } = renderApp(<Rolls />, "/rolls");
  await screen.findByText("roll 0");
  await user.click(screen.getByRole("button", { name: "Show more (10 older)" }));
  expect(await screen.findByText("roll 29")).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Filter" }));
  await screen.findByRole("option", { name: "Nikon FM2 (archived)" });
  await user.selectOptions(screen.getByLabelText("Camera"), "cam1");
  await waitFor(() => expect(lastQuery().get("camera")).toBe("cam1"));
});

it("says when nothing matches and clears the filters", async () => {
  const { user } = renderApp(<Rolls />, "/rolls?q=nothing");
  expect(await screen.findByText("No rolls match.")).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Clear filters" }));
  expect(await screen.findByText("roll 0")).toBeInTheDocument();
});

it("keeps the filters closed until asked for, but open when the address has some", async () => {
  const plain = renderApp(<Rolls />, "/rolls");
  await screen.findByText("roll 0");
  expect(screen.getByLabelText("Search subject and notes")).not.toBeVisible();
  plain.unmount();

  renderApp(<Rolls />, "/rolls?film=film1&q=sea");
  await screen.findByText("roll 0");
  expect(screen.getByLabelText("Search subject and notes")).toBeVisible();
  expect(screen.getByRole("button", { name: /Filter/, expanded: true })).toHaveTextContent("Filter2");
});

it("groups the rolls by the month they were developed", async () => {
  renderApp(<Rolls />, "/rolls");
  const february = await screen.findByRole("region", { name: "February 2026" });
  expect(within(february).getAllByRole("listitem")).toHaveLength(3);
  expect(within(screen.getByRole("region", { name: "January 2026" })).getAllByRole("listitem")).toHaveLength(17);
});
