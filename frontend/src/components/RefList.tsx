import { type FormEvent, useState } from "react";
import { Alert } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { CheckField } from "./CheckField";
import { Loading } from "./Loading";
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
      <Label className="full">
        Name
        <Input value={name} onChange={(e) => setName(e.target.value)} required maxLength={100} />
      </Label>
      {isGear(kind) && (
        <>
          <Label>
            Status
            <NativeSelect value={status} onChange={(e) => setStatus(e.target.value as GearStatus)}>
              {(Object.keys(GEAR_STATUS_LABELS) as GearStatus[]).map((s) => (
                <NativeSelectOption key={s} value={s}>
                  {GEAR_STATUS_LABELS[s]}
                </NativeSelectOption>
              ))}
            </NativeSelect>
          </Label>
          {status !== "owned" && (initial?.status ?? "owned") === "owned" && (
            <p className="small">Saving archives it, so it leaves the logging lists.</p>
          )}
          <Label>
            Mount
            <Input
              value={mount}
              onChange={(e) => setMount(e.target.value)}
              maxLength={100}
              placeholder="e.g. Nikon F"
            />
          </Label>
        </>
      )}
      {kind === "cameras" && (
        <CheckField checked={fixedLens} onChange={setFixedLens}>
          Fixed lens
        </CheckField>
      )}
      {kind === "lenses" && (
        <>
          <div className="row">
            <Label>
              Focal length (mm)
              <Input
                type="number"
                inputMode="numeric"
                min={1}
                step={1}
                value={focalMin}
                onChange={(e) => setFocalMin(e.target.value)}
              />
            </Label>
            <Label>
              Zoom to (mm)
              <Input
                type="number"
                inputMode="numeric"
                min={1}
                step={1}
                value={focalMax}
                onChange={(e) => setFocalMax(e.target.value)}
              />
            </Label>
          </div>
          <Label>
            Max aperture (f/)
            <Input
              type="number"
              inputMode="decimal"
              min={0.1}
              step={0.1}
              value={aperture}
              onChange={(e) => setAperture(e.target.value)}
            />
          </Label>
        </>
      )}
      {isGear(kind) && (
        <Label>
          Notes
          <Input value={notes} onChange={(e) => setNotes(e.target.value)} maxLength={2000} />
        </Label>
      )}
      {kind === "films" && (
        <>
          <Label>
            Type
            <NativeSelect value={type} onChange={(e) => setType(e.target.value as FilmType)}>
              {(Object.keys(FILM_TYPE_LABELS) as FilmType[]).map((t) => (
                <NativeSelectOption key={t} value={t}>
                  {FILM_TYPE_LABELS[t]}
                </NativeSelectOption>
              ))}
            </NativeSelect>
          </Label>
          <Label>
            Box ISO
            <Input
              type="number"
              inputMode="numeric"
              min={1}
              step={1}
              value={boxIso}
              onChange={(e) => setBoxIso(e.target.value)}
              required
            />
          </Label>
        </>
      )}
      <div className="row">
        <Button type="submit" size="lg" disabled={pending || !name.trim()}>
          {submitLabel}
        </Button>
        {onCancel && (
          <Button variant="secondary" onClick={onCancel}>
            Cancel
          </Button>
        )}
      </div>
      {error && (
        <Alert variant="destructive">{error}</Alert>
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
            <Badge variant="secondary">{GEAR_STATUS_LABELS[item.status].toLowerCase()}</Badge>
          ) : (
            item.archived_at && <Badge variant="secondary">archived</Badge>
          )}
        </div>
        {extra && <p className="small">{extra}</p>}
        <div className="actions">
          <Button variant="secondary" onClick={() => setEditing(true)}>
            Edit
          </Button>
          {!gone && (
            <Button
              variant="secondary"
              disabled={archive.isPending}
              onClick={() => archive.mutate({ id: item.id, archive: !item.archived_at })}
            >
              {item.archived_at ? "Unarchive" : "Archive"}
            </Button>
          )}
        </div>
        {archive.isError && (
          <Alert variant="destructive">{archive.error.message}</Alert>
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
        <CheckField checked={showArchived} onChange={setShowArchived}>
          Show archived
        </CheckField>
        {!adding && (
          <Button onClick={() => setAdding(true)}>
            Add {singular}
          </Button>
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

      {items.isPending && <Loading rows={6} />}
      {items.isError && (
        <Alert variant="destructive">{items.error.message}</Alert>
      )}
      {items.data && items.data.length === 0 && <p>Nothing here yet.</p>}
      <ul className="cards">
        {items.data?.map((item) => <Row key={item.id} kind={kind} item={item} />)}
      </ul>
    </section>
  );
}
