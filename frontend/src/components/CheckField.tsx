import type { ReactNode } from "react";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";

interface Props {
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
  children: ReactNode;
}

/** A checkbox and its text in one row, all of which can be tapped. */
export function CheckField({ checked, onChange, disabled, children }: Props) {
  return (
    <Label className="min-h-touch flex-none flex-row items-center gap-3 self-end text-base text-foreground">
      <Checkbox checked={checked} onCheckedChange={(now) => onChange(now)} disabled={disabled} />
      {children}
    </Label>
  );
}
