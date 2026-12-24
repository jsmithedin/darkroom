import { type FormEvent, useState } from "react";
import {
  FILM_TYPE_LABELS,
  type FilmType,
  GEAR_STATUS_LABELS,
  type GearStatus,
  isGear,
  lensSpec,
  type RefInput,
  type RefItem,
  type RefKind,
  useArchiveRef,
  useCreateRef,
  useRefItems,
  useUpdateRef,
} from "../api/reference";
import { FilmBox } from "../filmboxes/FilmBox";

function RefForm({
  kind,
  initial,
  submitLabel,
  pending,
  error,
  onSubmit,
  onCancel,
}: {
  kind: RefKind;
  initial?: RefItem;
  submitLabel: string;
  pending: boolean;
  error?: string;
  onSubmit: (values: RefInput) => void;
  onCancel?: () => void;
}) {
  const [name, setName] = useState(initial?.name ?? "");
  const [fixedLens, setFixedLens] = useState(initial?.fixed_lens ?? false);
  const [notes, setNotes] = useState(initial?.notes ?? "");
  const [type, setType] = useState<FilmType>(initial?.type ?? "bw");
  const [boxIso, setBoxIso] = useState(initial?.box_iso ? String(initial.box_iso) : "");
  const [status, setStatus] = useState<GearStatus>(initial?.status ?? "owned");
  const [mount, setMount] = useState(initial?.mount ?? "");
  const [focalMin, setFocalMin] = useState(numberText(initial?.focal_min_mm));
  const [focalMax, setFocalMax] = useState(numberText(initial?.focal_max_mm));
  const [aperture, setAperture] = useState(numberText(initial?.max_aperture));

  function submit(e: FormEvent) {
    e.preventDefault();
    const values: RefInput = { name: name.trim() };
    if (isGear(kind)) {
      values.status = status;
      values.mount = mount.trim() || null;
      values.notes = notes.trim() || null;
    }
    if (kind === "cameras") {
      values.fixed_lens = fixedLens;
    }
    if (kind === "lenses") {
      values.focal_min_mm = focalMin ? Number(focalMin) : null;
      values.focal_max_mm = focalMax ? Number(focalMax) : null;
      values.max_aperture = aperture ? Number(aperture) : null;
    }
    if (kind === "films") {
      values.type = type;
      values.box_iso = Number(boxIso);
    }
    onSubmit(values);
  }

  return (
    <form onSubmit={submit} className="stack form-grid">
      <label className="full">
        Name
        <input value={name} onChange={(e) => setName(e.target.value)} required maxLength={100} />
      </label>
      {isGear(kind) && (
        <>
          <label>
            Status
            <select value={status} onChange={(e) => setStatus(e.target.value as GearStatus)}>
              {(Object.keys(GEAR_STATUS_LABELS) as GearStatus[]).map((s) => (
                <option key={s} value={s}>
                  {GEAR_STATUS_LABELS[s]}
                </option>
              ))}
            </select>
          </label>
          {status !== "owned" && (initial?.status ?? "owned") === "owned" && (
            <p className="small">Saving archives it, so it leaves the logging lists.</p>
          )}
          <label>
            Mount
            <input
              value={mount}
              onChange={(e) => setMount(e.target.value)}
              maxLength={100}
              placeholder="e.g. Nikon F"
            />
          </label>
        </>
      )}
      {kind === "cameras" && (
        <label className="check">
          <input
            type="checkbox"
            checked={fixedLens}
            onChange={(e) => setFixedLens(e.target.checked)}
          />
          Fixed lens
        </label>
      )}
      {kind === "lenses" && (
        <>
          <div className="row">
            <label>
              Focal length (mm)
              <input
                type="number"
                inputMode="numeric"
                min={1}
                step={1}
                value={focalMin}
                onChange={(e) => setFocalMin(e.target.value)}
              />
            </label>
            <label>
              Zoom to (mm)
              <input
                type="number"
                inputMode="numeric"
                min={1}
                step={1}
                value={focalMax}
                onChange={(e) => setFocalMax(e.target.value)}
              />
            </label>
          </div>
          <label>
            Max aperture (f/)
            <input
              type="number"
              inputMode="decimal"
              min={0.1}
              step={0.1}
              value={aperture}
              onChange={(e) => setAperture(e.target.value)}
            />
          </label>
        </>
      )}
      {isGear(kind) && (
        <label>
          Notes
          <input value={notes} onChange={(e) => setNotes(e.target.value)} maxLength={2000} />
        </label>
      )}
      {kind === "films" && (
        <>
          <label>
            Type
            <select value={type} onChange={(e) => setType(e.target.value as FilmType)}>
              {(Object.keys(FILM_TYPE_LABELS) as FilmType[]).map((t) => (
                <option key={t} value={t}>
                  {FILM_TYPE_LABELS[t]}
                </option>
              ))}
            </select>
          </label>
          <label>
            Box ISO
            <input
              type="number"
              inputMode="numeric"
              min={1}
              step={1}
              value={boxIso}
              onChange={(e) => setBoxIso(e.target.value)}
              required
            />
          </label>
        </>
      )}
      <div className="row">
        <button type="submit" className="button primary" disabled={pending || !name.trim()}>
          {submitLabel}
        </button>
        {onCancel && (
          <button type="button" className="button" onClick={onCancel}>
            Cancel
          </button>
        )}
      </div>
      {error && (
        <p role="alert" className="error">
          {error}
        </p>
      )}
    </form>
  );
}

function numberText(value: number | null | undefined): string {
  return value == null ? "" : String(value);
}

export function describe(kind: RefKind, item: RefItem): string {
  if (isGear(kind)) {
    return [
      kind === "lenses" ? lensSpec(item) : "",
      item.mount ?? "",
      item.fixed_lens ? "Fixed lens" : "",
      item.notes ?? "",
    ]
      .filter(Boolean)
      .join(", ");
  }
  if (kind === "films" && item.type) {
    return `${FILM_TYPE_LABELS[item.type]}, ISO ${item.box_iso}`;
  }
  return "";
}

function Row({ kind, item }: { kind: RefKind; item: RefItem }) {
  const [editing, setEditing] = useState(false);
  const update = useUpdateRef(kind);
  const archive = useArchiveRef(kind);
  const extra = describe(kind, item);
  const gone = item.status !== undefined && item.status !== "owned";

  if (editing) {
    return (
      <li>
        <RefForm
          kind={kind}
          initial={item}
          submitLabel="Save"
          pending={update.isPending}
          error={update.error?.message}
          onCancel={() => setEditing(false)}
          onSubmit={(values) =>
            update.mutate({ id: item.id, ...values }, { onSuccess: () => setEditing(false) })
          }
        />
      </li>
    );
  }

  return (
    <li className={`${kind === "films" ? "boxed" : ""}${item.archived_at ? " muted" : ""}`}>
      {kind === "films" && <FilmBox film={item} />}
      <div className="record">
        <div className="record-head">
          <strong>{item.name}</strong>
          {gone && item.status ? (
            <span className="badge">{GEAR_STATUS_LABELS[item.status].toLowerCase()}</span>
          ) : (
            item.archived_at && <span className="badge">archived</span>
          )}
        </div>
        {extra && <p className="small">{extra}</p>}
        <div className="actions">
          <button type="button" className="button" onClick={() => setEditing(true)}>
            Edit
          </button>
          {!gone && (
            <button
              type="button"
              className="button"
              disabled={archive.isPending}
              onClick={() => archive.mutate({ id: item.id, archive: !item.archived_at })}
            >
              {item.archived_at ? "Unarchive" : "Archive"}
            </button>
          )}
        </div>
        {archive.isError && (
          <p role="alert" className="error">
            {archive.error.message}
          </p>
        )}
      </div>
    </li>
  );
}

export function RefList({ kind, singular }: { kind: RefKind; singular: string }) {
  const [showArchived, setShowArchived] = useState(false);
  const [adding, setAdding] = useState(false);
  const items = useRefItems(kind, { includeArchived: showArchived });
  const create = useCreateRef(kind);

  return (
    <section className="wide">
      <div className="row spread list-filters">
        <label className="check">
          <input
            type="checkbox"
            checked={showArchived}
            onChange={(e) => setShowArchived(e.target.checked)}
          />
          Show archived
        </label>
        {!adding && (
          <button type="button" className="button primary" onClick={() => setAdding(true)}>
            Add {singular}
          </button>
        )}
      </div>

      {adding && (
        <RefForm
          key={kind}
          kind={kind}
          submitLabel={`Add ${singular}`}
          pending={create.isPending}
          error={create.error?.message}
          onCancel={() => {
            create.reset();
            setAdding(false);
          }}
          onSubmit={(values) => create.mutate(values, { onSuccess: () => setAdding(false) })}
        />
      )}

      {items.isPending && <p>Loading…</p>}
      {items.isError && (
        <p role="alert" className="error">
          {items.error.message}
        </p>
      )}
      {items.data && items.data.length === 0 && <p>Nothing here yet.</p>}
      <ul className="cards">
        {items.data?.map((item) => <Row key={item.id} kind={kind} item={item} />)}
      </ul>
    </section>
  );
}
