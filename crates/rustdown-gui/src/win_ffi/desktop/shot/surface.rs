use super::{
    super::ocr::Pixels,
    model::{P, R},
};
use std::ptr;
use windows_sys::Win32::{
    Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, BitBlt, CAPTUREBLT, COLORONCOLOR,
        CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject,
        GdiAlphaBlend, GdiFlush, GetDC, HALFTONE, HBITMAP, HDC, HGDIOBJ, ReleaseDC, SRCCOPY,
        SelectObject, SetStretchBltMode, StretchBlt,
    },
    UI::WindowsAndMessaging::{
        CURSOR_SHOWING, CURSORINFO, DI_NORMAL, DrawIconEx, GetCursorInfo, GetIconInfo, ICONINFO,
    },
};
use zeroize::Zeroizing;

pub(super) struct Surface {
    pub dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    pub bounds: R,
}
impl Surface {
    #[allow(unsafe_code)]
    pub fn new(w: i32, h: i32) -> Option<Self> {
        if w <= 0 || h <= 0 || i64::from(w) * i64::from(h) > 40_000_000 {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = ptr::null_mut();
        // SAFETY: a private, top-down 32bpp DIB of checked dimensions stays selected in one memory DC.
        unsafe {
            let dc = CreateCompatibleDC(ptr::null_mut());
            if dc.is_null() {
                return None;
            }
            let bitmap = CreateDIBSection(
                dc,
                &raw const info,
                DIB_RGB_COLORS,
                &raw mut bits,
                ptr::null_mut(),
                0,
            );
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let previous = SelectObject(dc, bitmap);
            if previous.is_null() {
                DeleteObject(bitmap);
                DeleteDC(dc);
                return None;
            }
            Some(Self {
                dc,
                bitmap,
                previous,
                bits: bits.cast(),
                bounds: R::new(0, 0, w, h),
            })
        }
    }
    #[allow(unsafe_code)]
    pub fn freeze(r: R, cursor: bool) -> Option<Self> {
        let screen = Self::new(r.w, r.h)?;
        // SAFETY: only an explicit capture action reaches this call. No live desktop polling.
        unsafe {
            let src = GetDC(ptr::null_mut());
            if src.is_null() {
                return None;
            }
            let ok = BitBlt(
                screen.dc,
                0,
                0,
                r.w,
                r.h,
                src,
                r.x,
                r.y,
                SRCCOPY | CAPTUREBLT,
            );
            ReleaseDC(ptr::null_mut(), src);
            if ok == 0 {
                return None;
            }
        }
        if cursor {
            screen.draw_cursor(r.at());
        }
        Some(screen)
    }
    #[allow(unsafe_code)]
    fn draw_cursor(&self, origin: P) {
        let mut cursor = CURSORINFO {
            cbSize: std::mem::size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        let mut icon = ICONINFO::default();
        // SAFETY: the shared cursor stays owned by Windows. GetIconInfo copies two bitmaps.
        unsafe {
            if GetCursorInfo(&raw mut cursor) == 0
                || cursor.flags != CURSOR_SHOWING
                || GetIconInfo(cursor.hCursor, &raw mut icon) == 0
            {
                return;
            }
            DrawIconEx(
                self.dc,
                cursor.ptScreenPos.x - origin.x - icon.xHotspot.cast_signed(),
                cursor.ptScreenPos.y - origin.y - icon.yHotspot.cast_signed(),
                cursor.hCursor,
                0,
                0,
                0,
                ptr::null_mut(),
                DI_NORMAL,
            );
            DeleteObject(icon.hbmMask);
            DeleteObject(icon.hbmColor);
        }
    }
    #[allow(unsafe_code)]
    pub fn pixels(&self) -> Option<Pixels> {
        let r = self.bounds;
        // SAFETY: flush the owning thread's GDI queue before reading exactly w*h BGRA pixels.
        unsafe {
            if GdiFlush() == 0 {
                return None;
            }
            let data = Zeroizing::new(
                std::slice::from_raw_parts(self.bits, (r.w * r.h * 4) as usize).to_vec(),
            );
            Some(Pixels {
                width: r.w,
                height: r.h,
                data,
            })
        }
    }
    #[allow(unsafe_code)]
    pub fn blit(&self, dest: HDC, p: P, src: R) -> bool {
        // SAFETY: both DCs are live for the synchronous raster operation.
        unsafe { BitBlt(dest, p.x, p.y, src.w, src.h, self.dc, src.x, src.y, SRCCOPY) != 0 }
    }
    #[allow(unsafe_code)]
    pub fn tint(&self, dest: HDC, r: R, src: R, alpha: u8) {
        self.blend(dest, r, src, alpha, 0);
    }
    #[allow(unsafe_code)]
    pub fn toolbar(map: &hayro::vello_cpu::Pixmap) -> Option<Self> {
        let image = Self::new(i32::from(map.width()), i32::from(map.height()))?;
        // SAFETY: this new top-down DIB has exactly one BGRA quad per Pixmap pixel.
        let data = unsafe {
            if GdiFlush() == 0 {
                return None;
            }
            std::slice::from_raw_parts_mut(
                image.bits,
                (image.bounds.w * image.bounds.h * 4) as usize,
            )
        };
        for (dst, src) in data.chunks_exact_mut(4).zip(map.data()) {
            dst.copy_from_slice(&[src.b, src.g, src.r, src.a]);
        }
        Some(image)
    }
    pub fn overlay(&self, dest: HDC, r: R) {
        self.blend(
            dest,
            r,
            self.bounds,
            255,
            windows_sys::Win32::Graphics::Gdi::AC_SRC_ALPHA as u8,
        );
    }
    #[allow(unsafe_code)]
    fn blend(&self, dest: HDC, r: R, src: R, alpha: u8, format: u8) {
        // SAFETY: the complete source DIB is blended synchronously.
        unsafe {
            GdiAlphaBlend(
                dest,
                r.x,
                r.y,
                r.w,
                r.h,
                self.dc,
                src.x,
                src.y,
                src.w,
                src.h,
                BLENDFUNCTION {
                    SourceConstantAlpha: alpha,
                    AlphaFormat: format,
                    ..Default::default()
                },
            );
        }
    }
    #[allow(unsafe_code)]
    pub fn mosaic(dc: HDC, r: R) {
        let (w, h) = ((r.w / 12).max(1), (r.h / 12).max(1));
        let Some(tiny) = Self::new(w, h) else {
            return;
        };
        // SAFETY: the scratch surface and destination are on the same drawing thread.
        unsafe {
            SetStretchBltMode(tiny.dc, HALFTONE);
            StretchBlt(tiny.dc, 0, 0, w, h, dc, r.x, r.y, r.w, r.h, SRCCOPY);
            SetStretchBltMode(dc, COLORONCOLOR);
            StretchBlt(dc, r.x, r.y, r.w, r.h, tiny.dc, 0, 0, w, h, SRCCOPY);
        }
    }
}
impl Drop for Surface {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: restore the original object before releasing our DIB and memory DC.
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
