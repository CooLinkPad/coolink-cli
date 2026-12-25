use std::env;
use std::f32::consts::TAU;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::thread;
use std::time::{Duration, Instant};

use coolink_cli_lib::gamepad::{
    GamepadAxes, GamepadButtons, GamepadService, GamepadState, GamepadTriggers,
    VigemGamepadProvider, DEFAULT_WATCHDOG_TIMEOUT_MS,
};

struct CliOptions {
    check_only: bool,
    hold_seconds: Option<u64>,
    pulse_start: bool,
}

fn parse_args() -> CliOptions {
    let mut args = env::args().skip(1);
    let mut opts = CliOptions {
        check_only: false,
        hold_seconds: None,
        pulse_start: false,
    };

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--check" => opts.check_only = true,
            "--pulse-start" => opts.pulse_start = true,
            "--hold-seconds" => {
                if let Some(val) = args.next() {
                    opts.hold_seconds = val.parse::<u64>().ok();
                }
            }
            "--help" | "-h" => {
                println!("CoLink Fase 0.1 — PoC Gamepad Virtual (Xbox 360 / ViGEmBus)");
                println!();
                println!("Uso:");
                println!("  cargo run --bin gamepad_poc                             Ciclo completo para testar no joy.cpl");
                println!("  cargo run --bin gamepad_poc -- --check                  Teste rapido de conexao, input e desconexao");
                println!("  cargo run --bin gamepad_poc -- --hold-seconds 60        Mantem controle conectado por N segundos");
                println!("  cargo run --bin gamepad_poc -- --hold-seconds 60 --pulse-start");
                println!("                                                          Pulsa Start/A periodicamente (teste Cult of the Lamb)");
                std::process::exit(0);
            }
            other => {
                eprintln!("Argumento ignorado: {other} (use --help para opcoes)");
            }
        }
    }

    opts
}

fn sleep_interruptible(duration: Duration, interrupted: &AtomicBool) -> bool {
    let start = Instant::now();
    while start.elapsed() < duration {
        if interrupted.load(Ordering::Acquire) {
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
    true
}

fn main() {
    let opts = parse_args();
    let interrupted = Arc::new(AtomicBool::new(false));
    let signal_flag = Arc::clone(&interrupted);

    if let Err(err) = ctrlc::set_handler(move || {
        println!("\n[Ctrl+C] Encerrando e liberando todos os botoes...");
        signal_flag.store(true, Ordering::Release);
    }) {
        eprintln!("Aviso: nao foi possivel registrar handler de Ctrl+C: {err}");
    }

    let service = GamepadService::new(
        Box::new(VigemGamepadProvider::new()),
        Duration::from_millis(DEFAULT_WATCHDOG_TIMEOUT_MS),
    );

    println!("[CoLink PoC 0.1] Conectando ao ViGEmBus e plugando controle Xbox 360 virtual...");
    let status = match service.connect() {
        Ok(status) => status,
        Err(err) => {
            eprintln!("Erro ao conectar gamepad virtual: {err}");
            std::process::exit(1);
        }
    };

    match status.player_slot {
        Some(slot) => println!(
            "OK! Driver={} conectado no XInput Slot {} (Jogador {}).",
            status.driver_name,
            slot,
            slot + 1
        ),
        None => println!(
            "OK! Driver={} conectado (slot XInput ainda nao informado pelo LED do host).",
            status.driver_name
        ),
    }

    let mut seq: u64 = 1;
    let send = |state: GamepadState| {
        if let Err(err) = service.apply_state(&state) {
            eprintln!("Erro ao enviar estado (seq={}): {err}", state.sequence);
        }
    };

    if opts.check_only {
        println!("[--check] Enviando toque rapido no botao A...");
        send(GamepadState {
            sequence: seq,
            buttons: GamepadButtons {
                a: true,
                ..Default::default()
            },
            ..Default::default()
        });
        seq += 1;
        thread::sleep(Duration::from_millis(120));

        send(GamepadState::neutral(seq));
        seq += 1;
        let _ = seq;

        println!("[--check] Testando watchdog de timeout ({DEFAULT_WATCHDOG_TIMEOUT_MS}ms)...");
        send(GamepadState {
            sequence: 999,
            buttons: GamepadButtons {
                x: true,
                ..Default::default()
            },
            ..Default::default()
        });
        thread::sleep(Duration::from_millis(DEFAULT_WATCHDOG_TIMEOUT_MS + 180));
        let after_wd = service.status();
        println!(
            "[--check] Apos timeout: active_input={}, watchdog_releases={}",
            after_wd.active_input, after_wd.watchdog_releases
        );

        let _ = service.disconnect();
        println!("[--check] Controle virtual desconectado com seguranca.");
        return;
    }

    if let Some(seconds) = opts.hold_seconds {
        println!(
            "Modo Co-op/Hold ativo por {seconds}s. Abra o jogo (Cult of the Lamb) ou joy.cpl."
        );
        println!("Pressione Ctrl+C a qualquer momento para liberar e desconectar.");

        let start = Instant::now();
        let total = Duration::from_secs(seconds);
        let mut tick = 0u64;

        while start.elapsed() < total && !interrupted.load(Ordering::Acquire) {
            if opts.pulse_start {
                if tick.is_multiple_of(2) {
                    println!("  -> Pulsando Start + A (para entrar como Jogador 2)...");
                    send(GamepadState {
                        sequence: seq,
                        buttons: GamepadButtons {
                            start: true,
                            a: true,
                            ..Default::default()
                        },
                        ..Default::default()
                    });
                    seq += 1;
                    if !sleep_interruptible(Duration::from_millis(250), &interrupted) {
                        break;
                    }
                    send(GamepadState::neutral(seq));
                    seq += 1;
                } else {
                    println!("  -> Movendo analogico esquerdo (direita -> esquerda)...");
                    send(GamepadState {
                        sequence: seq,
                        axes: GamepadAxes {
                            left_x: 0.85,
                            ..Default::default()
                        },
                        ..Default::default()
                    });
                    seq += 1;
                    if !sleep_interruptible(Duration::from_millis(300), &interrupted) {
                        break;
                    }
                    send(GamepadState {
                        sequence: seq,
                        axes: GamepadAxes {
                            left_x: -0.85,
                            ..Default::default()
                        },
                        ..Default::default()
                    });
                    seq += 1;
                    if !sleep_interruptible(Duration::from_millis(300), &interrupted) {
                        break;
                    }
                    send(GamepadState::neutral(seq));
                    seq += 1;
                }
                tick += 1;
                if !sleep_interruptible(Duration::from_secs(2), &interrupted) {
                    break;
                }
            } else if !sleep_interruptible(Duration::from_millis(250), &interrupted) {
                break;
            }
        }
    } else {
        println!("Abra 'joy.cpl' (Win+R -> joy.cpl) para observar o controle virtual.");
        println!("Iniciando ciclo de testes em 3 segundos (Ctrl+C para cancelar)...");
        if sleep_interruptible(Duration::from_secs(3), &interrupted) {
            let steps: [(&str, GamepadButtons); 10] = [
                ("Botao A", GamepadButtons { a: true, ..Default::default() }),
                ("Botao B", GamepadButtons { b: true, ..Default::default() }),
                ("Botao X", GamepadButtons { x: true, ..Default::default() }),
                ("Botao Y", GamepadButtons { y: true, ..Default::default() }),
                ("LB + RB", GamepadButtons { lb: true, rb: true, ..Default::default() }),
                ("D-Pad Cima", GamepadButtons { up: true, ..Default::default() }),
                ("D-Pad Direita", GamepadButtons { right: true, ..Default::default() }),
                ("D-Pad Baixo", GamepadButtons { down: true, ..Default::default() }),
                ("D-Pad Esquerda", GamepadButtons { left: true, ..Default::default() }),
                ("Start", GamepadButtons { start: true, ..Default::default() }),
            ];

            for (label, buttons) in steps {
                if interrupted.load(Ordering::Acquire) {
                    break;
                }
                println!("  -> {label}");
                send(GamepadState {
                    sequence: seq,
                    buttons,
                    ..Default::default()
                });
                seq += 1;
                if !sleep_interruptible(Duration::from_millis(300), &interrupted) {
                    break;
                }
                send(GamepadState::neutral(seq));
                seq += 1;
                if !sleep_interruptible(Duration::from_millis(150), &interrupted) {
                    break;
                }
            }

            if !interrupted.load(Ordering::Acquire) {
                println!("  -> Rotacao completa do analogico esquerdo + gatilhos LT/RT");
                let frames = 40;
                for i in 0..=frames {
                    if interrupted.load(Ordering::Acquire) {
                        break;
                    }
                    let angle = (i as f32 / frames as f32) * TAU;
                    let trigger = i as f32 / frames as f32;
                    send(GamepadState {
                        sequence: seq,
                        axes: GamepadAxes {
                            left_x: angle.cos(),
                            left_y: angle.sin(),
                            right_x: -angle.cos(),
                            right_y: angle.sin(),
                        },
                        triggers: GamepadTriggers {
                            left: trigger,
                            right: 1.0 - trigger,
                        },
                        ..Default::default()
                    });
                    seq += 1;
                    if !sleep_interruptible(Duration::from_millis(40), &interrupted) {
                        break;
                    }
                }
                send(GamepadState::neutral(seq));
                seq += 1;
            }

            if !interrupted.load(Ordering::Acquire) {
                println!(
                    "  -> Testando watchdog: segurando botao A e parando envio por {}ms...",
                    DEFAULT_WATCHDOG_TIMEOUT_MS + 150
                );
                send(GamepadState {
                    sequence: seq,
                    buttons: GamepadButtons {
                        a: true,
                        ..Default::default()
                    },
                    ..Default::default()
                });
                let _ = sleep_interruptible(
                    Duration::from_millis(DEFAULT_WATCHDOG_TIMEOUT_MS + 200),
                    &interrupted,
                );
                let after = service.status();
                println!(
                    "     Resultado watchdog: active_input={}, watchdog_releases={}",
                    after.active_input, after.watchdog_releases
                );
            }
        }
    }

    let _ = service.release_all();
    let _ = service.disconnect();
    println!("[CoLink PoC 0.1] Todos os botoes liberados e controle virtual desconectado.");
}
