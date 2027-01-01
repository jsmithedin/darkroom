import { fireEvent, screen, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { renderApp } from "../../test/render";
import { comparison, installStatsApi } from "../../test/stats";
import { PastYears } from "./PastYears";

afterEach(() => vi.unstubAllGlobals());

const TO_DATE = "/api/stats/compare?whole_years=false";
const show = () => renderApp(<PastYears />, "/dashboard?tab=past");
const cells = (row: HTMLElement) => within(row).getAllByRole("cell").map((c) => c.textContent);

it("puts the change after last year, then older years", async () => {
  installStatsApi();
  show();
  const films = await screen.findByRole("table", { name: "Films" });
  expect(within(films).getAllByRole("columnheader").map((c) => c.textContent)).toEqual(
    ["Films", "2026", "2025", "Change", "2024"]);
  expect(cells(within(films).getByRole("row", { name: /Ilford HP5/ }))).toEqual(["8", "1", "+7", "0"]);
  expect(cells(within(films).getByRole("row", { name: /Kentmere 400/ }))).toEqual(["2", "8", "-6", "3"]);
  expect(cells(within(films).getByRole("row", { name: /Fomapan 400/ }))).toEqual(["4", "4", "0", "1"]);
});

it("totals each year", async () => {
  installStatsApi();
  show();
  const totals = await screen.findByRole("table", { name: "Totals" });
  expect(cells(within(totals).getByRole("row", { name: /^Rolls/ }))).toEqual(["60", "59", "+1", "30"]);
  expect(cells(within(totals).getByRole("row", { name: /^Films used/ }))).toEqual(["22", "23", "-1", "9"]);
  expect(cells(within(totals).getByRole("row", { name: /^Cameras used/ }))).toEqual(["14", "17", "-3", "6"]);
});

it("compares the smaller tallies in words", async () => {
  installStatsApi();
  show();
  expect(await screen.findByRole("rowheader", { name: "Black and white" })).toBeInTheDocument();
  expect(screen.getByRole("rowheader", { name: "Loaded from bulk" })).toBeInTheDocument();
  expect(cells(screen.getByRole("row", { name: /^Pushed 12/ }))).toEqual(["12", "9", "+3", "2"]);
  expect(cells(screen.getByRole("row", { name: /^Planar/ }))).toEqual(["7", "0", "+7", "0"]);
  for (const name of ["Cameras", "Lenses", "Pushed and pulled", "Formats", "Film type", "Developers", "Source"]) {
    expect(screen.getByRole("table", { name })).toBeInTheDocument();
  }
});

it("charts running totals, one line per year", async () => {
  installStatsApi();
  show();
  const chart = await screen.findByRole("img", { name: "Running total for 2026, 2025, 2024" });
  expect(chart.querySelectorAll(".recharts-line-curve")).toHaveLength(3);
  fireEvent.mouseMove(chart, { clientX: 22, clientY: 60 });
  expect((await screen.findByText("Jan")).parentElement).toHaveTextContent(/^Jan ?2026 ?60 ?2025 ?59 ?2024 ?30$/);
});

it("shortens a long list of films", async () => {
  const film = Array.from({ length: 10 }, (_, i) => ({ id: `f${i}`, name: `Film ${i}`, counts: [1, 0, 0], change: 1 }));
  installStatsApi({ [TO_DATE]: comparison({ breakdowns: { film } }) });
  const { user } = show();
  const films = await screen.findByRole("table", { name: "Films" });
  expect(within(films).getAllByRole("rowheader")).toHaveLength(8);
  await user.click(screen.getByRole("button", { name: "Show all 10" }));
  expect(within(films).getAllByRole("rowheader")).toHaveLength(10);
});

it("counts to today by default and whole years on request", async () => {
  const api = installStatsApi();
  const { user } = show();
  expect(await screen.findByRole("button", { name: "Up to 28 December" })).toHaveAttribute("aria-pressed", "true");
  await user.click(screen.getByRole("button", { name: "Whole years" }));
  expect(await screen.findByText("2026 so far, against whole earlier years")).toBeInTheDocument();
  expect(api.calls.some((c) => c.url === "/api/stats/compare?whole_years=true")).toBe(true);
});

it("says when there is nothing to compare", async () => {
  installStatsApi({ [TO_DATE]: comparison({ years: comparison().years.slice(0, 1) }), "/api/stats/spend": [] });
  show();
  expect(
    await screen.findByText("Nothing to compare yet. Past years appear here once there are rolls in more than one."),
  ).toBeInTheDocument();
  expect(screen.queryByRole("table")).not.toBeInTheDocument();
});

it("says so instead of drawing empty tables early in January", async () => {
  const years = comparison().years.map((y) => ({ ...y, rolls: 0, films: 0, cameras: 0 }));
  const breakdowns = { film: [], camera: [], developer: [], format: [], type: [], source: [] };
  installStatsApi({ [TO_DATE]: comparison({ today: "2026-01-01", years, breakdowns }), "/api/stats/spend": [] });
  show();
  expect(
    await screen.findByText("No rolls up to 1 January in any of these years. Whole years shows their full figures."),
  ).toBeInTheDocument();
  expect(screen.queryByRole("table")).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Whole years" })).toBeInTheDocument();
});

it("shows spend when something has a price", async () => {
  installStatsApi();
  show();
  const spend = await screen.findByRole("region", { name: "Spend" });
  expect(within(spend).getByText("£26.55")).toBeInTheDocument();
  expect(within(spend).getByText("–")).toBeInTheDocument();
});

it("hides spend until something has a price", async () => {
  installStatsApi({
    "/api/stats/spend": [{ year: 2026, purchases_pence: 0, bulk_pence: 0, rolls: 60, cost_per_roll_pence: 0 }],
  });
  show();
  await screen.findByRole("table", { name: "Films" });
  await new Promise((r) => setTimeout(r, 50)); // let the spend request settle
  expect(screen.queryByRole("region", { name: "Spend" })).not.toBeInTheDocument();
});

it("keeps spend when the comparison fails, and the tables when spend fails", async () => {
  installStatsApi({ [TO_DATE]: 500 });
  const first = show();
  expect(await screen.findByText(/Could not load the comparison/)).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Whole years" })).toBeInTheDocument();
  expect(await screen.findByRole("region", { name: "Spend" })).toBeInTheDocument();
  first.unmount();

  installStatsApi({ "/api/stats/spend": 500 });
  show();
  expect(await screen.findByText(/Could not load the spend figures/)).toBeInTheDocument();
  expect(await screen.findByRole("table", { name: "Films" })).toBeInTheDocument();
});
