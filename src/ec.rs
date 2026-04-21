// --- ec interacting (unsafe bounds) ---

use std::arch::asm;
use std::thread;
use std::time::Duration;

// EC Constants
const EC_SC: u16 = 0x66;
const EC_DATA: u16 = 0x62;
const IBF: u8 = 1;
pub const EC_REG_SIZE: usize = 0x100;

// EC Registers
pub const EC_REG_CPU_TEMP: usize = 0x07;
pub const EC_REG_GPU_TEMP: usize = 0xCD;
pub const EC_REG_FAN_DUTY: usize = 0xCE;

// --- Port I/O Wrappers ---

#[inline]
pub unsafe fn inb(port: u16) -> u8 {
    let value: u8;
    unsafe {
        asm!(
            "in al, dx",
             out("al") value,
             in("dx") port,
             options(nomem, nostack, preserves_flags)
        );
    }
    value
}

#[inline]
pub unsafe fn outb(port: u16, value: u8) {
    unsafe {
        asm!(
            "out dx, al",
             in("dx") port,
             in("al") value,
             options(nomem, nostack, preserves_flags)
        );
    }
}

pub fn ec_init() -> bool {
    unsafe {
        libc::ioperm(EC_DATA as libc::c_ulong, 1, 1) == 0 &&
        libc::ioperm(EC_SC as libc::c_ulong, 1, 1) == 0
    }
}

pub fn ec_write_fan_duty(duty_percentage: i32, fan_number: u8) -> Result<(), &'static str> {
    if !(0..=100).contains(&duty_percentage) {
        return Err("Duty percentage out of bounds");
    }
    let v_i = (duty_percentage * 255) / 100;
    ec_io_do(0x99, fan_number, v_i as u8)
}

fn ec_io_wait(port: u16, flag: u8, value: u8) -> Result<(), &'static str> {
    for _ in 0..100 {
        let data = unsafe { inb(port) };
        if ((data >> flag) & 0x1) == value {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(1));
    }
    Err("EC wait timeout")
}

fn ec_io_do(cmd: u8, port: u8, value: u8) -> Result<(), &'static str> {
    ec_io_wait(EC_SC, IBF, 0)?;
    unsafe { outb(EC_SC, cmd) };

    ec_io_wait(EC_SC, IBF, 0)?;
    unsafe { outb(EC_DATA, port) };

    ec_io_wait(EC_SC, IBF, 0)?;
    unsafe { outb(EC_DATA, value) };

    ec_io_wait(EC_SC, IBF, 0)
}