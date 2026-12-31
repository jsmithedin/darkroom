import { useState } from "react";
import { Bar, BarChart, CartesianGrid, Line, LineChart, XAxis, YAxis, useChartWidth } from "recharts";
import { ChartContainer, ChartTooltip, ChartTooltipContent } from "@/components/ui/chart";
import { Choice } from "./Choice";

export const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/**
 * The newest series is white and older ones are greys, because colour is kept for the films. Lines
 * past the third are dashed too, so five years can be told apart.
 */
const STYLES: { colour: string; dash?: string }[] = [
  { colour: "var(--foreground)" },
  { colour: "var(--muted-foreground)" },
  { colour: "var(--past)" },
  { colour: "var(--muted-foreground)", dash: "6 4" },
  { colour: "var(--past)", dash: "2 4" },
];
const styleOf = (index: number) => STYLES[index % STYLES.length];

/** A phone has no room for twelve month names, so use their first letters. */
const NARROW = 480;

const TICK = { fill: "var(--muted-foreground)" };

export interface Series {
  label: string;
  counts: number[];
  cumulative: (number | null)[];
}

function Months() {
  const letters = (useChartWidth() ?? 0) < NARROW ? 1 : 3;
  return (
    <XAxis
      dataKey="month"
      scale="band"
      interval={0}
      tickFormatter={(month: string) => month.slice(0, letters)}
      tick={TICK}
      tickMargin={8}
      tickLine={false}
      axisLine={{ stroke: "var(--border)" }}
    />
  );
}

/** Which series is which. Lines are drawn as lines here too, so a dashed year can be found. */
function Key({ series, lines }: { series: Series[]; lines: boolean }) {
  return (
    <ul className="m-0 mb-3 flex list-none flex-wrap gap-x-4 gap-y-1 p-0 text-[0.8125rem]">
      {series.map((one, i) => (
        <li key={one.label} className="flex items-center gap-2">
          <svg aria-hidden="true" width={lines ? 28 : 12} height={12}>
            {lines ? (
              <line x2={28} y1={6} y2={6} stroke={styleOf(i).colour} strokeWidth={2} strokeDasharray={styleOf(i).dash} />
            ) : (
              <rect width={12} height={12} fill={styleOf(i).colour} />
            )}
          </svg>
          {one.label}
        </li>
      ))}
    </ul>
  );
}

export function MonthlyChart({
  series,
  labels,
  label,
  start = "monthly",
}: {
  /** Newest first. */
  series: Series[];
  /** One per point, starting with the month's three letters: "Dec" or "Dec 2025". */
  labels: string[];
  /** The accessible name of the monthly view. */
  label: string;
  start?: "monthly" | "total";
}) {
  const [view, setView] = useState(start);
  const total = view === "total";
  // One row per month, with each series under its place in the list.
  const data = labels.map((month, m) => ({
    month,
    ...Object.fromEntries(series.map((one, i) => [i, total ? one.cumulative[m] : one.counts[m]])),
  }));

  const chart = {
    data,
    margin: { top: 8, right: 4, bottom: 0, left: 0 },
    role: "img",
    "aria-label": total ? `Running total for ${series.map((s) => s.label).join(", ")}` : label,
    accessibilityLayer: false,
  };
  const frame = (
    <>
      <CartesianGrid vertical={false} stroke="var(--border)" />
      <Months />
      <YAxis width="auto" allowDecimals={false} niceTicks="snap125" tick={TICK} tickLine={false} axisLine={false} />
      <ChartTooltip
        cursor={false}
        content={(tip) => (
          <ChartTooltipContent
            {...tip}
            payload={[...tip.payload].sort((a, b) => Number(a.dataKey) - Number(b.dataKey))}
          />
        )}
        isAnimationActive={false}
      />
    </>
  );

  return (
    <>
      <Choice
        className="mb-4"
        label="Chart view"
        options={[
          { value: "monthly", text: "Monthly" },
          { value: "total", text: "Running total" },
        ]}
        value={view}
        onChange={setView}
      />
      <Key series={series} lines={total} />
      <ChartContainer className="h-44.5 sm:h-60.5">
        {total ? (
          <LineChart {...chart}>
            {frame}
            {/* Oldest first, so that the newest is drawn on top. */}
            {series
              .map((one, i) => (
                <Line
                  key={one.label}
                  dataKey={String(i)}
                  name={one.label}
                  type="linear"
                  stroke={styleOf(i).colour}
                  strokeWidth={2}
                  strokeDasharray={styleOf(i).dash}
                  dot={{ r: 3, fill: styleOf(i).colour, strokeWidth: 0 }}
                  activeDot={{ r: 5, strokeWidth: 0 }}
                  isAnimationActive={false}
                />
              ))
              .reverse()}
          </LineChart>
        ) : (
          <BarChart {...chart} barCategoryGap="11%" barGap={2}>
            {frame}
            {series.map((one, i) => (
              <Bar
                key={one.label}
                dataKey={String(i)}
                name={one.label}
                fill={styleOf(i).colour}
                radius={[3, 3, 0, 0]}
                maxBarSize={20}
                isAnimationActive={false}
              />
            ))}
          </BarChart>
        )}
      </ChartContainer>
    </>
  );
}
