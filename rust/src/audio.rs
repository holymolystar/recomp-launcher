// The PC's sound (Audio.cs): the volume and mute of the output in use, the outputs plugged in, and switching
// between them (as Windows' own sound menu does). Core Audio, called through its COM tables directly.
#![allow(non_snake_case)]
use std::ffi::c_void;
use windows_sys::core::{GUID, HRESULT};
use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_APARTMENTTHREADED};

const fn guid(a: u32, b: u16, c: u16, d: [u8; 8]) -> GUID {
    GUID { data1: a, data2: b, data3: c, data4: d }
}
const CLSID_ENUMERATOR: GUID = guid(0xBCDE0395, 0xE52F, 0x467C, [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E]);
const IID_ENUMERATOR: GUID = guid(0xA95664D2, 0x9614, 0x4F35, [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6]);
const IID_VOLUME: GUID = guid(0x5CDF2C82, 0x841E, 0x4546, [0x97, 0x22, 0x0C, 0xF7, 0x40, 0x78, 0x22, 0x9A]);
const CLSID_POLICY: GUID = guid(0x870af99c, 0x171d, 0x4f9e, [0xaf, 0x0d, 0xe6, 0x3d, 0xf4, 0x0c, 0x2b, 0xc9]);
const IID_POLICY: GUID = guid(0xf8679f50, 0x850a, 0x41cf, [0x9c, 0x72, 0x43, 0x0f, 0x29, 0x02, 0x90, 0xc8]);
const NAME_KEY: (GUID, u32) = (guid(0xa45c254e, 0xdf1c, 0x4efd, [0x80, 0x20, 0x67, 0xd1, 0x46, 0xa8, 0x50, 0xe0]), 14);

/// a COM object: a pointer to its table of functions
struct Com(*mut *const *const c_void);
impl Com {
    unsafe fn f(&self, i: usize) -> *const c_void {
        *(*self.0).add(i)
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        unsafe {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(self.f(2));
            release(self.0 as *mut c_void);
        }
    }
}
fn init() {
    unsafe {
        CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
    }
}
fn create(clsid: &GUID, iid: &GUID) -> Option<Com> {
    init();
    unsafe {
        let mut p: *mut c_void = std::ptr::null_mut();
        if CoCreateInstance(clsid, std::ptr::null_mut(), CLSCTX_ALL, iid, &mut p) == 0 && !p.is_null() {
            Some(Com(p as _))
        } else {
            None
        }
    }
}
fn out_com(hr: HRESULT, p: *mut c_void) -> Option<Com> {
    (hr == 0 && !p.is_null()).then(|| Com(p as _))
}
fn enumerator() -> Option<Com> {
    create(&CLSID_ENUMERATOR, &IID_ENUMERATOR)
}
/// the output in use (render, multimedia)
fn default_device(en: &Com) -> Option<Com> {
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> HRESULT = std::mem::transmute(en.f(4));
        let mut d = std::ptr::null_mut();
        out_com(f(en.0 as _, 0, 1, &mut d), d)
    }
}
fn device_id(d: &Com) -> Option<String> {
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> HRESULT = std::mem::transmute(d.f(5));
        let mut s: *mut u16 = std::ptr::null_mut();
        if f(d.0 as _, &mut s) != 0 || s.is_null() {
            return None;
        }
        let r = wide_to_string(s);
        CoTaskMemFree(s as _);
        Some(r)
    }
}
unsafe fn wide_to_string(s: *const u16) -> String {
    let mut n = 0;
    while *s.add(n) != 0 {
        n += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(s, n))
}
fn volume() -> Option<Com> {
    let en = enumerator()?;
    let d = default_device(&en)?;
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, *const GUID, u32, *mut c_void, *mut *mut c_void) -> HRESULT = std::mem::transmute(d.f(3));
        let mut v = std::ptr::null_mut();
        out_com(f(d.0 as _, &IID_VOLUME, CLSCTX_ALL, std::ptr::null_mut(), &mut v), v)
    }
}

/// the volume of the output in use, 0-100 (-1: no output)
pub fn level() -> i32 {
    let Some(v) = volume() else { return -1 };
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, *mut f32) -> HRESULT = std::mem::transmute(v.f(9));
        let mut x = 0f32;
        if f(v.0 as _, &mut x) == 0 {
            (x * 100.0).round() as i32
        } else {
            -1
        }
    }
}
pub fn set_level(percent: i32) {
    let Some(v) = volume() else { return };
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, f32, *const GUID) -> HRESULT = std::mem::transmute(v.f(7));
        f(v.0 as _, percent.clamp(0, 100) as f32 / 100.0, std::ptr::null());
    }
}
pub fn muted() -> bool {
    let Some(v) = volume() else { return false };
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT = std::mem::transmute(v.f(15));
        let mut m = 0;
        f(v.0 as _, &mut m) == 0 && m != 0
    }
}
pub fn set_muted(on: bool) {
    let Some(v) = volume() else { return };
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, i32, *const GUID) -> HRESULT = std::mem::transmute(v.f(14));
        f(v.0 as _, on as i32, std::ptr::null());
    }
}

pub struct Output {
    pub id: String,
    pub name: String,
}
/// the outputs plugged in, and the id of the one in use
pub fn outputs() -> (Vec<Output>, Option<String>) {
    let mut l = vec![];
    let Some(en) = enumerator() else { return (l, None) };
    let current = default_device(&en).and_then(|d| device_id(&d));
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, i32, u32, *mut *mut c_void) -> HRESULT = std::mem::transmute(en.f(3));
        let mut c = std::ptr::null_mut();
        let Some(col) = out_com(f(en.0 as _, 0, 1, &mut c), c) else { return (l, current) };
        let count: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT = std::mem::transmute(col.f(3));
        let item: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT = std::mem::transmute(col.f(4));
        let mut n = 0u32;
        count(col.0 as _, &mut n);
        for i in 0..n {
            let mut d = std::ptr::null_mut();
            let Some(dev) = out_com(item(col.0 as _, i, &mut d), d) else { continue };
            let Some(id) = device_id(&dev) else { continue };
            let mut name = id.clone();
            let open: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT = std::mem::transmute(dev.f(4));
            let mut ps = std::ptr::null_mut();
            if let Some(store) = out_com(open(dev.0 as _, 0, &mut ps), ps) {
                #[repr(C)]
                struct Key {
                    fmtid: GUID,
                    pid: u32,
                }
                #[repr(C)]
                struct PropVar {
                    vt: u16,
                    r1: u16,
                    r2: u16,
                    r3: u16,
                    p: *mut u16,
                    pad: usize,
                }
                let key = Key { fmtid: NAME_KEY.0, pid: NAME_KEY.1 };
                let mut v = PropVar { vt: 0, r1: 0, r2: 0, r3: 0, p: std::ptr::null_mut(), pad: 0 };
                let get: unsafe extern "system" fn(*mut c_void, *const Key, *mut PropVar) -> HRESULT = std::mem::transmute(store.f(5));
                if get(store.0 as _, &key, &mut v) == 0 {
                    if v.vt == 31 && !v.p.is_null() {
                        name = wide_to_string(v.p);
                    }
                    windows_sys::Win32::System::Com::StructuredStorage::PropVariantClear(&mut v as *mut PropVar as *mut _);
                }
            }
            l.push(Output { id, name });
        }
    }
    (l, current)
}
/// the sound plays on this output from now on (for every role, as Windows' own menu does)
pub fn use_output(id: &str) -> bool {
    let Some(pc) = create(&CLSID_POLICY, &IID_POLICY) else { return false };
    let w = crate::win::wide(id);
    unsafe {
        let f: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> HRESULT = std::mem::transmute(pc.f(13));
        let mut ok = true;
        for role in 0..3 {
            ok &= f(pc.0 as _, w.as_ptr(), role) == 0;
        }
        ok
    }
}
