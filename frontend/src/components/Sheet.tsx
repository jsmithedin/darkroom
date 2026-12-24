import { type ReactNode, useLayoutEffect, useRef } from "react";

/**
 * A native dialog that rises from the bottom of a phone. The browser keeps focus inside, closes
 * it on Escape and returns focus to whatever opened it.
 */
export function Sheet({ label, onClose, children }: { label: string; onClose: () => void; children: ReactNode }) {
  const dialog = useRef<HTMLDialogElement>(null);
  // A layout effect, so that it closes while still on the page: that is what returns the focus.
  useLayoutEffect(() => {
    const el = dialog.current!;
    if (!el.open) el.showModal();
    return () => el.close();
  }, []);
  return (
    <dialog
      ref={dialog}
      className="sheet"
      aria-label={label}
      onCancel={(e) => {
        e.preventDefault(); // React decides when it goes
        onClose();
      }}
      // The dialog's own box is all padding and children, so a click that lands on the element
      // itself and outside its rectangle is on the backdrop.
      onClick={(e) => {
        if (e.target !== e.currentTarget) return;
        const box = e.currentTarget.getBoundingClientRect();
        const inside =
          e.clientX >= box.left && e.clientX <= box.right && e.clientY >= box.top && e.clientY <= box.bottom;
        if (!inside) onClose();
      }}
    >
      {children}
    </dialog>
  );
}
