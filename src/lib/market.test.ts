import { describe, expect, it } from "vitest";
import { isTransientMarketFailure } from "./market";

describe("market transient failure detection", () => {
  it.each([
    "GitHub 返回状态码 504",
    "GitHub returned HTTP 429",
    "GitHub returned HTTP 403 (rate limit)",
    "request timed out after 30s",
    "network error while fetching catalog",
    "GitHub 暂时繁忙",
  ])("keeps the local catalog for %s", (message) => {
    expect(isTransientMarketFailure(message)).toBe(true);
  });

  it.each([
    "GitHub returned HTTP 401",
    "GitHub returned HTTP 404",
    "invalid JSON in cached catalog",
    "permission denied",
  ])("still surfaces %s", (message) => {
    expect(isTransientMarketFailure(message)).toBe(false);
  });
});
