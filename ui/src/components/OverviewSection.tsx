import type { ReactNode } from "react";
import { CaretDownIcon, CaretRightIcon } from "./Icons";

export interface OverviewSectionProps {
  id: string;
  title: string;
  summary: ReactNode;
  open: boolean;
  onToggle: () => void;
  children: ReactNode;
}

/** Hairline-divided progressive disclosure band for the Overview workspace. */
export function OverviewSection({
  id,
  title,
  summary,
  open,
  onToggle,
  children,
}: OverviewSectionProps) {
  const panelId = `${id}-panel`;
  const headingId = `${id}-heading`;

  return (
    <section className="lp-disclosure" aria-labelledby={headingId}>
      <button
        type="button"
        className="lp-disclosure-trigger"
        aria-expanded={open}
        aria-controls={panelId}
        onClick={onToggle}
      >
        <div className="lp-disclosure-head">
          <h2 id={headingId} className="lp-disclosure-title">
            {title}
          </h2>
          {!open && <div className="lp-disclosure-summary">{summary}</div>}
        </div>
        <span className="lp-disclosure-action" aria-hidden="true">
          <span>{open ? "Hide" : "Show"}</span>
          {open ? <CaretDownIcon size={14} /> : <CaretRightIcon size={14} />}
        </span>
      </button>

      {open && (
        <div id={panelId} className="lp-disclosure-body">
          {children}
        </div>
      )}
    </section>
  );
}
