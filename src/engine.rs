//! Small dynamic binding to the libmpv 2.x software rendering API.
//! One worker owns the handle, the render context and all command buffers.
use eframe::egui::ColorImage;
use libloading::Library;
use std::{
    ffi::{CStr, CString, c_char, c_void},
    ptr::null_mut,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};
type Handle = *mut c_void;
#[repr(C)]
struct Param {
    kind: i32,
    data: Handle,
}
impl Param {
    fn end() -> Self {
        Self {
            kind: 0,
            data: null_mut(),
        }
    }
}
#[repr(C)]
struct Event {
    id: i32,
    error: i32,
    userdata: u64,
    data: Handle,
}
macro_rules! api {
 ($($name:ident : ($($param:ty),*) -> $result:ty),* $(,)?)=>{
 struct Api{_library:Library,$($name:unsafe extern "C" fn($($param),*)->$result,)*}
 impl Api{
 fn load()->Result<Self,String>{
 #[cfg(all(windows,test))] let path=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/debug/libmpv-2.dll");
 #[cfg(all(windows,not(test)))]
 let path=std::env::current_exe().map_err(|e|e.to_string())?.with_file_name("libmpv-2.dll");
 #[cfg(target_os="linux")] let path="libmpv.so.2";
 #[cfg(target_os="macos")] let path=["/opt/homebrew/lib/libmpv.2.dylib","/usr/local/lib/libmpv.2.dylib"].into_iter().find(|p|std::path::Path::new(p).exists()).unwrap_or("libmpv.2.dylib");
 #[cfg(not(any(windows,target_os="linux",target_os="macos")))] let path="libmpv.so.2";
 // The library stays loaded for the lifetime of the process. Signatures follow client.h/render.h.
 unsafe{
 let lib=Library::new(path).map_err(|_|"Install libmpv 2 or place libmpv-2.dll beside Cielata.".to_string())?;
 Ok(Self{$($name:*lib.get(stringify!($name).as_bytes()).map_err(|_|"Incompatible libmpv library")?,)*_library:lib})
 }
 }
 }
 }
}
api! {
 mpv_create:()->Handle,
 mpv_initialize:(Handle)->i32,
 mpv_set_option_string:(Handle,*const c_char,*const c_char)->i32,
 mpv_command_async:(Handle,u64,*const *const c_char)->i32,
 mpv_get_property:(Handle,*const c_char,i32,Handle)->i32,
 mpv_get_property_string:(Handle,*const c_char)->*mut c_char,
 mpv_free:(Handle)->(),
 mpv_wait_event:(Handle,f64)->*const Event,
 mpv_terminate_destroy:(Handle)->(),
 mpv_render_context_create:(*mut Handle,Handle,*mut Param)->i32,
 mpv_render_context_set_update_callback:(Handle,Option<unsafe extern "C" fn(Handle)>,Handle)->(),
 mpv_render_context_render:(Handle,*mut Param)->i32,
 mpv_render_context_free:(Handle)->(),
}
static API: OnceLock<Result<Api, String>> = OnceLock::new();
pub struct Engine {
    api: &'static Api,
    ctx: Handle,
    render: Handle,
    dirty: Box<AtomicBool>,
    pixels: Vec<u64>,
    size: [usize; 2],
    pub track_error: bool,
}
unsafe extern "C" fn mark(ptr: Handle) {
    // The box is stable until the render context has been freed.
    unsafe { &*ptr.cast::<AtomicBool>() }.store(true, Ordering::Release)
}
impl Engine {
    pub fn new(script: &std::path::Path, paused: bool) -> Result<Self, String> {
        let api = API.get_or_init(Api::load).as_ref().map_err(Clone::clone)?;
        let ctx = unsafe { (api.mpv_create)() };
        if ctx.is_null() {
            return Err("Could not create player".into());
        }
        let mut e = Self {
            api,
            ctx,
            render: null_mut(),
            dirty: Box::new(AtomicBool::new(true)),
            pixels: vec![],
            size: [0; 2],
            track_error: false,
        };
        for (key, value) in [
            ("vo", "libmpv"),
            ("config", "no"),
            ("load-scripts", "no"),
            ("osc", "no"),
            ("ytdl", "no"),
            ("keep-open", "yes"),
            ("network-timeout", "30"),
            ("pause", if paused { "yes" } else { "no" }),
            ("scripts", script.to_str().ok_or("Unsupported script path")?),
        ] {
            let k = CString::new(key).unwrap();
            let v = CString::new(value).map_err(|_| "Invalid player option")?;
            if unsafe { (api.mpv_set_option_string)(ctx, k.as_ptr(), v.as_ptr()) } < 0 {
                return Err(format!("Unsupported player option {key}"));
            }
        }
        if unsafe { (api.mpv_initialize)(ctx) } < 0 {
            return Err("Could not initialize player".into());
        }
        let mut params = [
            Param {
                kind: 1,
                data: c"sw".as_ptr().cast_mut().cast(),
            },
            Param::end(),
        ];
        unsafe {
            if (api.mpv_render_context_create)(&mut e.render, ctx, params.as_mut_ptr()) < 0 {
                return Err("Could not initialize video output".into());
            }
            (api.mpv_render_context_set_update_callback)(
                e.render,
                Some(mark),
                (&mut *e.dirty as *mut AtomicBool).cast(),
            );
        }
        Ok(e)
    }
    pub fn command(&self, args: &[&str]) -> Result<(), String> {
        self.submit(args, 0)
    }
    pub fn track_command(&mut self, args: &[&str]) {
        self.track_error = self.submit(args, 1).is_err();
    }
    fn submit(&self, args: &[&str], tag: u64) -> Result<(), String> {
        let args = args
            .iter()
            .map(|s| CString::new(*s))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "Invalid media address")?;
        let mut pointers: Vec<_> = args.iter().map(|s| s.as_ptr()).collect();
        pointers.push(std::ptr::null());
        if unsafe { (self.api.mpv_command_async)(self.ctx, tag, pointers.as_ptr()) } < 0 {
            return Err("Player command failed".into());
        }
        Ok(())
    }
    pub fn string(&self, key: &str) -> String {
        let key = CString::new(key).unwrap();
        // mpv allocates each returned property string for the caller.
        unsafe {
            let ptr = (self.api.mpv_get_property_string)(self.ctx, key.as_ptr());
            if ptr.is_null() {
                return String::new();
            }
            let value = CStr::from_ptr(ptr).to_string_lossy().into_owned();
            (self.api.mpv_free)(ptr.cast());
            value
        }
    }
    pub fn number(&self, key: &CStr) -> f64 {
        self.optional_number(key).unwrap_or_default()
    }
    pub fn optional_number(&self, key: &CStr) -> Option<f64> {
        let mut value = 0f64;
        let result = unsafe {
            (self.api.mpv_get_property)(self.ctx, key.as_ptr(), 5, (&mut value as *mut f64).cast())
        };
        (result >= 0).then_some(value)
    }
    pub fn flag(&self, key: &CStr) -> bool {
        let mut value = 0i32;
        unsafe {
            (self.api.mpv_get_property)(self.ctx, key.as_ptr(), 3, (&mut value as *mut i32).cast())
        };
        value != 0
    }
    pub fn poll(&mut self, loaded: &mut bool) -> Result<(), String> {
        loop {
            let event = unsafe { &*(self.api.mpv_wait_event)(self.ctx, 0.) };
            match event.id {
                5 if event.userdata == 1 => self.track_error = event.error < 0,
                0 => return Ok(()),
                8 => *loaded = true,
                1 => return Err("Playback finished".into()),
                7 if !event.data.is_null() && unsafe { *event.data.cast::<i32>() } == 4 => {
                    return Err(
                        "Cannot play this source. Check the link, codec or peer availability."
                            .into(),
                    );
                }
                _ => {}
            }
        }
    }
    pub fn frame(&mut self, size: [usize; 2]) -> Option<ColorImage> {
        if !self.dirty.swap(false, Ordering::AcqRel) && size == self.size {
            return None;
        }
        let [w, h] = size;
        let mut dims = [w as i32, h as i32];
        let mut stride = w * 4;
        self.pixels.resize((w * h).div_ceil(2), 0);
        let mut params = [
            Param {
                kind: 17,
                data: dims.as_mut_ptr().cast(),
            },
            Param {
                kind: 18,
                data: c"rgb0".as_ptr().cast_mut().cast(),
            },
            Param {
                kind: 19,
                data: (&mut stride as *mut usize).cast(),
            },
            Param {
                kind: 20,
                data: self.pixels.as_mut_ptr().cast(),
            },
            Param::end(),
        ];
        if unsafe { (self.api.mpv_render_context_render)(self.render, params.as_mut_ptr()) } < 0 {
            return None;
        }
        self.size = size;
        // rgb0's fourth byte is unspecified. Force opaque alpha before handing it to egui.
        let alpha = u64::from_ne_bytes([0, 0, 0, 255, 0, 0, 0, 255]);
        for pair in &mut self.pixels {
            *pair |= alpha;
        }
        // Color32 is repr(C) over four RGBA bytes. u64 storage is aligned and large enough for w*h pixels.
        const _: () = assert!(std::mem::size_of::<eframe::egui::Color32>() == 4);
        let pixels = unsafe {
            std::slice::from_raw_parts(self.pixels.as_ptr().cast::<eframe::egui::Color32>(), w * h)
        }
        .to_vec();
        Some(ColorImage { size, pixels })
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        unsafe {
            if !self.render.is_null() {
                (self.api.mpv_render_context_free)(self.render);
            }
            (self.api.mpv_terminate_destroy)(self.ctx);
        }
    }
}
