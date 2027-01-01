//! Copies frames off the GPU.
//!
//! Waiting for the GPU can cost more than the copying: `Map` has some drivers spin on threads of
//! theirs until the copy is done. So the copy raises a fence, the thread sleeps until it does, and
//! `Map` finds it finished.

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_FENCE_FLAG_NONE, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, ID3D11Device,
    ID3D11Device5, ID3D11DeviceContext, ID3D11DeviceContext4, ID3D11Fence, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::{Interface, Owned, Result};

use super::window::Area;
use crate::Pixels;

/// The longest to sleep for a copy before asking for it outright, which waits however long it
/// takes: a fence that never comes mustn't hold the capture.
const COPY_TIMEOUT_MS: u32 = 1_000;
/// The textures kept to copy into: one for the rows the consumer wants, one for whole frames.
const STAGED: usize = 2;

/// Copies frames to where the CPU can read them, into textures used again and again.
pub struct Copier {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    /// `None` where the driver has no fences: `Map` waits for the copy by itself there.
    fence: Option<Fence>,
    staging: Vec<(ID3D11Texture2D, (u32, u32))>,
}

impl Copier {
    pub fn new(device: ID3D11Device, context: ID3D11DeviceContext) -> Self {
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

    /// Copies an area of a frame and hands `read` its rows.
    pub fn read<T>(
        &mut self,
        from: &ID3D11Texture2D,
        area: Area,
        read: impl FnOnce(Pixels<'_>) -> T,
    ) -> Result<T> {
        let Area {
            left,
            top,
            width,
            height,
        } = area;
        let staging = self.staging(width, height)?;
        let area = D3D11_BOX {
            left,
            top,
            front: 0,
            right: left + width,
            bottom: top + height,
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
        let bytes = unsafe {
            std::slice::from_raw_parts(mapped.pData.cast::<u8>(), pitch * height as usize)
        };
        let out = read(Pixels {
            bytes,
            pitch,
            width,
            height,
        });
        // SAFETY: mapped above, and `bytes` isn't used after this.
        unsafe { self.context.Unmap(&staging, 0) };
        Ok(out)
    }

    /// Why the GPU is lost, if it is: the driver was updated or reset.
    pub fn check_device(&self) -> Result<()> {
        // SAFETY: no pointers.
        unsafe { self.device.GetDeviceRemovedReason() }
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
