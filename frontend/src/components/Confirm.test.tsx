import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import { ConfirmButton } from "./Confirm";

const remove = vi.fn();
const submit = vi.fn((e: { preventDefault: () => void }) => e.preventDefault());

beforeEach(() => {
  remove.mockClear();
  submit.mockClear();
});

async function ask() {
  const user = userEvent.setup();
  render(
    <form onSubmit={submit}>
      <ConfirmButton variant="destructive" title="Delete this roll?" detail="This cannot be undone." onConfirm={remove}>
        Delete
      </ConfirmButton>
    </form>,
  );
  await user.click(screen.getByRole("button", { name: "Delete" }));
  return { user, question: await screen.findByRole("alertdialog", { name: "Delete this roll?" }) };
}

it("asks first, with Cancel in focus", async () => {
  const { question } = await ask();
  expect(question).toHaveAccessibleDescription("This cannot be undone.");
  expect(remove).not.toHaveBeenCalled();
  await vi.waitFor(() => expect(within(question).getByRole("button", { name: "Cancel" })).toHaveFocus());
});

it.each(["Cancel", "Escape"])("does nothing on %s, and gives the focus back", async (way) => {
  const { user, question } = await ask();
  if (way === "Escape") await user.keyboard("{Escape}");
  else await user.click(within(question).getByRole("button", { name: "Cancel" }));
  expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  expect(remove).not.toHaveBeenCalled();
  await vi.waitFor(() => expect(screen.getByRole("button", { name: "Delete" })).toHaveFocus());
});

it("goes ahead once, and does not send the form it is in", async () => {
  const { user, question } = await ask();
  await user.click(within(question).getByRole("button", { name: "Delete" }));
  expect(remove).toHaveBeenCalledOnce();
  expect(submit).not.toHaveBeenCalled();
  expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
});
