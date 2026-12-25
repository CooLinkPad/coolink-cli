import { Component, inject, signal } from "@angular/core";
import { type GamepadButtonKey } from "../../core/models/gamepad.models";
import { GamepadBridgeService } from "../../core/services/gamepad-bridge.service";

@Component({
  selector: "app-virtual-pad",
  template: `
    <div
      class="pad-surface relative rounded-2xl border border-slate-800 bg-slate-900/90 p-5 shadow-xl"
    >
      @if (!gamepad.isConnected()) {
        <div
          class="absolute inset-0 z-10 flex flex-col items-center justify-center gap-3 rounded-2xl bg-slate-950/75 backdrop-blur-[2px] p-6 text-center"
        >
          <p class="text-sm font-medium text-slate-200">
            Controle virtual desconectado
          </p>
          <p class="max-w-sm text-xs text-slate-400">
            Conecte o controle Xbox 360 virtual para testar botoes, analogicos e
            gatilhos em tempo real.
          </p>
          <button
            type="button"
            [disabled]="gamepad.busy()"
            (click)="gamepad.connect()"
            class="rounded-lg bg-indigo-600 px-4 py-2 text-xs font-semibold text-white shadow hover:bg-indigo-500 disabled:opacity-50 cursor-pointer"
          >
            {{
              gamepad.busy()
                ? "Conectando..."
                : "Conectar Controle Virtual Agora"
            }}
          </button>
        </div>
      }

      <!-- Shoulder & Trigger Row -->
      <div class="mb-5 grid grid-cols-2 gap-4">
        <div class="space-y-2 rounded-xl border border-slate-800 bg-slate-950/70 p-3">
          <div class="flex items-center justify-between gap-2">
            <span class="text-xs font-semibold text-slate-300">
              LT ({{ Math.round(gamepad.currentState().triggers.left * 100) }}%)
            </span>
            <button
              type="button"
              (pointerdown)="onTriggerQuickPress('left', true)"
              (pointerup)="onTriggerQuickPress('left', false)"
              (pointerleave)="onTriggerQuickPress('left', false)"
              class="rounded bg-slate-800 px-2 py-0.5 text-[11px] text-slate-300 hover:bg-slate-700 cursor-pointer"
            >
              100%
            </button>
          </div>
          <input
            type="range"
            min="0"
            max="1"
            step="0.02"
            [value]="gamepad.currentState().triggers.left"
            (input)="onTriggerSlider('left', $event)"
            class="w-full accent-indigo-500 cursor-pointer"
          />
          <button
            type="button"
            (pointerdown)="onButtonDown('LB', $event)"
            (pointerup)="onButtonUp('LB')"
            (pointercancel)="onButtonUp('LB')"
            (pointerleave)="onButtonLeave('LB')"
            class="w-full rounded-lg border py-1.5 text-xs font-bold tracking-wider transition cursor-pointer"
            [class]="buttonClass('LB', 'slate')"
          >
            LB
          </button>
        </div>

        <div class="space-y-2 rounded-xl border border-slate-800 bg-slate-950/70 p-3">
          <div class="flex items-center justify-between gap-2">
            <span class="text-xs font-semibold text-slate-300">
              RT ({{ Math.round(gamepad.currentState().triggers.right * 100) }}%)
            </span>
            <button
              type="button"
              (pointerdown)="onTriggerQuickPress('right', true)"
              (pointerup)="onTriggerQuickPress('right', false)"
              (pointerleave)="onTriggerQuickPress('right', false)"
              class="rounded bg-slate-800 px-2 py-0.5 text-[11px] text-slate-300 hover:bg-slate-700 cursor-pointer"
            >
              100%
            </button>
          </div>
          <input
            type="range"
            min="0"
            max="1"
            step="0.02"
            [value]="gamepad.currentState().triggers.right"
            (input)="onTriggerSlider('right', $event)"
            class="w-full accent-indigo-500 cursor-pointer"
          />
          <button
            type="button"
            (pointerdown)="onButtonDown('RB', $event)"
            (pointerup)="onButtonUp('RB')"
            (pointercancel)="onButtonUp('RB')"
            (pointerleave)="onButtonLeave('RB')"
            class="w-full rounded-lg border py-1.5 text-xs font-bold tracking-wider transition cursor-pointer"
            [class]="buttonClass('RB', 'slate')"
          >
            RB
          </button>
        </div>
      </div>

      <!-- Main Pad Grid -->
      <div class="grid grid-cols-1 gap-5 md:grid-cols-3 items-center">
        <!-- Left Column: Left Stick + D-Pad -->
        <div class="flex flex-col items-center gap-4">
          <div class="flex flex-col items-center gap-1.5">
            <span class="text-[11px] font-semibold uppercase tracking-wider text-slate-400">
              Analogico Esquerdo
            </span>
            <div
              class="pad-surface relative h-32 w-32 rounded-full border-2 border-slate-700 bg-slate-950 shadow-inner cursor-grab active:cursor-grabbing"
              (pointerdown)="onStickPointerDown('left', $event)"
              (pointermove)="onStickPointerMove('left', $event)"
              (pointerup)="onStickPointerUp('left', $event)"
              (pointercancel)="onStickPointerUp('left', $event)"
            >
              <div
                class="pointer-events-none absolute inset-x-0 top-1/2 h-px bg-slate-800"
              ></div>
              <div
                class="pointer-events-none absolute inset-y-0 left-1/2 w-px bg-slate-800"
              ></div>
              <div
                class="pointer-events-none absolute h-10 w-10 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-indigo-400 bg-indigo-500/40 shadow-lg transition-transform duration-75"
                [style.left.%]="50 + gamepad.currentState().axes.leftX * 36"
                [style.top.%]="50 - gamepad.currentState().axes.leftY * 36"
              ></div>
            </div>
            <div class="flex items-center gap-2 text-[11px] font-mono text-slate-400">
              <span>X: {{ gamepad.currentState().axes.leftX.toFixed(2) }}</span>
              <span>Y: {{ gamepad.currentState().axes.leftY.toFixed(2) }}</span>
              <button
                type="button"
                (pointerdown)="onButtonDown('L3', $event)"
                (pointerup)="onButtonUp('L3')"
                (pointercancel)="onButtonUp('L3')"
                (pointerleave)="onButtonLeave('L3')"
                class="rounded border px-1.5 py-0.5 text-[10px] font-bold cursor-pointer"
                [class]="buttonClass('L3', 'slate')"
              >
                L3
              </button>
            </div>
          </div>

          <!-- D-Pad -->
          <div class="grid grid-cols-3 gap-1.5 w-32">
            <div></div>
            <button
              type="button"
              (pointerdown)="onButtonDown('up', $event)"
              (pointerup)="onButtonUp('up')"
              (pointercancel)="onButtonUp('up')"
              (pointerleave)="onButtonLeave('up')"
              class="h-9 rounded-lg border text-sm font-bold transition cursor-pointer"
              [class]="buttonClass('up', 'slate')"
            >
              ↑
            </button>
            <div></div>
            <button
              type="button"
              (pointerdown)="onButtonDown('left', $event)"
              (pointerup)="onButtonUp('left')"
              (pointercancel)="onButtonUp('left')"
              (pointerleave)="onButtonLeave('left')"
              class="h-9 rounded-lg border text-sm font-bold transition cursor-pointer"
              [class]="buttonClass('left', 'slate')"
            >
              ←
            </button>
            <div class="flex items-center justify-center rounded-lg bg-slate-950/60 text-[10px] text-slate-500">
              D-PAD
            </div>
            <button
              type="button"
              (pointerdown)="onButtonDown('right', $event)"
              (pointerup)="onButtonUp('right')"
              (pointercancel)="onButtonUp('right')"
              (pointerleave)="onButtonLeave('right')"
              class="h-9 rounded-lg border text-sm font-bold transition cursor-pointer"
              [class]="buttonClass('right', 'slate')"
            >
              →
            </button>
            <div></div>
            <button
              type="button"
              (pointerdown)="onButtonDown('down', $event)"
              (pointerup)="onButtonUp('down')"
              (pointercancel)="onButtonUp('down')"
              (pointerleave)="onButtonLeave('down')"
              class="h-9 rounded-lg border text-sm font-bold transition cursor-pointer"
              [class]="buttonClass('down', 'slate')"
            >
              ↓
            </button>
            <div></div>
          </div>
        </div>

        <!-- Center Column: Select / Start & Telemetry -->
        <div class="flex flex-col items-center gap-4">
          <div class="flex items-center gap-3">
            <button
              type="button"
              (pointerdown)="onButtonDown('Select', $event)"
              (pointerup)="onButtonUp('Select')"
              (pointercancel)="onButtonUp('Select')"
              (pointerleave)="onButtonLeave('Select')"
              class="rounded-full border px-3.5 py-1.5 text-[11px] font-bold uppercase tracking-wider transition cursor-pointer"
              [class]="buttonClass('Select', 'slate')"
            >
              Select
            </button>
            <button
              type="button"
              (pointerdown)="onButtonDown('Start', $event)"
              (pointerup)="onButtonUp('Start')"
              (pointercancel)="onButtonUp('Start')"
              (pointerleave)="onButtonLeave('Start')"
              class="rounded-full border px-3.5 py-1.5 text-[11px] font-bold uppercase tracking-wider transition cursor-pointer"
              [class]="buttonClass('Start', 'indigo')"
            >
              Start
            </button>
          </div>

          <div
            class="w-full rounded-xl border border-slate-800 bg-slate-950/80 p-3 text-center space-y-1.5"
          >
            <div class="text-[11px] uppercase tracking-wider text-slate-500">
              XInput Virtual
            </div>
            <div class="text-sm font-semibold text-emerald-400">
              {{ gamepad.slotLabel() }}
            </div>
            <div class="flex justify-center gap-3 font-mono text-[11px] text-slate-400">
              <span>seq #{{ gamepad.status().lastSequence ?? 0 }}</span>
              <span>•</span>
              <span
                [class]="
                  gamepad.status().activeInput
                    ? 'text-amber-300 font-semibold'
                    : 'text-slate-500'
                "
              >
                {{ gamepad.status().activeInput ? "INPUT ATIVO" : "NEUTRO" }}
              </span>
            </div>
          </div>

          <label
            class="flex items-center gap-2 text-[11px] text-slate-400 cursor-pointer select-none"
          >
            <input
              type="checkbox"
              [checked]="stickKeepPosition()"
              (change)="stickKeepPosition.set($any($event.target).checked)"
              class="accent-indigo-500 rounded"
            />
            Manter posicao do analogico ao soltar mouse
          </label>
        </div>

        <!-- Right Column: ABXY Diamond + Right Stick -->
        <div class="flex flex-col items-center gap-4">
          <div class="grid grid-cols-3 gap-1.5 w-36">
            <div></div>
            <button
              type="button"
              (pointerdown)="onButtonDown('Y', $event)"
              (pointerup)="onButtonUp('Y')"
              (pointercancel)="onButtonUp('Y')"
              (pointerleave)="onButtonLeave('Y')"
              class="h-11 rounded-full border text-sm font-black transition cursor-pointer"
              [class]="buttonClass('Y', 'amber')"
            >
              Y
            </button>
            <div></div>
            <button
              type="button"
              (pointerdown)="onButtonDown('X', $event)"
              (pointerup)="onButtonUp('X')"
              (pointercancel)="onButtonUp('X')"
              (pointerleave)="onButtonLeave('X')"
              class="h-11 rounded-full border text-sm font-black transition cursor-pointer"
              [class]="buttonClass('X', 'sky')"
            >
              X
            </button>
            <div></div>
            <button
              type="button"
              (pointerdown)="onButtonDown('B', $event)"
              (pointerup)="onButtonUp('B')"
              (pointercancel)="onButtonUp('B')"
              (pointerleave)="onButtonLeave('B')"
              class="h-11 rounded-full border text-sm font-black transition cursor-pointer"
              [class]="buttonClass('B', 'rose')"
            >
              B
            </button>
            <div></div>
            <button
              type="button"
              (pointerdown)="onButtonDown('A', $event)"
              (pointerup)="onButtonUp('A')"
              (pointercancel)="onButtonUp('A')"
              (pointerleave)="onButtonLeave('A')"
              class="h-11 rounded-full border text-sm font-black transition cursor-pointer"
              [class]="buttonClass('A', 'emerald')"
            >
              A
            </button>
            <div></div>
          </div>

          <div class="flex flex-col items-center gap-1.5">
            <span class="text-[11px] font-semibold uppercase tracking-wider text-slate-400">
              Analogico Direito
            </span>
            <div
              class="pad-surface relative h-32 w-32 rounded-full border-2 border-slate-700 bg-slate-950 shadow-inner cursor-grab active:cursor-grabbing"
              (pointerdown)="onStickPointerDown('right', $event)"
              (pointermove)="onStickPointerMove('right', $event)"
              (pointerup)="onStickPointerUp('right', $event)"
              (pointercancel)="onStickPointerUp('right', $event)"
            >
              <div
                class="pointer-events-none absolute inset-x-0 top-1/2 h-px bg-slate-800"
              ></div>
              <div
                class="pointer-events-none absolute inset-y-0 left-1/2 w-px bg-slate-800"
              ></div>
              <div
                class="pointer-events-none absolute h-10 w-10 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-cyan-400 bg-cyan-500/40 shadow-lg transition-transform duration-75"
                [style.left.%]="50 + gamepad.currentState().axes.rightX * 36"
                [style.top.%]="50 - gamepad.currentState().axes.rightY * 36"
              ></div>
            </div>
            <div class="flex items-center gap-2 text-[11px] font-mono text-slate-400">
              <span>X: {{ gamepad.currentState().axes.rightX.toFixed(2) }}</span>
              <span>Y: {{ gamepad.currentState().axes.rightY.toFixed(2) }}</span>
              <button
                type="button"
                (pointerdown)="onButtonDown('R3', $event)"
                (pointerup)="onButtonUp('R3')"
                (pointercancel)="onButtonUp('R3')"
                (pointerleave)="onButtonLeave('R3')"
                class="rounded border px-1.5 py-0.5 text-[10px] font-bold cursor-pointer"
                [class]="buttonClass('R3', 'slate')"
              >
                R3
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  `,
})
export class VirtualPadComponent {
  readonly gamepad = inject(GamepadBridgeService);
  readonly Math = Math;
  readonly stickKeepPosition = signal(false);

  private activeStickPointer: Record<"left" | "right", number | null> = {
    left: null,
    right: null,
  };

  onButtonDown(button: GamepadButtonKey, event: PointerEvent): void {
    event.preventDefault();
    const mode = this.gamepad.interactionMode();
    if (mode === "hold") {
      void this.gamepad.setButton(button, true);
    } else if (mode === "pulse") {
      void this.gamepad.pulseButton(button);
    } else if (mode === "lock") {
      void this.gamepad.toggleButton(button);
    }
  }

  onButtonUp(button: GamepadButtonKey): void {
    if (this.gamepad.interactionMode() === "hold") {
      void this.gamepad.setButton(button, false);
    }
  }

  onButtonLeave(button: GamepadButtonKey): void {
    if (
      this.gamepad.interactionMode() === "hold" &&
      this.gamepad.currentState().buttons[button]
    ) {
      void this.gamepad.setButton(button, false);
    }
  }

  onTriggerSlider(side: "left" | "right", event: Event): void {
    const value = Number((event.target as HTMLInputElement).value);
    void this.gamepad.setTrigger(side, value);
  }

  onTriggerQuickPress(side: "left" | "right", pressed: boolean): void {
    void this.gamepad.setTrigger(side, pressed ? 1 : 0);
  }

  onStickPointerDown(side: "left" | "right", event: PointerEvent): void {
    const el = event.currentTarget as HTMLElement;
    el.setPointerCapture(event.pointerId);
    this.activeStickPointer[side] = event.pointerId;
    this.updateStickFromEvent(side, event, el);
  }

  onStickPointerMove(side: "left" | "right", event: PointerEvent): void {
    if (this.activeStickPointer[side] !== event.pointerId) {
      return;
    }
    const el = event.currentTarget as HTMLElement;
    this.updateStickFromEvent(side, event, el);
  }

  onStickPointerUp(side: "left" | "right", event: PointerEvent): void {
    if (this.activeStickPointer[side] !== event.pointerId) {
      return;
    }
    const el = event.currentTarget as HTMLElement;
    if (el.hasPointerCapture(event.pointerId)) {
      el.releasePointerCapture(event.pointerId);
    }
    this.activeStickPointer[side] = null;
    if (!this.stickKeepPosition()) {
      void this.gamepad.setStick(side, 0, 0);
    }
  }

  private updateStickFromEvent(
    side: "left" | "right",
    event: PointerEvent,
    el: HTMLElement,
  ): void {
    const rect = el.getBoundingClientRect();
    const radius = rect.width / 2;
    const rawX = (event.clientX - (rect.left + radius)) / (radius * 0.8);
    const rawY = -((event.clientY - (rect.top + radius)) / (radius * 0.8));

    const mag = Math.hypot(rawX, rawY);
    const x = mag > 1 ? rawX / mag : rawX;
    const y = mag > 1 ? rawY / mag : rawY;
    void this.gamepad.setStick(side, x, y);
  }

  buttonClass(
    button: GamepadButtonKey,
    accent: "emerald" | "rose" | "sky" | "amber" | "indigo" | "slate",
  ): string {
    const active = this.gamepad.currentState().buttons[button];
    if (active) {
      switch (accent) {
        case "emerald":
          return "border-emerald-300 bg-emerald-500 text-slate-950 shadow-lg shadow-emerald-500/30 scale-95";
        case "rose":
          return "border-rose-300 bg-rose-500 text-white shadow-lg shadow-rose-500/30 scale-95";
        case "sky":
          return "border-sky-300 bg-sky-500 text-slate-950 shadow-lg shadow-sky-500/30 scale-95";
        case "amber":
          return "border-amber-200 bg-amber-400 text-slate-950 shadow-lg shadow-amber-400/30 scale-95";
        case "indigo":
          return "border-indigo-300 bg-indigo-500 text-white shadow-lg shadow-indigo-500/30 scale-95";
        case "slate":
          return "border-indigo-400 bg-indigo-600 text-white shadow-lg shadow-indigo-600/30 scale-95";
      }
    }

    switch (accent) {
      case "emerald":
        return "border-emerald-500/40 bg-emerald-500/10 text-emerald-300 hover:bg-emerald-500/20";
      case "rose":
        return "border-rose-500/40 bg-rose-500/10 text-rose-300 hover:bg-rose-500/20";
      case "sky":
        return "border-sky-500/40 bg-sky-500/10 text-sky-300 hover:bg-sky-500/20";
      case "amber":
        return "border-amber-500/40 bg-amber-500/10 text-amber-300 hover:bg-amber-500/20";
      case "indigo":
        return "border-indigo-500/40 bg-indigo-500/10 text-indigo-300 hover:bg-indigo-500/20";
      case "slate":
        return "border-slate-700 bg-slate-800/80 text-slate-200 hover:bg-slate-700";
    }
  }
}
