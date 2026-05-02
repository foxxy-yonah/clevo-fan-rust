mod ec;

use serde::Deserialize;
use std::cmp::max;
use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::os::unix::io::AsRawFd;
use std::process::{self, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

const CONFIG_PATH: &str = "/etc/clevo-fan.json";
const LOCKFILE_PATH: &str = "/var/run/clevo-fand.lock";

#[derive(Deserialize, Debug, Clone)]
struct FanConfig {
    #[serde(default = "default_mode")]
    mode: String,
    #[serde(default)]
    duty: i32,
}

fn default_mode() -> String {
    "auto".to_string()
}

struct DaemonState {
    config_last_mtime: i64,
    current_mode_auto: bool,
    current_manual_duty: i32,
    last_applied_duty: i32,
}

impl DaemonState {
    fn new() -> Self {
        Self {
            config_last_mtime: 0,
            current_mode_auto: true,
            current_manual_duty: 0,
            last_applied_duty: -1,
        }
    }
}

fn main() {
    println!("Clevo Fan Control Daemon started.");

    if unsafe { libc::getuid() } != 0 {
        eprintln!("Error: This program must be run as root.");
        process::exit(1);
    }

    let lockfile = OpenOptions::new()
        .create(true)
        .write(true)
        .open(LOCKFILE_PATH)
        .expect("Failed to create lockfile");

    if unsafe { libc::flock(lockfile.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        eprintln!("Error: Another instance is already running!");
        process::exit(1);
    }

    if !ec::ec_init() {
        eprintln!("Error: Unable to request EC I/O port permissions.");
        process::exit(1);
    }

    let _ = Command::new("modprobe").arg("ec_sys").status();

    let exit_flag = Arc::new(AtomicBool::new(false));
    for sig in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT, signal_hook::consts::SIGQUIT] {
        signal_hook::flag::register(sig, Arc::clone(&exit_flag))
        .expect("Failed to register the signal handler");
    }

    let mut state = DaemonState::new();

    while !exit_flag.load(Ordering::Relaxed) {
        reload_config_if_changed(&mut state);

        match File::open("/sys/kernel/debug/ec/ec0/io") {
            Ok(mut io_file) => {
                let mut buf = vec![0u8; ec::EC_REG_SIZE];
                if let Ok(len) = io_file.read(&mut buf) {
                    if len == ec::EC_REG_SIZE {
                        process_ec_data(&buf, &mut state);
                    } else {
                        eprintln!("Warning: Wrong EC size from sysfs: {len}");
                    }
                }
            }
            Err(e) => {
                eprintln!("Error: Unable to read EC from sysfs: {e}");
                process::exit(1);
            }
        }

        thread::sleep(Duration::from_secs(1));
    }

    println!("Daemon exited successfully.");
}

////////////////// logic

fn process_ec_data(buf: &[u8], state: &mut DaemonState) {
    let cpu_temp = buf[ec::EC_REG_CPU_TEMP] as i32;
    let gpu_temp = buf[ec::EC_REG_GPU_TEMP] as i32;
    let fan_duty = ((buf[ec::EC_REG_FAN_DUTY] as i32) * 100) / 255;

    let next_duty = if state.current_mode_auto {
        ec_auto_duty_adjust(cpu_temp, gpu_temp, fan_duty)
    } else {
        state.current_manual_duty
    };

    if next_duty != state.last_applied_duty && (next_duty != 0 || !state.current_mode_auto) {
        if ec::ec_write_fan_duty(next_duty, 1).is_ok() && ec::ec_write_fan_duty(next_duty, 2).is_ok() {
            state.last_applied_duty = next_duty;
        }
    }
}

fn reload_config_if_changed(state: &mut DaemonState) {
    if let Ok(metadata) = fs::metadata(CONFIG_PATH) {
        let mtime = metadata.mtime();
        if mtime > state.config_last_mtime {
            state.config_last_mtime = mtime;

            if let Ok(config_str) = fs::read_to_string(CONFIG_PATH) {
                match serde_json::from_str::<FanConfig>(&config_str) {
                    Ok(config) => {
                        state.current_mode_auto = config.mode.to_lowercase() != "manual";
                        state.current_manual_duty = config.duty.clamp(0, 100);
                        println!("Config reloaded: Auto mode: {}, Duty: {}%",
                                 state.current_mode_auto, state.current_manual_duty);
                    }
                    Err(e) => eprintln!("Warning: Failed to parse JSON config: {e}"),
                }
            }
        }
    }
}

fn ec_auto_duty_adjust(cpu_temp: i32, gpu_temp: i32, current_duty: i32) -> i32 {
    // TODO: refactor this
    let temp = max(cpu_temp, gpu_temp);

    match temp {
        t if t >= 80 && current_duty < 50 => 75,
        t if t >= 70 && current_duty < 50 => 50,
        t if t >= 60 && current_duty < 30 => 30,
        t if t >= 55 && current_duty < 25 => 25,
        t if t >= 40 && current_duty < 20 => 20,
        t if t >= 30 && current_duty < 10 => 10,
        t if t <= 15 && current_duty > 0  => 0,
        t if t <= 25 && current_duty > 10 => 10,
        t if t <= 35 && current_duty > 15 => 15,
        t if t <= 45 && current_duty > 20 => 20,
        t if t <= 55 && current_duty > 25 => 25,
        t if t <= 65 && current_duty > 30 => 30,
        t if t <= 75 && current_duty > 50 => 50,
        _ => 0,
    }
}

