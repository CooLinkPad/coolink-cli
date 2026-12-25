export type GamepadButtonKey =
  | "A"
  | "B"
  | "X"
  | "Y"
  | "LB"
  | "RB"
  | "Start"
  | "Select"
  | "L3"
  | "R3"
  | "up"
  | "down"
  | "left"
  | "right";

export interface GamepadButtons {
  A: boolean;
  B: boolean;
  X: boolean;
  Y: boolean;
  LB: boolean;
  RB: boolean;
  Start: boolean;
  Select: boolean;
  L3: boolean;
  R3: boolean;
  up: boolean;
  down: boolean;
  left: boolean;
  right: boolean;
}

export interface GamepadAxes {
  leftX: number;
  leftY: number;
  rightX: number;
  rightY: number;
}

export interface GamepadTriggers {
  left: number;
  right: number;
}

export interface GamepadState {
  sequence: number;
  buttons: GamepadButtons;
  axes: GamepadAxes;
  triggers: GamepadTriggers;
}

export interface GamepadStatus {
  connected: boolean;
  driverName: string;
  playerSlot: number | null;
  lastSequence: number | null;
  activeInput: boolean;
  watchdogTimeoutMs: number;
  watchdogReleases: number;
}

export interface DriverDiagnostic {
  available: boolean;
  driverName: string;
  message: string;
}

export type ApplyOutcome = "applied" | "ignoredStale";

export type InteractionMode = "hold" | "pulse" | "lock";

export type FocusDelaySeconds = 0 | 3 | 5;

export interface ActiveMacroState {
  id: string;
  label: string;
  phase: "countdown" | "running";
  countdownRemaining: number;
  stepLabel: string;
  progress: number;
}

export const INITIAL_GAMEPAD_STATUS: GamepadStatus = {
  connected: false,
  driverName: "vigem-x360",
  playerSlot: null,
  lastSequence: null,
  activeInput: false,
  watchdogTimeoutMs: 400,
  watchdogReleases: 0,
};

export function createNeutralButtons(): GamepadButtons {
  return {
    A: false,
    B: false,
    X: false,
    Y: false,
    LB: false,
    RB: false,
    Start: false,
    Select: false,
    L3: false,
    R3: false,
    up: false,
    down: false,
    left: false,
    right: false,
  };
}

export function createNeutralGamepadState(sequence = 0): GamepadState {
  return {
    sequence,
    buttons: createNeutralButtons(),
    axes: {
      leftX: 0,
      leftY: 0,
      rightX: 0,
      rightY: 0,
    },
    triggers: {
      left: 0,
      right: 0,
    },
  };
}

export function cloneGamepadState(
  state: GamepadState,
  sequence = state.sequence,
): GamepadState {
  return {
    sequence,
    buttons: { ...state.buttons },
    axes: { ...state.axes },
    triggers: { ...state.triggers },
  };
}

export function isNeutralGamepadState(state: GamepadState): boolean {
  const anyButton = Object.values(state.buttons).some(Boolean);
  if (anyButton) {
    return false;
  }
  const { leftX, leftY, rightX, rightY } = state.axes;
  const { left, right } = state.triggers;
  return (
    Math.abs(leftX) < 0.001 &&
    Math.abs(leftY) < 0.001 &&
    Math.abs(rightX) < 0.001 &&
    Math.abs(rightY) < 0.001 &&
    left < 0.001 &&
    right < 0.001
  );
}

export function clampAxis(value: number): number {
  if (!Number.isFinite(value)) {
    return 0;
  }
  const clamped = Math.max(-1, Math.min(1, value));
  return Math.abs(clamped) < 0.005 ? 0 : Number(clamped.toFixed(3));
}

export function clampTrigger(value: number): number {
  if (!Number.isFinite(value)) {
    return 0;
  }
  const clamped = Math.max(0, Math.min(1, value));
  return clamped < 0.005 ? 0 : Number(clamped.toFixed(3));
}
