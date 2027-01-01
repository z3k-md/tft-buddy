use std::sync::Once;

use windows::Win32::System::Com::CoIncrementMTAUsage;

/// Starts WinRT for every thread and keeps it until the program ends. Threads of its own outlive
/// what they were started for, and once nothing uses it, Windows unloads the code they are running.
pub fn keep_winrt() {
    static KEPT: Once = Once::new();
    KEPT.call_once(|| {
        // SAFETY: never undone. Should it fail, so does the first call of WinRT's, which says why.
        let _ = unsafe { CoIncrementMTAUsage() };
    });
}
