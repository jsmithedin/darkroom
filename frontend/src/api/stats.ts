import { useQuery } from "@tanstack/react-query";
import { apiFetch } from "./client";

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
  points: (MonthPoint & { year: number })[];
  breakdowns: Record<string, BreakdownRow[]>;
}

export interface CameraIdle {
  camera_id: string;
  name: string;
  last_used: string | null;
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

export function useCameraIdle() {
  return useQuery({
    queryKey: ["stats", "camera-idle"],
    queryFn: () => apiFetch<CameraIdle[]>("/api/stats/camera-idle"),
  });
}

export function useSpend() {
  return useQuery({
    queryKey: ["stats", "spend"],
    queryFn: () => apiFetch<SpendYear[]>("/api/stats/spend"),
  });
}
