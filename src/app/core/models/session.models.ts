export interface NetworkStatus {
  provider: string;
  installed: boolean;
  connected: boolean;
  backendState: string | null;
  ipv4: string | null;
  lanIpv4: string | null;
  dnsName: string | null;
  suggestedHttpsUrl: string | null;
  suggestedLanUrl: string | null;
  message: string;
}

export type SessionStatus =
  | "waiting_guest"
  | "pending_approval"
  | "active"
  | "closed";

export interface PendingGuestInfo {
  clientId: string;
  name: string;
  requestedAt: number;
}

export interface ApprovedGuestInfo {
  clientId: string;
  name: string;
  approvedAt: number;
}

export interface PublicSessionView {
  sessionId: string;
  inviteCode: string;
  hostName: string;
  gameTitle: string;
  hostOnline: boolean;
  maxGuests: 1;
  status: SessionStatus;
  createdAt: number;
  expiresAt: number;
  pendingGuest: PendingGuestInfo | null;
  approvedGuest: ApprovedGuestInfo | null;
}

export interface ApiHealthResponse {
  status: "ok";
  service: string;
  wsPath: string;
  activeConnections: number;
  activeSessions: number;
  timestamp: number;
}
