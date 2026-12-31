import type { ReactNode } from "react";
import { Dialog, DialogContent } from "@/components/ui/dialog";

/**
 * A dialog that rises from the bottom of a phone and sits in the middle of a larger screen. It is
 * open for as long as it is rendered. Focus stays inside, and goes back to whatever opened it.
 */
export function Sheet({ label, onClose, children }: { label: string; onClose: () => void; children: ReactNode }) {
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent
        aria-label={label}
        showCloseButton={false}
        className={[
          "block max-h-[calc(100dvh-var(--safe-top)-1rem)] overflow-y-auto overscroll-contain motion-reduce:animate-none",
          "max-sm:inset-x-0 max-sm:top-auto max-sm:bottom-0 max-sm:max-w-full max-sm:translate-0 max-sm:rounded-b-none",
          "max-sm:pt-5.5 max-sm:pr-[calc(1.25rem+var(--safe-right))] max-sm:pb-[calc(1.4rem+var(--safe-bottom))] max-sm:pl-[calc(1.25rem+var(--safe-left))]",
          "max-sm:data-open:zoom-in-100 max-sm:data-open:slide-in-from-bottom-6",
          "rounded-[1.25rem] sm:max-w-108 sm:p-7",
        ].join(" ")}
      >
        {children}
      </DialogContent>
    </Dialog>
  );
}
