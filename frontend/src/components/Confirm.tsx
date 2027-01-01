import { type ComponentProps, type ReactNode, type RefObject, useRef, useState } from "react";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";

interface Question {
  /** The question itself: "Delete this roll?" */
  title: string;
  /** What will happen, where the question does not say. */
  detail?: string;
  onConfirm: () => void;
}

/** A question to answer before going on. It is open for as long as it is rendered. */
export function Confirm({
  title,
  detail,
  action,
  destructive = false,
  focusAfter,
  onConfirm,
  onClose,
}: Question & {
  /** What the button that goes ahead says: the thing it does, not "OK". */
  action: ReactNode;
  destructive?: boolean;
  /** Where going ahead puts the focus. Without it, and on Cancel, it goes back to where it was. */
  focusAfter?: RefObject<HTMLElement | null>;
  onClose: () => void;
}) {
  const agreed = useRef(false);
  return (
    <AlertDialog open onOpenChange={(open) => !open && onClose()}>
      <AlertDialogContent finalFocus={() => (agreed.current && focusAfter?.current) || true}>
        <AlertDialogHeader>
          <AlertDialogTitle>{title}</AlertDialogTitle>
          {detail && <AlertDialogDescription>{detail}</AlertDialogDescription>}
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel>Cancel</AlertDialogCancel>
          <AlertDialogAction
            variant={destructive ? "destructive" : "default"}
            onClick={() => {
              agreed.current = true;
              onClose();
              onConfirm();
            }}
          >
            {action}
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}

/** A button that asks before it does anything. The question's own button has the same text. */
export function ConfirmButton({
  title,
  detail,
  onConfirm,
  children,
  ...button
}: Question & Omit<ComponentProps<typeof Button>, "title" | "onClick">) {
  const [asking, setAsking] = useState(false);
  return (
    <>
      <Button {...button} onClick={() => setAsking(true)}>
        {children}
      </Button>
      {asking && (
        <Confirm
          title={title}
          detail={detail}
          action={children}
          destructive
          onConfirm={onConfirm}
          onClose={() => setAsking(false)}
        />
      )}
    </>
  );
}
