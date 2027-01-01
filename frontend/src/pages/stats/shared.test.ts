import { expect, it } from "vitest";
import { duration } from "./shared";

it.each([
  [0, "0 days"], [1, "1 day"], [13, "13 days"], [14, "2 weeks"], [45, "6 weeks"], [91, "13 weeks"],
  [92, "3 months"], [637, "21 months"], [729, "24 months"], [730, "2 years"], [2555, "7 years"],
])("%i days is about %s", (days, text) => expect(duration(days)).toBe(text));
