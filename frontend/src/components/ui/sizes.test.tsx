import { render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, inject, it } from "vitest";
import { Button, buttonVariants } from "./button";
import { Input } from "./input";
import { NativeSelect } from "./native-select";
import { Tabs, TabsList, TabsTrigger } from "./tabs";
import { ToggleGroup, ToggleGroupItem } from "./toggle-group";
import { Textarea } from "./textarea";

let style: HTMLStyleElement;
beforeEach(() => {
  style = document.createElement("style");
  style.textContent = inject("builtCss");
  document.head.append(style);
});
afterEach(() => style.remove());

const minHeight = (el: Element) => Number.parseFloat(getComputedStyle(el).minHeight) || 0;

// Copies of shadcn's own files are 32px tall with 14px text, so a component that is added again
// or refreshed with the CLI fails here until its sizes are put back.
const variants = ["default", "secondary", "ghost", "destructive", "link"] as const;
const sizes = ["default", "lg", "icon"] as const;
for (const variant of variants) {
  for (const size of sizes) {
    it(`a ${variant} button at size ${size} is at least 44px tall`, () => {
      render(<Button variant={variant} size={size}>Save</Button>);
      expect(minHeight(screen.getByRole("button"))).toBeGreaterThanOrEqual(44);
    });
  }
}

it("a tab is at least 44px tall", () => {
  render(
    <Tabs defaultValue="a">
      <TabsList>
        <TabsTrigger value="a">This year</TabsTrigger>
      </TabsList>
    </Tabs>,
  );
  expect(minHeight(screen.getByRole("tab"))).toBeGreaterThanOrEqual(44);
});

it.each([
  ["input", <Input key="i" aria-label="field" />],
  ["textarea", <Textarea key="t" aria-label="field" />],
  ["select", <NativeSelect key="s" aria-label="field" />],
])("a %s is at least 44px tall, with 16px text so that iOS does not zoom", (_, field) => {
  render(field);
  const el = screen.getByLabelText("field");
  expect(minHeight(el)).toBeGreaterThanOrEqual(44);
  expect(getComputedStyle(el).fontSize).toBe("16px");
  // Tailwind's md: and sm: sizes only apply on wide screens, where an iPad zooms as well.
  expect(el.className).not.toMatch(/(sm|md|lg):text-/);
});

it("a button does not submit a form unless told to", () => {
  render(<Button>Cancel</Button>);
  expect(screen.getByRole("button")).toHaveAttribute("type", "button");
});

it("gives a link that looks like a button the same classes as the button", () => {
  render(<Button variant="ghost">Go</Button>);
  const classes = buttonVariants({ variant: "ghost" }).split(" ");
  expect(classes).toEqual([...screen.getByRole("button").classList]);
  expect(classes.filter((c) => c.startsWith("px-"))).toEqual(["px-2.5"]);
});

it("makes a toggle 44px tall", () => {
  render(
    <ToggleGroup>
      <ToggleGroupItem value="a">A</ToggleGroupItem>
    </ToggleGroup>,
  );
  expect(minHeight(screen.getByRole("button"))).toBeGreaterThanOrEqual(44);
});

// With its native look, iOS sizes a date field itself: too short, and wide enough to slide under
// the field beside it.
it("a date field gives up its native look, so that our sizes hold on iOS", () => {
  render(<Input type="date" aria-label="field" />);
  expect(getComputedStyle(screen.getByLabelText("field")).getPropertyValue("appearance")).toBe("none");
});
