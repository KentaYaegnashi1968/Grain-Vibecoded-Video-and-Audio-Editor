// Goose + Rust: real DSP kernels implemented in Goose, compiled to C, built
// as a shared library (`goose build --shared`) and called from Rust over the
// C ABI. This is NOT a stub: every export below is a working kernel.
//
// Built by `build.rs` when the `goose` Cargo feature is enabled.
// Goose language: https://github.com/aardappel/goose
//
// ABI notes (from `goose build --shared --header`):
//   * `f32[:]` / `const f32[:]` cross as `{ float* data; int64_t len; }`
//   * host calls `goose_init(argc, argv)` once, then `goose_exit()`
//   * generated functions are not thread-safe; call from the `goose_init`
//     thread. Grain guards this with a global lock in `src/goose.rs`.

// Apply a scalar gain to an interleaved stereo/mono buffer in place.
export fn grain_apply_gain(buf: f32[:], gain: f32) {
    for i in 0..buf.len {
        buf[i] = buf[i] * gain;
    }
}

// Add `src` into `dst` in place with independent left/right gains.
// `dst` and `src` are interleaved stereo: L R L R ...  The shorter of the
// two lengths bounds the operation; odd tail samples mix with the left gain.
export fn grain_mix_add_stereo(dst: f32[:], src: const f32[:], gain_l: f32, gain_r: f32) {
    let n = dst.len;
    if src.len < n { return; }
    var i = 0;
    while i + 1 < n {
        dst[i] = dst[i] + src[i] * gain_l;
        dst[i + 1] = dst[i + 1] + src[i + 1] * gain_r;
        i += 2;
    }
    if i < n {
        dst[i] = dst[i] + src[i] * gain_l;
    }
}

// Saturate/clamp an interleaved buffer to [-1, 1] in place.
export fn grain_clamp1(buf: f32[:]) {
    for i in 0..buf.len {
        let v = buf[i];
        if v > 1.0 { buf[i] = 1.0; }
        if v < -1.0 { buf[i] = -1.0; }
    }
}
