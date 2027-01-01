//! A Windows Graphics Capture session on a thread of its own.

use std::ops::ControlFlow;
use std::sync::Once;
use std::thread::JoinHandle;
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender, bounded, select};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
    ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::Com::CoIncrementMTAUsage;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::IsWindow;
use windows::core::{Interface, Result, factory};

use super::copier::Copier;
use super::window::{Area, handle};
use crate::Pixels;

const FORMAT: DirectXPixelFormat = DirectXPixelFormat::R8G8B8A8UIntNormalized;
/// How long without a frame before looking whether the window and the GPU are still there. The
/// capture item's own `Closed` event only comes to a thread that pumps messages.
const QUIET: Duration = Duration::from_millis(500);

/// A frame still on the GPU.
pub struct GpuFrame<'a> {
    texture: ID3D11Texture2D,
    pub width: u32,
    pub height: u32,
    copier: &'a mut Copier,
}

impl GpuFrame<'_> {
    /// Copies an area of the frame off the GPU and hands `read` its rows.
    pub fn read<T>(&mut self, area: Area, read: impl FnOnce(Pixels<'_>) -> T) -> Result<T> {
        self.copier.read(&self.texture, area, read)
    }
}

/// A capture of a window under way. It ends when the window closes, when a frame says so or
/// fails, or when it's stopped.
pub struct Session {
    stop: Sender<()>,
    thread: Option<JoinHandle<()>>,
}

impl Session {
    /// Captures `hwnd` on a thread called `name`, handing `on_frame` frames no closer than
    /// `min_interval` where Windows can space them. Each says how far apart they're to come from
    /// then on, or breaks to end it.
    /// Returns once the capture is running, or couldn't start.
    pub fn start(
        name: String,
        hwnd: isize,
        min_interval: Duration,
        mut on_frame: impl FnMut(GpuFrame<'_>) -> Result<ControlFlow<(), Duration>> + Send + 'static,
    ) -> std::result::Result<Self, String> {
        let (stop, stopped) = bounded(1);
        let (started, is_started) = bounded(1);
        let thread = std::thread::Builder::new()
            .name(name)
            .spawn(move || {
                keep_winrt();
                let mut capture = match Capture::start(hwnd, min_interval) {
                    Ok(c) => c,
                    Err(e) => return drop(started.send(Err(e.to_string()))),
                };
                let _ = started.send(Ok(()));
                if let Err(why) = capture.run(&stopped, &mut on_frame) {
                    log::warn!("capture ended: {why}");
                }
            })
            .map_err(|e| e.to_string())?;
        match is_started.recv() {
            Ok(Ok(())) => Ok(Self {
                stop,
                thread: Some(thread),
            }),
            failed => {
                let _ = thread.join();
                Err(match failed {
                    Ok(Err(why)) => why,
                    _ => "the capture thread stopped".into(),
                })
            }
        }
    }

    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }
}

impl Drop for Session {
    /// Ends the capture and waits for it: no frame is handed out after this.
    fn drop(&mut self) {
        let _ = self.stop.try_send(());
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            log::warn!("the capture thread panicked");
        }
    }
}

/// Keeps WinRT until the program ends. Threads of its own outlive a capture, and once nothing uses
/// it, Windows unloads the code they are running.
fn keep_winrt() {
    static KEPT: Once = Once::new();
    KEPT.call_once(|| {
        // SAFETY: never undone. Should it fail, so does the first call of WinRT's, which says why.
        let _ = unsafe { CoIncrementMTAUsage() };
    });
}

/// The capture as its thread holds it.
struct Capture {
    device: IDirect3DDevice,
    copier: Copier,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    /// How close together its frames may come.
    min_interval: Duration,
    hwnd: isize,
    size: SizeInt32,
    arrived: Receiver<()>,
}

impl Capture {
    fn start(hwnd: isize, min_interval: Duration) -> Result<Self> {
        let (d3d, context) = d3d_device()?;
        // SAFETY: a device of ours, wrapped for WinRT.
        let device: IDirect3DDevice =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&d3d.cast::<IDXGIDevice>()?) }?.cast()?;
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        // SAFETY: a window that has closed by now is an error, not a fault.
        let item: GraphicsCaptureItem = unsafe { interop.CreateForWindow(handle(hwnd)) }?;
        let size = item.Size()?;

        // Free-threaded: it says so on a thread of its own, and the frames are taken here.
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&device, FORMAT, 1, size)?;
        let (arrive, arrived) = bounded(1);
        pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
            // Full: it hasn't looked since the last one.
            let _ = arrive.try_send(());
            Ok(())
        }))?;

        let session = pool.CreateCaptureSession(&item)?;
        session.SetIsCursorCaptureEnabled(false)?;
        // Windows 10 can't leave out the yellow capture border.
        let _ = session.SetIsBorderRequired(false);
        let mut capture = Self {
            device,
            copier: Copier::new(d3d, context),
            pool,
            session,
            min_interval: Duration::ZERO,
            hwnd,
            size,
            arrived,
        };
        capture.space(min_interval);
        capture.session.StartCapture()?;
        Ok(capture)
    }

    /// Hands out frames until it's stopped, the window closes, or a frame ends it.
    fn run(
        &mut self,
        stopped: &Receiver<()>,
        on_frame: &mut impl FnMut(GpuFrame<'_>) -> Result<ControlFlow<(), Duration>>,
    ) -> Result<()> {
        loop {
            select! {
                recv(stopped) -> _ => return Ok(()),
                recv(self.arrived) -> _ => {}
                default(QUIET) => {
                    // SAFETY: any value may be asked about.
                    if !unsafe { IsWindow(Some(handle(self.hwnd))) }.as_bool() {
                        log::info!("game window closed; capture ended");
                        return Ok(());
                    }
                    self.copier.check_device()?;
                    continue;
                }
            }
            let frame = match self.pool.TryGetNextFrame() {
                Ok(frame) => frame,
                // None, which isn't a failure: it was taken with the one before.
                Err(e) if e.code().is_ok() => continue,
                Err(e) => return Err(e),
            };
            let Some(texture) = self.texture(&frame)? else {
                continue;
            };
            let gpu = GpuFrame {
                texture,
                width: self.size.Width.max(0) as u32,
                height: self.size.Height.max(0) as u32,
                copier: &mut self.copier,
            };
            match on_frame(gpu)? {
                ControlFlow::Continue(apart) => self.space(apart),
                ControlFlow::Break(()) => return Ok(()),
            }
        }
    }

    /// Has Windows send frames no closer than `apart`: those it doesn't send cost nothing. Before
    /// Windows 11 24H2 it can't, and sends each one drawn, of which only those due are copied.
    fn space(&mut self, apart: Duration) {
        if apart != self.min_interval {
            let _ = self.session.SetMinUpdateInterval(apart.into());
            self.min_interval = apart;
        }
    }

    /// The frame's picture; `None` when the window has changed size. The frame still has the
    /// old one, so it's let go, and the next comes in the new.
    fn texture(&mut self, frame: &Direct3D11CaptureFrame) -> Result<Option<ID3D11Texture2D>> {
        let size = frame.ContentSize()?;
        if size != self.size {
            frame.Close()?;
            self.pool.Recreate(&self.device, FORMAT, 1, size)?;
            self.size = size;
            return Ok(None);
        }
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        // SAFETY: the surface of a frame we hold.
        unsafe { access.GetInterface() }.map(Some)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

fn d3d_device() -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let (mut device, mut context) = (None, None);
    // SAFETY: every out pointer is to a local.
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
    }
    device.zip(context).ok_or_else(windows::core::Error::empty)
}
