export type LogLevel = "DEBUG" | "INFO" | "SUCCESS" | "WARN" | "ERROR";

export type LogSource =
  | "RUST"
  | "DRIVER"
  | "WATCHDOG"
  | "NETWORK"
  | "STREAMING"
  | "UI";

export type LogSourceFilter = "ALL" | LogSource;

export interface AppLogEvent {
  timestampMs: number;
  source: LogSource;
  level: LogLevel;
  message: string;
  details?: unknown;
}

export interface LogEntry extends AppLogEvent {
  id: number;
}

export const LOG_LEVEL_PRIORITY: Record<LogLevel, number> = {
  DEBUG: 0,
  INFO: 1,
  SUCCESS: 2,
  WARN: 3,
  ERROR: 4,
};
