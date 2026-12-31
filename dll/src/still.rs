//! The game stands still while our menu is open: its clock (timeGetTime) and its sounds.
use crate::{get, put};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use windows::Win32::Media::timeGetTime;

/// Time taken out so far, and since when the clock stands (0: it goes).
static OUT: AtomicU32 = AtomicU32::new(0);
static SINCE: AtomicU32 = AtomicU32::new(0);
pub unsafe extern "system" fn clock() -> u32 {
    let since = SINCE.load(Relaxed);
    (if since != 0 { since } else { timeGetTime() }).wrapping_sub(OUT.load(Relaxed))
}
pub fn stop_clock() {
    if SINCE.load(Relaxed) == 0 {
        SINCE.store(unsafe { timeGetTime() }.max(1), Relaxed);
    }
}
pub fn start_clock() {
    let since = SINCE.load(Relaxed);
    if since != 0 {
        OUT.fetch_add(unsafe { timeGetTime() }.wrapping_sub(since), Relaxed);
        SINCE.store(0, Relaxed);
    }
}
static PACED: AtomicBool = AtomicBool::new(false);
/// The game has asked for its time since: it makes steps.
pub fn paced() -> bool {
    PACED.swap(false, Relaxed)
}
/// Where 431430 keeps when the last step was, and before when the next must not be.
const LAST: usize = 0x492674;
const NEXT: usize = 0x492678;
/// 431430 asks for the time. While we do the waiting (`state().steady`), a step that came about in time is exactly 4/120 s.
pub unsafe extern "C" fn step_time() -> u32 {
    static mut WAS: u32 = 0;
    static mut LEFT: f32 = 0.0;
    PACED.store(true, Relaxed);
    let now = clock();
    if crate::state().steady && get::<u32>(LAST) != 0 {
        LEFT += (now.wrapping_sub(WAS).min(1000) as f32 * 0.12).min(40.0);
        let ticks = if (LEFT - 4.0).abs() < 1.5 { 4.0 } else { LEFT.floor().max(1.0) };
        LEFT = (LEFT - ticks).clamp(-2.0, 2.0);
        put(LAST, now.wrapping_sub((ticks * 1000.0 / 120.0).ceil() as u32));
        put(NEXT, now);
    }
    WAS = now;
    now
}
/// 46e320 (keeps ecx, edx).
#[unsafe(naked)]
pub unsafe extern "C" fn time() {
    core::arch::naked_asm!("push ecx", "push edx", "call {f}", "pop edx", "pop ecx", "ret", f = sym step_time);
}
/// The address the game calls timeGetTime by.
const IMPORT: usize = 0x48a310;
pub unsafe fn install() {
    use windows::Win32::System::Memory::*;
    let mut was = PAGE_PROTECTION_FLAGS(0);
    let _ = VirtualProtect(IMPORT as *const _, 4, PAGE_READWRITE, &mut was);
    put(IMPORT, clock as *const () as usize);
}
/// A routine of the game's, with what it wants in its registers; whatever it changes is put back. Returns its eax.
#[unsafe(naked)]
pub unsafe extern "C" fn game(at: usize, eax: usize, edx: usize, ebx: usize, ecx: usize) -> usize {
    core::arch::naked_asm!("pushad", "mov ebp, esp", "mov eax, [ebp + 40]", "mov edx, [ebp + 44]", "mov ebx, [ebp + 48]", "mov ecx, [ebp + 52]", "call dword ptr [ebp + 36]", "mov esp, ebp", "mov [esp + 28], eax", "popad", "cld", "ret");
}
pub unsafe fn call(at: usize) {
    game(at, 0, 0, 0, 0);
}
/// The game's own pause (4030c0, 403140; the latter sets the volumes too). Its pages over a level have paused it already.
static mut STOPPED: bool = false;
pub unsafe fn stop_sounds() {
    if !STOPPED && (get::<u8>(0x539657) == 0 || get::<u8>(0x539656) == 0) {
        call(0x4030c0);
        STOPPED = true;
    }
}
/// They are not to go on: the level ends.
pub unsafe fn drop_sounds() {
    STOPPED = false;
}
pub unsafe fn start_sounds() {
    if std::mem::take(&mut STOPPED) {
        call(0x403140);
    }
}
