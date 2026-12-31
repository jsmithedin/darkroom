import { Label } from "@/components/ui/label";
import { NativeSelect, NativeSelectOptGroup, NativeSelectOption } from "@/components/ui/native-select";
import { type RefItem, type RefKind, useRefItems } from "../api/reference";

interface Props {
  kind: RefKind;
  value: string;
  /** Called with the chosen id and, when one was chosen, the full item. */
  onChange: (id: string, item?: RefItem) => void;
  label: string;
  /** Text for the empty choice; leave out to require a value. */
  emptyLabel?: string;
  required?: boolean;
  /** Offer archived items too, for searching old records. */
  showArchived?: boolean;
  /** Rolls in stock per item id: those in stock are listed first, with the count. */
  counts?: Map<string, number>;
}

/**
 * Pick a reference item. Archived items are hidden, except the one currently selected,
 * so old records still display (and can be saved) with their archived camera or film.
 */
export function RefSelect(props: Props) {
  const { kind, value, onChange, label, emptyLabel, required, showArchived, counts } = props;
  const { data = [], isPending, isError } = useRefItems(kind, { includeArchived: true });
  const visible = data.filter((i: RefItem) => showArchived || !i.archived_at || i.id === value);

  const option = (i: RefItem) => {
    const count = counts?.get(i.id);
    return (
      <NativeSelectOption key={i.id} value={i.id}>
        {i.name}
        {i.archived_at ? " (archived)" : ""}
        {count ? ` (${count})` : ""}
      </NativeSelectOption>
    );
  };
  const inStock = visible.filter((i) => counts?.get(i.id));
  const rest = visible.filter((i) => !counts?.get(i.id));

  return (
    <Label>
      {label}
      <NativeSelect
        value={value}
        onChange={(e) => onChange(e.target.value, data.find((i) => i.id === e.target.value))}
        required={required}
        disabled={isPending || isError}
      >
        {(emptyLabel !== undefined || !value) && <NativeSelectOption value="">{emptyLabel ?? "Choose…"}</NativeSelectOption>}
        {inStock.length ? (
          <>
            <NativeSelectOptGroup label="In stock">{inStock.map(option)}</NativeSelectOptGroup>
            <NativeSelectOptGroup label="Not in stock">{rest.map(option)}</NativeSelectOptGroup>
          </>
        ) : (
          visible.map(option)
        )}
      </NativeSelect>
    </Label>
  );
}
