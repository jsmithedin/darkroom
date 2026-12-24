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
import type { MonthPoint } from "../api/stats";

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

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** Canvas cannot use CSS variables, so read the theme's values from the page. */
function theme() {
  const root = getComputedStyle(document.documentElement);
  const read = (name: string) => root.getPropertyValue(name).trim();
  return { fg: read("--fg"), mute: read("--mute"), line: read("--line"), past: read("--past"), font: root.fontFamily };
}

/** A phone has no room for twelve month names, so use their first letters. */
const NARROW = 480;

export interface Series {
  label: string;
  points: MonthPoint[];
}

export function MonthlyChart({
  current,
  previous,
  label,
}: {
  current: Series;
  previous: Series;
  label: string;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [cumulative, setCumulative] = useState(false);

  useEffect(() => {
    if (!canvas.current) return;
    const { fg, mute, line, past, font } = theme();
    Object.assign(Chart.defaults.font, { family: font, size: 13 });
    const chart = new Chart(canvas.current, {
      type: "bar",
      data: {
        labels: MONTHS,
        // This year in white, last year behind it in grey: colour is kept for the films.
        datasets: [current, previous].map((series, index) => ({
          type: cumulative ? "line" : "bar",
          label: series.label,
          data: series.points.map((point) => cumulative ? point.cumulative : point.count),
          backgroundColor: index === 0 ? fg : past,
          borderColor: index === 0 ? fg : past,
          borderWidth: cumulative ? 2 : 0,
          borderRadius: 3,
          maxBarThickness: 20,
          categoryPercentage: 0.78,
          barPercentage: 0.92,
          pointRadius: 3,
          pointHoverRadius: 5,
        })),
      },
      options: {
        responsive: true,
        maintainAspectRatio: false,
        animation: false,
        interaction: { mode: "index", intersect: false },
        plugins: {
          legend: { position: "top", align: "start", labels: { color: fg, boxWidth: 12, boxHeight: 12, padding: 16 } },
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
                return this.chart.width < NARROW ? MONTHS[i][0] : MONTHS[i];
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
  }, [current, previous, cumulative]);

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
        <canvas ref={canvas} role="img" aria-label={cumulative ? `Running totals for ${current.label} and ${previous.label}` : label} />
      </div>
    </>
  );
}
