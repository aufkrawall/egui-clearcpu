//! CLEARCPU (#27): hands the pictures of the CPU renderer to Windows without tearing.
//!
//! Windows starts to read a window about a millisecond after `BitBlt` starts to write to it. If the
//! copy takes longer, the screen shows the upper part of the new picture above the lower part of
//! the old one. A swap chain only ever shows finished pictures.
//!
//! The swap chain belongs to WARP, the part of Windows that runs Direct3D on the CPU. So the
//! graphics driver is not loaded, which would take more than 100 MB. WARP only copies here.
//!
//! The few functions that this needs are called through the tables of their COM interfaces, because
//! `windows-sys` has no interfaces, and the fork does not depend on `windows`.

#![expect(unsafe_code)]

use core::{
    ffi::c_void,
    mem,
    ptr::{self, NonNull},
};

use windows_sys::{
    Win32::{
        Foundation::{HMODULE, HWND, RECT},
        System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
    },
    core::{GUID, HRESULT},
};

/// A picture in memory, from top to bottom.
pub(super) struct Picture<'a> {
    pub pixels: &'a [u32],

    /// The distance between two rows, in pixels.
    pub stride: u32,

    pub size: (u32, u32),
}

/// Shows pictures in one window. After the first one, `BitBlt` has no effect on that window.
pub(super) struct SwapChain {
    // In the order in which they are released.
    chain: Com,
    context: Context,

    size: (u32, u32),

    /// What changed with the last picture. The buffer for the next one does not have it yet.
    /// `None` if there was no picture of this size.
    missing: Option<RECT>,
}

const BUFFERS: u32 = 2;

impl SwapChain {
    pub fn new(window: HWND, size: (u32, u32)) -> Result<Self, String> {
        let (device, context) = warp_device()?;
        let dxgi_device = device.cast(&IDXGI_DEVICE)?;
        let adapter = dxgi_device.get("GetAdapter", |this, out| {
            // SAFETY: the signature of `IDXGIDevice::GetAdapter`.
            unsafe {
                let f: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT =
                    mem::transmute(dxgi_device.function(7));
                f(this, out)
            }
        })?;
        let factory = adapter.get("GetParent", |this, out| {
            // SAFETY: the signature of `IDXGIObject::GetParent`.
            unsafe {
                let f: unsafe extern "system" fn(
                    *mut c_void,
                    *const GUID,
                    *mut *mut c_void,
                ) -> HRESULT = mem::transmute(adapter.function(6));
                f(this, &IDXGI_FACTORY_2, out)
            }
        })?;

        let description = SwapChainDescription {
            width: size.0,
            height: size.1,
            format: FORMAT_B8G8R8A8,
            stereo: 0,
            sample_count: 1,
            sample_quality: 0,
            usage: 0x20, // DXGI_USAGE_RENDER_TARGET_OUTPUT
            buffers: BUFFERS,
            scaling: 1, // DXGI_SCALING_NONE: do not stretch the picture during a resize
            swap_effect: 3, // DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL
            alpha_mode: 3, // DXGI_ALPHA_MODE_IGNORE
            flags: 0,
        };
        let chain = factory.get("CreateSwapChainForHwnd", |this, out| {
            // SAFETY: the signature of `IDXGIFactory2::CreateSwapChainForHwnd`. The caller's
            // thread owns `window`.
            unsafe {
                let f: unsafe extern "system" fn(
                    *mut c_void,
                    *mut c_void,
                    HWND,
                    *const SwapChainDescription,
                    *const c_void,
                    *mut c_void,
                    *mut *mut c_void,
                ) -> HRESULT = mem::transmute(factory.function(15));
                f(
                    this,
                    device.0.as_ptr(),
                    window,
                    &raw const description,
                    ptr::null(),
                    ptr::null_mut(),
                    out,
                )
            }
        })?;
        // Keep DXGI from handling Alt+Enter and from watching the messages of the window.
        // SAFETY: the signature of `IDXGIFactory::MakeWindowAssociation`.
        let result = unsafe {
            let f: unsafe extern "system" fn(*mut c_void, HWND, u32) -> HRESULT =
                mem::transmute(factory.function(8));
            f(factory.0.as_ptr(), window, 1 | 2)
        };
        check("MakeWindowAssociation", result)?;

        Ok(Self {
            chain,
            context: Context(context),
            size,
            missing: None,
        })
    }

    /// Shows `picture`, which differs from the one before only in `changed`.
    ///
    /// After an error, the window needs a new swap chain.
    pub fn show(&mut self, picture: &Picture<'_>, changed: RECT) -> Result<(), String> {
        if picture.size != self.size {
            self.resize(picture.size)?;
        }
        let whole = everything(self.size);
        // The two buffers take turns, so this one lacks the changes of the last picture, too.
        let (changed, outdated) = match self.missing {
            Some(last) => match intersection(changed, whole) {
                Some(changed) => (changed, union(changed, last)),
                None => return Ok(()),
            },
            None => (whole, whole),
        };
        self.upload(picture, outdated)?;

        let mut dirty = changed;
        let parameters = PresentParameters {
            dirty_rects: u32::from(self.missing.is_some()), // none means everything
            dirty_rect: &raw mut dirty,
            scroll_rect: ptr::null_mut(),
            scroll_offset: ptr::null_mut(),
        };
        // The pacing of the frames is not done here. So do not wait for the display.
        // SAFETY: the signature of `IDXGISwapChain1::Present1`.
        let result = unsafe {
            let f: unsafe extern "system" fn(
                *mut c_void,
                u32,
                u32,
                *const PresentParameters,
            ) -> HRESULT = mem::transmute(self.chain.function(22));
            f(self.chain.0.as_ptr(), 0, 0, &raw const parameters)
        };
        check("Present1", result)?;
        self.missing = Some(changed);
        Ok(())
    }

    fn resize(&mut self, size: (u32, u32)) -> Result<(), String> {
        // The buffers can only be replaced when nothing uses them.
        self.context.flush();
        // SAFETY: the signature of `IDXGISwapChain::ResizeBuffers`.
        let result = unsafe {
            let f: unsafe extern "system" fn(*mut c_void, u32, u32, u32, i32, u32) -> HRESULT =
                mem::transmute(self.chain.function(13));
            f(
                self.chain.0.as_ptr(),
                BUFFERS,
                size.0,
                size.1,
                FORMAT_B8G8R8A8,
                0,
            )
        };
        check("ResizeBuffers", result)?;
        self.size = size;
        self.missing = None;
        Ok(())
    }

    /// Copies `area` of the picture to the buffer that is shown next.
    fn upload(&self, picture: &Picture<'_>, area: RECT) -> Result<(), String> {
        let buffer = self.chain.get("GetBuffer", |this, out| {
            // SAFETY: the signature of `IDXGISwapChain::GetBuffer`.
            unsafe {
                let f: unsafe extern "system" fn(
                    *mut c_void,
                    u32,
                    *const GUID,
                    *mut *mut c_void,
                ) -> HRESULT = mem::transmute(self.chain.function(9));
                f(this, 0, &ID3D11_TEXTURE_2D, out)
            }
        })?;
        let [left, top, right, bottom] =
            [area.left, area.top, area.right, area.bottom].map(|v| v as u32); // inside the picture
        let stride = picture.stride as usize;
        let source = picture
            .pixels
            .get(
                top as usize * stride + left as usize
                    ..(bottom as usize - 1) * stride + right as usize,
            )
            .ok_or("the picture is too small")?;
        let bounds = D3dBox {
            left,
            top,
            front: 0,
            right,
            bottom,
            back: 1,
        };
        // SAFETY: the signature of `ID3D11DeviceContext::UpdateSubresource`. `source` reaches from
        // the first to the last pixel of `bounds`, and the function has read it when it returns.
        unsafe {
            let f: unsafe extern "system" fn(
                *mut c_void,
                *mut c_void,
                u32,
                *const D3dBox,
                *const c_void,
                u32,
                u32,
            ) = mem::transmute(self.context.0.function(48));
            f(
                self.context.0.0.as_ptr(),
                buffer.0.as_ptr(),
                0,
                &raw const bounds,
                source.as_ptr().cast(),
                picture.stride * 4,
                0,
            );
        }
        Ok(())
    }
}

/// Direct3D releases objects only when it gets to it. A window cannot have a new swap chain before
/// the old one is gone, so this makes sure of that.
struct Context(Com);

impl Context {
    fn flush(&self) {
        // SAFETY: the signature of `ID3D11DeviceContext::Flush`.
        unsafe {
            let f: unsafe extern "system" fn(*mut c_void) = mem::transmute(self.0.function(111));
            f(self.0.0.as_ptr());
        }
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        self.flush();
    }
}

/// A device that runs on the CPU, and its context.
fn warp_device() -> Result<(Com, Com), String> {
    type CreateDevice = unsafe extern "system" fn(
        *mut c_void,
        i32,
        HMODULE,
        u32,
        *const i32,
        u32,
        u32,
        *mut *mut c_void,
        *mut i32,
        *mut *mut c_void,
    ) -> HRESULT;

    // Loaded only when it is needed, and only from the folder of Windows.
    // SAFETY: the name ends with a zero. The library stays loaded.
    let library = unsafe {
        LoadLibraryExW(
            windows_sys::w!("d3d11.dll"),
            ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    };
    if library.is_null() {
        return Err(format!("d3d11.dll: {}", std::io::Error::last_os_error()));
    }
    // SAFETY: `library` is valid and the name ends with a zero.
    let create = unsafe { GetProcAddress(library, windows_sys::s!("D3D11CreateDevice")) }
        .ok_or("d3d11.dll has no D3D11CreateDevice")?;
    // SAFETY: the signature of `D3D11CreateDevice`.
    let create: CreateDevice = unsafe { mem::transmute(create) };

    const DRIVER_TYPE_WARP: i32 = 5;
    const SINGLETHREADED: u32 = 0x1;
    const BGRA_SUPPORT: u32 = 0x20;
    const SDK_VERSION: u32 = 7;
    let (mut device, mut context) = (ptr::null_mut(), ptr::null_mut());
    // SAFETY: optional parameters are null, and the others outlive the call.
    let result = unsafe {
        create(
            ptr::null_mut(),
            DRIVER_TYPE_WARP,
            ptr::null_mut(),
            SINGLETHREADED | BGRA_SUPPORT,
            ptr::null(),
            0,
            SDK_VERSION,
            &raw mut device,
            ptr::null_mut(),
            &raw mut context,
        )
    };
    let (device, context) = (Com::from_raw(device), Com::from_raw(context));
    check("D3D11CreateDevice", result)?;
    device.zip(context).ok_or_else(|| "no device".to_owned())
}

/// A reference to a COM object.
struct Com(NonNull<c_void>);

impl Com {
    /// Takes over a reference that a function returned.
    fn from_raw(object: *mut c_void) -> Option<Self> {
        NonNull::new(object).map(Self)
    }

    /// The function at `index` in the table of the object's interface, including those of the
    /// interfaces that it extends.
    ///
    /// # Safety
    /// The interface must have that many functions.
    unsafe fn function(&self, index: usize) -> *const c_void {
        // SAFETY: a COM object starts with the address of its table.
        unsafe { *(*self.0.as_ptr().cast::<*const *const c_void>()).add(index) }
    }

    /// The object that `call` returns through its second parameter.
    fn get(
        &self,
        name: &str,
        call: impl FnOnce(*mut c_void, *mut *mut c_void) -> HRESULT,
    ) -> Result<Self, String> {
        let mut object = ptr::null_mut();
        let result = call(self.0.as_ptr(), &raw mut object);
        let object = Self::from_raw(object);
        check(name, result)?;
        object.ok_or_else(|| format!("{name} returned nothing"))
    }

    fn cast(&self, interface: &GUID) -> Result<Self, String> {
        self.get("QueryInterface", |this, out| {
            // SAFETY: the signature of `IUnknown::QueryInterface`.
            unsafe {
                let f: unsafe extern "system" fn(
                    *mut c_void,
                    *const GUID,
                    *mut *mut c_void,
                ) -> HRESULT = mem::transmute(self.function(0));
                f(this, ptr::from_ref(interface), out)
            }
        })
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: the signature of `IUnknown::Release`. This reference is not used again.
        unsafe {
            let f: unsafe extern "system" fn(*mut c_void) -> u32 = mem::transmute(self.function(2));
            f(self.0.as_ptr());
        }
    }
}

fn check(name: &str, result: HRESULT) -> Result<(), String> {
    if result < 0 {
        Err(format!("{name} failed: {result:#010X}"))
    } else {
        Ok(())
    }
}

fn everything(size: (u32, u32)) -> RECT {
    RECT {
        left: 0,
        top: 0,
        right: i32::try_from(size.0).unwrap_or(i32::MAX),
        bottom: i32::try_from(size.1).unwrap_or(i32::MAX),
    }
}

fn union(a: RECT, b: RECT) -> RECT {
    RECT {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    }
}

fn intersection(a: RECT, b: RECT) -> Option<RECT> {
    let both = RECT {
        left: a.left.max(b.left),
        top: a.top.max(b.top),
        right: a.right.min(b.right),
        bottom: a.bottom.min(b.bottom),
    };
    (both.left < both.right && both.top < both.bottom).then_some(both)
}

const FORMAT_B8G8R8A8: i32 = 87;

const IDXGI_DEVICE: GUID = GUID::from_u128(0x54ec77fa_1377_44e6_8c32_88fd5f44c84c);
const IDXGI_FACTORY_2: GUID = GUID::from_u128(0x50c83a1c_e072_4c48_87b0_3630fa36a6d0);
const ID3D11_TEXTURE_2D: GUID = GUID::from_u128(0x6f15aaf2_d208_4e89_9ab4_489535d34f9c);

/// `DXGI_SWAP_CHAIN_DESC1`
#[repr(C)]
struct SwapChainDescription {
    width: u32,
    height: u32,
    format: i32,
    stereo: i32,
    sample_count: u32,
    sample_quality: u32,
    usage: u32,
    buffers: u32,
    scaling: i32,
    swap_effect: i32,
    alpha_mode: i32,
    flags: u32,
}

/// `DXGI_PRESENT_PARAMETERS`
#[repr(C)]
struct PresentParameters {
    dirty_rects: u32,
    dirty_rect: *mut RECT,
    scroll_rect: *mut RECT,
    scroll_offset: *mut c_void,
}

/// `D3D11_BOX`
#[repr(C)]
struct D3dBox {
    left: u32,
    top: u32,
    front: u32,
    right: u32,
    bottom: u32,
    back: u32,
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_POPUP};

    use super::*;

    /// Calls every function through its table, also with a new size. A wrong position or signature
    /// in there would crash or fail.
    #[test]
    fn pictures_of_changing_size_reach_a_hidden_window() {
        // SAFETY: the class belongs to Windows and the strings end with a zero.
        let window = unsafe {
            CreateWindowExW(
                0,
                windows_sys::w!("Static"),
                windows_sys::w!(""),
                WS_POPUP, // not visible
                0,
                0,
                300,
                200,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            )
        };
        assert!(!window.is_null(), "no window");
        let pixels = vec![0x0011_2233; 320 * 200];
        let mut chain = SwapChain::new(window, (300, 200)).expect("Windows 10 has WARP");
        for (size, changed) in [
            ((300, 200), everything((300, 200))),
            ((300, 200), rect(10, 20, 30, 40)),
            ((300, 200), rect(290, 190, 999, 999)),
            ((300, 200), rect(500, 0, 600, 10)),
            ((310, 150), rect(0, 0, 1, 1)),
            ((310, 150), rect(309, 149, 310, 150)),
            ((1, 1), rect(0, 0, 1, 1)),
        ] {
            let picture = Picture {
                pixels: &pixels,
                stride: 320,
                size,
            };
            assert_eq!(chain.show(&picture, changed), Ok(()), "at {size:?}");
        }
        let too_large = Picture {
            pixels: &pixels,
            stride: 320,
            size: (320, 201),
        };
        assert!(
            chain.show(&too_large, rect(0, 0, 1, 1)).is_err(),
            "must not read behind the picture"
        );
        // A window that was hidden for a while gets a new one.
        drop(chain);
        drop(SwapChain::new(window, (300, 200)).expect("the old one is gone"));
        // SAFETY: created above, on this thread.
        unsafe { DestroyWindow(window) };
    }

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }
}
