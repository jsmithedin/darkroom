import { fireEvent, screen, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { renderApp } from "../../test/render";
import { installStatsApi, period } from "../../test/stats";
import { ThisYear } from "./ThisYear";

afterEach(() => vi.unstubAllGlobals());

it("charts the year alone", async () => {
  installStatsApi();
  renderApp(<ThisYear />, "/dashboard");
  expect(await screen.findByRole("img", { name: "Rolls per month in 2026" })).toBeInTheDocument();
  const key = within(screen.getByRole("region", { name: "Rolls per month" })).getAllByRole("listitem");
  expect(key.map((k) => k.textContent)).toEqual(["2026"]);
});

it("switches to the last 12 months", async () => {
  installStatsApi();
  const { user } = renderApp(<ThisYear />, "/dashboard");
  await user.click(await screen.findByRole("button", { name: "Last 12 months" }));
  expect(
    await screen.findByText("61 rolls in the last 12 months, 3 more than in the 12 before"),
  ).toBeInTheDocument();
  const chart = screen.getByRole("img", { name: "Rolls per month in the last 12 months" });
  fireEvent.mouseMove(chart, { clientX: 22, clientY: 60 });
  expect(await screen.findByText("Dec 2025")).toBeInTheDocument();
});

it.each([
  [59, "59 rolls in 2026, the same as at this point in 2025"],
  [1, "1 roll in 2026, 58 fewer than at this point in 2025"],
  [0, "0 rolls in 2026, 59 fewer than at this point in 2025"],
])("words a level or slower year (%i)", async (total, headline) => {
  installStatsApi({ "/api/stats/period?period=year": period({ total }) });
  renderApp(<ThisYear />, "/dashboard");
  expect(await screen.findByText(headline)).toBeInTheDocument();
});

it("links a film and a camera to their rolls in the period", async () => {
  installStatsApi();
  renderApp(<ThisYear />, "/dashboard");
  expect(await screen.findByRole("link", { name: "Ilford HP5" })).toHaveAttribute(
    "href", "/rolls?film=f1&from=2026-01-01&to=2026-12-28");
  expect(screen.getByRole("link", { name: "Contax RX" })).toHaveAttribute(
    "href", "/rolls?camera=c1&from=2026-01-01&to=2026-12-28");
});

it("scales the bars to the most used", async () => {
  installStatsApi();
  renderApp(<ThisYear />, "/dashboard");
  const cameras = await screen.findByRole("region", { name: "Cameras" });
  const bars = within(cameras).getAllByTestId("bar");
  expect(bars[0]).toHaveStyle({ width: "100%" });
  expect(bars[1]).toHaveStyle({ width: "25%" });
});

it("says how long low film will last", async () => {
  installStatsApi();
  renderApp(<ThisYear />, "/dashboard");
  const low = await screen.findByRole("region", { name: "Running low" });
  expect(await within(low).findByText("1 left, about 6 weeks")).toBeInTheDocument();
  expect(within(low).getByText("None left, film on a bulk spool")).toBeInTheDocument();
  expect(within(low).getByText("1 left, about 9 days")).toBeInTheDocument();
  expect(within(low).getByRole("link", { name: "See stock" })).toHaveAttribute("href", "/stock");
});

it("says when nothing is running low", async () => {
  installStatsApi({ "/api/stats/low-stock": [] });
  renderApp(<ThisYear />, "/dashboard");
  expect(await screen.findByText("Nothing running low.")).toBeInTheDocument();
});

it("totals the stock by format and type", async () => {
  installStatsApi();
  renderApp(<ThisYear />, "/dashboard");
  const stock = await screen.findByRole("region", { name: "In stock" });
  expect(await within(stock).findByText("22 rolls")).toBeInTheDocument();
  expect(stock).toHaveTextContent("120 21");
  expect(stock).toHaveTextContent("35mm 1");
  expect(stock).toHaveTextContent("Black and white 6");
  expect(stock).toHaveTextContent("Colour 16");
});

it("lists the smaller tallies in words", async () => {
  installStatsApi();
  renderApp(<ThisYear />, "/dashboard");
  const rest = await screen.findByRole("region", { name: "Also" });
  expect(rest).toHaveTextContent("35mm 37 · 120 23");
  expect(rest).toHaveTextContent("Black and white 51");
  expect(rest).toHaveTextContent("Rodinal 1+50 25");
  expect(rest).toHaveTextContent("Factory roll 54 · Loaded from bulk 6");
  // "120 23" is two numbers in a row, so the count stands out from the name.
  expect(within(rest).getByText("23").tagName).toBe("STRONG");
});

it("lists cameras not used lately", async () => {
  installStatsApi();
  renderApp(<ThisYear />, "/dashboard");
  const idle = await screen.findByRole("region", { name: "Cameras not used lately" });
  expect(await within(idle).findByText("Holga")).toBeInTheDocument();
  expect(within(idle).getByText("never used")).toBeInTheDocument();
});

it("keeps the other panels when the tallies fail", async () => {
  installStatsApi({ "/api/stats/period?period=year": 500 });
  renderApp(<ThisYear />, "/dashboard");
  expect(await screen.findByText(/Could not load the tallies/)).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Try again" })).toBeInTheDocument();
  expect(await screen.findByText("22 rolls")).toBeInTheDocument();
});

it.each([
  ["/api/stats/low-stock", /Could not load what is running low/],
  ["/api/stock", /Could not load the stock/],
  ["/api/stats/camera-idle", /Could not load the cameras/],
])("offers a retry when %s fails", async (url, message) => {
  installStatsApi({ [url]: 500 });
  renderApp(<ThisYear />, "/dashboard");
  expect(await screen.findByText(message)).toBeInTheDocument();
  expect(await screen.findByText(/60 rolls in 2026/)).toBeInTheDocument();
});
