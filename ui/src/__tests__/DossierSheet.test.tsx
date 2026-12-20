import { useRef, useState } from "react";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { DossierSheet } from "../components/DossierSheet";
import type { DossierRequest, DossierResponse } from "../types/api";

function makeDossier(req: DossierRequest): DossierResponse {
  const ip = req.redact ? "[REDACTED-IP]" : "10.56.0.1";
  const credit =
    req.monthly_fee !== null && req.monthly_fee >= 0
      ? Number(((req.monthly_fee / (30 * 24)) * 2).toFixed(2))
      : null;

  return {
    window: req.window,
    generated_at_ms: 1766148000000,
    redacted: req.redact,
    html: "<!doctype html><html><body>Dossier</body></html>",
    csv: "ts_ms,fault_domain\n",
    bundle_json: "{\"entries\":[]}",
    support_script: `ISP hop ${ip} dropped probes for ${req.isp_name ?? "your ISP"}.`,
    proration:
      credit !== null
        ? {
            monthly_fee: req.monthly_fee ?? 0,
            currency: req.currency ?? "USD",
            billing_days: 30,
            total_downtime_s: 7200,
            isp_downtime_s: 7200,
            isp_downtime_hours: 2,
            estimated_credit: credit,
          }
        : null,
    ledger_fingerprint: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
  };
}

function Harness({
  onGenerate,
}: {
  onGenerate: (req: DossierRequest, signal?: AbortSignal) => Promise<DossierResponse>;
}) {
  const [open, setOpen] = useState(false);
  const triggerRef = useRef<HTMLButtonElement>(null);

  return (
    <div>
      <button ref={triggerRef} type="button" onClick={() => setOpen(true)}>
        Export proof
      </button>
      <DossierSheet
        open={open}
        initialWindow="24h"
        onClose={() => setOpen(false)}
        onGenerate={onGenerate}
        triggerRef={triggerRef}
      />
    </div>
  );
}

describe("DossierSheet", () => {
  it("defaults redaction ON, toggles redaction, calculates proration, and closes on Escape", async () => {
    const user = userEvent.setup();
    const onGenerate = vi.fn(async (req: DossierRequest) => makeDossier(req));

    render(<Harness onGenerate={onGenerate} />);
    const trigger = screen.getByRole("button", { name: /export proof/i });
    await user.click(trigger);

    const redactSwitch = screen.getByRole("switch", { name: /privacy redaction/i });
    expect(redactSwitch).toHaveAttribute("aria-checked", "true");

    await waitFor(() => {
      expect(screen.getByText(/\[REDACTED-IP\]/)).toBeInTheDocument();
    });

    await user.click(redactSwitch);
    expect(redactSwitch).toHaveAttribute("aria-checked", "false");

    await waitFor(() => {
      expect(onGenerate).toHaveBeenLastCalledWith(
        expect.objectContaining({ redact: false }),
        expect.any(AbortSignal),
      );
      expect(screen.getByText(/10\.56\.0\.1/)).toBeInTheDocument();
    });

    await user.type(screen.getByLabelText(/monthly fee/i), "72");
    await user.clear(screen.getByLabelText(/currency/i));
    await user.type(screen.getByLabelText(/currency/i), "EUR");
    await user.type(screen.getByLabelText(/isp name/i), "FiberCo");

    await user.click(screen.getByRole("button", { name: /refresh dossier/i }));

    await waitFor(() => {
      expect(onGenerate).toHaveBeenLastCalledWith(
        {
          window: "24h",
          redact: false,
          monthly_fee: 72,
          currency: "EUR",
          isp_name: "FiberCo",
        },
        expect.any(AbortSignal),
      );
      expect(screen.getByText(/EUR 0\.20/)).toBeInTheDocument();
    });

    expect(screen.getByRole("button", { name: /print \/ save pdf/i })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /download a4 html\/pdf/i })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /download csv/i })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /download json/i })).toBeInTheDocument();

    const dialog = screen.getByRole("dialog");
    fireEvent(dialog, new Event("cancel", { bubbles: true, cancelable: true }));

    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
    expect(trigger).toHaveFocus();
  });

  it("rejects negative monthly fee inline", async () => {
    const user = userEvent.setup();
    const onGenerate = vi.fn(async (req: DossierRequest) => makeDossier(req));

    render(<Harness onGenerate={onGenerate} />);
    await user.click(screen.getByRole("button", { name: /export proof/i }));

    await waitFor(() => {
      expect(onGenerate).toHaveBeenCalledTimes(1);
    });

    const feeInput = screen.getByLabelText(/monthly fee/i);
    fireEvent.change(feeInput, { target: { value: "-10" } });
    await user.click(screen.getByRole("button", { name: /refresh dossier/i }));

    expect(screen.getByText(/non-negative number/i)).toBeInTheDocument();
    expect(onGenerate).toHaveBeenCalledTimes(1);
  });

  it("submits proration form via Enter, aborts stale requests, and downloads .lineproof.json", async () => {
    const user = userEvent.setup();
    const resolvers: ((resp: DossierResponse) => void)[] = [];
    const signals: AbortSignal[] = [];

    const onGenerate = vi.fn((req: DossierRequest, signal?: AbortSignal) => {
      if (signal) signals.push(signal);
      return new Promise<DossierResponse>((resolve) => {
        resolvers.push((resp) => resolve(resp ?? makeDossier(req)));
      });
    });

    render(<Harness onGenerate={onGenerate} />);
    await user.click(screen.getByRole("button", { name: /export proof/i }));
    await waitFor(() => expect(onGenerate).toHaveBeenCalledTimes(1));

    const ispInput = screen.getByLabelText(/isp name/i);
    await user.type(ispInput, "FastNet{enter}");
    await waitFor(() => expect(onGenerate).toHaveBeenCalledTimes(2));
    expect(signals[0].aborted).toBe(true);

    resolvers[1]({
      ...makeDossier({
        window: "24h",
        redact: true,
        monthly_fee: null,
        currency: "USD",
        isp_name: "FastNet",
      }),
      support_script: "LATEST FastNet script",
    });
    await waitFor(() => {
      expect(screen.getByText("LATEST FastNet script")).toBeInTheDocument();
    });

    resolvers[0]({
      ...makeDossier({
        window: "24h",
        redact: true,
        monthly_fee: null,
        currency: "USD",
        isp_name: "StaleISP",
      }),
      support_script: "STALE script should not render",
    });
    await waitFor(() => {
      expect(screen.getByText("LATEST FastNet script")).toBeInTheDocument();
    });
    expect(screen.queryByText("STALE script should not render")).not.toBeInTheDocument();

    const originalCreateObjectURL = URL.createObjectURL;
    const originalRevokeObjectURL = URL.revokeObjectURL;
    URL.createObjectURL = vi.fn(() => "blob:lineproof-test");
    URL.revokeObjectURL = vi.fn();
    let capturedDownload = "";
    const clickSpy = vi
      .spyOn(HTMLAnchorElement.prototype, "click")
      .mockImplementation(function (this: HTMLAnchorElement) {
        capturedDownload = this.download;
      });
    try {
      await user.click(screen.getByRole("button", { name: /download json/i }));
      expect(capturedDownload).toMatch(/\.lineproof\.json$/);
    } finally {
      clickSpy.mockRestore();
      URL.createObjectURL = originalCreateObjectURL;
      URL.revokeObjectURL = originalRevokeObjectURL;
    }
  });
});
