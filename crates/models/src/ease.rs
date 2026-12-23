//! Out of the user's way: how much a program takes of the PC while nobody needs it.
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
use windows::Win32::System::Threading::*;

/// Dive itself. It goes on listening, but every other program gets the processor and the memory first. What the microphone hears waits up to
/// 12 seconds for its turn, so a game that uses the whole processor makes Dive slower and not deaf.
pub fn me(rest: bool) {
    let me = unsafe { GetCurrentProcess() };
    set(me, rest, MEMORY_PRIORITY_LOW);
    let _ = unsafe { SetPriorityClass(me, if rest { BELOW_NORMAL_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS }) };
}
/// A program that only waits. Its memory goes back to Windows, and what it needs again comes back when it is asked something.
pub fn helper(program: HANDLE, rest: bool) {
    set(program, rest, MEMORY_PRIORITY_VERY_LOW);
    unsafe {
        let _ = SetPriorityClass(program, if rest { IDLE_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS });
        if rest {
            let _ = EmptyWorkingSet(program);
        }
    }
}
/// Older versions of Windows do not know all of this. Then things stay as they were.
fn set(program: HANDLE, rest: bool, memory: MEMORY_PRIORITY) {
    let speed = PROCESS_POWER_THROTTLING_EXECUTION_SPEED;
    let power = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: speed, StateMask: if rest { speed } else { 0 } };
    let memory = MEMORY_PRIORITY_INFORMATION { MemoryPriority: if rest { memory } else { MEMORY_PRIORITY_NORMAL } };
    unsafe {
        let _ = SetProcessInformation(program, ProcessPowerThrottling, (&raw const power).cast(), size_of_val(&power) as u32);
        let _ = SetProcessInformation(program, ProcessMemoryPriority, (&raw const memory).cast(), size_of_val(&memory) as u32);
    }
}
