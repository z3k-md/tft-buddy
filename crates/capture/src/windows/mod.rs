//! The game's window, and captures of it through Windows Graphics Capture.

use std::ops::{ControlFlow, Range};
use std::time::Instant;

use windows::core::Result;

use crate::buffers::Buffers;
use crate::outlet::{Outlet, Picture};
use crate::{CaptureError, FrameImage, GameWindow, Pixels};
use session::GpuFrame;
use window::{Area, client_in};

mod copier;
mod session;
mod window;

pub use session::Session;
pub use window::{find_game_window, find_game_window_again, refresh_game_window};

pub fn start(
    window: &GameWindow,
    mut outlet: Outlet,
) -> std::result::Result<Session, CaptureError> {
    let hwnd = window.id;
    let mut in_place = None;
    let (thread, spacing) = (outlet.thread_name(), outlet.spacing_now());
    Session::start(thread, hwnd, spacing, move |frame| {
        let goes_on = take(&mut outlet, hwnd, frame, &mut in_place)?;
        // Asked again: what the frame showed may have changed it.
        Ok(goes_on.map_continue(|()| outlet.spacing_now()))
    })
    .map_err(CaptureError::Capture)
}

fn take(
    outlet: &mut Outlet,
    hwnd: isize,
    frame: GpuFrame<'_>,
    in_place: &mut Option<bool>,
) -> Result<ControlFlow<()>> {
    outlet.came();
    let Some(due) = outlet.due(Instant::now()) else {
        return Ok(ControlFlow::Continue(()));
    };
    let Some(area) = client_in(hwnd, (frame.width, frame.height)) else {
        return Ok(ControlFlow::Continue(()));
    };
    outlet.give(
        due,
        &mut ClientArea {
            frame,
            area,
            in_place,
        },
    )
}

struct ClientArea<'a> {
    frame: GpuFrame<'a>,
    /// Where it is in the frame, which has the window's title bar and borders too.
    area: Area,
    /// Whether frames can be looked at where they are mapped; told by the first.
    in_place: &'a mut Option<bool>,
}

impl Picture for ClientArea<'_> {
    type Error = windows::core::Error;

    fn size(&self) -> (u32, u32) {
        (self.area.width, self.area.height)
    }

    /// Only these rows leave the GPU.
    fn copy(&mut self, rows: Range<u32>, buffers: &Buffers) -> Result<Option<FrameImage>> {
        let area = Area {
            top: self.area.top + rows.start,
            height: rows.end - rows.start,
            ..self.area
        };
        off_gpu(&mut self.frame, area, "", |mapped| unpad(buffers, &mapped))
    }

    fn look(&mut self, buffers: &Buffers, see: impl FnOnce(Pixels<'_>)) -> Result<()> {
        off_gpu(&mut self.frame, self.area, "whole", |mapped| {
            let in_place = *self.in_place.get_or_insert_with(|| {
                let quick = quick_to_read(mapped.bytes);
                if !quick {
                    log::info!("frames are copied to be read: the graphics driver's are slow");
                }
                quick
            });
            if in_place {
                return see(mapped);
            }
            if let Some(copied) = unpad(buffers, &mapped) {
                see(Pixels {
                    bytes: copied.as_raw(),
                    pitch: mapped.width as usize * 4,
                    ..mapped
                });
            }
        })
    }
}

/// [`GpuFrame::read`], timing the copy off the GPU and the wait for it.
fn off_gpu<T>(
    frame: &mut GpuFrame<'_>,
    area: Area,
    tag: &'static str,
    see: impl FnOnce(Pixels<'_>) -> T,
) -> Result<T> {
    let copy = buddy_perf::span_of("capture.copy", tag).size((area.width, area.height));
    frame.read(area, |mapped| {
        drop(copy);
        see(mapped)
    })
}

fn unpad(buffers: &Buffers, mapped: &Pixels<'_>) -> Option<FrameImage> {
    let _span = buddy_perf::span("capture.unpad");
    buffers.unpadded(mapped)
}

/// How much of a frame is read to tell whether the CPU keeps it in its cache, and how often.
const TRIED: usize = 64 * 1024;
const TRIES: usize = 4;
/// Bytes a nanosecond copied the second time over, under which the memory isn't cached: that's
/// several times what uncached memory gives, and a tenth of what a cache does.
const CACHED: f64 = 1.0;

/// Whether a mapped frame can be looked at in place. Some drivers map it as memory the CPU doesn't
/// cache, where each look at a pixel is a trip to it: there, a copy comes first.
fn quick_to_read(pixels: &[u8]) -> bool {
    let some = &pixels[..pixels.len().min(TRIED)];
    // Nothing to read, and any tick of the clock would be too long for it.
    if some.is_empty() {
        return true;
    }
    let mut copy = vec![0; some.len()];
    let mut time_copy = || {
        let started = Instant::now();
        copy.copy_from_slice(some);
        std::hint::black_box(&copy);
        started.elapsed()
    };
    time_copy();
    // The quickest: another thread may take the CPU during any of them.
    let best = (0..TRIES).map(|_| time_copy()).min().unwrap_or_default();
    some.len() as f64 >= CACHED * best.as_nanos() as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_memory_is_quick() {
        assert!(quick_to_read(&vec![1; 1 << 20]));
        assert!(quick_to_read(&[]));
    }
}
