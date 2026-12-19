import { useRef, useState } from "react";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { LagMarkerSheet } from "../components/LagMarkerSheet";
import type { CreateMomentRequest } from "../types/api";

function Harness({
  onSubmit,
}: {
  onSubmit: (req: CreateMomentRequest) => Promise<void>;
}) {
  const [open, setOpen] = useState(false);
  const triggerRef = useRef<HTMLButtonElement>(null);

  return (
    <div>
      <button ref={triggerRef} type="button" onClick={() => setOpen(true)}>
        I felt a lag
      </button>
      <LagMarkerSheet
        open={open}
        onClose={() => setOpen(false)}
        onSubmit={onSubmit}
        triggerRef={triggerRef}
      />
    </div>
  );
}

describe("LagMarkerSheet", () => {
  it("submits selected tag and note, locks while pending, closes, and restores focus", async () => {
    const user = userEvent.setup();
    let resolveSubmit: () => void = () => {};
    const onSubmit = vi.fn(
      () =>
        new Promise<void>((resolve) => {
          resolveSubmit = resolve;
        }),
    );

    render(<Harness onSubmit={onSubmit} />);
    const trigger = screen.getByRole("button", { name: /i felt a lag/i });
    await user.click(trigger);

    expect(screen.getByRole("dialog")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /game lag/i }));
    await user.type(screen.getByLabelText(/optional note/i), "Rubber-banded mid match");

    const submitBtn = screen.getByRole("button", { name: /save lag moment/i });
    await user.click(submitBtn);

    expect(onSubmit).toHaveBeenCalledWith({
      tag: "game_lag",
      note: "Rubber-banded mid match",
    });
    expect(submitBtn).toBeDisabled();

    resolveSubmit();
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
    expect(trigger).toHaveFocus();
  });

  it("closes on Escape without submitting and restores focus to trigger", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn(async () => {});

    render(<Harness onSubmit={onSubmit} />);
    const trigger = screen.getByRole("button", { name: /i felt a lag/i });
    await user.click(trigger);

    const dialog = screen.getByRole("dialog");
    fireEvent(dialog, new Event("cancel", { bubbles: true, cancelable: true }));

    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
    expect(onSubmit).not.toHaveBeenCalled();
    expect(trigger).toHaveFocus();
  });

  it("shows inline validation when note exceeds 1024 characters", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn(async () => {});

    render(<Harness onSubmit={onSubmit} />);
    await user.click(screen.getByRole("button", { name: /i felt a lag/i }));

    const noteInput = screen.getByLabelText(/optional note/i);
    fireEvent.change(noteInput, { target: { value: "x".repeat(1025) } });
    await user.click(screen.getByRole("button", { name: /save lag moment/i }));

    expect(screen.getByText(/at most 1024 characters/i)).toBeInTheDocument();
    expect(onSubmit).not.toHaveBeenCalled();
  });
});
