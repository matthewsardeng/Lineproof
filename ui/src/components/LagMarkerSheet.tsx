import { useEffect, useId, useRef, useState } from "react";
import type { FormEvent, MouseEvent, RefObject } from "react";
import type { CreateMomentRequest, MomentTag } from "../types/api";
import { formatMomentTag } from "../lib/format";
import { CloseIcon, PinIcon } from "./Icons";

const TAG_OPTIONS: MomentTag[] = [
  "call_froze",
  "game_lag",
  "page_hung",
  "full_drop",
  "custom",
];

const MAX_NOTE_LENGTH = 1024;

export interface LagMarkerSheetProps {
  open: boolean;
  onClose: () => void;
  onSubmit: (req: CreateMomentRequest) => Promise<void>;
  triggerRef?: RefObject<HTMLButtonElement | null>;
}

/** Native dialog sheet for bookmarking a perceived lag moment with optional note. */
export function LagMarkerSheet({
  open,
  onClose,
  onSubmit,
  triggerRef,
}: LagMarkerSheetProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const noteId = useId();
  const wasOpenRef = useRef(false);

  const [tag, setTag] = useState<MomentTag>("call_froze");
  const [note, setNote] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) {
      return;
    }
    if (open) {
      wasOpenRef.current = true;
      setError(null);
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

  function handleDismiss() {
    if (submitting) {
      return;
    }
    onClose();
  }

  function handleBackdropClick(event: MouseEvent<HTMLDialogElement>) {
    if (event.target === dialogRef.current) {
      handleDismiss();
    }
  }

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    if (submitting) {
      return;
    }
    if (note.length > MAX_NOTE_LENGTH) {
      setError(`Note must be at most ${MAX_NOTE_LENGTH} characters.`);
      return;
    }

    setError(null);
    setSubmitting(true);
    try {
      const trimmed = note.trim();
      await onSubmit({
        tag,
        note: trimmed.length > 0 ? trimmed : null,
      });
      setNote("");
      setTag("call_froze");
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not save lag moment.");
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <dialog
      ref={dialogRef}
      className="lp-dialog"
      aria-labelledby={titleId}
      onCancel={(event) => {
        event.preventDefault();
        handleDismiss();
      }}
      onClick={handleBackdropClick}
    >
      <div className="sheet-panel">
        <div className="sheet-header">
          <h2 id={titleId} className="text-lg font-semibold text-ink m-0 flex items-center gap-2.5">
            <span className="lp-icon-bubble">
              <PinIcon size={17} />
            </span>
            <span>Bookmark a lag moment</span>
          </h2>
          <button
            type="button"
            className="lp-btn lp-btn-quiet pressable"
            onClick={handleDismiss}
            aria-label="Close lag marker"
            disabled={submitting}
          >
            <CloseIcon size={18} />
          </button>
        </div>

        <form className="sheet-body flex flex-col gap-4" onSubmit={handleSubmit}>
          <p className="text-xs text-ink-2 m-0 leading-relaxed">
            Saves a timestamped pin on your graph with Lineproof's live fault verdict so you can include
            it in an ISP support report.
          </p>
          <fieldset className="border-0 p-0 m-0 flex flex-col gap-2">
            <legend className="text-sm font-medium text-ink mb-2">What happened?</legend>
            <div className="flex flex-wrap gap-2">
              {TAG_OPTIONS.map((option) => (
                <button
                  key={option}
                  type="button"
                  className="lp-tag-btn pressable"
                  aria-pressed={tag === option}
                  onClick={() => setTag(option)}
                >
                  {formatMomentTag(option)}
                </button>
              ))}
            </div>
          </fieldset>

          <div className="flex flex-col gap-2">
            <div className="flex items-center justify-between gap-2">
              <label htmlFor={noteId} className="text-sm font-medium text-ink">
                Optional note
              </label>
              <span
                className={`text-xs tabular-nums ${
                  note.length > MAX_NOTE_LENGTH ? "text-danger font-medium" : "text-ink-muted"
                }`}
              >
                {note.length}/{MAX_NOTE_LENGTH}
              </span>
            </div>
            <textarea
              id={noteId}
              className="lp-input resize-y"
              rows={3}
              value={note}
              onChange={(event) => setNote(event.target.value)}
              placeholder="Example: Video call froze for 8 seconds during screen share."
              autoComplete="off"
              disabled={submitting}
            />
          </div>

          {error && (
            <p role="alert" className="text-sm text-danger m-0">
              {error}
            </p>
          )}

          <div className="flex flex-wrap items-center justify-end gap-2">
            <button
              type="button"
              className="lp-btn pressable"
              onClick={handleDismiss}
              disabled={submitting}
            >
              Cancel
            </button>
            <button
              type="submit"
              className="lp-btn lp-btn-primary pressable"
              disabled={submitting}
            >
              <PinIcon size={16} />
              <span>{submitting ? "Saving..." : "Save lag moment"}</span>
            </button>
          </div>
        </form>
      </div>
    </dialog>
  );
}
