import type { ComponentProps } from "react";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { PromptOrb } from "./PromptOrb";

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    startDragging: vi.fn(async () => undefined),
  }),
}));

afterEach(cleanup);

function renderExpanded(overrides: Partial<ComponentProps<typeof PromptOrb>> = {}) {
  const props: ComponentProps<typeof PromptOrb> = {
    expanded: true,
    onExpandedChange: vi.fn(),
    onSubmit: vi.fn(),
    onClose: vi.fn(),
    locale: "zh-CN",
    mode: "embedded",
    ...overrides,
  };
  render(<PromptOrb {...props} />);
  return props;
}

describe("PromptOrb", () => {
  it("opens from the collapsed sphere", () => {
    const onExpandedChange = vi.fn();
    render(
      <PromptOrb
        expanded={false}
        onExpandedChange={onExpandedChange}
        onSubmit={vi.fn()}
        onClose={vi.fn()}
        mode="embedded"
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "打开码丹炉灵球" }));
    expect(onExpandedChange).toHaveBeenCalledWith(true);
  });

  it("closes the embedded island on Escape instead of trying to collapse twice", () => {
    const props = renderExpanded();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(props.onClose).toHaveBeenCalledTimes(1);
    expect(props.onExpandedChange).not.toHaveBeenCalled();
  });

  it("rejects an empty Enter submission and focuses the composer", async () => {
    const props = renderExpanded();
    const input = screen.getByRole("textbox");
    fireEvent.keyDown(input, { key: "Enter" });

    expect(await screen.findByRole("alert")).toHaveTextContent("先告诉灵球要改什么");
    expect(props.onSubmit).not.toHaveBeenCalled();
    await waitFor(() => expect(input).toHaveFocus());
  });

  it("brings the request and selected heat into the workbench", async () => {
    const props = renderExpanded();
    fireEvent.change(screen.getByRole("textbox"), { target: { value: "把登录页做得更清爽" } });
    fireEvent.click(screen.getByRole("button", { name: "深度" }));
    fireEvent.click(screen.getByRole("button", { name: "只带入" }));

    await waitFor(() =>
      expect(props.onSubmit).toHaveBeenCalledWith({
        request: "把登录页做得更清爽",
        heat: "deep",
        autoGenerate: false,
      }),
    );
    expect(screen.getByRole("textbox")).toHaveValue("");
  });

  it("submits a complete-and-open request with Enter", async () => {
    const props = renderExpanded();
    const input = screen.getByRole("textbox");
    fireEvent.change(input, { target: { value: "修复接口鉴权" } });
    fireEvent.keyDown(input, { key: "Enter" });

    await waitFor(() =>
      expect(props.onSubmit).toHaveBeenCalledWith({
        request: "修复接口鉴权",
        heat: "standard",
        autoGenerate: true,
      }),
    );
  });

  it("explains when voice recording is unavailable", () => {
    renderExpanded();
    fireEvent.click(screen.getByRole("button", { name: "语音输入" }));
    expect(screen.getByRole("alert")).toHaveTextContent("当前环境不支持麦克风录音");
  });
});
