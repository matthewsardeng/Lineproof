import { useEffect, useId, useRef } from "react";
import type { MouseEvent, RefObject } from "react";
import { CloseIcon, DocumentIcon, HelpIcon, PathIcon, PinIcon } from "./Icons";

export interface HowItWorksSheetProps {
  open: boolean;
  onClose: () => void;
  triggerRef?: RefObject<HTMLButtonElement | null>;
}

/** Concise 3-step quick guide explaining what Lineproof measures, how to read the graph, and what to click. */
export function HowItWorksSheet({ open, onClose, triggerRef }: HowItWorksSheetProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const wasOpenRef = useRef(false);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) {
      return;
    }
    if (open) {
      wasOpenRef.current = true;
      if (!dialog.open) {
        dialog.showModal();
      }
    } else if (wasOpenRef.current) {
      wasOpenRef.current = false;
      if (dialog.open) {
        dialog.close();
      }
      triggerRef?.current?.focus();
    }
  }, [open, triggerRef]);

  function handleBackdropClick(event: MouseEvent<HTMLDialogElement>) {
    if (event.target === dialogRef.current) {
      onClose();
    }
  }

  return (
    <dialog
      ref={dialogRef}
      className="lp-dialog"
      aria-labelledby={titleId}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
      onClick={handleBackdropClick}
    >
      <div className="sheet-panel">
        <div className="sheet-header">
          <h2 id={titleId} className="text-lg font-semibold text-ink m-0 flex items-center gap-2.5">
            <span className="lp-icon-bubble lp-icon-bubble-dark">
              <HelpIcon size={17} />
            </span>
            <span>How Lineproof works</span>
          </h2>
          <button
            type="button"
            className="lp-btn lp-btn-quiet pressable"
            onClick={onClose}
            aria-label="Close guide"
          >
            <CloseIcon size={18} />
          </button>
        </div>

        <div className="sheet-body flex flex-col gap-4">
          <p className="text-sm text-ink-2 m-0 leading-relaxed">
            Lineproof quietly tests your connection every few seconds to prove whether slowdowns come
            from your home Wi-Fi or from your internet provider (ISP). Everything stays local on your
            device.
          </p>

          <ol className="m-0 p-0 list-none flex flex-col gap-3">
            <li className="lp-sunken p-3.5 flex items-start gap-3">
              <span className="lp-icon-bubble lp-icon-bubble-emerald shrink-0">
                <PathIcon size={17} />
              </span>
              <div className="flex flex-col gap-1 min-w-0">
                <h3 className="text-sm font-semibold text-ink m-0">
                  1. Check who is causing the lag
                </h3>
                <p className="text-xs text-ink-2 m-0 leading-relaxed">
                  Look at the 5-step path on the right. If <strong>Home Router</strong> is green while{" "}
                  <strong>ISP Line</strong> turns yellow or red, the problem is outside your home.
                  Click any step for plain-English advice.
                </p>
              </div>
            </li>

            <li className="lp-sunken p-3.5 flex items-start gap-3">
              <span className="lp-icon-bubble lp-icon-bubble-dark shrink-0">
                <PinIcon size={17} />
              </span>
              <div className="flex flex-col gap-1 min-w-0">
                <h3 className="text-sm font-semibold text-ink m-0">
                  2. Read the speed delay graph & bookmark freezes
                </h3>
                <p className="text-xs text-ink-2 m-0 leading-relaxed">
                  In the dark graph, <strong>lower lines mean faster internet</strong> and tall spikes
                  mean lag. Red bands mark dropouts. Whenever a call or game freezes, click{" "}
                  <strong>I felt a lag</strong> to pin that exact second on the chart.
                </p>
              </div>
            </li>

            <li className="lp-sunken p-3.5 flex items-start gap-3">
              <span className="lp-icon-bubble shrink-0">
                <DocumentIcon size={17} />
              </span>
              <div className="flex flex-col gap-1 min-w-0">
                <h3 className="text-sm font-semibold text-ink m-0">
                  3. Export tamper-proof ISP evidence
                </h3>
                <p className="text-xs text-ink-2 m-0 leading-relaxed">
                  Click <strong>Export ISP report</strong> to generate a printable A4 PDF, raw CSV,
                  and ready-to-paste support script with your personal IP addresses masked by default.
                </p>
              </div>
            </li>
          </ol>

          <div className="flex justify-end pt-1">
            <button type="button" className="lp-btn lp-btn-primary pressable" onClick={onClose}>
              Got it
            </button>
          </div>
        </div>
      </div>
    </dialog>
  );
}
