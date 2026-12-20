import { useCallback, useEffect, useId, useRef, useState } from "react";
import type { FormEvent, MouseEvent, RefObject } from "react";
import type { DossierRequest, DossierResponse, TimeWindow } from "../types/api";
import { formatWindow, truncateHash } from "../lib/format";
import {
  CheckCircleIcon,
  CloseIcon,
  CopyIcon,
  DocumentIcon,
  DownloadIcon,
  PrinterIcon,
  RefreshIcon,
  ShieldIcon,
} from "./Icons";

const WINDOW_OPTIONS: TimeWindow[] = ["1h", "24h", "7d", "30d"];

function downloadTextArtifact(content: string, mimeType: string, filename: string) {
  const blob = new Blob([content], { type: mimeType });
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  link.rel = "noopener";
  document.body.appendChild(link);
  link.click();
  link.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export interface DossierSheetProps {
  open: boolean;
  initialWindow: TimeWindow;
  onClose: () => void;
  onGenerate: (req: DossierRequest, signal?: AbortSignal) => Promise<DossierResponse>;
  triggerRef?: RefObject<HTMLButtonElement | null>;
}

/** Accountability dossier sheet with redaction toggle, proration calculator, and exports. */
export function DossierSheet({
  open,
  initialWindow,
  onClose,
  onGenerate,
  triggerRef,
}: DossierSheetProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const feeId = useId();
  const currencyId = useId();
  const ispNameId = useId();
  const wasOpenRef = useRef(false);
  const copyTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const activeGenControllerRef = useRef<AbortController | null>(null);
  const requestSeqRef = useRef(0);

  const [windowRange, setWindowRange] = useState<TimeWindow>(initialWindow);
  const [redact, setRedact] = useState(true);
  const [monthlyFeeText, setMonthlyFeeText] = useState("");
  const [currency, setCurrency] = useState("USD");
  const [ispName, setIspName] = useState("");
  const [dossier, setDossier] = useState<DossierResponse | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  const buildRequest = useCallback(
    (
      nextWindow: TimeWindow,
      nextRedact: boolean,
      feeRaw: string,
      currencyRaw: string,
      ispRaw: string,
    ): { ok: true; req: DossierRequest } | { ok: false; error: string } => {
      const trimmedFee = feeRaw.trim();
      let monthlyFee: number | null = null;
      if (trimmedFee !== "") {
        const parsed = Number(trimmedFee);
        if (!Number.isFinite(parsed) || parsed < 0) {
          return { ok: false, error: "Monthly fee must be a finite non-negative number." };
        }
        monthlyFee = parsed;
      }
      const trimmedCurrency = currencyRaw.trim();
      if (trimmedCurrency.length > 8) {
        return { ok: false, error: "Currency code must be at most 8 characters." };
      }
      const trimmedIsp = ispRaw.trim();
      if (trimmedIsp.length > 120) {
        return { ok: false, error: "ISP name must be at most 120 characters." };
      }
      return {
        ok: true,
        req: {
          window: nextWindow,
          redact: nextRedact,
          monthly_fee: monthlyFee,
          currency: trimmedCurrency.length > 0 ? trimmedCurrency : null,
          isp_name: trimmedIsp.length > 0 ? trimmedIsp : null,
        },
      };
    },
    [],
  );

  const runGenerate = useCallback(
    async (
      nextWindow: TimeWindow,
      nextRedact: boolean,
      feeRaw: string,
      currencyRaw: string,
      ispRaw: string,
    ) => {
      const built = buildRequest(nextWindow, nextRedact, feeRaw, currencyRaw, ispRaw);
      if (!built.ok) {
        setError(built.error);
        return;
      }
      activeGenControllerRef.current?.abort();
      const controller = new AbortController();
      activeGenControllerRef.current = controller;
      const reqId = ++requestSeqRef.current;

      setError(null);
      setLoading(true);
      try {
        const result = await onGenerate(built.req, controller.signal);
        if (!controller.signal.aborted && requestSeqRef.current === reqId) {
          setDossier(result);
        }
      } catch (err) {
        if (!controller.signal.aborted && requestSeqRef.current === reqId) {
          setError(err instanceof Error ? err.message : "Could not generate dossier.");
        }
      } finally {
        if (requestSeqRef.current === reqId) {
          setLoading(false);
        }
      }
    },
    [buildRequest, onGenerate],
  );

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) {
      return;
    }
    if (open) {
      wasOpenRef.current = true;
      setWindowRange(initialWindow);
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
  }, [open, initialWindow, triggerRef]);

  useEffect(() => {
    if (!open) {
      return;
    }
    void runGenerate(initialWindow, redact, monthlyFeeText, currency, ispName);
    return () => {
      activeGenControllerRef.current?.abort();
      activeGenControllerRef.current = null;
    };
    // Only auto-refresh when sheet opens; window/redaction handlers trigger explicit updates.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  useEffect(() => {
    return () => {
      activeGenControllerRef.current?.abort();
      if (copyTimerRef.current !== null) {
        clearTimeout(copyTimerRef.current);
      }
    };
  }, []);

  function handleWindowChange(next: TimeWindow) {
    setWindowRange(next);
    void runGenerate(next, redact, monthlyFeeText, currency, ispName);
  }

  function handleRedactToggle() {
    const next = !redact;
    setRedact(next);
    void runGenerate(windowRange, next, monthlyFeeText, currency, ispName);
  }

  function handleBackdropClick(event: MouseEvent<HTMLDialogElement>) {
    if (event.target === dialogRef.current) {
      onClose();
    }
  }

  async function handleCopyScript() {
    if (!dossier?.support_script) {
      return;
    }
    try {
      await navigator.clipboard.writeText(dossier.support_script);
      setCopied(true);
      if (copyTimerRef.current !== null) {
        clearTimeout(copyTimerRef.current);
      }
      copyTimerRef.current = setTimeout(() => setCopied(false), 2000);
    } catch {
      setError("Clipboard access denied. Select and copy the script manually.");
    }
  }

  function handleProrationSubmit(event: FormEvent) {
    event.preventDefault();
    void runGenerate(windowRange, redact, monthlyFeeText, currency, ispName);
  }

  function handlePrintDossier() {
    if (!dossier) {
      return;
    }
    const iframe = document.createElement("iframe");
    iframe.setAttribute("aria-hidden", "true");
    iframe.setAttribute("sandbox", "allow-same-origin allow-modals");
    iframe.style.position = "fixed";
    iframe.style.right = "0";
    iframe.style.bottom = "0";
    iframe.style.width = "0";
    iframe.style.height = "0";
    iframe.style.border = "0";
    document.body.appendChild(iframe);

    const cleanup = () => {
      window.setTimeout(() => iframe.remove(), 500);
    };
    iframe.onload = () => {
      try {
        const win = iframe.contentWindow;
        if (!win) {
          setError("Could not open print preview. Download the A4 HTML/PDF file instead.");
          cleanup();
          return;
        }
        win.addEventListener("afterprint", cleanup, { once: true });
        win.focus();
        win.print();
        cleanup();
      } catch {
        setError("Print preview unavailable. Download the A4 HTML/PDF file instead.");
        cleanup();
      }
    };
    iframe.srcdoc = dossier.html;
  }

  const stamp = dossier ? `${dossier.window}-${dossier.redacted ? "redacted" : "full"}` : "draft";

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
              <DocumentIcon size={17} />
            </span>
            <span>Export ISP report</span>
          </h2>
          <button
            type="button"
            className="lp-btn lp-btn-quiet pressable"
            onClick={onClose}
            aria-label="Close dossier"
          >
            <CloseIcon size={18} />
          </button>
        </div>

        <div className="sheet-body flex flex-col gap-4">
          <p className="text-xs text-ink-2 m-0 leading-relaxed">
            Creates an offline printable PDF, raw CSV log, and ready-to-paste support message proving
            whether drops came from your ISP. Personal IPs are hidden when Privacy redaction is on.
          </p>
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="lp-segmented" role="group" aria-label="Dossier time window">
              {WINDOW_OPTIONS.map((option) => (
                <button
                  key={option}
                  type="button"
                  className="lp-seg-btn pressable"
                  aria-pressed={windowRange === option}
                  onClick={() => handleWindowChange(option)}
                >
                  {formatWindow(option)}
                </button>
              ))}
            </div>

            <button
              type="button"
              role="switch"
              aria-checked={redact}
              className="lp-switch pressable"
              onClick={handleRedactToggle}
            >
              <ShieldIcon size={16} />
              <span>Privacy redaction</span>
              <span className="lp-switch-track" aria-hidden="true">
                <span className="lp-switch-thumb" />
              </span>
            </button>
          </div>

          <form className="lp-sunken p-4 flex flex-col gap-3" noValidate onSubmit={handleProrationSubmit}>
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h3 className="text-sm font-semibold text-ink m-0">Bill proration</h3>
            </div>
            <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
              <div className="flex flex-col gap-1">
                <label htmlFor={feeId} className="text-xs font-medium text-ink-muted">
                  Monthly fee
                </label>
                <input
                  id={feeId}
                  type="number"
                  min="0"
                  step="0.01"
                  inputMode="decimal"
                  className="lp-input tabular-nums"
                  value={monthlyFeeText}
                  onChange={(event) => setMonthlyFeeText(event.target.value)}
                  placeholder="79.99"
                />
              </div>
              <div className="flex flex-col gap-1">
                <label htmlFor={currencyId} className="text-xs font-medium text-ink-muted">
                  Currency
                </label>
                <input
                  id={currencyId}
                  type="text"
                  maxLength={8}
                  className="lp-input"
                  value={currency}
                  onChange={(event) => setCurrency(event.target.value)}
                  placeholder="USD"
                />
              </div>
              <div className="flex flex-col gap-1">
                <label htmlFor={ispNameId} className="text-xs font-medium text-ink-muted">
                  ISP name
                </label>
                <input
                  id={ispNameId}
                  type="text"
                  maxLength={120}
                  className="lp-input"
                  value={ispName}
                  onChange={(event) => setIspName(event.target.value)}
                  placeholder="Example Fiber ISP"
                />
              </div>
            </div>

            <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
              {dossier?.proration ? (
                <p className="text-sm text-ink m-0 tabular-nums">
                  Estimated credit:{" "}
                  <strong>
                    {dossier.proration.currency} {dossier.proration.estimated_credit.toFixed(2)}
                  </strong>{" "}
                  <span className="text-xs text-ink-muted">
                    ({dossier.proration.isp_downtime_hours.toFixed(2)}h ISP-side downtime)
                  </span>
                </p>
              ) : (
                <span />
              )}
              <button
                type="submit"
                className="lp-btn pressable"
              >
                <RefreshIcon size={16} />
                <span>{loading ? "Refreshing..." : "Refresh dossier"}</span>
              </button>
            </div>
          </form>

          {error && (
            <p role="alert" className="text-sm text-danger m-0">
              {error}
            </p>
          )}

          <div className="lp-script-box p-4 flex flex-col gap-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="text-sm font-medium text-stage-ink">ISP escalation script</span>
              <button
                type="button"
                className="lp-btn lp-btn-stage pressable"
                onClick={() => void handleCopyScript()}
                disabled={!dossier}
              >
                {copied ? <CheckCircleIcon size={16} /> : <CopyIcon size={16} />}
                <span>{copied ? "Copied" : "Copy script"}</span>
              </button>
            </div>
            <pre
              className="m-0 font-mono text-xs leading-relaxed text-stage-ink whitespace-pre-wrap break-words"
              data-selectable="true"
            >
              {dossier ? dossier.support_script : loading ? "Preparing dossier..." : "No dossier loaded."}
            </pre>
            {dossier && (
              <div
                className="text-xs font-mono text-stage-muted border-t border-white/10 pt-2 tabular-nums"
                data-selectable="true"
              >
                Ledger fingerprint: {truncateHash(dossier.ledger_fingerprint)}
              </div>
            )}
          </div>

          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              className="lp-btn lp-btn-primary pressable"
              disabled={!dossier}
              onClick={handlePrintDossier}
            >
              <PrinterIcon size={16} />
              <span>Print / Save PDF</span>
            </button>
            <button
              type="button"
              className="lp-btn pressable"
              disabled={!dossier}
              onClick={() =>
                dossier &&
                downloadTextArtifact(
                  dossier.html,
                  "text/html;charset=utf-8",
                  `lineproof-dossier-${stamp}.html`,
                )
              }
            >
              <DownloadIcon size={16} />
              <span>Download A4 HTML/PDF</span>
            </button>
            <button
              type="button"
              className="lp-btn pressable"
              disabled={!dossier}
              onClick={() =>
                dossier &&
                downloadTextArtifact(
                  dossier.csv,
                  "text/csv;charset=utf-8",
                  `lineproof-samples-${stamp}.csv`,
                )
              }
            >
              <DownloadIcon size={16} />
              <span>Download CSV</span>
            </button>
            <button
              type="button"
              className="lp-btn pressable"
              disabled={!dossier}
              onClick={() =>
                dossier &&
                downloadTextArtifact(
                  dossier.bundle_json,
                  "application/json;charset=utf-8",
                  `lineproof-bundle-${stamp}.lineproof.json`,
                )
              }
            >
              <DownloadIcon size={16} />
              <span>Download JSON</span>
            </button>
          </div>
        </div>
      </div>
    </dialog>
  );
}
