import { useState } from "react";
import { Link } from "react-router-dom";
import {
  GEAR_STATUS_LABELS,
  type GearStatus,
  type InventoryFilter,
  type RefItem,
  lensSpec,
  useInventory,
  useUpdateRef,
} from "../api/reference";
import { ErrorNote } from "../components/ErrorNote";

const FILTERS: { value: InventoryFilter; label: string }[] = [
  ...(Object.keys(GEAR_STATUS_LABELS) as GearStatus[]).map((s) => ({
    value: s,
    label: GEAR_STATUS_LABELS[s],
  })),
  { value: "all", label: "All" },
];

function plural(n: number, one: string, many: string) {
  return `${n} ${n === 1 ? one : many}`;
}

/** Items in server order (mount, then name), split into mount groups; no mount comes last. */
function byMount(items: RefItem[]): [string, RefItem[]][] {
  const groups = new Map<string, RefItem[]>();
  for (const item of items) {
    const key = item.mount ?? "";
    groups.set(key, [...(groups.get(key) ?? []), item]);
  }
  return [...groups.entries()];
}

function GearRow({
  kind,
  item,
  showStatus,
}: {
  kind: "cameras" | "lenses";
  item: RefItem;
  showStatus: boolean;
}) {
  const update = useUpdateRef(kind);
  const status = item.status ?? "owned";
  const detail = [
    kind === "lenses" ? lensSpec(item) : "",
    item.fixed_lens ? "Fixed lens" : "",
    item.notes ?? "",
  ]
    .filter(Boolean)
    .join(", ");

  return (
    <li className={status === "owned" ? "" : "muted"}>
      <div className="record-head">
        <div>
          <strong>{item.name}</strong>{" "}
          {showStatus && status !== "owned" && (
            <span className="badge">{GEAR_STATUS_LABELS[status].toLowerCase()}</span>
          )}
          {status === "owned" && item.archived_at && <span className="badge">archived</span>}
          {detail && <p className="small">{detail}</p>}
        </div>
        <label>
          <span className="visually-hidden">Status of {item.name}</span>
          <select
            value={status}
            disabled={update.isPending}
            onChange={(e) => update.mutate({ id: item.id, status: e.target.value as GearStatus })}
          >
            {(Object.keys(GEAR_STATUS_LABELS) as GearStatus[]).map((s) => (
              <option key={s} value={s}>
                {GEAR_STATUS_LABELS[s]}
              </option>
            ))}
          </select>
        </label>
      </div>
      {update.isError && <ErrorNote error={update.error} />}
    </li>
  );
}

function GearSection({
  kind,
  title,
  items,
  showStatus,
}: {
  kind: "cameras" | "lenses";
  title: string;
  items: RefItem[];
  showStatus: boolean;
}) {
  return (
    <section aria-label={title}>
      <h2>{title}</h2>
      {items.length === 0 && <p>None.</p>}
      <div className="groups">
        {byMount(items).map(([mount, group]) => (
          <div key={mount}>
            <h3>{mount || "No mount recorded"}</h3>
            <ul className="cards">
              {group.map((item) => (
                <GearRow key={item.id} kind={kind} item={item} showStatus={showStatus} />
              ))}
            </ul>
          </div>
        ))}
      </div>
    </section>
  );
}

export function Inventory() {
  const [filter, setFilter] = useState<InventoryFilter>("owned");
  const inventory = useInventory(filter);
  const data = inventory.data;
  const heading = filter === "all" ? "in the inventory" : GEAR_STATUS_LABELS[filter].toLowerCase();

  return (
    <div className="wide">
      <header className="page-head">
        <div>
          <h1>Inventory</h1>
          {data && (
            <p className="muted">
              <span>
                {plural(data.cameras.length, "camera", "cameras")},{" "}
                {plural(data.lenses.length, "lens", "lenses")}
              </span>{" "}
              {heading}
            </p>
          )}
        </div>
        <label>
          Show
          <select value={filter} onChange={(e) => setFilter(e.target.value as InventoryFilter)}>
            {FILTERS.map((f) => (
              <option key={f.value} value={f.value}>
                {f.label}
              </option>
            ))}
          </select>
        </label>
      </header>
      <p className="small measure">
        Add cameras and lenses, or change their mount and details, under{" "}
        <Link to="/reference/cameras">Reference: cameras</Link> and{" "}
        <Link to="/reference/lenses">lenses</Link>. Marking an item sold, given away or broken
        archives it, so it leaves the logging lists; old rolls keep it.
      </p>

      {inventory.isPending && <p>Loading…</p>}
      {inventory.isError && <ErrorNote error={inventory.error} />}
      {data && (
        <>
          <GearSection
            kind="cameras"
            title="Cameras"
            items={data.cameras}
            showStatus={filter === "all"}
          />
          <GearSection
            kind="lenses"
            title="Lenses"
            items={data.lenses}
            showStatus={filter === "all"}
          />
        </>
      )}
    </div>
  );
}
