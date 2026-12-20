export interface IconProps {
  size?: number;
  className?: string;
}

/** Circular bubbly Lineproof brand mark in obsidian black, pure white, and vivid emerald. */
export function LineproofMark({ size = 30, className }: IconProps) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 32 32"
      fill="none"
      aria-hidden="true"
      className={className}
    >
      <circle cx="16" cy="16" r="15.2" fill="#181a19" stroke="rgba(255,255,255,0.16)" strokeWidth="1.4" />
      <path
        d="M6.2 18.2 C9.4 18.2 10.3 11 13.8 11 C17.3 11 17.5 21 21 21 C23.2 21 24.1 16.8 25.8 16.8"
        stroke="#ffffff"
        strokeWidth="2.6"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <circle cx="13.8" cy="11" r="3.6" fill="#181a19" />
      <circle cx="13.8" cy="11" r="2.5" fill="#4ade80" />
      <circle cx="13" cy="10.2" r="0.65" fill="#ffffff" />
    </svg>
  );
}

/** 2x2 bubbly circle grid for Overview navigation. */
export function OverviewIcon({ size = 18, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <circle cx="7.5" cy="7.5" r="3.6" fill="currentColor" fillOpacity="0.2" stroke="currentColor" strokeWidth="2" />
      <circle cx="16.5" cy="7.5" r="3.6" fill="currentColor" stroke="currentColor" strokeWidth="2" />
      <circle cx="7.5" cy="16.5" r="3.6" fill="currentColor" fillOpacity="0.2" stroke="currentColor" strokeWidth="2" />
      <circle cx="16.5" cy="16.5" r="3.6" fill="currentColor" fillOpacity="0.2" stroke="currentColor" strokeWidth="2" />
    </svg>
  );
}

/** Circular pulse bubble for Logs & Proof and Stability. */
export function ActivityIcon({ size = 18, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <circle cx="12" cy="12" r="9.2" fill="currentColor" fillOpacity="0.16" stroke="currentColor" strokeWidth="2" />
      <path
        d="M6.4 13 C8.2 13 8.9 8.8 11 8.8 C13.1 8.8 13.3 15.2 15.2 15.2 C16.4 15.2 16.9 12.4 17.8 12.4"
        stroke="currentColor"
        strokeWidth="2.1"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

/** Stacked pill-rounded capsules with circular beads for Devices / Monitor Source. */
export function ServerIcon({ size = 18, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <rect x="3.2" y="4" width="17.6" height="6.8" rx="3.4" fill="currentColor" fillOpacity="0.18" stroke="currentColor" strokeWidth="2" />
      <rect x="3.2" y="13.2" width="17.6" height="6.8" rx="3.4" fill="currentColor" fillOpacity="0.18" stroke="currentColor" strokeWidth="2" />
      <circle cx="7.5" cy="7.4" r="1.25" fill="currentColor" />
      <circle cx="7.5" cy="16.6" r="1.25" fill="currentColor" />
      <path d="M11.5 7.4h5.3M11.5 16.6h5.3" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
    </svg>
  );
}

/** Bubbly circular speed dial for Internet Ping. */
export function GaugeIcon({ size = 18, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <circle cx="12" cy="12" r="9.2" fill="currentColor" fillOpacity="0.16" stroke="currentColor" strokeWidth="2" />
      <path
        d="M7.6 15.6 A5.6 5.6 0 1 1 16.4 15.6"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
        strokeOpacity="0.55"
      />
      <path d="M12 13 L15.4 9.2" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" />
      <circle cx="12" cy="13.2" r="2.1" fill="currentColor" />
    </svg>
  );
}

/** Plump circular reliability ring with smooth checkmark for Uptime. */
export function TrendIcon({ size = 18, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <circle cx="12" cy="12" r="9.2" fill="currentColor" fillOpacity="0.16" stroke="currentColor" strokeWidth="2" />
      <path
        d="M8.3 12.4 L10.9 15 L16 9.4"
        stroke="currentColor"
        strokeWidth="2.3"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

/** Three connected round bubble nodes on a smooth curve for Connection Checkpoints. */
export function PathIcon({ size = 18, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <path
        d="M8.2 7.5 H14.5 C16.8 7.5 16.8 12 14.5 12 H9.5 C7.2 12 7.2 16.5 9.5 16.5 H15.8"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
      />
      <circle cx="6.2" cy="7.5" r="2.6" fill="currentColor" fillOpacity="0.24" stroke="currentColor" strokeWidth="2" />
      <circle cx="17.8" cy="16.5" r="2.6" fill="currentColor" stroke="currentColor" strokeWidth="2" />
    </svg>
  );
}

/** Bubbly rounded laptop screen with pill base for Your Device. */
export function DeviceIcon({ size = 17, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <rect x="4" y="4.8" width="16" height="11.2" rx="4.2" fill="currentColor" fillOpacity="0.18" stroke="currentColor" strokeWidth="2" />
      <circle cx="12" cy="10.4" r="1.7" fill="currentColor" />
      <path d="M6.8 19.2 H17.2" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" />
    </svg>
  );
}

/** Plump pill router with bubbly circular signal arcs for Home Router. */
export function RouterIcon({ size = 17, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <rect x="3.5" y="13.2" width="17" height="6.6" rx="3.3" fill="currentColor" fillOpacity="0.18" stroke="currentColor" strokeWidth="2" />
      <circle cx="7.6" cy="16.5" r="1.2" fill="currentColor" />
      <circle cx="11.2" cy="16.5" r="1.2" fill="currentColor" fillOpacity="0.45" />
      <path d="M9.2 9.8 A4.2 4.2 0 0 1 14.8 9.8" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
      <path d="M6.8 7.2 A7.5 7.5 0 0 1 17.2 7.2" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
    </svg>
  );
}

/** Circular hub bubble with twin satellite nodes for ISP Entry Line. */
export function IspLineIcon({ size = 17, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <circle cx="12" cy="12" r="3.4" fill="currentColor" fillOpacity="0.22" stroke="currentColor" strokeWidth="2" />
      <path d="M5.5 16.5 A8 8 0 0 1 5.5 7.5" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
      <path d="M18.5 7.5 A8 8 0 0 1 18.5 16.5" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
      <circle cx="12" cy="4.2" r="1.4" fill="currentColor" />
      <circle cx="12" cy="19.8" r="1.4" fill="currentColor" />
    </svg>
  );
}

/** Bubbly circular globe with soft curved meridians for Global Internet. */
export function InternetIcon({ size = 17, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <circle cx="12" cy="12" r="9" fill="currentColor" fillOpacity="0.16" stroke="currentColor" strokeWidth="2" />
      <ellipse cx="12" cy="12" rx="4" ry="9" stroke="currentColor" strokeWidth="1.9" />
      <path d="M3.6 12 H20.4" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" />
    </svg>
  );
}

/** Plump circular magnifier bubble for Site Lookup (DNS). */
export function DnsIcon({ size = 17, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <circle cx="10.6" cy="10.6" r="6.4" fill="currentColor" fillOpacity="0.18" stroke="currentColor" strokeWidth="2.1" />
      <circle cx="9.2" cy="9.2" r="1.3" fill="currentColor" fillOpacity="0.55" />
      <path d="M15.4 15.4 L20 20" stroke="currentColor" strokeWidth="2.6" strokeLinecap="round" />
    </svg>
  );
}

/** Bubbly pill camera with round lens dot for Video Calls. */
export function VideoIcon({ size = 18, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <rect x="3" y="6.2" width="12.6" height="11.6" rx="4.4" fill="currentColor" fillOpacity="0.18" stroke="currentColor" strokeWidth="2" />
      <circle cx="8.4" cy="12" r="1.9" fill="currentColor" />
      <path
        d="M15.6 10.2 L19.6 8 C20.5 7.5 21.4 8.2 21.4 9.2 V14.8 C21.4 15.8 20.5 16.5 19.6 16 L15.6 13.8 Z"
        fill="currentColor"
        fillOpacity="0.22"
        stroke="currentColor"
        strokeWidth="1.9"
        strokeLinejoin="round"
      />
    </svg>
  );
}

/** Plump circular-ended pill controller with bubble buttons for Gaming. */
export function GamepadIcon({ size = 18, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <rect x="2.6" y="6.8" width="18.8" height="10.4" rx="5.2" fill="currentColor" fillOpacity="0.18" stroke="currentColor" strokeWidth="2" />
      <path d="M7.8 10.3 V13.7 M6.1 12 H9.5" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
      <circle cx="15.2" cy="10.8" r="1.25" fill="currentColor" />
      <circle cx="17.5" cy="13.2" r="1.25" fill="currentColor" />
    </svg>
  );
}

/** Full bubbly circle with softly rounded play pebble for Streaming. */
export function PlayIcon({ size = 18, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <circle cx="12" cy="12" r="9.2" fill="currentColor" fillOpacity="0.18" stroke="currentColor" strokeWidth="2" />
      <path
        d="M10.4 8.8 C10.4 8.2 11.1 7.8 11.6 8.2 L16.2 11.3 C16.7 11.6 16.7 12.4 16.2 12.7 L11.6 15.8 C11.1 16.2 10.4 15.8 10.4 15.2 Z"
        fill="currentColor"
      />
    </svg>
  );
}

/** Bubbly circular compass/world bubble for Browsing. */
export function GlobeIcon({ size = 18, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <circle cx="12" cy="12" r="9.2" fill="currentColor" fillOpacity="0.18" stroke="currentColor" strokeWidth="2" />
      <path
        d="M14.8 9.2 L13.4 13.4 L9.2 14.8 L10.6 10.6 Z"
        fill="currentColor"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinejoin="round"
      />
    </svg>
  );
}

/** Plump bubbly drop-pin with round inner bubble for Bookmark Lag. */
export function PinIcon({ size = 17, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <path
        d="M12 21 C12 21 18.4 15.2 18.4 10.2 A6.4 6.4 0 1 0 5.6 10.2 C5.6 15.2 12 21 12 21 Z"
        fill="currentColor"
        fillOpacity="0.2"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinejoin="round"
      />
      <circle cx="12" cy="10.2" r="2.4" fill="currentColor" />
    </svg>
  );
}

/** Rounded bubbly report card with pill lines and circular seal for Export ISP Report. */
export function DocumentIcon({ size = 17, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <rect x="4.6" y="3.2" width="14.8" height="17.6" rx="4.4" fill="currentColor" fillOpacity="0.18" stroke="currentColor" strokeWidth="2" />
      <path d="M8.5 8.6 H15.5 M8.5 12.2 H13.8" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
      <circle cx="14.5" cy="16.2" r="1.7" fill="currentColor" />
    </svg>
  );
}

/** Plump circular question bubble for How It Works guide. */
export function HelpIcon({ size = 17, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <circle cx="12" cy="12" r="9.2" fill="currentColor" fillOpacity="0.16" stroke="currentColor" strokeWidth="2" />
      <path
        d="M9.7 9.4 C9.7 8 10.8 7.2 12.1 7.2 C13.5 7.2 14.5 8 14.5 9.2 C14.5 10.4 13.6 11 12.6 11.5 C12.1 11.8 12 12.2 12 12.8"
        stroke="currentColor"
        strokeWidth="2.1"
        strokeLinecap="round"
      />
      <circle cx="12" cy="16.2" r="1.25" fill="currentColor" />
    </svg>
  );
}

/** Filled plump circle check for healthy status. */
export function CheckCircleIcon({ size = 16, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <circle cx="12" cy="12" r="9.8" fill="currentColor" />
      <path
        d="M8.2 12.3 L10.8 14.9 L16 9.3"
        stroke="#ffffff"
        strokeWidth="2.4"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

/** Softly rounded bubbly warning badge (distinct non-circular silhouette for accessibility). */
export function AlertTriangleIcon({ size = 16, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <path
        d="M9.6 4.4 C10.7 2.5 13.3 2.5 14.4 4.4 L21 15.8 C22.1 17.7 20.8 20.1 18.6 20.1 H5.4 C3.2 20.1 1.9 17.7 3 15.8 Z"
        fill="currentColor"
      />
      <path d="M12 8.7 V13" stroke="#ffffff" strokeWidth="2.4" strokeLinecap="round" />
      <circle cx="12" cy="16.4" r="1.35" fill="#ffffff" />
    </svg>
  );
}

/** Filled plump circle cross for fault status. */
export function XCircleIcon({ size = 16, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <circle cx="12" cy="12" r="9.8" fill="currentColor" />
      <path d="M9 9 L15 15 M15 9 L9 15" stroke="#ffffff" strokeWidth="2.4" strokeLinecap="round" />
    </svg>
  );
}

/** Soft circular-shouldered bubbly shield for ledger integrity and privacy redaction. */
export function ShieldIcon({ size = 18, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <path
        d="M12 3.2 C15.2 4.8 18 5.2 19.4 5.5 V11.5 C19.4 16.2 16 19.6 12 21 C8 19.6 4.6 16.2 4.6 11.5 V5.5 C6 5.2 8.8 4.8 12 3.2 Z"
        fill="currentColor"
        fillOpacity="0.18"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinejoin="round"
      />
      <path d="M9 12.2 L11.1 14.3 L15.4 9.8" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

/** Plump circular refresh arc. */
export function RefreshIcon({ size = 16, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <path
        d="M19.4 12 A7.4 7.4 0 1 1 17.2 6.8"
        stroke="currentColor"
        strokeWidth="2.2"
        strokeLinecap="round"
      />
      <path
        d="M17.6 3.8 V7.6 H13.8"
        stroke="currentColor"
        strokeWidth="2.2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

/** Bubbly overlapping rounded copy cards. */
export function CopyIcon({ size = 16, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <rect x="8.2" y="8.2" width="12" height="12" rx="4" fill="currentColor" fillOpacity="0.2" stroke="currentColor" strokeWidth="2" />
      <path d="M5.8 15.4 H5.4 A2.6 2.6 0 0 1 2.8 12.8 V5.4 A2.6 2.6 0 0 1 5.4 2.8 H12.8 A2.6 2.6 0 0 1 15.4 5.4 V5.8" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
    </svg>
  );
}

/** Bubbly circle download icon. */
export function DownloadIcon({ size = 16, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <circle cx="12" cy="12" r="9.2" fill="currentColor" fillOpacity="0.16" stroke="currentColor" strokeWidth="2" />
      <path d="M12 7.4 V14.6 M9.2 12.2 L12 15 L14.8 12.2" stroke="currentColor" strokeWidth="2.1" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

/** Plump pill-rounded printer with circular indicator dot. */
export function PrinterIcon({ size = 16, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <rect x="3.5" y="8.8" width="17" height="8.2" rx="3.8" fill="currentColor" fillOpacity="0.18" stroke="currentColor" strokeWidth="2" />
      <path d="M7.5 8.8 V5.8 A2 2 0 0 1 9.5 3.8 H14.5 A2 2 0 0 1 16.5 5.8 V8.8" stroke="currentColor" strokeWidth="2" />
      <rect x="7.5" y="14.2" width="9" height="6" rx="2.2" fill="currentColor" fillOpacity="0.12" stroke="currentColor" strokeWidth="2" />
      <circle cx="16.8" cy="12.2" r="1.1" fill="currentColor" />
    </svg>
  );
}

/** Smooth rounded close cross. */
export function CloseIcon({ size = 17, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <path d="M7 7 L17 17 M17 7 L7 17" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" />
    </svg>
  );
}

/** Soft rounded right chevron. */
export function CaretRightIcon({ size = 14, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <path d="M9.5 6.8 L15 12 L9.5 17.2" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

/** Soft rounded down chevron. */
export function CaretDownIcon({ size = 14, className }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true" className={className}>
      <path d="M6.8 9.5 L12 15 L17.2 9.5" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}
