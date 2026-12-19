import type { SVGProps } from "react";

interface IconProps extends SVGProps<SVGSVGElement> {
  size?: number;
}

function BaseIcon({ size = 18, children, ...props }: IconProps) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.6}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
      {...props}
    >
      {children}
    </svg>
  );
}

/** Laptop/device glyph for the local endpoint layer. */
export function DeviceIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <rect x="4" y="5" width="16" height="11" rx="2" />
      <path d="M2 19h20" />
    </BaseIcon>
  );
}

/** Router hardware glyph for the LAN gateway layer. */
export function RouterIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <rect x="3" y="13" width="18" height="6" rx="2" />
      <path d="M7 13V8" />
      <path d="M17 13V8" />
      <path d="M7 16h.01" />
      <path d="M11 16h.01" />
    </BaseIcon>
  );
}

/** Access-line conduit glyph for the ISP first-hop layer. */
export function IspLineIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <path d="M4 17l5-5 4 4 7-8" />
      <path d="M15 8h5v5" />
    </BaseIcon>
  );
}

/** Globe glyph representing the upstream internet quorum. */
export function InternetIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <circle cx="12" cy="12" r="9" />
      <path d="M3 12h18" />
      <path d="M12 3a14 14 0 0 1 0 18" />
      <path d="M12 3a14 14 0 0 0 0 18" />
    </BaseIcon>
  );
}

/** Lookup glyph representing system and direct DNS resolution. */
export function DnsIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <circle cx="11" cy="11" r="6" />
      <path d="M20 20l-4.3-4.3" />
    </BaseIcon>
  );
}

/** Positive health status glyph. */
export function CheckCircleIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <circle cx="12" cy="12" r="9" />
      <path d="M8.5 12.5l2.3 2.3 4.7-5.1" />
    </BaseIcon>
  );
}

/** Warning or degraded status glyph. */
export function AlertTriangleIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <path d="M12 4l9 16H3l9-16z" />
      <path d="M12 10v4" />
      <path d="M12 17h.01" />
    </BaseIcon>
  );
}

/** Down or faulted status glyph. */
export function XCircleIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <circle cx="12" cy="12" r="9" />
      <path d="M9 9l6 6" />
      <path d="M15 9l-6 6" />
    </BaseIcon>
  );
}

/** Unknown or pending status glyph. */
export function HelpCircleIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <circle cx="12" cy="12" r="9" />
      <path d="M9.6 9.5a2.4 2.4 0 0 1 4.6.9c0 1.6-2.2 2-2.2 3.3" />
      <path d="M12 17h.01" />
    </BaseIcon>
  );
}

/** Pin glyph for user-bookmarked lag moments. */
export function PinIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <path d="M12 21s-6-5.2-6-10a6 6 0 1 1 12 0c0 4.8-6 10-6 10z" />
      <circle cx="12" cy="11" r="2.2" />
    </BaseIcon>
  );
}

/** Document glyph for dossier exports. */
export function DocumentIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <path d="M7 3h7l5 5v13a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z" />
      <path d="M14 3v5h5" />
      <path d="M9 13h6" />
      <path d="M9 17h4" />
    </BaseIcon>
  );
}

/** Sun glyph for light surface theme control. */
export function SunIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <circle cx="12" cy="12" r="4" />
      <path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" />
    </BaseIcon>
  );
}

/** Moon glyph for dark surface theme control. */
export function MoonIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <path d="M20 14.5A8.5 8.5 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z" />
    </BaseIcon>
  );
}

/** Close glyph for sheets and inline dismissals. */
export function CloseIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <path d="M6 6l12 12" />
      <path d="M18 6L6 18" />
    </BaseIcon>
  );
}

/** Copy-to-clipboard glyph. */
export function CopyIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <rect x="9" y="9" width="11" height="11" rx="2" />
      <path d="M5 15H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1" />
    </BaseIcon>
  );
}

/** Shield glyph for privacy redaction and ledger integrity. */
export function ShieldIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <path d="M12 3l7 3v5c0 5-3.1 8.4-7 10-3.9-1.6-7-5-7-10V6l7-3z" />
      <path d="M9.5 12l1.7 1.7 3.3-3.4" />
    </BaseIcon>
  );
}

/** Server node glyph for local vs remote node switching. */
export function ServerIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <rect x="3" y="4" width="18" height="6" rx="2" />
      <rect x="3" y="14" width="18" height="6" rx="2" />
      <path d="M7 7h.01" />
      <path d="M7 17h.01" />
    </BaseIcon>
  );
}

/** Download glyph for artifact export actions. */
export function DownloadIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <path d="M12 4v11" />
      <path d="M7 11l5 5 5-5" />
      <path d="M5 20h14" />
    </BaseIcon>
  );
}

/** Printer glyph for direct A4 print/PDF export. */
export function PrinterIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <path d="M6 9V3h12v6" />
      <path d="M6 18H4a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2h-2" />
      <rect x="6" y="14" width="12" height="7" />
    </BaseIcon>
  );
}

/** Refresh glyph for retry and verification actions. */
export function RefreshIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <path d="M20 11a8 8 0 1 0-2.3 5.7" />
      <path d="M20 4v7h-7" />
    </BaseIcon>
  );
}

/** Camera glyph for video call readiness. */
export function VideoIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <rect x="3" y="7" width="13" height="10" rx="2" />
      <path d="M16 10l5-3v10l-5-3" />
    </BaseIcon>
  );
}

/** Controller glyph for gaming readiness. */
export function GamepadIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <rect x="3" y="7" width="18" height="10" rx="5" />
      <path d="M8 10v4" />
      <path d="M6 12h4" />
      <path d="M16 11h.01" />
      <path d="M18 13h.01" />
    </BaseIcon>
  );
}

/** Play glyph for streaming readiness. */
export function PlayIcon(props: IconProps) {
  return (
    <BaseIcon {...props}>
      <polygon points="6,4 20,12 6,20" />
    </BaseIcon>
  );
}

/** Compass/browser glyph for web browsing readiness. */
export function GlobeIcon(props: IconProps) {
  return <InternetIcon {...props} />;
}
