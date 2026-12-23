//! Four native transparent click-through overlay windows driven by the Rust HUD state.
use rwr_x_core::{
    audio::AudioResult,
    hud::{self, Alert, Display, Rect, Style},
    hud_render::{Bitmap, Renderer},
};
use std::{mem::size_of, ptr};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM},
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};
const CLASS: &str = "RWR-X-Preview-HUD";
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_ERASEBKGND => 1,
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}
fn primary() -> Rect {
    unsafe {
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if !monitor.is_null() && GetMonitorInfoW(monitor, &mut info) != 0 {
            let r = info.rcMonitor;
            Rect {
                x: r.left,
                y: r.top,
                w: r.right - r.left,
                h: r.bottom - r.top,
            }
        } else {
            Rect {
                x: 0,
                y: 0,
                w: GetSystemMetrics(SM_CXSCREEN).max(1),
                h: GetSystemMetrics(SM_CYSCREEN).max(1),
            }
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct PaintKey {
    alert: Alert,
    style: Style,
    screen: Rect,
}
struct Layer {
    hwnd: HWND,
    cached: Option<((Alert, u32, [u8; 3]), Bitmap)>,
    painted: Option<PaintKey>,
}
impl Layer {
    fn new() -> AudioResult<Self> {
        let class = wide(CLASS);
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST,
                class.as_ptr(),
                class.as_ptr(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                ptr::null_mut(),
                ptr::null_mut(),
                GetModuleHandleW(ptr::null()),
                ptr::null(),
            )
        };
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(Self {
            hwnd,
            cached: None,
            painted: None,
        })
    }
    fn hide(&mut self) {
        if self.painted.take().is_some() {
            unsafe {
                ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }
    fn show(
        &mut self,
        renderer: &Renderer,
        alert: Alert,
        style: Style,
        screen: Rect,
    ) -> AudioResult<()> {
        let key = PaintKey {
            alert,
            style,
            screen,
        };
        if self.painted == Some(key) {
            return Ok(());
        }
        let bitmap_key = (alert, alert.font_px(style), alert.color(style));
        if !self.cached.as_ref().is_some_and(|(k, _)| *k == bitmap_key) {
            self.cached = Some((bitmap_key, renderer.render(alert, style)));
        }
        let bitmap = &self.cached.as_ref().unwrap().1;
        let (x, y) = hud::position(screen, alert, (bitmap.width, bitmap.height), style);
        let opacity = if matches!(alert, Alert::CapacitorLow(_) | Alert::CapacitorEmpty(_)) {
            (u16::from(style.opacity) * 255 / 100) as u8
        } else {
            255
        };
        draw(self.hwnd, bitmap, x, y, opacity)?;
        // No activation or z-order interference with focused game window.
        if self.painted.is_none() {
            unsafe {
                if SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                ) == 0
                {
                    ShowWindow(self.hwnd, SW_HIDE);
                    return Err(std::io::Error::last_os_error().into());
                }
            }
        }
        self.painted = Some(key);
        Ok(())
    }
}
impl Drop for Layer {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}
fn draw(hwnd: HWND, bitmap: &Bitmap, x: i32, y: i32, opacity: u8) -> AudioResult<()> {
    unsafe {
        let dc = CreateCompatibleDC(ptr::null_mut());
        if dc.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = bitmap.width;
        info.bmiHeader.biHeight = -bitmap.height; // top-down premultiplied BGRA
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let mut bits = ptr::null_mut();
        let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
        if dib.is_null() || bits.is_null() {
            if !dib.is_null() {
                DeleteObject(dib);
            }
            DeleteDC(dc);
            return Err("Unable to allocate HUD bitmap".into());
        }
        let old = SelectObject(dc, dib);
        if old.is_null() || old as isize == -1 {
            DeleteObject(dib);
            DeleteDC(dc);
            return Err("Unable to select HUD bitmap".into());
        }
        ptr::copy_nonoverlapping(bitmap.bgra.as_ptr(), bits.cast::<u8>(), bitmap.bgra.len());
        let dst = POINT { x, y };
        let src = POINT { x: 0, y: 0 };
        let size = SIZE {
            cx: bitmap.width,
            cy: bitmap.height,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: opacity,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let result = UpdateLayeredWindow(
            hwnd,
            ptr::null_mut(),
            &dst,
            &size,
            dc,
            &src,
            0,
            &blend,
            ULW_ALPHA,
        );
        let error = if result == 0 {
            Some(std::io::Error::last_os_error())
        } else {
            None
        };
        SelectObject(dc, old);
        DeleteObject(dib);
        DeleteDC(dc);
        if let Some(e) = error {
            return Err(e.into());
        }
        Ok(())
    }
}
pub struct NativeHud {
    layers: [Layer; 4],
    renderer: Renderer,
}
impl NativeHud {
    pub fn open() -> AudioResult<Self> {
        let name = wide(CLASS);
        let mut class: WNDCLASSW = unsafe { std::mem::zeroed() };
        class.lpfnWndProc = Some(wndproc);
        class.lpszClassName = name.as_ptr();
        class.hInstance = unsafe { GetModuleHandleW(ptr::null()) };
        if unsafe { RegisterClassW(&class) } == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(Self {
            layers: [Layer::new()?, Layer::new()?, Layer::new()?, Layer::new()?],
            renderer: Renderer::new(),
        })
    }
    /// Called from the desktop thread. Only changes create GDI bitmaps.
    pub fn sync(&mut self, display: Display) -> AudioResult<()> {
        let screen = primary();
        let mut error = None;
        for (i, layer) in self.layers.iter_mut().enumerate() {
            if let Some(alert) = display.slots[i] {
                if let Err(e) = layer.show(&self.renderer, alert, display.style, screen) {
                    layer.hide();
                    error = Some(e);
                }
            } else {
                layer.hide();
            }
        }
        if let Some(e) = error {
            Err(e)
        } else {
            Ok(())
        }
    }
    /// The Windows CI smoke run verifies actual layered rendering and nonactivating styles.
    pub fn smoke_check(&mut self) -> AudioResult<()> {
        self.sync(Display {
            slots: [
                Some(Alert::Flare),
                Some(Alert::FlareLow),
                Some(Alert::NoiseOut),
                Some(Alert::CapacitorLow(25)),
            ],
            style: Style::default(),
        })?;
        let mut valid = true;
        for layer in &self.layers {
            unsafe {
                let style = GetWindowLongPtrW(layer.hwnd, GWL_EXSTYLE) as u32;
                let required = WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST;
                let mut rect = std::mem::zeroed();
                valid &= IsWindowVisible(layer.hwnd) != 0
                    && style & required == required
                    && GetWindowRect(layer.hwnd, &mut rect) != 0
                    && rect.right > rect.left
                    && rect.bottom > rect.top;
            }
        }
        self.hide_all();
        if !valid
            || self
                .layers
                .iter()
                .any(|l| unsafe { IsWindowVisible(l.hwnd) != 0 })
        {
            return Err("HUD transparency/visibility smoke check failed".into());
        }
        Ok(())
    }
    pub fn hide_all(&mut self) {
        for layer in &mut self.layers {
            layer.hide();
        }
    }
}
