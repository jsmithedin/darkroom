import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { expect, it, vi } from "vitest";
import { Sheet } from "./Sheet";

function Page({ onClose }: { onClose: () => void }) {
  const [open, setOpen] = useState(false);
  const close = () => {
    onClose();
    setOpen(false);
  };
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>Open</button>
      {open && (
        <Sheet label="Recount" onClose={close}>
          <p>How many are there?</p>
          <button type="button" onClick={close}>Cancel</button>
        </Sheet>
      )}
    </>
  );
}

async function openSheet() {
  const onClose = vi.fn();
  const user = userEvent.setup();
  render(<Page onClose={onClose} />);
  await user.click(screen.getByRole("button", { name: "Open" }));
  await screen.findByRole("dialog", { name: "Recount" });
  return { user, onClose };
}

it.each([
  ["Escape", (user: ReturnType<typeof userEvent.setup>) => user.keyboard("{Escape}")],
  ["its own button", (user: ReturnType<typeof userEvent.setup>) =>
    user.click(screen.getByRole("button", { name: "Cancel" }))],
])("%s closes it once and puts the focus back", async (_, close) => {
  const { user, onClose } = await openSheet();
  await close(user);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(onClose).toHaveBeenCalledTimes(1);
  await waitFor(() => expect(screen.getByRole("button", { name: "Open" })).toHaveFocus());
});

// The focus goes back here too, but only in a browser that can focus without scrolling, which
// jsdom does not claim to be.
it("a tap outside closes it once", async () => {
  const { user, onClose } = await openSheet();
  await user.click(document.querySelector('[data-slot="dialog-overlay"]')!);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(onClose).toHaveBeenCalledTimes(1);
});

it("stays open when something inside is tapped, and takes the focus", async () => {
  const { user, onClose } = await openSheet();
  await user.click(screen.getByText("How many are there?"));
  expect(onClose).not.toHaveBeenCalled();
  expect(screen.getByRole("dialog").contains(document.activeElement)).toBe(true);
});
