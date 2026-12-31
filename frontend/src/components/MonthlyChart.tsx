import {
  BarController,
  BarElement,
  CategoryScale,
  Chart,
  Legend,
  LineController,
  LineElement,
  LinearScale,
  PointElement,
  Tooltip,
} from "chart.js";
import { useEffect, useRef, useState } from "react";

// Register only what is used, so the bundle stays small.
Chart.register(
  BarController,
  BarElement,
  LineController,
  LineElement,
  PointElement,
  CategoryScale,
  LinearScale,
  Legend,
  Tooltip,
);

export const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** Canvas cannot use CSS variables, so read the theme's values from the page. */
function theme() {
  const root = getComputedStyle(document.documentElement);
  const read = (name: string) => root.getPropertyValue(name).trim();
  return { fg: read("--fg"), mute: read("--mute"), line: read("--line"), past: read("--past"), font: root.fontFamily };
}

/**
 * The newest series is white and older ones are greys, because colour is kept for the films. Lines
 * past the third are dashed too, so five years can be told apart.
 */
const STYLES: { colour: "fg" | "mute" | "past"; dash: number[] }[] = [
  { colour: "fg", dash: [] },
  { colour: "mute", dash: [] },
  { colour: "past", dash: [] },
  { colour: "mute", dash: [6, 4] },
  { colour: "past", dash: [2, 4] },
];

/** A phone has no room for twelve month names, so use their first letters. */
const NARROW = 480;

export interface Series {
  label: string;
  counts: number[];
  cumulative: (number | null)[];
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
  const canvas = useRef<HTMLCanvasElement>(null);
  const [cumulative, setCumulative] = useState(start === "total");

  useEffect(() => {
    if (!canvas.current) return;
    const colours = theme();
    const { fg, mute, line, font } = colours;
    Object.assign(Chart.defaults.font, { family: font, size: 13 });
    const chart = new Chart(canvas.current, {
      type: "bar",
      data: {
        labels,
        datasets: series.map((one, index) => {
          const { colour, dash } = STYLES[index % STYLES.length];
          return {
            type: cumulative ? "line" : "bar",
            label: one.label,
            data: cumulative ? one.cumulative : one.counts,
            backgroundColor: colours[colour],
            borderColor: colours[colour],
            borderDash: dash,
            borderWidth: cumulative ? 2 : 0,
            borderRadius: 3,
            maxBarThickness: 20,
            categoryPercentage: 0.78,
            barPercentage: 0.92,
            pointRadius: 3,
            pointHoverRadius: 5,
          };
        }),
      },
      options: {
        responsive: true,
        maintainAspectRatio: false,
        animation: false,
        interaction: { mode: "index", intersect: false },
        plugins: {
          legend: { position: "top", align: "start", labels: {
              color: fg, boxWidth: 12, boxHeight: 12, padding: 16,
              // Lines are drawn as lines in the key too, so a dashed year can be found.
              usePointStyle: cumulative, pointStyle: "line", pointStyleWidth: 28,
              generateLabels: (c) =>
                Chart.defaults.plugins.legend.labels.generateLabels(c).map((item, i) => ({
                  ...item,
                  lineDash: STYLES[i % STYLES.length].dash,
                })),
            } },
          tooltip: { backgroundColor: "#111", padding: 10, cornerRadius: 8 },
        },
        scales: {
          x: {
            border: { color: line },
            grid: { display: false },
            ticks: {
              color: mute,
              autoSkip: false,
              maxRotation: 0,
              callback(_, i) {
                return labels[i].slice(0, this.chart.width < NARROW ? 1 : 3);
              },
            },
          },
          y: { beginAtZero: true, border: { display: false }, ticks: { color: mute, precision: 0, maxTicksLimit: 6 }, grid: { color: line } },
        },
      },
    });
    // Text drawn before the font arrives stays in the fallback until something redraws it.
    let gone = false;
    void document.fonts?.ready.then(() => {
      if (!gone) chart.update();
    });
    return () => {
      gone = true;
      chart.destroy();
    };
  }, [series, labels, cumulative]);

  return (
    <>
      <div className="chart-modes" role="group" aria-label="Chart view">
        <button type="button" className="tab" aria-pressed={!cumulative} onClick={() => setCumulative(false)}>
          Monthly
        </button>
        <button type="button" className="tab" aria-pressed={cumulative} onClick={() => setCumulative(true)}>
          Running total
        </button>
      </div>
      <div className="chart">
        <canvas ref={canvas} role="img" aria-label={cumulative ? `Running total for ${series.map((s) => s.label).join(", ")}` : label} />
      </div>
    </>
  );
}
