import { fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { MONTHS, MonthlyChart, type Series } from "./MonthlyChart";

const year = (label: string, counts: number[], months = 12): Series => ({
  label,
  counts,
  cumulative: counts.map((_, i) => (i < months ? counts.slice(0, i + 1).reduce((a, b) => a + b, 0) : null)),
});
const now = year("2026", [2, 0, 4, 1, 1, 1, 0, 0, 0, 0, 0, 0], 6);
const before = year("2025", [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1]);

const all = (selector: string) => [...screen.getByRole("img").querySelectorAll<SVGElement>(selector)];
const ticks = () => all(".recharts-cartesian-axis-tick-value").map((t) => t.textContent).join("");
const height = (bar: Element) => Number(bar.getAttribute("height"));

it("draws a bar per month, as tall as its count", () => {
  render(<MonthlyChart series={[now]} labels={MONTHS} label="Rolls per month in 2026" />);
  expect(screen.getByRole("img", { name: "Rolls per month in 2026" })).toBeInTheDocument();
  const bars = all(".recharts-bar-rectangle path");
  expect(bars).toHaveLength(5); // nothing is drawn for a month with none
  expect(height(bars[1])).toBeCloseTo(2 * height(bars[0]));
});

it("uses single letters for the months where there is little room", () => {
  render(<MonthlyChart series={[now]} labels={MONTHS} label="Rolls" />);
  expect(ticks()).toMatch(/^JFMAMJJASOND0/);
});

it("switches to a line per year, with the newest white and on top", async () => {
  render(<MonthlyChart series={[now, before]} labels={MONTHS} label="Rolls" />);
  await userEvent.click(screen.getByRole("button", { name: "Running total" }));
  expect(screen.getByRole("img", { name: "Running total for 2026, 2025" })).toBeInTheDocument();
  expect(all(".recharts-line-curve").map((l) => l.getAttribute("stroke"))).toEqual(["var(--muted-foreground)", "var(--foreground)"]);
  // The year so far stops at the last month there is a total for.
  expect(all(".recharts-line-dot")).toHaveLength(12 + 6);
});

it("names every year in the key, and dashes the fourth and fifth", () => {
  const years = [2026, 2025, 2024, 2023, 2022].map((y) => year(String(y), before.counts));
  render(<MonthlyChart start="total" series={years} labels={MONTHS} label="Rolls" />);
  const key = within(screen.getByRole("list")).getAllByRole("listitem");
  expect(key.map((k) => k.textContent)).toEqual(["2026", "2025", "2024", "2023", "2022"]);
  expect(key.map((k) => k.querySelector("line")!.getAttribute("stroke-dasharray"))).toEqual([null, null, null, "6 4", "2 4"]);
});

it("keeps the axis text light, and counts up in round steps", () => {
  render(<MonthlyChart start="total" series={[year("2026", Array(12).fill(3))]} labels={MONTHS} label="Rolls" />);
  expect(ticks()).toBe("JFMAMJJASOND" + "010203040");
  for (const tick of all(".recharts-cartesian-axis-tick-value")) expect(tick).toHaveAttribute("fill", "var(--muted-foreground)");
});

it("shows a month's figures under the pointer, newest first", async () => {
  render(<MonthlyChart series={[now, before]} labels={MONTHS.map((m) => `${m} 2026`)} label="Rolls" />);
  fireEvent.mouseMove(screen.getByRole("img").parentElement!, { clientX: 22, clientY: 60 });
  const tip = (await screen.findByText("Jan 2026")).parentElement!;
  expect(tip).toHaveTextContent(/^Jan 2026 ?2026 ?2 ?2025 ?1$/);
});

it("draws an empty year without failing", () => {
  render(<MonthlyChart series={[year("2026", Array(12).fill(0))]} labels={MONTHS} label="Rolls" />);
  expect(ticks()).toMatch(/^JFMAMJJASOND01/);
  expect(all(".recharts-bar-rectangle path")).toHaveLength(0);
});

const byFormat = {
  text: "Format",
  parts: [
    { label: "35mm", counts: [2, 0, 1, 1, 0, 1, 0, 0, 0, 0, 0, 0] },
    { label: "120", counts: [0, 0, 3, 0, 1, 0, 0, 0, 0, 0, 0, 0] },
  ],
};

it("splits each month into parts that add up to it", async () => {
  render(<MonthlyChart series={[now]} splits={[byFormat]} labels={MONTHS} label="Rolls per month" />);
  const whole = all(".recharts-bar-rectangle path").map(height);
  await userEvent.click(screen.getByRole("button", { name: "Format" }));
  const chart = screen.getByRole("img", { name: "Rolls per month, by format" });
  const [first, second] = [...chart.querySelectorAll(".recharts-bar")].map((bar) =>
    [...bar.querySelectorAll(".recharts-bar-rectangle path")].map(height));
  expect(first).toHaveLength(4);
  expect(second).toHaveLength(2);
  expect(first[1] + second[0]).toBeCloseTo(whole[1]); // March: 1 and 3 make 4
  expect(within(screen.getByRole("list")).getAllByRole("listitem").map((k) => k.textContent)).toEqual(["35mm", "120"]);
  fireEvent.mouseMove(chart, { clientX: 78, clientY: 60 });
  expect((await screen.findByText("Mar: 4")).parentElement).toHaveTextContent(/^Mar: 4 ?35mm ?1 ?120 ?3$/);
});

it("does not split the running total, and remembers the split", async () => {
  render(<MonthlyChart series={[now]} splits={[byFormat]} labels={MONTHS} label="Rolls" />);
  await userEvent.click(screen.getByRole("button", { name: "Format" }));
  await userEvent.click(screen.getByRole("button", { name: "Running total" }));
  expect(screen.queryByRole("group", { name: "Split by" })).not.toBeInTheDocument();
  expect(all(".recharts-line-curve")).toHaveLength(1);
  await userEvent.click(screen.getByRole("button", { name: "Monthly" }));
  expect(screen.getByRole("button", { name: "Format" })).toHaveAttribute("aria-pressed", "true");
  await userEvent.click(screen.getByRole("button", { name: "Nothing" }));
  expect(screen.getByRole("img", { name: "Rolls" })).toBeInTheDocument();
});
