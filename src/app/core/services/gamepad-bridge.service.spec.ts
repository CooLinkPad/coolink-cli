import { TestBed } from "@angular/core/testing";
import {
  INITIAL_GAMEPAD_STATUS,
  type DriverDiagnostic,
  type GamepadState,
  type GamepadStatus,
} from "../models/gamepad.models";
import {
  GAMEPAD_IPC_ADAPTER,
  GamepadBridgeService,
  type GamepadIpcAdapter,
} from "./gamepad-bridge.service";

function createMockAdapter() {
  const updates: GamepadState[] = [];
  let status: GamepadStatus = { ...INITIAL_GAMEPAD_STATUS };
  let releaseCalls = 0;
  let statusListener: ((s: GamepadStatus) => void) | null = null;

  const adapter: GamepadIpcAdapter = {
    isTauri: () => true,
    checkDriver: async (): Promise<DriverDiagnostic> => ({
      available: true,
      driverName: "vigem-x360",
      message: "OK",
    }),
    getStatus: async () => ({ ...status }),
    connect: async () => {
      status = { ...status, connected: true, playerSlot: 1 };
      return { ...status };
    },
    disconnect: async () => {
      status = { ...status, connected: false, playerSlot: null, activeInput: false };
      return { ...status };
    },
    update: async (state) => {
      updates.push(state);
      status = { ...status, lastSequence: state.sequence };
      return "applied";
    },
    releaseAll: async () => {
      releaseCalls += 1;
      status = { ...status, activeInput: false };
      return { ...status };
    },
    onStatusChange: async (handler) => {
      statusListener = handler;
      return () => {
        statusListener = null;
      };
    },
  };

  return {
    adapter,
    updates,
    getReleaseCalls: () => releaseCalls,
    triggerWatchdog: () => {
      status = {
        ...status,
        activeInput: false,
        watchdogReleases: status.watchdogReleases + 1,
      };
      statusListener?.({ ...status });
    },
  };
}

describe("GamepadBridgeService", () => {
  it("increments sequence monotonically, clamps axes, and resets on releaseAll", async () => {
    const mock = createMockAdapter();
    TestBed.configureTestingModule({
      providers: [{ provide: GAMEPAD_IPC_ADAPTER, useValue: mock.adapter }],
    });

    const service = TestBed.inject(GamepadBridgeService);
    await service.initialize();
    expect(service.driverDiagnostic()?.available).toBe(true);

    const connected = await service.connect();
    expect(connected).toBe(true);
    expect(service.slotLabel()).toBe("Slot 1 (Jogador 2)");

    await service.setButton("A", true);
    await service.setStick("left", 1.9, -2.5);
    await service.setTrigger("right", 1.4);

    expect(mock.updates.length).toBe(3);
    expect(mock.updates.map((u) => u.sequence)).toEqual([1, 2, 3]);
    expect(mock.updates[1].axes.leftX).toBe(1);
    expect(mock.updates[1].axes.leftY).toBe(-1);
    expect(mock.updates[2].triggers.right).toBe(1);

    await service.releaseAll();
    expect(mock.getReleaseCalls()).toBe(1);
    expect(service.currentState().buttons.A).toBe(false);
    expect(service.currentState().axes.leftX).toBe(0);

    service.ngOnDestroy();
  });

  it("marks watchdogValidated when status event reports watchdog release", async () => {
    const mock = createMockAdapter();
    TestBed.configureTestingModule({
      providers: [{ provide: GAMEPAD_IPC_ADAPTER, useValue: mock.adapter }],
    });

    const service = TestBed.inject(GamepadBridgeService);
    await service.initialize();
    await service.connect();

    expect(service.watchdogValidated()).toBe(false);
    mock.triggerWatchdog();
    expect(service.watchdogValidated()).toBe(true);

    service.ngOnDestroy();
  });
});
