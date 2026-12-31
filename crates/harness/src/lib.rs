//! The app's planner commands over memory alone, for the browser harness and the UI's tests: what
//! `src-tauri` does with files, locks and windows, without them. `src/planner/mock/wasm.ts` is the
//! other side.
//!
//! A call is JSON both ways, through one buffer: the page asks for room, writes
//! `[now_ms, { command, args }]` there and calls; the answer, `{ Ok }` or `{ Err }`, is in its place.

mod app;
mod stats;

use std::cell::RefCell;

use app::App;

thread_local! {
    static BUFFER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Where `len` bytes of the buffer are.
#[unsafe(no_mangle)]
pub extern "C" fn buffer(len: usize) -> *mut u8 {
    BUFFER.with_borrow_mut(|buffer| {
        buffer.resize(len, 0);
        buffer.as_mut_ptr()
    })
}

/// Answers the call in the buffer. Returns the answer's length.
#[unsafe(no_mangle)]
pub extern "C" fn call() -> usize {
    let answer = APP.with_borrow_mut(|app| app::answer(app, &BUFFER.take()));
    let len = answer.len();
    BUFFER.set(answer.into_bytes());
    len
}
