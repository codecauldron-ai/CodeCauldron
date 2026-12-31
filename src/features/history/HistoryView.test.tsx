import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { I18nProvider } from "../../i18n";
import { createDemoHistory } from "../../lib/mock-data";
import type { GenerationRecord, HistoryFilter } from "../../lib/types";
import { HistoryView } from "./HistoryView";

function makeRecords(start: number, count: number): GenerationRecord[] {
  const base = createDemoHistory()[0];
  return Array.from({ length: count }, (_, offset) => {
    const index = start + offset;
    return {
      ...base,
      id: `history-${index}`,
      originalRequest: `Record ${index}`,
      promptText: `## 1. Goal\n\nRecord ${index}`,
    };
  });
}

describe("HistoryView pagination", () => {
  it("loads the next 50-row offset and appends it without replacing the first page", async () => {
    const pageOne = makeRecords(0, 50);
    const pageTwo = makeRecords(50, 1);
    const onSearch = vi.fn(async (filter: HistoryFilter) =>
      filter.offset === 0 ? pageOne : pageTwo,
    );
    const noop = async () => undefined;

    render(
      <I18nProvider initialLocale="en-US">
        <HistoryView
          history={pageOne}
          projects={[]}
          onSearch={onSearch}
          onToggleFavorite={async () => true}
          onDelete={noop}
          onExport={noop}
          onReuse={() => undefined}
          onSaveAsSkill={async () => "skill-id"}
        />
      </I18nProvider>,
    );

    await waitFor(() =>
      expect(onSearch).toHaveBeenCalledWith(expect.objectContaining({ limit: 50, offset: 0 })),
    );
    const loadMore = await screen.findByRole("button", { name: "Load more" });
    fireEvent.click(loadMore);

    await waitFor(() => expect(screen.getByText("Record 50")).toBeInTheDocument());
    expect(screen.getByText("Record 0")).toBeInTheDocument();
    expect(onSearch).toHaveBeenLastCalledWith(
      expect.objectContaining({ limit: 50, offset: 50 }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("button", { name: "Load more" })).not.toBeInTheDocument(),
    );
  });
});
