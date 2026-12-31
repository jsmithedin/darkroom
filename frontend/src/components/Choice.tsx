import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";

interface Props<T extends string> {
  label: string;
  options: readonly { value: T; text: string }[];
  value: T;
  onChange: (value: T) => void;
  className?: string;
}

/** Two or more views of the same figures, exactly one of them pressed. */
export function Choice<T extends string>({ label, options, value, onChange, className }: Props<T>) {
  return (
    <ToggleGroup
      className={className}
      aria-label={label}
      value={[value]}
      // Pressing the one already chosen would leave none, so that does nothing.
      onValueChange={([next]) => next !== undefined && onChange(next)}
    >
      {options.map((o) => (
        <ToggleGroupItem key={o.value} value={o.value}>
          {o.text}
        </ToggleGroupItem>
      ))}
    </ToggleGroup>
  );
}
