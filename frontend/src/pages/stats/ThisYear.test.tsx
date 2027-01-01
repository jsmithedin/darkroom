import { fireEvent, screen, within } from "@testing-library/react";
import { useLocation } from "react-router-dom";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { renderApp } from "../../test/render";
import { installStatsApi, period } from "../../test/stats";
import { ThisYear } from "./ThisYear";

/** What the tab opens on depends on the month. */
const todayIs = (day: string) => vi.useFakeTimers({ toFake: ["Date"], now: new Date(`${day}T12:00:00`) });
beforeEach(() => void todayIs("2026-12-28"));
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

function Address() {
  const { pathname, search } = useLocation();
  return <output>{pathname + search}</output>;
}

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
  ["/api/stats/lens-idle", /Could not load the lenses/],
  ["/api/stats/stock-cover", /Could not load how long it lasts/],
])("offers a retry when %s fails", async (url, message) => {
  installStatsApi({ [url]: 500 });
  renderApp(<ThisYear />, "/dashboard");
  expect(await screen.findByText(message)).toBeInTheDocument();
  expect(await screen.findByText(/60 rolls in 2026/)).toBeInTheDocument();
});

it.each([
  ["2027-01-01", "/dashboard", "Last 12 months"],
  ["2027-03-31", "/dashboard", "Last 12 months"],
  ["2027-04-01", "/dashboard", "Calendar year"],
  ["2027-01-01", "/dashboard?period=year", "Calendar year"],
  ["2027-04-01", "/dashboard?period=last12", "Last 12 months"],
])("on %s, %s opens on %s", async (day, address, period) => {
  todayIs(day);
  installStatsApi();
  renderApp(<ThisYear />, address);
  const periods = within(screen.getByRole("group", { name: "Months counted" }));
  expect(periods.getByRole("button", { pressed: true })).toHaveTextContent(period);
  expect(await screen.findByText(period === "Calendar year" ? /^60 rolls in 2026/ : /^61 rolls in the last/)).toBeInTheDocument();
});

it("splits the months by format and by type, in an order that stays the same", async () => {
  installStatsApi();
  const { user } = renderApp(<ThisYear />, "/dashboard?period=last12");
  const chart = within(await screen.findByRole("region", { name: "Rolls per month" }));
  const key = () => chart.getAllByRole("list")[0].textContent;
  await user.click(chart.getByRole("button", { name: "Format" }));
  // The first month has only 120, and 35mm still comes first.
  expect(key()).toBe("35mm120");
  await user.click(chart.getByRole("button", { name: "Type" }));
  expect(key()).toBe("Black and whiteColour");
});

it("opens a month in History, within the period", async () => {
  installStatsApi();
  const { user } = renderApp(<><ThisYear /><Address /></>, "/dashboard?period=last12");
  const chart = await screen.findByRole("img", { name: "Rolls per month in the last 12 months" });
  // The period starts on 29 December, so the rest of that December is not in the count.
  expect(screen.getByRole("link", { name: "Dec 2025, 1 roll" })).toHaveAttribute("href", "/rolls?from=2025-12-29&to=2025-12-31");
  expect(screen.getByRole("link", { name: "Jan 2026, 60 rolls" })).toHaveAttribute("href", "/rolls?from=2026-01-01&to=2026-01-31");
  expect(screen.queryByRole("link", { name: /^Feb 2026/ })).not.toBeInTheDocument();
  const months = chart.querySelectorAll("[data-month]");
  expect(months).toHaveLength(2); // the ones without rolls lead nowhere
  await user.click(months[0]);
  expect(await screen.findByText("/rolls?from=2025-12-29&to=2025-12-31")).toBeInTheDocument();
});

it("counts lenses, and lists the ones not used lately", async () => {
  installStatsApi();
  renderApp(<ThisYear />, "/dashboard");
  const lenses = await screen.findByRole("region", { name: "Lenses" });
  expect(within(lenses).getAllByRole("listitem").map((li) => li.textContent)).toEqual(["Planar 50mm7", "Mandler 35mm5"]);
  const idle = screen.getByRole("region", { name: "Lenses not used lately" });
  expect((await within(idle).findByText("Jupiter-8")).textContent).toBe("Jupiter-8 never used");
});

it("says how often film was pushed or pulled, and which", async () => {
  installStatsApi();
  renderApp(<ThisYear />, "/dashboard");
  const pushed = await screen.findByRole("region", { name: "Pushed and pulled" });
  expect(pushed).toHaveTextContent("Box speed 47 · Pushed 12 · Pulled 1");
  expect(within(pushed).getAllByRole("listitem").map((li) => li.querySelector(".bar-label")!.textContent)).toEqual([
    "Ilford HP5 at 1600, +2", "Ilford HP5 at 800, +1", "Fomapan 400 at 200, -1",
  ]);
});

it("only counts when everything was shot at box speed", async () => {
  const s = period();
  const breakdowns = { ...s.breakdowns, exposure: [{ id: null, name: "box", count: 60 }] };
  installStatsApi({ "/api/stats/period?period=year": { ...s, breakdowns, off_box: [] } });
  renderApp(<ThisYear />, "/dashboard");
  const pushed = await screen.findByRole("region", { name: "Pushed and pulled" });
  expect(pushed).toHaveTextContent(/^Pushed and pulledBox speed 60$/);
});

it("says how long the stock lasts, where there is a pace to go by", async () => {
  const cover = [
    { type: "bw", rolls: 6, rolls_developed: 51, window_days: 365, days_of_stock: 637 },
    { type: "colour", rolls: 16, rolls_developed: 0, window_days: 365, days_of_stock: null },
  ];
  installStatsApi({ "/api/stats/stock-cover": cover });
  renderApp(<ThisYear />, "/dashboard");
  const stock = await screen.findByRole("region", { name: "In stock" });
  expect(await within(stock).findByText("about 21 months")).toBeInTheDocument();
  expect(within(stock).getByText("Colour").closest("li")).toHaveTextContent(/^Colour 16$/);
});
