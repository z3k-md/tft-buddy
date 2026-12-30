//! A Windows Graphics Capture session on a thread of its own, and the copy of its frames off the
//! GPU.
//!
//! Waiting for the GPU can cost more than the copying: `Map` has some drivers spin on threads of
//! theirs until the copy is done. So the copy raises a fence, the thread sleeps until it does, and
//! `Map` finds it finished.

use std::ffi::c_void;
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
use windows::Win32::Foundation::{HANDLE, HMODULE, HWND};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_FENCE_FLAG_NONE,
    D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device, ID3D11Device5, ID3D11DeviceContext,
    ID3D11DeviceContext4, ID3D11Fence, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
use windows::Win32::UI::WindowsAndMessaging::IsWindow;
use windows::core::{Interface, Owned, Result, factory};

const FORMAT: DirectXPixelFormat = DirectXPixelFormat::R8G8B8A8UIntNormalized;
/// The longest to sleep for a copy before asking for it outright, which waits however long it
/// takes: a fence that never comes mustn't hold the capture.
const COPY_TIMEOUT_MS: u32 = 1_000;
/// How long without a frame before looking whether the window is still there. The capture item's
/// own `Closed` event only comes to a thread that pumps messages.
const QUIET: Duration = Duration::from_millis(500);

/// What becomes of a capture after a frame.
pub enum Next {
    /// It goes on, with frames no closer than this from now on.
    Go(Duration),
    Stop,
}

/// A frame still on the GPU.
pub struct GpuFrame<'a> {
    texture: ID3D11Texture2D,
    pub width: u32,
    pub height: u32,
    copier: &'a mut Copier,
}

impl GpuFrame<'_> {
    /// Copies a box (left, top, right, bottom) of the frame off the GPU and hands `read` its
    /// rows, with how many bytes apart they start.
    pub fn read<T>(
        &mut self,
        area: (u32, u32, u32, u32),
        read: impl FnOnce(Mapped<'_>) -> T,
    ) -> Result<T> {
        self.copier.read(&self.texture, area, read)
    }
}

/// Rows of a frame, readable while the copy is mapped.
pub struct Mapped<'a> {
    pub raw: &'a [u8],
    pub pitch: usize,
}

/// A capture of a window under way. It ends when the window closes, when a frame says so or
/// fails, or when it's stopped.
pub struct Session {
    stop: Sender<()>,
    thread: Option<JoinHandle<()>>,
}

impl Session {
    /// Captures `hwnd` on a thread called `name`, handing it frames no closer than
    /// `min_interval`, until one says otherwise ([`Next::Go`]). Returns once the capture is running, or couldn't start.
    pub fn start<E: std::fmt::Display>(
        name: String,
        hwnd: isize,
        min_interval: Duration,
        mut on_frame: impl FnMut(GpuFrame<'_>) -> std::result::Result<Next, E> + Send + 'static,
    ) -> std::result::Result<Self, String> {
        let (stop, stopped) = bounded(1);
        let (started, is_started) = bounded(1);
        let thread = std::thread::Builder::new()
            .name(name)
            .spawn(move || {
                let _winrt = match WinRt::new() {
                    Ok(w) => w,
                    Err(e) => return drop(started.send(Err(e.to_string()))),
                };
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

/// This thread's use of WinRT.
struct WinRt;

impl WinRt {
    fn new() -> Result<Self> {
        // SAFETY: undone by `drop`, on the same thread.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }?;
        Ok(Self)
    }
}

impl Drop for WinRt {
    fn drop(&mut self) {
        // SAFETY: `new` initialized it on this thread, and what used it is gone: it's declared
        // first.
        unsafe { RoUninitialize() };
    }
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
        let item: GraphicsCaptureItem =
            unsafe { interop.CreateForWindow(HWND(hwnd as *mut c_void)) }?;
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
        // Windows 11 lets an unpackaged app skip the yellow capture border.
        session.SetIsBorderRequired(false)?;
        session.SetMinUpdateInterval(min_interval.into())?;
        let capture = Self {
            device,
            copier: Copier::new(d3d, context),
            pool,
            session,
            min_interval,
            hwnd,
            size,
            arrived,
        };
        capture.session.StartCapture()?;
        Ok(capture)
    }

    /// Hands out frames until it's stopped, the window closes, or a frame ends it.
    fn run<E: std::fmt::Display>(
        &mut self,
        stopped: &Receiver<()>,
        on_frame: &mut impl FnMut(GpuFrame<'_>) -> std::result::Result<Next, E>,
    ) -> std::result::Result<(), String> {
        loop {
            select! {
                recv(stopped) -> _ => return Ok(()),
                recv(self.arrived) -> _ => {}
                default(QUIET) => {
                    // SAFETY: any value may be asked about.
                    if unsafe { IsWindow(Some(HWND(self.hwnd as *mut c_void))) }.as_bool() {
                        continue;
                    }
                    log::info!("game window closed; capture ended");
                    return Ok(());
                }
            }
            // None: it was taken with the one before.
            let Ok(frame) = self.pool.TryGetNextFrame() else {
                continue;
            };
            let Some(texture) = self.texture(&frame).map_err(|e| e.to_string())? else {
                continue;
            };
            let gpu = GpuFrame {
                texture,
                width: self.size.Width.max(0) as u32,
                height: self.size.Height.max(0) as u32,
                copier: &mut self.copier,
            };
            match on_frame(gpu).map_err(|e| e.to_string())? {
                Next::Go(apart) => self.space(apart).map_err(|e| e.to_string())?,
                Next::Stop => return Ok(()),
            }
        }
    }

    /// Has Windows send frames no closer than `apart`: those it doesn't send cost nothing.
    fn space(&mut self, apart: Duration) -> Result<()> {
        if apart != self.min_interval {
            self.session.SetMinUpdateInterval(apart.into())?;
            self.min_interval = apart;
        }
        Ok(())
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

/// The textures kept to copy into: one for the rows the consumer wants, one for whole frames.
const STAGED: usize = 2;

/// Copies frames to where the CPU can read them, into textures used again and again.
struct Copier {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    /// `None` where the driver has no fences: `Map` waits for the copy by itself there.
    fence: Option<Fence>,
    staging: Vec<(ID3D11Texture2D, (u32, u32))>,
}

impl Copier {
    fn new(device: ID3D11Device, context: ID3D11DeviceContext) -> Self {
        let fence = Fence::new(&device, &context)
            .inspect_err(|e| log::info!("capture waits without a fence: {e}"))
            .ok();
        Self {
            device,
            context,
            fence,
            staging: Vec::with_capacity(STAGED),
        }
    }

    fn read<T>(
        &mut self,
        from: &ID3D11Texture2D,
        (left, top, right, bottom): (u32, u32, u32, u32),
        read: impl FnOnce(Mapped<'_>) -> T,
    ) -> Result<T> {
        let (width, height) = (right - left, bottom - top);
        let staging = self.staging(width, height)?;
        let area = D3D11_BOX {
            left,
            top,
            front: 0,
            right,
            bottom,
            back: 1,
        };
        // SAFETY: both textures are this device's, and the box is within the frame and as large
        // as the staging texture.
        unsafe {
            self.context
                .CopySubresourceRegion(&staging, 0, 0, 0, 0, from, 0, Some(&area));
        }
        if let Some(fence) = &mut self.fence {
            fence.wait(&self.context)?;
        }
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: a staging texture made for reading, unmapped below before it's used again.
        unsafe {
            self.context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        }
        let pitch = mapped.RowPitch as usize;
        // SAFETY: a mapped texture is `height` rows of `pitch` bytes, there until it's unmapped.
        let raw = unsafe {
            std::slice::from_raw_parts(mapped.pData.cast::<u8>(), pitch * height as usize)
        };
        let out = read(Mapped { raw, pitch });
        // SAFETY: mapped above, and `raw` isn't used after this.
        unsafe { self.context.Unmap(&staging, 0) };
        Ok(out)
    }

    /// The texture for copies of this size.
    fn staging(&mut self, width: u32, height: u32) -> Result<ID3D11Texture2D> {
        let kept = self.staging.iter().find(|(_, s)| *s == (width, height));
        if let Some((texture, _)) = kept {
            return Ok(texture.clone());
        }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..Default::default()
        };
        let mut texture = None;
        // SAFETY: the description and the out pointer are to locals.
        unsafe {
            self.device
                .CreateTexture2D(&desc, None, Some(&mut texture))?;
        }
        let texture = texture.ok_or_else(windows::core::Error::empty)?;
        // Sizes change with the window's, and then both do.
        if self.staging.len() >= STAGED {
            self.staging.remove(0);
        }
        self.staging.push((texture.clone(), (width, height)));
        Ok(texture)
    }
}

/// Says when the GPU has done what it was given.
struct Fence {
    fence: ID3D11Fence,
    context: ID3D11DeviceContext4,
    event: Owned<HANDLE>,
    value: u64,
}

impl Fence {
    fn new(device: &ID3D11Device, context: &ID3D11DeviceContext) -> Result<Self> {
        let device: ID3D11Device5 = device.cast()?;
        let mut fence = None;
        // SAFETY: the out pointer is to a local; the event is closed by `Owned`.
        let event = unsafe {
            device.CreateFence(0, D3D11_FENCE_FLAG_NONE, &mut fence)?;
            Owned::new(CreateEventW(None, false, false, None)?)
        };
        Ok(Self {
            fence: fence.ok_or_else(windows::core::Error::empty)?,
            context: context.cast()?,
            event,
            value: 0,
        })
    }

    /// Sleeps until the GPU has done everything `context` was given so far.
    fn wait(&mut self, context: &ID3D11DeviceContext) -> Result<()> {
        self.value += 1;
        // SAFETY: the fence is `context`'s device's and the event is ours.
        unsafe {
            self.context.Signal(&self.fence, self.value)?;
            self.fence.SetEventOnCompletion(self.value, *self.event)?;
            context.Flush();
            // Late: `Map` waits for the rest. The event may then come during a later wait, whose
            // `Map` does the same.
            let _ = WaitForSingleObject(*self.event, COPY_TIMEOUT_MS);
        }
        Ok(())
    }
}
