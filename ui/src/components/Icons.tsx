import {
  ArrowClockwise,
  Broadcast,
  CaretDown,
  CaretRight,
  ChartLineUp,
  CheckCircle,
  Copy,
  Desktop,
  DownloadSimple,
  FileText,
  GameController,
  Gauge,
  Globe,
  HardDrives,
  MagnifyingGlass,
  MapPin,
  Path,
  Play,
  Printer,
  Pulse,
  ShieldCheck,
  SquaresFour,
  VideoCamera,
  Warning,
  WifiHigh,
  X,
  XCircle,
} from "@phosphor-icons/react";

export interface IconProps {
  size?: number;
  className?: string;
}

/** Geometric Lineproof brand mark in obsidian black, pure white, and vivid emerald. */
export function LineproofMark({ size = 28, className }: IconProps) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 32 32"
      fill="none"
      aria-hidden="true"
      className={className}
    >
      <rect width="32" height="32" rx="9" fill="#181a19" />
      <rect x="0.75" y="0.75" width="30.5" height="30.5" rx="8.25" stroke="rgba(255,255,255,0.12)" strokeWidth="1.5" />
      <path
        d="M5.5 19.5h5.2l3.1-7.5 3.6 10.5 3.1-5.5H26.5"
        stroke="#ffffff"
        strokeWidth="2.2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <circle cx="13.8" cy="12" r="2.8" fill="#181a19" />
      <circle cx="13.8" cy="12" r="1.9" fill="#4ade80" />
    </svg>
  );
}

export function OverviewIcon({ size = 18, className }: IconProps) {
  return <SquaresFour size={size} weight="duotone" aria-hidden="true" className={className} />;
}

export function ActivityIcon({ size = 18, className }: IconProps) {
  return <Pulse size={size} weight="duotone" aria-hidden="true" className={className} />;
}

export function ServerIcon({ size = 18, className }: IconProps) {
  return <HardDrives size={size} weight="duotone" aria-hidden="true" className={className} />;
}

export function GaugeIcon({ size = 18, className }: IconProps) {
  return <Gauge size={size} weight="duotone" aria-hidden="true" className={className} />;
}

export function TrendIcon({ size = 18, className }: IconProps) {
  return <ChartLineUp size={size} weight="duotone" aria-hidden="true" className={className} />;
}

export function PathIcon({ size = 18, className }: IconProps) {
  return <Path size={size} weight="duotone" aria-hidden="true" className={className} />;
}

export function DeviceIcon({ size = 16, className }: IconProps) {
  return <Desktop size={size} weight="duotone" aria-hidden="true" className={className} />;
}

export function RouterIcon({ size = 16, className }: IconProps) {
  return <Broadcast size={size} weight="duotone" aria-hidden="true" className={className} />;
}

export function IspLineIcon({ size = 16, className }: IconProps) {
  return <WifiHigh size={size} weight="duotone" aria-hidden="true" className={className} />;
}

export function InternetIcon({ size = 16, className }: IconProps) {
  return <Globe size={size} weight="duotone" aria-hidden="true" className={className} />;
}

export function DnsIcon({ size = 16, className }: IconProps) {
  return <MagnifyingGlass size={size} weight="duotone" aria-hidden="true" className={className} />;
}

export function VideoIcon({ size = 17, className }: IconProps) {
  return <VideoCamera size={size} weight="duotone" aria-hidden="true" className={className} />;
}

export function GamepadIcon({ size = 17, className }: IconProps) {
  return <GameController size={size} weight="duotone" aria-hidden="true" className={className} />;
}

export function PlayIcon({ size = 17, className }: IconProps) {
  return (
    <Play
      size={size}
      weight="duotone"
      aria-hidden="true"
      className={className ? `translate-x-px ${className}` : "translate-x-px"}
    />
  );
}

export function GlobeIcon({ size = 17, className }: IconProps) {
  return <Globe size={size} weight="duotone" aria-hidden="true" className={className} />;
}

export function PinIcon({ size = 16, className }: IconProps) {
  return <MapPin size={size} weight="regular" aria-hidden="true" className={className} />;
}

export function DocumentIcon({ size = 16, className }: IconProps) {
  return <FileText size={size} weight="regular" aria-hidden="true" className={className} />;
}

export function CheckCircleIcon({ size = 15, className }: IconProps) {
  return <CheckCircle size={size} weight="fill" aria-hidden="true" className={className} />;
}

export function AlertTriangleIcon({ size = 15, className }: IconProps) {
  return <Warning size={size} weight="fill" aria-hidden="true" className={className} />;
}

export function XCircleIcon({ size = 15, className }: IconProps) {
  return <XCircle size={size} weight="fill" aria-hidden="true" className={className} />;
}

export function ShieldIcon({ size = 18, className }: IconProps) {
  return <ShieldCheck size={size} weight="duotone" aria-hidden="true" className={className} />;
}

export function RefreshIcon({ size = 15, className }: IconProps) {
  return <ArrowClockwise size={size} weight="regular" aria-hidden="true" className={className} />;
}

export function CopyIcon({ size = 15, className }: IconProps) {
  return <Copy size={size} weight="regular" aria-hidden="true" className={className} />;
}

export function DownloadIcon({ size = 15, className }: IconProps) {
  return <DownloadSimple size={size} weight="regular" aria-hidden="true" className={className} />;
}

export function PrinterIcon({ size = 15, className }: IconProps) {
  return <Printer size={size} weight="regular" aria-hidden="true" className={className} />;
}

export function CloseIcon({ size = 17, className }: IconProps) {
  return <X size={size} weight="regular" aria-hidden="true" className={className} />;
}

export function CaretRightIcon({ size = 14, className }: IconProps) {
  return <CaretRight size={size} weight="bold" aria-hidden="true" className={className} />;
}

export function CaretDownIcon({ size = 14, className }: IconProps) {
  return <CaretDown size={size} weight="bold" aria-hidden="true" className={className} />;
}
