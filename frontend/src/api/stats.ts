import { useQuery } from "@tanstack/react-query";
import { apiFetch } from "./client";
import type { FilmType } from "./reference";

export interface MonthPoint {
  month: number;
  count: number;
  cumulative: number | null;
}

export interface BreakdownRow {
  id: string | null;
  name: string;
  count: number;
}

export type Period = "year" | "last12";

export interface PeriodStats {
  period: Period;
  /** The days counted; `end` is today as the server sees it. */
  start: string;
  end: string;
  total: number;
  previous_total: number;
  points: (MonthPoint & { year: number; formats: BreakdownRow[]; types: BreakdownRow[] })[];
  breakdowns: Record<string, BreakdownRow[]>;
  /** Films shot at another speed than their box says, the most rolls first. */
  off_box: OffBox[];
}

export interface OffBox {
  film_id: string;
  name: string;
  ei: number;
  /** "+2" is pushed two stops, "-1" pulled one. */
  stops: string;
  count: number;
}

export interface CameraIdle {
  camera_id: string;
  name: string;
  last_used: string | null;
}

export interface LensIdle {
  lens_id: string;
  name: string;
  last_used: string | null;
}

export interface StockCover {
  type: FilmType;
  rolls: number;
  rolls_developed: number;
  window_days: number;
  /** Null when none was developed in that time. */
  days_of_stock: number | null;
}

export interface SpendYear {
  year: number;
  purchases_pence: number;
  bulk_pence: number;
  rolls: number;
  cost_per_roll_pence: number | null;
}

export function usePeriodStats(period: Period) {
  return useQuery({
    queryKey: ["stats", "period", period],
    queryFn: () => apiFetch<PeriodStats>(`/api/stats/period?period=${period}`),
  });
}

export interface YearSummary {
  year: number;
  end: string;
  rolls: number;
  films: number;
  cameras: number;
  monthly: MonthPoint[];
}

export interface CompareRow {
  id: string | null;
  name: string;
  /** One per year, in the order of `years`. */
  counts: number[];
  /** This year less last year; null with one year. */
  change: number | null;
}

export interface YearComparison {
  whole_years: boolean;
  today: string;
  /** Newest first. */
  years: YearSummary[];
  breakdowns: Record<string, CompareRow[]>;
}

export function useYearComparison(wholeYears: boolean) {
  return useQuery({
    queryKey: ["stats", "compare", wholeYears],
    queryFn: () => apiFetch<YearComparison>(`/api/stats/compare?whole_years=${wholeYears}`),
  });
}

export function useCameraIdle() {
  return useQuery({
    queryKey: ["stats", "camera-idle"],
    queryFn: () => apiFetch<CameraIdle[]>("/api/stats/camera-idle"),
  });
}

export function useLensIdle() {
  return useQuery({
    queryKey: ["stats", "lens-idle"],
    queryFn: () => apiFetch<LensIdle[]>("/api/stats/lens-idle"),
  });
}

/** Kept with the stock, so that a stock or roll write refreshes it. */
export function useStockCover() {
  return useQuery({
    queryKey: ["stock", "cover"],
    queryFn: () => apiFetch<StockCover[]>("/api/stats/stock-cover"),
  });
}

export function useSpend() {
  return useQuery({
    queryKey: ["stats", "spend"],
    queryFn: () => apiFetch<SpendYear[]>("/api/stats/spend"),
  });
}
