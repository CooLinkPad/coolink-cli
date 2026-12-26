export interface CoLinkConfig {
  resolution: "480p" | "720p" | "1080p";
  fps: 30 | 60;
  bitrateMbps: number;
  audioEnabled: boolean;
  captureCursor: boolean;
}

export interface CaptureTarget {
  id: string;
  kind: "monitor" | "window";
  title: string;
  processName: string | null;
  width: number;
  height: number;
  isPrimary: boolean;
}

export interface StreamingStats {
  active: boolean;
  iceState: string;
  peerState: string;
  dataChannelState: string;
  targetTitle: string;
  width: number;
  height: number;
  targetFps: number;
  actualFps: number;
  bitrateKbps: number;
  videoFramesSent: number;
  audioPacketsSent: number;
  gamepadPacketsReceived: number;
  gamepadPacketsPerSec: number;
  audioActive: boolean;
  encoderName?: string;
}

export interface WebRtcSignalEvent {
  signalType: "offer" | "answer" | "ice-candidate";
  payload: unknown;
}

export const DEFAULT_COLINK_CONFIG: CoLinkConfig = {
  resolution: "720p",
  fps: 60,
  bitrateMbps: 6,
  audioEnabled: true,
  captureCursor: false,
};

export const INITIAL_STREAMING_STATS: StreamingStats = {
  active: false,
  iceState: "new",
  peerState: "new",
  dataChannelState: "closed",
  targetTitle: "",
  width: 1280,
  height: 720,
  targetFps: 60,
  actualFps: 0,
  bitrateKbps: 0,
  videoFramesSent: 0,
  audioPacketsSent: 0,
  gamepadPacketsReceived: 0,
  gamepadPacketsPerSec: 0,
  audioActive: false,
  encoderName: "",
};
