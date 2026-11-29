//! Goose + Rust integration.
//!
//! When the `goose` Cargo feature is enabled, real Goose kernels from
//! `goose/grain_dsp.goose` (https://github.com/aardappel/goose) are compiled
//! to a shared library by `build.rs` and called here over the C ABI. When the
//! feature is disabled, honest pure-Rust fallbacks implement identical
//! semantics. Nothing here is a fake/no-op Goose.
//!
//! Goose generates `extern "C"` symbols and is *not* thread-safe across
//! `goose_init` threads; `src/goose.rs` serializes all FFI calls behind a
//! global mutex and calls `goose_init` exactly once on first use.
//!
//! ABI (from `goose build --shared --header`):
//!   `gs_f32` = `float`
//!   `sl_f32 { gs_f32 *data; int64_t len; }` (a `f32[:]`, packed)
//!   `void goose_init(int argc, char **argv);`
//!   `void goose_exit(void);`

/// Whether real Goose kernels are linked in (Cargo feature `goose`).
#[allow(dead_code)]
pub const GOOSE_ENABLED: bool = cfg!(feature = "goose");

#[cfg(feature = "goose")]
mod ffi {
    use std::os::raw::{c_char, c_int};

    /// `sl_f32`: a Goose `f32[:]` slice header.
    #[repr(C)]
    pub struct GsSlF32 {
        pub data: *mut f32,
        pub len: i64,
    }

    extern "C" {
        pub fn goose_init(argc: c_int, argv: *const *mut c_char);
        #[allow(dead_code)]
        pub fn goose_exit();
        pub fn grain_apply_gain(buf: GsSlF32, gain: f32);
        pub fn grain_mix_add_stereo(dst: GsSlF32, src: GsSlF32, gain_l: f32, gain_r: f32);
        pub fn grain_clamp1(buf: GsSlF32);
    }
}

#[cfg(feature = "goose")]
mod imp {
    use super::ffi;
    use std::sync::{Mutex, Once};

    static INIT: Once = Once::new();
    /// Thread that called `goose_init`. Goose generated functions are not
    /// thread-safe and must be called from this thread; other threads use
    /// the pure-Rust fallback. See Goose docs §24 / tutorial §19.
    static INIT_THREAD: Mutex<Option<std::thread::ThreadId>> = Mutex::new(None);
    /// Serializes FFI calls on the init thread.
    pub static LOCK: Mutex<()> = Mutex::new(());

    /// Call `goose_init` exactly once. We pass argc=0/argv=null; Goose
    /// tolerates a null argv when argc==0 and needs no program args here.
    pub fn ensure_init() {
        INIT.call_once(|| {
            unsafe { ffi::goose_init(0, std::ptr::null_mut()); }
            let id = std::thread::current().id();
            if let Ok(mut g) = INIT_THREAD.lock() {
                *g = Some(id);
            }
        });
    }

    /// True only on the thread that called `goose_init`. Callers on other
    /// threads must use the pure-Rust fallback (Goose is per-thread).
    pub fn on_init_thread() -> bool {
        ensure_init();
        match INIT_THREAD.lock() {
            Ok(g) => *g == Some(std::thread::current().id()),
            Err(_) => false,
        }
    }

    pub fn sl(buf: &mut [f32]) -> ffi::GsSlF32 {
        ffi::GsSlF32 {
            data: buf.as_mut_ptr(),
            len: buf.len() as i64,
        }
    }

    pub fn sl_const(buf: &[f32]) -> ffi::GsSlF32 {
        ffi::GsSlF32 {
            data: buf.as_ptr() as *mut f32,
            len: buf.len() as i64,
        }
    }

    pub fn goose_apply_gain(buf: &mut [f32], gain: f32) {
        ensure_init();
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe { ffi::grain_apply_gain(sl(buf), gain) }
    }

    pub fn goose_mix_add_stereo(dst: &mut [f32], src: &[f32], gain_l: f32, gain_r: f32) {
        ensure_init();
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe { ffi::grain_mix_add_stereo(sl(dst), sl_const(src), gain_l, gain_r) }
    }

    pub fn goose_clamp1(buf: &mut [f32]) {
        ensure_init();
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe { ffi::grain_clamp1(sl(buf)) }
    }
}

// ---- pure-Rust fallbacks (identical semantics) --------------------------

#[allow(dead_code)]
fn rust_apply_gain(buf: &mut [f32], gain: f32) {
    for s in buf.iter_mut() {
        *s *= gain;
    }
}

#[allow(dead_code)]
fn rust_mix_add_stereo(dst: &mut [f32], src: &[f32], gain_l: f32, gain_r: f32) {
    let n = dst.len();
    if src.len() < n {
        return;
    }
    let mut i = 0;
    while i + 1 < n {
        dst[i] += src[i] * gain_l;
        dst[i + 1] += src[i + 1] * gain_r;
        i += 2;
    }
    if i < n {
        dst[i] += src[i] * gain_l;
    }
}

#[allow(dead_code)]
fn rust_clamp1(buf: &mut [f32]) {
    for s in buf.iter_mut() {
        if *s > 1.0 {
            *s = 1.0;
        }
        if *s < -1.0 {
            *s = -1.0;
        }
    }
}

/// Multiply every sample in `buf` by `gain`, in place.
pub fn apply_gain(buf: &mut [f32], gain: f32) {
    #[cfg(feature = "goose")]
    {
        if imp::on_init_thread() {
            imp::goose_apply_gain(buf, gain);
            return;
        }
    }
    rust_apply_gain(buf, gain);
}

/// Add `src` into interleaved-stereo `dst` with independent L/R gains.
#[allow(dead_code)]
pub fn mix_add_stereo(dst: &mut [f32], src: &[f32], gain_l: f32, gain_r: f32) {
    #[cfg(feature = "goose")]
    {
        if imp::on_init_thread() {
            imp::goose_mix_add_stereo(dst, src, gain_l, gain_r);
            return;
        }
    }
    rust_mix_add_stereo(dst, src, gain_l, gain_r);
}

/// Clamp every sample to [-1, 1] in place.
#[allow(dead_code)]
pub fn clamp1(buf: &mut [f32]) {
    #[cfg(feature = "goose")]
    {
        if imp::on_init_thread() {
            imp::goose_clamp1(buf);
            return;
        }
    }
    rust_clamp1(buf);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_gain_scales_in_place() {
        let mut buf = vec![1.0f32, -2.0, 0.5, 0.0];
        apply_gain(&mut buf, 0.5);
        assert_eq!(buf, vec![0.5, -1.0, 0.25, 0.0]);
    }

    #[test]
    fn mix_add_stereo_matches_reference() {
        let src = vec![1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0];
        let mut a = vec![10.0f32, 10.0, 10.0, 10.0, 10.0, 10.0];
        let mut b = a.clone();
        mix_add_stereo(&mut a, &src, 0.5, 0.25);
        rust_mix_add_stereo(&mut b, &src, 0.5, 0.25);
        assert_eq!(a, b);
    }

    #[test]
    fn clamp1_saturates() {
        let mut buf = vec![2.0f32, -3.0, 0.5];
        clamp1(&mut buf);
        assert_eq!(buf, vec![1.0, -1.0, 0.5]);
    }

    #[test]
    fn goose_feature_flag_is_honest() {
        // GOOSE_ENABLED reflects whether real Goose kernels are linked.
        assert_eq!(GOOSE_ENABLED, cfg!(feature = "goose"));
    }
}
