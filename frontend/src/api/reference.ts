import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { apiFetch } from "./client";

export type RefKind = "cameras" | "lenses" | "developers" | "filters" | "films" | "formats";
export type FilmType = "bw" | "colour" | "slide";

export const REF_KINDS: { kind: RefKind; label: string; singular: string }[] = [
  { kind: "cameras", label: "Cameras", singular: "camera" },
  { kind: "lenses", label: "Lenses", singular: "lens" },
  { kind: "films", label: "Films", singular: "film" },
  { kind: "developers", label: "Developers", singular: "developer" },
  { kind: "filters", label: "Filters", singular: "filter" },
  { kind: "formats", label: "Formats", singular: "format" },
];

export const FILM_TYPE_LABELS: Record<FilmType, string> = {
  bw: "Black and white",
  colour: "Colour",
  slide: "Slide",
};

export type GearStatus = "owned" | "sold" | "given_away" | "broken";

export const GEAR_STATUS_LABELS: Record<GearStatus, string> = {
  owned: "Owned",
  sold: "Sold",
  given_away: "Given away",
  broken: "Broken",
};

/** Cameras and lenses are the inventory: they have an ownership status and a mount. */
export function isGear(kind: RefKind): kind is "cameras" | "lenses" {
  return kind === "cameras" || kind === "lenses";
}

export interface RefItem {
  id: string;
  name: string;
  archived_at: string | null;
  // cameras and lenses
  status?: GearStatus;
  mount?: string | null;
  notes?: string | null;
  // cameras
  fixed_lens?: boolean;
  // lenses
  focal_min_mm?: number | null;
  focal_max_mm?: number | null;
  max_aperture?: number | null;
  // films
  type?: FilmType;
  box_iso?: number;
}

/** Fields accepted when creating or editing an item (extras apply to cameras, lenses, films). */
export interface RefInput {
  name?: string;
  status?: GearStatus;
  mount?: string | null;
  notes?: string | null;
  fixed_lens?: boolean;
  focal_min_mm?: number | null;
  focal_max_mm?: number | null;
  max_aperture?: number | null;
  type?: FilmType;
  box_iso?: number;
}

/** "28-85mm f/3.5", "50mm f/1.4", "f/2.8" or "" from a lens's details. */
export function lensSpec(item: RefItem): string {
  const focal = item.focal_min_mm
    ? item.focal_max_mm && item.focal_max_mm !== item.focal_min_mm
      ? `${item.focal_min_mm}-${item.focal_max_mm}mm`
      : `${item.focal_min_mm}mm`
    : "";
  const aperture = item.max_aperture ? `f/${item.max_aperture}` : "";
  return [focal, aperture].filter(Boolean).join(" ");
}

export function useRefItems(kind: RefKind, opts: { includeArchived?: boolean } = {}) {
  const includeArchived = opts.includeArchived ?? false;
  return useQuery({
    queryKey: ["ref", kind, includeArchived],
    queryFn: () =>
      apiFetch<RefItem[]>(`/api/${kind}${includeArchived ? "?include_archived=true" : ""}`),
  });
}

function useInvalidate(kind: RefKind) {
  const qc = useQueryClient();
  return async () => {
    await qc.invalidateQueries({ queryKey: ["ref", kind] });
    if (isGear(kind)) await qc.invalidateQueries({ queryKey: ["inventory"] });
  };
}

export type InventoryFilter = GearStatus | "all";

export interface Inventory {
  cameras: RefItem[];
  lenses: RefItem[];
}

export function useInventory(status: InventoryFilter) {
  return useQuery({
    queryKey: ["inventory", status],
    queryFn: () => apiFetch<Inventory>(`/api/inventory?status=${status}`),
  });
}

export function useCreateRef(kind: RefKind) {
  const invalidate = useInvalidate(kind);
  return useMutation({
    mutationFn: (body: RefInput) =>
      apiFetch<RefItem>(`/api/${kind}`, { method: "POST", body: JSON.stringify(body) }),
    onSuccess: invalidate,
  });
}

export function useUpdateRef(kind: RefKind) {
  const invalidate = useInvalidate(kind);
  return useMutation({
    mutationFn: ({ id, ...body }: RefInput & { id: string }) =>
      apiFetch<RefItem>(`/api/${kind}/${id}`, { method: "PATCH", body: JSON.stringify(body) }),
    onSuccess: invalidate,
  });
}

export function useArchiveRef(kind: RefKind) {
  const invalidate = useInvalidate(kind);
  return useMutation({
    mutationFn: ({ id, archive }: { id: string; archive: boolean }) =>
      apiFetch<RefItem>(`/api/${kind}/${id}/${archive ? "archive" : "unarchive"}`, {
        method: "POST",
      }),
    onSuccess: invalidate,
  });
}
