import { useState } from "react";
import { Bar, BarChart, BarStack, CartesianGrid, Line, LineChart, XAxis, YAxis, useChartWidth, usePlotArea } from "recharts";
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

/** One way of dividing the bars, such as by format. */
export interface Split {
  /** What the button says: "Format". */
  text: string;
  /** From the bottom of the bar up. Keep an order that does not depend on the counts, so that a part keeps its shade. */
  parts: { label: string; counts: number[] }[];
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

/**
 * The whole height of each month, to click or tap. The chart's own onClick reports the month under
 * the pointer, which on a phone's first tap it does not know yet.
 */
function MonthTargets({ months, onMonth }: { months: number[]; onMonth: (month: number) => void }) {
  const plot = usePlotArea();
  if (!plot) return null;
  const width = plot.width / months.length;
  return months.map(
    (count, m) =>
      count > 0 && (
        <rect
          key={m}
          data-month={m}
          className="cursor-pointer"
          x={plot.x + m * width}
          y={plot.y}
          width={width}
          height={plot.height}
          fill="transparent"
          onClick={() => onMonth(m)}
        />
      ),
  );
}

/** Which series is which. Lines are drawn as lines here too, so a dashed year can be found. */
function Key({ series, lines }: { series: { label: string }[]; lines: boolean }) {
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
  splits = [],
  onMonth,
}: {
  /** Newest first. */
  series: Series[];
  /** One per point, starting with the month's three letters: "Dec" or "Dec 2025". */
  labels: string[];
  /** The accessible name of the monthly view. */
  label: string;
  start?: "monthly" | "total";
  /** Offered with the monthly view of a single series. */
  splits?: Split[];
  /** Called with the place in `labels` of a month of the first series that is clicked, if it has any rolls. */
  onMonth?: (month: number) => void;
}) {
  const [view, setView] = useState(start);
  const [splitBy, setSplitBy] = useState("");
  const total = view === "total";
  const split = total ? undefined : splits.find((s) => s.text === splitBy);
  const shown = split?.parts ?? series;
  // One row per month, with each series under its place in the list.
  const data = labels.map((month, m) => ({
    month,
    ...Object.fromEntries(
      split
        ? split.parts.map((part, i) => [i, part.counts[m]])
        : series.map((one, i) => [i, total ? one.cumulative[m] : one.counts[m]]),
    ),
  }));

  const chart = {
    data,
    margin: { top: 8, right: 4, bottom: 0, left: 0 },
    role: "img",
    "aria-label": total
      ? `Running total for ${series.map((s) => s.label).join(", ")}`
      : split
        ? `${label}, by ${split.text.toLowerCase()}`
        : label,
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
            label={split ? `${tip.label}: ${tip.payload.reduce((sum, part) => sum + Number(part.value), 0)}` : tip.label}
            payload={tip.payload
              .filter((part) => !split || Number(part.value) > 0)
              .sort((a, b) => Number(a.dataKey) - Number(b.dataKey))}
          />
        )}
        isAnimationActive={false}
      />
    </>
  );

  return (
    <>
      <div className="mb-4 flex flex-wrap items-center gap-x-6 gap-y-2">
        <Choice
          label="Chart view"
          options={[
            { value: "monthly", text: "Monthly" },
            { value: "total", text: "Running total" },
          ]}
          value={view}
          onChange={setView}
        />
        {!total && splits.length > 0 && (
          <div className="flex flex-wrap items-center gap-2">
            <span className="small" aria-hidden="true">Split by</span>
            <Choice
              label="Split by"
              options={[{ value: "", text: "Nothing" }, ...splits.map(({ text }) => ({ value: text, text }))]}
              value={splitBy}
              onChange={setSplitBy}
            />
          </div>
        )}
      </div>
      <Key series={shown} lines={total} />
      {/* Recharts draws the bars above the months' targets, so a tap has to go through them. */}
      <ChartContainer className="h-44.5 sm:h-60.5 [&_.recharts-bar]:pointer-events-none">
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
          <BarChart
            {...chart}
            barCategoryGap="11%"
            barGap={2}
          >
            {frame}
            {split ? (
              <BarStack radius={[3, 3, 0, 0]}>
                {split.parts.map((part, i) => (
                  <Bar
                    key={part.label}
                    dataKey={String(i)}
                    name={part.label}
                    fill={styleOf(i).colour}
                    stroke="var(--background)"
                    strokeWidth={1.5}
                    maxBarSize={20}
                    isAnimationActive={false}
                  />
                ))}
              </BarStack>
            ) : (
              series.map((one, i) => (
                <Bar
                  key={one.label}
                  dataKey={String(i)}
                  name={one.label}
                  fill={styleOf(i).colour}
                  radius={[3, 3, 0, 0]}
                  maxBarSize={20}
                  isAnimationActive={false}
                />
              ))
            )}
            {onMonth && <MonthTargets months={series[0].counts} onMonth={onMonth} />}
          </BarChart>
        )}
      </ChartContainer>
    </>
  );
}
