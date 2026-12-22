//! Oyun kolu. Ayrı iş parçacığında okunur; kol bağlı değilken üç saniyede bir bakılır.
use crate::loader::HWND_UI;
use std::sync::atomic::Ordering;
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::XboxController::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_PAD: u32 = WM_APP + 3;
pub const UP: u32 = 1;
pub const DOWN: u32 = 2;
pub const LEFT: u32 = 4;
pub const RIGHT: u32 = 8;
pub const START: u32 = 0x10;
pub const BACK: u32 = 0x20;
pub const LB: u32 = 0x100;
pub const RB: u32 = 0x200;
pub const A: u32 = 0x1000;
pub const B: u32 = 0x2000;
pub const X: u32 = 0x4000;
pub const Y: u32 = 0x8000;

pub fn start() {
    std::thread::spawn(|| {
        let mut last = 0u32;
        let mut hold = 0u32;
        loop {
            let mut s = XINPUT_STATE::default();
            let Some(_) = (0..4).find(|i| unsafe { XInputGetState(*i, &mut s) } == 0) else {
                last = 0;
                std::thread::sleep(Duration::from_secs(3));
                continue;
            };
            let mut b = s.Gamepad.wButtons.0 as u32;
            let (x, y) = (s.Gamepad.sThumbLX as i32, s.Gamepad.sThumbLY as i32);
            const D: i32 = 17000;
            for (on, k) in [(x < -D, LEFT), (x > D, RIGHT), (y > D, UP), (y < -D, DOWN)] {
                if on {
                    b |= k;
                }
            }
            let mut fire = b & !last;
            // Yön tuşları basılı tutulunca yinelenir.
            let dir = b & 0xF;
            if dir != 0 && dir == last & 0xF {
                hold += 1;
                if hold > 12 && hold % 4 == 0 {
                    fire |= dir;
                }
            } else {
                hold = 0;
            }
            last = b;
            let h = HWND(HWND_UI.load(Ordering::Acquire) as *mut _);
            // Yalnızca pencere öndeyken: başka oyunların tuşları karışmasın.
            if fire != 0 && unsafe { GetForegroundWindow() } == h {
                for i in 0..16 {
                    if fire & (1 << i) != 0 {
                        unsafe {
                            let _ = PostMessageW(h, WM_PAD, WPARAM(1 << i), LPARAM(0));
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    });
}
