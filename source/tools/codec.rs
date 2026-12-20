//! libvips 8.x is the codec and resampler used to author the approved PNGs.
//! Keep it out of both the application and the runtime tests.
use super::*;
use libloading::Library;
use std::ffi::{CStr, c_char, c_void};
use std::ptr::null_mut;

type Ptr = *mut c_void;
type Unary = unsafe extern "C" fn(Ptr, *mut Ptr, ...) -> i32;
type Save = unsafe extern "C" fn(Ptr, *mut Ptr, *mut usize, ...) -> i32;
const END: *const c_char = std::ptr::null();

macro_rules! api {
    ($($name:ident: $ty:ty),* $(,)?)=>{
        pub struct Codec { $($name:$ty,)* _lib:Library }
        impl Codec {
            pub fn open()->Result<Self>{
                let lib=env::var_os("VIPS_LIB").map(std::path::PathBuf::from);
                let path=if let Some(p)=lib {p.canonicalize().context("VIPS_LIB must identify the libvips shared library")?}
                else if cfg!(target_os="linux") {"libvips.so.42".into()}
                else {anyhow::bail!("Set VIPS_LIB to the path of libvips-42.dll")};
                // SAFETY: each signature here matches the libvips 8 C ABI. Keep
                // the library loaded until all images and exported buffers drop.
                unsafe{
                    let dll=Library::new(path).context("load libvips")?;
                    let api=Self{$($name:*dll.get::<$ty>(stringify!($name).as_bytes())?,)*_lib:dll};
                    ensure!((api.vips_init)(c"cats-tools".as_ptr())==0,"{}",api.error());
                    (api.vips_cache_set_max)(0);
                    Ok(api)
                }
            }
        }
    }
}
api! {
 vips_init:unsafe extern "C" fn(*const c_char)->i32,
 vips_cache_set_max:unsafe extern "C" fn(i32),
 vips_shutdown:unsafe extern "C" fn(),
 vips_error_buffer:unsafe extern "C" fn()->*const c_char,
 vips_error_clear:unsafe extern "C" fn(),
 vips_image_new_from_buffer:unsafe extern "C" fn(*const c_void,usize,*const c_char,...)->Ptr,
 vips_image_new_from_memory_copy:unsafe extern "C" fn(*const c_void,usize,i32,i32,i32,i32)->Ptr,
 vips_image_write_to_memory:unsafe extern "C" fn(Ptr,*mut usize)->Ptr,
 vips_image_get_width:unsafe extern "C" fn(Ptr)->i32,
 vips_image_get_height:unsafe extern "C" fn(Ptr)->i32,
 vips_image_get_bands:unsafe extern "C" fn(Ptr)->i32,
 vips_image_get_format:unsafe extern "C" fn(Ptr)->i32,
 vips_icc_transform:unsafe extern "C" fn(Ptr,*mut Ptr,*const c_char,...)->i32,
 vips_premultiply:Unary,
 vips_resize:unsafe extern "C" fn(Ptr,*mut Ptr,f64,...)->i32,
 vips_unpremultiply:Unary,
 vips_cast:unsafe extern "C" fn(Ptr,*mut Ptr,i32,...)->i32,
 vips_pngsave_buffer:Save,
 vips_webpsave_buffer:Save,
 g_object_unref:unsafe extern "C" fn(Ptr),
 g_free:unsafe extern "C" fn(Ptr),
}
// Each command opens libvips once. Stop its worker threads before unloading.
impl Drop for Codec {
    fn drop(&mut self) {
        unsafe { (self.vips_shutdown)() }
    }
}
struct Image<'a>(&'a Codec, Ptr);
impl Drop for Image<'_> {
    fn drop(&mut self) {
        unsafe { (self.0.g_object_unref)(self.1) }
    }
}
impl Codec {
    fn error(&self) -> String {
        unsafe {
            let msg = CStr::from_ptr((self.vips_error_buffer)())
                .to_string_lossy()
                .into_owned();
            (self.vips_error_clear)();
            msg
        }
    }
    fn image(&self, p: Ptr) -> Result<Image<'_>> {
        ensure!(!p.is_null(), "libvips: {}", self.error());
        Ok(Image(self, p))
    }
    fn bytes(&self, ptr: Ptr, len: usize) -> Result<Vec<u8>> {
        ensure!(!ptr.is_null(), "libvips: {}", self.error());
        // All buffer exporters below transfer ownership via glib.
        unsafe {
            let out = std::slice::from_raw_parts(ptr.cast::<u8>(), len).to_vec();
            (self.g_free)(ptr);
            Ok(out)
        }
    }
    fn raw(&self, data: &[u8], w: usize, h: usize) -> Result<Image<'_>> {
        ensure!(
            w > 0 && h > 0 && w <= 16384 && h <= 16384 && data.len() == w * h * 4,
            "invalid RGBA geometry {w}x{h}"
        );
        self.image(unsafe {
            (self.vips_image_new_from_memory_copy)(
                data.as_ptr().cast(),
                data.len(),
                w as i32,
                h as i32,
                4,
                0,
            )
        })
    }
    fn pixels(&self, im: &Image<'_>, w: usize, h: usize, rgb_allowed: bool) -> Result<Vec<u8>> {
        unsafe {
            let bands = (self.vips_image_get_bands)(im.1);
            ensure!(
                (self.vips_image_get_width)(im.1) == w as i32
                    && (self.vips_image_get_height)(im.1) == h as i32
                    && (self.vips_image_get_format)(im.1) == 0
                    && (bands == 4 || rgb_allowed && bands == 3),
                "unexpected image, expected {w}x{h} 8-bit, got {}x{} {bands} bands",
                (self.vips_image_get_width)(im.1),
                (self.vips_image_get_height)(im.1)
            );
            let mut n = 0;
            let bytes = self.bytes((self.vips_image_write_to_memory)(im.1, &mut n), n)?;
            ensure!(bytes.len() == w * h * bands as usize);
            if bands == 4 {
                Ok(bytes)
            } else {
                Ok(bytes
                    .chunks_exact(3)
                    .flat_map(|p| [p[0], p[1], p[2], 255])
                    .collect())
            }
        }
    }
    pub fn decode(&self, data: &[u8], w: usize, h: usize, rgb_allowed: bool) -> Result<Vec<u8>> {
        // Force evaluation while the caller's encoded bytes are alive.
        let im = self.image(unsafe {
            (self.vips_image_new_from_buffer)(data.as_ptr().cast(), data.len(), c"".as_ptr(), END)
        })?;
        // The approved JPEGs contain an ICC profile. Convert to the same
        // sRGB working space before cropping, including transparent pixels.
        if data.starts_with(&[0xff, 0xd8]) {
            let mut p = null_mut();
            unsafe {
                ensure!(
                    (self.vips_icc_transform)(
                        im.1,
                        &mut p,
                        c"srgb".as_ptr(),
                        c"embedded".as_ptr(),
                        1i32,
                        c"intent".as_ptr(),
                        0i32,
                        END
                    ) == 0,
                    "{}",
                    self.error()
                )
            }
            self.pixels(&self.image(p)?, w, h, rgb_allowed)
        } else {
            self.pixels(&im, w, h, rgb_allowed)
        }
    }
    pub fn resize(&self, data: &[u8], w: usize, h: usize, dw: usize, dh: usize) -> Result<Vec<u8>> {
        let input = self.raw(data, w, h)?;
        let mut p = null_mut();
        // Interpolate premultiplied colors, then return straight 8-bit RGBA.
        unsafe {
            ensure!(
                (self.vips_premultiply)(input.1, &mut p, END) == 0,
                "{}",
                self.error()
            );
            let floats = self.image(p)?;
            // The approved pipeline quantizes premultiplied data before resampling.
            ensure!(
                (self.vips_cast)(floats.1, &mut p, 0, END) == 0,
                "{}",
                self.error()
            );
            let pre = self.image(p)?;
            ensure!(
                (self.vips_resize)(
                    pre.1,
                    &mut p,
                    1.0 / (w as f64 / dw as f64),
                    c"vscale".as_ptr(),
                    1.0 / (h as f64 / dh as f64),
                    c"kernel".as_ptr(),
                    5i32,
                    END
                ) == 0,
                "{}",
                self.error()
            );
            let scaled = self.image(p)?;
            ensure!(
                (self.vips_unpremultiply)(scaled.1, &mut p, END) == 0,
                "{}",
                self.error()
            );
            let rgba = self.image(p)?;
            ensure!(
                (self.vips_cast)(rgba.1, &mut p, 0, END) == 0,
                "{}",
                self.error()
            );
            self.pixels(&self.image(p)?, dw, dh, false)
        }
    }
    pub fn png(&self, data: &[u8], w: usize, h: usize, adaptive: bool) -> Result<Vec<u8>> {
        let im = self.raw(data, w, h)?;
        let mut out = null_mut();
        let mut n = 0;
        unsafe {
            ensure!(
                (self.vips_pngsave_buffer)(
                    im.1,
                    &mut out,
                    &mut n,
                    c"compression".as_ptr(),
                    9i32,
                    c"filter".as_ptr(),
                    if adaptive { 248i32 } else { 8i32 },
                    c"keep".as_ptr(),
                    0i32,
                    END
                ) == 0,
                "{}",
                self.error()
            );
        }
        self.bytes(out, n)
    }
    pub fn webp(&self, data: &[u8], w: usize, h: usize) -> Result<Vec<u8>> {
        let im = self.raw(data, w, h)?;
        let mut out = null_mut();
        let mut n = 0;
        unsafe {
            ensure!(
                (self.vips_webpsave_buffer)(
                    im.1,
                    &mut out,
                    &mut n,
                    c"Q".as_ptr(),
                    80i32,
                    c"lossless".as_ptr(),
                    1i32,
                    c"effort".as_ptr(),
                    2i32,
                    c"keep".as_ptr(),
                    0i32,
                    END
                ) == 0,
                "{}",
                self.error()
            );
        }
        self.bytes(out, n)
    }
}
