import { describe, expect, it } from "vitest";
import { matchesShortcut } from "./shortcuts";

function event(key: string, patch: Partial<Parameters<typeof matchesShortcut>[0]> = {}) {
  return {
    key,
    altKey: false,
    ctrlKey: false,
    shiftKey: false,
    metaKey: false,
    ...patch,
  };
}

describe("matchesShortcut", () => {
  it("matches modifiers exactly and ignores letter case", () => {
    expect(matchesShortcut(event("e", { altKey: true }), "Alt+E")).toBe(true);
    expect(matchesShortcut(event("e", { ctrlKey: true }), "Alt+E")).toBe(false);
    expect(matchesShortcut(event("e", { altKey: true, shiftKey: true }), "Alt+E")).toBe(false);
  });

  it("supports aliases and macOS meta names", () => {
    expect(matchesShortcut(event("Escape"), "Esc")).toBe(true);
    expect(matchesShortcut(event("Enter", { metaKey: true }), "Command+Return")).toBe(true);
    expect(matchesShortcut(event("1", { ctrlKey: true }), "Control+1")).toBe(true);
  });

  it("rejects malformed or unconfigured shortcuts", () => {
    expect(matchesShortcut(event("e", { altKey: true }), "")).toBe(false);
    expect(matchesShortcut(event("e", { altKey: true }), "Alt+E+F")).toBe(false);
  });
});
