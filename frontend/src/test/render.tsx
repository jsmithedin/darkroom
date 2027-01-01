import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, within } from "@testing-library/react";
import userEvent, { type UserEvent } from "@testing-library/user-event";
import type { ReactElement } from "react";
import { MemoryRouter } from "react-router-dom";

/** Render with a fresh query cache and a router; returns a ready-to-use user-event. */
export function renderApp(ui: ReactElement, route = "/") {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const user = userEvent.setup();
  const result = render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={[route]}>{ui}</MemoryRouter>
    </QueryClientProvider>,
  );
  return { user, ...result };
}

/** Presses a button of the question that is open. */
export async function answer(user: UserEvent, name: string) {
  await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name }));
}
