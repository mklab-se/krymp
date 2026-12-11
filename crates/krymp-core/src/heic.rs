//! HEIC through the operating system.
//!
//! HEIC is HEVC video compression inside a HEIF container. HEVC is patented
//! and there is no small, permissively licensed encoder to bundle, but macOS
//! ships one (often hardware accelerated) behind ImageIO. Calling it costs
//! krymp no binary size. Other platforms report that HEIC is unavailable.

#[cfg(not(target_os = "macos"))]
use crate::{Result, picture::Picture};

#[cfg(not(target_os = "macos"))]
pub fn decode(_data: &[u8]) -> Result<Picture> {
    Err(crate::Error::HeicUnsupported)
}

#[cfg(not(target_os = "macos"))]
pub fn encode(_pic: &Picture, _quality: u8) -> Result<Vec<u8>> {
    Err(crate::Error::HeicUnsupported)
}

#[cfg(target_os = "macos")]
pub use macos::{decode, encode};

#[cfg(target_os = "macos")]
#[allow(non_upper_case_globals, non_snake_case)]
mod macos {
    use std::ffi::c_void;
    use std::ptr;

    use crate::picture::Picture;
    use crate::{Error, Result};

    /// Any CoreFoundation or CoreGraphics object. They all share `CFRelease`.
    type Ref = *const c_void;

    #[repr(C)]
    struct CGRect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    }

    const kCFNumberSInt32Type: isize = 3;
    const kCFNumberFloat64Type: isize = 6;
    const kCFStringEncodingUTF8: u32 = 0x0800_0100;
    // CGImageAlphaInfo values.
    const kCGImageAlphaPremultipliedLast: u32 = 1;
    const kCGImageAlphaNoneSkipLast: u32 = 5;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        static kCFBooleanTrue: Ref;
        fn CFRelease(object: Ref);
        fn CFDataCreate(allocator: Ref, bytes: *const u8, length: isize) -> Ref;
        fn CFDataCreateMutable(allocator: Ref, capacity: isize) -> Ref;
        fn CFDataGetBytePtr(data: Ref) -> *const u8;
        fn CFDataGetLength(data: Ref) -> isize;
        fn CFDictionaryCreate(
            allocator: Ref,
            keys: *const Ref,
            values: *const Ref,
            count: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> Ref;
        fn CFNumberCreate(allocator: Ref, number_type: isize, value: *const c_void) -> Ref;
        fn CFStringCreateWithBytes(
            allocator: Ref,
            bytes: *const u8,
            length: isize,
            encoding: u32,
            is_external: u8,
        ) -> Ref;
    }

    #[link(name = "ImageIO", kind = "framework")]
    unsafe extern "C" {
        static kCGImageSourceCreateThumbnailFromImageAlways: Ref;
        static kCGImageSourceCreateThumbnailWithTransform: Ref;
        static kCGImageSourceThumbnailMaxPixelSize: Ref;
        static kCGImageDestinationLossyCompressionQuality: Ref;
        fn CGImageSourceCreateWithData(data: Ref, options: Ref) -> Ref;
        fn CGImageSourceCreateImageAtIndex(source: Ref, index: usize, options: Ref) -> Ref;
        fn CGImageSourceCreateThumbnailAtIndex(source: Ref, index: usize, options: Ref) -> Ref;
        fn CGImageDestinationCreateWithData(data: Ref, uti: Ref, count: usize, options: Ref)
        -> Ref;
        fn CGImageDestinationAddImage(destination: Ref, image: Ref, properties: Ref);
        fn CGImageDestinationFinalize(destination: Ref) -> bool;
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        static kCGColorSpaceSRGB: Ref;
        fn CGColorSpaceCreateWithName(name: Ref) -> Ref;
        fn CGColorSpaceCreateWithICCData(data: Ref) -> Ref;
        fn CGColorSpaceGetNumberOfComponents(space: Ref) -> usize;
        fn CGImageGetWidth(image: Ref) -> usize;
        fn CGImageGetHeight(image: Ref) -> usize;
        fn CGImageGetAlphaInfo(image: Ref) -> u32;
        fn CGBitmapContextCreate(
            data: *mut c_void,
            width: usize,
            height: usize,
            bits_per_component: usize,
            bytes_per_row: usize,
            space: Ref,
            bitmap_info: u32,
        ) -> Ref;
        fn CGBitmapContextCreateImage(context: Ref) -> Ref;
        fn CGContextDrawImage(context: Ref, rect: CGRect, image: Ref);
    }

    /// An owned system object, released when dropped.
    struct Owned(Ref);

    impl Owned {
        /// Take ownership of a freshly created object; `None` if creation failed.
        fn new(object: Ref) -> Option<Owned> {
            (!object.is_null()).then_some(Owned(object))
        }
    }

    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: `self.0` is non-null and we hold the one reference that
            // the Create/Copy function gave us.
            unsafe { CFRelease(self.0) }
        }
    }

    fn data(bytes: &[u8]) -> Option<Owned> {
        // SAFETY: the pointer and length describe `bytes`; CFData copies them.
        Owned::new(unsafe { CFDataCreate(ptr::null(), bytes.as_ptr(), bytes.len() as isize) })
    }

    fn dictionary(pairs: &[(Ref, Ref)]) -> Option<Owned> {
        let keys: Vec<Ref> = pairs.iter().map(|p| p.0).collect();
        let values: Vec<Ref> = pairs.iter().map(|p| p.1).collect();
        // SAFETY: both arrays hold `pairs.len()` valid objects, and the type
        // callbacks make the dictionary retain them.
        Owned::new(unsafe {
            CFDictionaryCreate(
                ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                pairs.len() as isize,
                &raw const kCFTypeDictionaryKeyCallBacks,
                &raw const kCFTypeDictionaryValueCallBacks,
            )
        })
    }

    fn srgb() -> Option<Owned> {
        // SAFETY: `kCGColorSpaceSRGB` is a constant string owned by the system.
        Owned::new(unsafe { CGColorSpaceCreateWithName(kCGColorSpaceSRGB) })
    }

    /// Decode a HEIC file into upright sRGB pixels.
    pub fn decode(input: &[u8]) -> Result<Picture> {
        let fail = |what: &str| Error::Decode(format!("HEIC: {what}"));
        let input = data(input).ok_or_else(|| fail("out of memory"))?;
        // SAFETY: `input` is a valid CFData; a null options dictionary is allowed.
        let source = Owned::new(unsafe { CGImageSourceCreateWithData(input.0, ptr::null()) })
            .ok_or_else(|| fail("not a readable image"))?;

        // The stored image may be rotated (phones store the sensor's view and
        // an orientation flag). Asking for a "thumbnail" as large as the image
        // itself makes ImageIO hand back the full picture, turned upright.
        // SAFETY: `source` is a valid image source.
        let stored =
            Owned::new(unsafe { CGImageSourceCreateImageAtIndex(source.0, 0, ptr::null()) })
                .ok_or_else(|| fail("no image inside"))?;
        // SAFETY: `stored` is a valid CGImage.
        let longest = unsafe { CGImageGetWidth(stored.0).max(CGImageGetHeight(stored.0)) } as i32;
        // SAFETY: the pointer is to a live i32, matching the SInt32 type.
        let longest = Owned::new(unsafe {
            CFNumberCreate(
                ptr::null(),
                kCFNumberSInt32Type,
                (&raw const longest).cast(),
            )
        })
        .ok_or_else(|| fail("out of memory"))?;
        // SAFETY: the keys and `kCFBooleanTrue` are constants owned by the system.
        let options = unsafe {
            dictionary(&[
                (kCGImageSourceCreateThumbnailFromImageAlways, kCFBooleanTrue),
                (kCGImageSourceCreateThumbnailWithTransform, kCFBooleanTrue),
                (kCGImageSourceThumbnailMaxPixelSize, longest.0),
            ])
        }
        .ok_or_else(|| fail("out of memory"))?;
        // SAFETY: `source` and `options` are valid.
        let image =
            Owned::new(unsafe { CGImageSourceCreateThumbnailAtIndex(source.0, 0, options.0) })
                .ok_or_else(|| fail("could not decode (is HEVC available on this Mac?)"))?;

        // SAFETY: `image` is a valid CGImage.
        let (width, height, alpha) = unsafe {
            (
                CGImageGetWidth(image.0),
                CGImageGetHeight(image.0),
                CGImageGetAlphaInfo(image.0),
            )
        };
        // Alpha info 1 to 4 means the image carries real alpha.
        let has_alpha = (1..=4).contains(&alpha);
        let mut rgba = vec![0u8; width * height * 4];
        let space = srgb().ok_or_else(|| fail("no sRGB colour space"))?;
        // Drawing into an sRGB bitmap converts from whatever the file uses
        // (Display P3 on recent phones), so the colours look the same without
        // carrying a profile along.
        // SAFETY: `rgba` holds exactly height rows of width*4 bytes and
        // outlives the context, which is dropped at the end of this block.
        unsafe {
            let context = Owned::new(CGBitmapContextCreate(
                rgba.as_mut_ptr().cast(),
                width,
                height,
                8,
                width * 4,
                space.0,
                if has_alpha {
                    kCGImageAlphaPremultipliedLast
                } else {
                    kCGImageAlphaNoneSkipLast
                },
            ))
            .ok_or_else(|| fail("could not allocate a bitmap"))?;
            let rect = CGRect {
                x: 0.0,
                y: 0.0,
                width: width as f64,
                height: height as f64,
            };
            CGContextDrawImage(context.0, rect, image.0);
        }

        for p in rgba.as_chunks_mut::<4>().0.iter_mut() {
            if !has_alpha {
                p[3] = 255;
            } else if p[3] != 0 && p[3] != 255 {
                // CoreGraphics only draws premultiplied; undo that.
                let a = p[3] as u32;
                for c in &mut p[..3] {
                    *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        Ok(Picture {
            width: width as u32,
            height: height as u32,
            rgba,
            icc: None,
        })
    }

    /// Encode pixels as HEIC at `quality` (1 to 100).
    pub fn encode(pic: &Picture, quality: u8) -> Result<Vec<u8>> {
        let fail = |what: &str| Error::Encode(format!("HEIC: {what}"));
        let (width, height) = (pic.width as usize, pic.height as usize);
        let has_alpha = pic.has_alpha();

        // CoreGraphics wants premultiplied alpha.
        let mut pixels = pic.rgba.clone();
        if has_alpha {
            for p in pixels.as_chunks_mut::<4>().0.iter_mut() {
                let a = p[3] as u32;
                for c in &mut p[..3] {
                    *c = ((*c as u32 * a + 127) / 255) as u8;
                }
            }
        }

        // Tag the pixels with the profile they came with, if it is a usable
        // RGB profile; otherwise they are sRGB.
        let profile = pic.icc.as_deref().and_then(data).and_then(|icc| {
            // SAFETY: `icc` is a valid CFData; a bad profile yields null.
            let space = Owned::new(unsafe { CGColorSpaceCreateWithICCData(icc.0) })?;
            // SAFETY: `space` is a valid colour space.
            (unsafe { CGColorSpaceGetNumberOfComponents(space.0) } == 3).then_some(space)
        });
        let space = match profile {
            Some(space) => space,
            None => srgb().ok_or_else(|| fail("no sRGB colour space"))?,
        };

        // SAFETY: `pixels` holds exactly height rows of width*4 bytes and
        // outlives the context; CGBitmapContextCreateImage copies the pixels.
        let image = unsafe {
            let context = Owned::new(CGBitmapContextCreate(
                pixels.as_mut_ptr().cast(),
                width,
                height,
                8,
                width * 4,
                space.0,
                if has_alpha {
                    kCGImageAlphaPremultipliedLast
                } else {
                    kCGImageAlphaNoneSkipLast
                },
            ))
            .ok_or_else(|| fail("could not allocate a bitmap"))?;
            Owned::new(CGBitmapContextCreateImage(context.0))
        }
        .ok_or_else(|| fail("could not build the image"))?;

        const UTI: &[u8] = b"public.heic";
        // SAFETY: pointer and length describe `UTI`, which is valid UTF-8.
        let uti = Owned::new(unsafe {
            CFStringCreateWithBytes(
                ptr::null(),
                UTI.as_ptr(),
                UTI.len() as isize,
                kCFStringEncodingUTF8,
                0,
            )
        })
        .ok_or_else(|| fail("out of memory"))?;
        // SAFETY: a null allocator and zero capacity mean "default, growable".
        let output = Owned::new(unsafe { CFDataCreateMutable(ptr::null(), 0) })
            .ok_or_else(|| fail("out of memory"))?;
        // SAFETY: `output` and `uti` are valid.
        let destination = Owned::new(unsafe {
            CGImageDestinationCreateWithData(output.0, uti.0, 1, ptr::null())
        })
        .ok_or_else(|| fail("this Mac has no HEIC encoder"))?;

        let quality = quality.clamp(1, 100) as f64 / 100.0;
        // SAFETY: the pointer is to a live f64, matching the Float64 type.
        let quality = Owned::new(unsafe {
            CFNumberCreate(
                ptr::null(),
                kCFNumberFloat64Type,
                (&raw const quality).cast(),
            )
        })
        .ok_or_else(|| fail("out of memory"))?;
        // SAFETY: the key is a constant owned by the system.
        let properties =
            unsafe { dictionary(&[(kCGImageDestinationLossyCompressionQuality, quality.0)]) }
                .ok_or_else(|| fail("out of memory"))?;

        // SAFETY: all three objects are valid; Finalize writes into `output`,
        // whose bytes are then copied out while it is still alive.
        unsafe {
            CGImageDestinationAddImage(destination.0, image.0, properties.0);
            if !CGImageDestinationFinalize(destination.0) {
                return Err(fail("the system encoder refused the image"));
            }
            let length = CFDataGetLength(output.0) as usize;
            Ok(std::slice::from_raw_parts(CFDataGetBytePtr(output.0), length).to_vec())
        }
    }
}
