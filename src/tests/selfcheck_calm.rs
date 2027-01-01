//! The calm pass on a real device with small textures, read back at 16 bit.

use std::f64::consts::LN_2;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    D3D11_USAGE_STAGING, ID3D11RenderTargetView, ID3D11ShaderResourceView, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows_core::Interface;

use super::{CalmParams, CalmPass};
use crate::d3d::D3dContext;

const SIZE: (u32, u32) = (5, 3);

struct Rig {
    gpu: D3dContext,
    pass: CalmPass,
}

/// A BGRA8 picture, its view and the RGBA values a 16-bit copy of it holds.
struct Picture {
    srv: ID3D11ShaderResourceView,
    texture: ID3D11Texture2D,
    size: (u32, u32),
    wide: Vec<u16>,
}

fn rig() -> Rig {
    let gpu = D3dContext::new().expect("D3D11 device");
    let pass = CalmPass::new(&gpu.device).expect("calm pass");
    Rig { gpu, pass }
}

fn calm(seconds: f32) -> CalmParams {
    CalmParams {
        seconds,
        hold: false,
    }
}

const HELD: CalmParams = CalmParams {
    seconds: 2.0,
    hold: true,
};

impl Rig {
    fn picture_of(&self, size: (u32, u32), rgba: impl Fn(u32) -> [u8; 4]) -> Picture {
        let texels: Vec<[u8; 4]> = (0..size.0 * size.1).map(rgba).collect();
        let bgra: Vec<u8> = texels
            .iter()
            .flat_map(|p| [p[2], p[1], p[0], p[3]])
            .collect();
        let wide = texels
            .iter()
            .flatten()
            .map(|&v| u16::from(v) * 257)
            .collect();
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size.0,
            Height: size.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let init = D3D11_SUBRESOURCE_DATA {
            pSysMem: bgra.as_ptr().cast(),
            SysMemPitch: size.0 * 4,
            SysMemSlicePitch: 0,
        };
        let mut texture = None;
        // SAFETY: `bgra` holds the pixels that `desc` and `init` describe.
        unsafe {
            self.gpu
                .device
                .CreateTexture2D(&desc, Some(&init), Some(&mut texture))
        }
        .expect("source texture");
        let texture = texture.expect("source texture");
        let mut srv = None;
        // SAFETY: `texture` has the shader-resource bind flag.
        unsafe {
            self.gpu
                .device
                .CreateShaderResourceView(&texture, None, Some(&mut srv))
        }
        .expect("source view");
        Picture {
            srv: srv.expect("source view"),
            texture,
            size,
            wide,
        }
    }

    fn flat(&self, value: u8) -> Picture {
        self.picture_of(SIZE, |_| [value; 4])
    }

    fn pattern(&self, size: (u32, u32), seed: u32) -> Picture {
        self.picture_of(size, |i| {
            [0, 1, 2, 3].map(|c| (i * 37 + c * 71 + seed * 113) as u8)
        })
    }

    fn run(&mut self, current: &Picture, params: CalmParams, dt: f32) -> ID3D11ShaderResourceView {
        self.pass
            .run(
                &self.gpu.device,
                &self.gpu.context,
                &current.srv,
                current.size,
                params,
                dt,
            )
            .expect("calm run")
    }

    /// The RGBA values of a history picture.
    fn read(&self, srv: &ID3D11ShaderResourceView) -> Vec<u16> {
        // SAFETY: `srv` is a live view of a 2D texture.
        let texture: ID3D11Texture2D = unsafe { srv.GetResource() }
            .and_then(|r| r.cast())
            .expect("history texture");
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: `texture` is live.
        unsafe { texture.GetDesc(&mut desc) };
        desc.Usage = D3D11_USAGE_STAGING;
        desc.BindFlags = 0;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        let mut staging = None;
        // SAFETY: `desc` describes a staging copy of `texture`.
        unsafe {
            self.gpu
                .device
                .CreateTexture2D(&desc, None, Some(&mut staging))
        }
        .expect("staging");
        let staging = staging.expect("staging");
        let mut out = Vec::new();
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: the staging texture matches the source; each mapped row holds `Width` RGBA16
        // texels and is read before `Unmap`.
        unsafe {
            self.gpu.context.CopyResource(&staging, &texture);
            self.gpu
                .context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .expect("map");
            for y in 0..desc.Height {
                let row = mapped
                    .pData
                    .cast::<u8>()
                    .add((y * mapped.RowPitch) as usize)
                    .cast::<u16>();
                out.extend_from_slice(std::slice::from_raw_parts(row, desc.Width as usize * 4));
            }
            self.gpu.context.Unmap(&staging, 0);
        }
        out
    }

    fn step(&mut self, current: &Picture, params: CalmParams, dt: f32) -> Vec<u16> {
        let srv = self.run(current, params, dt);
        self.read(&srv)
    }
}

/// The distance of two history pictures in steps of 1/255.
fn off(a: &[u16], b: &[u16]) -> f64 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(&a, &b)| (f64::from(a) - f64::from(b)).abs() / 257.0)
        .fold(0.0, f64::max)
}

#[test]
fn params_are_off_by_default_and_limit_the_seconds() {
    assert_eq!(CalmParams::default(), calm(0.0));
    assert!(!CalmParams::default().is_on());
    assert!(HELD.is_on());
    assert!(
        CalmParams {
            seconds: 0.0,
            hold: true
        }
        .is_on()
    );
    for (seconds, limited) in [
        (0.0, 0.0),
        (-3.0, 0.0),
        (f32::NAN, 0.0),
        (f32::NEG_INFINITY, 0.0),
        (0.01, 0.01),
        (30.0, 30.0),
        (31.0, 30.0),
        (f32::INFINITY, 30.0),
    ] {
        assert_eq!(calm(seconds).limited_seconds(), limited, "{seconds}");
        assert_eq!(calm(seconds).is_on(), limited > 0.0, "{seconds}");
    }
}

#[test]
fn first_run_reset_new_size_and_zero_seconds_copy_exactly() {
    let mut rig = rig();
    for params in [calm(0.0), calm(2.0), calm(f32::NAN), HELD] {
        rig.pass.reset();
        for (seed, size) in [(1, SIZE), (2, (8, 8)), (3, (1, 1)), (4, SIZE)] {
            let new = rig.pattern(size, seed);
            assert_eq!(
                rig.step(&new, params, 0.016),
                new.wide,
                "{params:?} {size:?}"
            );
            assert!(!rig.pass.is_settling());
            rig.pass.reset();
            let next = rig.pattern(size, seed + 9);
            assert_eq!(rig.step(&next, params, 0.0), next.wide, "reset {params:?}");
        }
    }
    for (seed, dt) in [(5, 0.016), (6, 0.0), (7, f32::NAN)] {
        let new = rig.pattern(SIZE, seed);
        assert_eq!(rig.step(&new, calm(0.0), dt), new.wide, "dt {dt}");
        assert!(!rig.pass.is_settling());
    }
}

#[test]
fn size_zero_counts_as_one() {
    let mut rig = rig();
    let new = rig.pattern((1, 1), 3);
    let srv = rig
        .pass
        .run(
            &rig.gpu.device,
            &rig.gpu.context,
            &new.srv,
            (0, 0),
            calm(1.0),
            0.1,
        )
        .expect("calm run");
    assert_eq!(rig.read(&srv), new.wide);
}

#[test]
fn history_follows_the_exponential_at_any_frame_rate() {
    let mut rig = rig();
    let from = rig.picture_of(SIZE, |i| [0, 255, (i * 17) as u8, 128]);
    let to = rig.picture_of(SIZE, |i| [255, 0, 255 - (i * 17) as u8, 140]);
    for seconds in [0.1_f32, 2.0, 30.0] {
        for hz in [30_u32, 60, 240] {
            rig.pass.reset();
            rig.run(&from, calm(seconds), 0.0);
            let frames = (3.0 * seconds * hz as f32).ceil() as u32;
            for frame in 1..=frames {
                let srv = rig.run(&to, calm(seconds), 1.0 / hz as f32);
                if frame % (frames / 12).max(1) != 0 {
                    continue;
                }
                let t = f64::from(frame) / f64::from(hz);
                let alpha = 1.0 - (-t / f64::from(seconds)).exp();
                let want: Vec<u16> = from
                    .wide
                    .iter()
                    .zip(&to.wide)
                    .map(|(&a, &b)| {
                        (f64::from(a) + (f64::from(b) - f64::from(a)) * alpha).round() as u16
                    })
                    .collect();
                let error = off(&rig.read(&srv), &want);
                assert!(error <= 1.0, "{seconds} s at {hz} Hz, t {t}: {error}");
            }
        }
    }
}

#[test]
fn two_runs_match_one_and_bad_dt_is_bounded() {
    let mut rig = rig();
    let from = rig.flat(0);
    let to = rig.flat(255);
    let after = |rig: &mut Rig, seconds: f32, dts: &[f32]| {
        rig.pass.reset();
        rig.run(&from, calm(seconds), 0.0);
        let mut last = Vec::new();
        for &dt in dts {
            last = rig.step(&to, calm(seconds), dt);
        }
        last
    };
    for seconds in [0.05, 1.0, 7.0, 30.0] {
        for dt in [0.001, 0.016, 0.1, 0.5] {
            let two = after(&mut rig, seconds, &[dt, dt]);
            let one = after(&mut rig, seconds, &[2.0 * dt]);
            assert!(off(&two, &one) <= 1.0, "{seconds} {dt}");
        }
        for none in [0.0, -1.0, f32::NAN, f32::NEG_INFINITY] {
            assert_eq!(after(&mut rig, seconds, &[none]), from.wide, "{none}");
        }
        let whole = after(&mut rig, seconds, &[1.0]);
        for long in [1.5, 1e9, f32::INFINITY] {
            assert_eq!(after(&mut rig, seconds, &[long]), whole, "{long}");
        }
    }
}

#[test]
fn hold_keeps_the_picture_until_it_is_released() {
    let mut rig = rig();
    let old = rig.pattern(SIZE, 1);
    let new = rig.pattern(SIZE, 2);
    rig.run(&old, calm(2.0), 0.0);
    rig.pass.note_new_backdrop();
    for dt in [0.016, 1.0, 100.0, 1.0] {
        assert_eq!(rig.step(&new, HELD, dt), old.wide);
        assert!(!rig.pass.is_settling());
        rig.pass.note_new_backdrop();
        assert!(!rig.pass.is_settling());
    }
    // Released: it follows, and settles on the new picture.
    let moved = rig.step(&new, calm(2.0), 0.5);
    assert!(moved != old.wide && moved != new.wide);
    assert!(rig.pass.is_settling());
    for _ in 0..20 {
        rig.run(&new, calm(2.0), 1.0);
    }
    assert!(!rig.pass.is_settling());
    // A backdrop that changed while held is caught up even without a note.
    rig.run(&new, HELD, 0.1);
    rig.run(&old, calm(2.0), 0.0);
    assert!(rig.pass.is_settling());
    // Reset and another size copy also while held.
    rig.pass.reset();
    assert_eq!(rig.step(&old, HELD, 0.1), old.wide);
    let other = rig.pattern((7, 2), 3);
    assert_eq!(rig.step(&other, HELD, 0.1), other.wide);
}

#[test]
fn settling_lasts_until_the_rest_is_small_then_ends_exactly() {
    let mut rig = rig();
    let old = rig.flat(0);
    let new = rig.flat(255);
    for seconds in [0.1_f32, 2.0, 30.0] {
        for dt in [1.0 / 240.0, 1.0 / 60.0, 1.0_f32] {
            rig.pass.reset();
            rig.run(&old, calm(seconds), 0.0);
            assert!(!rig.pass.is_settling());
            // ln 512 = 9 ln 2
            let need = f64::from(seconds) * 9.0 * LN_2;
            // A second note half way starts the clock again.
            rig.pass.note_new_backdrop();
            for _ in 0..(need / 2.0 / f64::from(dt)) as u32 {
                rig.run(&new, calm(seconds), dt);
            }
            rig.pass.note_new_backdrop();
            let mut runs = 0_u32;
            let mut srv = None;
            while rig.pass.is_settling() {
                srv = Some(rig.run(&new, calm(seconds), dt));
                runs += 1;
                assert!(
                    f64::from(runs) * f64::from(dt) < need + 2.0,
                    "{seconds} {dt}"
                );
            }
            let took = f64::from(runs) * f64::from(dt);
            assert!(took >= need * 0.999, "{seconds} {dt}: {took} < {need}");
            assert_eq!(rig.read(&srv.expect("ran")), new.wide, "{seconds} {dt}");
        }
    }
}

#[test]
fn never_draws_into_its_input_and_leaves_nothing_bound() {
    let mut rig = rig();
    let old = rig.flat(0);
    let new = rig.flat(255);
    let mut target = None;
    // SAFETY: `new.texture` has the render-target bind flag.
    unsafe {
        rig.gpu
            .device
            .CreateRenderTargetView(&new.texture, None, Some(&mut target))
    }
    .expect("target view");
    let mut last = rig.run(&old, calm(1.0), 0.0);
    for _ in 0..4 {
        let before = rig.read(&last);
        // The blur leaves its result bound as the render target.
        // SAFETY: `target` is a live view.
        unsafe {
            rig.gpu
                .context
                .OMSetRenderTargets(Some(std::slice::from_ref(&target)), None);
        }
        let next = rig.run(&new, calm(1.0), 0.1);
        assert_ne!(next, last);
        assert_eq!(rig.read(&last), before);
        assert!(rig.read(&next)[0] > before[0]);
        let mut srvs: [Option<ID3D11ShaderResourceView>; 2] = [None, None];
        let mut rtvs: [Option<ID3D11RenderTargetView>; 1] = [None];
        // SAFETY: both arrays are valid out-slots.
        unsafe {
            rig.gpu.context.PSGetShaderResources(0, Some(&mut srvs));
            rig.gpu.context.OMGetRenderTargets(Some(&mut rtvs), None);
        }
        assert!(srvs.iter().all(Option::is_none));
        assert!(rtvs[0].is_none());
        last = next;
    }
}

// Attacks on the finished unit.

/// Every byte value in one row, as `value(i)`.
fn ramp(rig: &Rig, value: impl Fn(u32) -> u32) -> Picture {
    rig.picture_of((256, 1), |i| [value(i) as u8; 4])
}

#[test]
fn irregular_frame_times_stay_on_the_exponential() {
    let mut rig = rig();
    let a = ramp(&rig, |i| i);
    let b = ramp(&rig, |i| 255 - i);
    let dts = [
        0.0,
        1e-6,
        0.001,
        0.004,
        1.0 / 144.0,
        0.016,
        0.05,
        0.11,
        0.3,
        0.999,
        2.0,
        -0.5,
        f32::NAN,
        f32::INFINITY,
    ];
    let mut cases = 0;
    for seconds in [0.001_f32, 0.05, 0.4, 3.0, 11.0, 30.0] {
        for seed in 0..6_u32 {
            // One target, or a target that changes on the way.
            let retarget = seed % 2 == 1;
            rig.pass.reset();
            rig.run(&a, calm(seconds), 0.0);
            let mut ideal: Vec<f64> = a.wide.iter().map(|&v| f64::from(v)).collect();
            let mut state = seed * 7919 + 1;
            for frame in 0..300 {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let dt = dts[(state >> 16) as usize % dts.len()];
                let target = if retarget && (frame / 40) % 2 == 1 {
                    &a
                } else {
                    &b
                };
                let got = rig.step(target, calm(seconds), dt);
                let spent = f64::from(if dt > 0.0 { dt.min(1.0) } else { 0.0 });
                let alpha = 1.0 - (-spent / f64::from(seconds)).exp();
                for (now, &to) in ideal.iter_mut().zip(&target.wide) {
                    *now += (f64::from(to) - *now) * alpha;
                }
                let want: Vec<u16> = ideal.iter().map(|v| v.round() as u16).collect();
                // A change of target may take the time not drawn yet with it: one step more.
                let allowed = if retarget { 2.0 } else { 1.0 };
                let error = off(&got, &want);
                assert!(
                    error <= allowed,
                    "{seconds} s, seed {seed}, frame {frame}: {error}"
                );
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 6 * 6 * 300);
}

#[test]
fn a_change_of_seconds_does_not_replay_old_time_at_the_new_rate() {
    let mut rig = rig();
    let from = rig.flat(0);
    let to = rig.flat(255);
    for (slow, fast) in [(30.0, 0.1), (30.0, 0.001), (5.0, 0.01), (0.5, 0.001)] {
        rig.pass.reset();
        rig.run(&from, calm(slow), 0.0);
        // Just under one step of the slow rate is left over.
        let dt = slow / 300.0;
        assert_eq!(rig.step(&to, calm(slow), dt), from.wide);
        let after = rig.step(&to, calm(fast), 0.0);
        assert!(
            off(&after, &from.wide) <= 1.0,
            "{slow} to {fast}: {}",
            off(&after, &from.wide)
        );
    }
}

#[test]
fn every_value_rests_exactly_and_a_one_step_change_is_followed() {
    let mut rig = rig();
    let same = ramp(&rig, |i| i);
    let next = ramp(&rig, |i| (i + 1).min(255));
    for seconds in [0.001_f32, 0.3, 30.0] {
        rig.pass.reset();
        for dt in [0.0, 0.01, 0.2, 1.0, 1.0] {
            assert_eq!(rig.step(&same, calm(seconds), dt), same.wide, "{seconds}");
        }
        // Without a note there is no last copy: it must still not stall short.
        let mut last = Vec::new();
        for _ in 0..(seconds * 8.0 * 60.0).ceil() as u32 {
            last = rig.step(&next, calm(seconds), 1.0 / 60.0);
        }
        assert!(off(&last, &next.wide) <= 0.5, "{seconds}");
        // With a note it ends on the picture and stays there.
        rig.pass.note_new_backdrop();
        for _ in 0..200 {
            last = rig.step(&same, calm(seconds), 1.0);
        }
        assert_eq!(last, same.wide, "{seconds}");
        assert!(!rig.pass.is_settling());
    }
}

#[test]
fn odd_times_are_limited_and_nan_counts_as_none() {
    for (value, want) in [
        (f32::NAN, 0.0),
        (f32::NEG_INFINITY, 0.0),
        (-1.0, 0.0),
        (-0.0, 0.0),
        (0.25, 0.25),
        (2.0, 2.0),
        (2.5, 2.0),
        (f32::INFINITY, 2.0),
    ] {
        assert_eq!(super::limited(value, 2.0), want, "{value}");
    }
}

#[test]
fn a_size_the_device_refuses_is_an_error_and_the_pass_recovers() {
    let mut rig = rig();
    let old = rig.flat(10);
    let new = rig.flat(200);
    rig.run(&old, calm(2.0), 0.0);
    rig.pass.note_new_backdrop();
    for size in [(u32::MAX, u32::MAX), (1 << 20, 1 << 20)] {
        let result = rig.pass.run(
            &rig.gpu.device,
            &rig.gpu.context,
            &new.srv,
            size,
            calm(2.0),
            0.1,
        );
        assert!(result.is_err(), "{size:?}");
        assert!(!rig.pass.is_settling());
        let next = catch_unwind(AssertUnwindSafe(|| rig.step(&new, calm(2.0), 0.1)));
        // SAFETY: a plain query of a live device.
        if unsafe { rig.gpu.device.GetDeviceRemovedReason() }.is_err() {
            // A software device gives up altogether, maybe only at its next work; the
            // renderer is rebuilt then.
            eprintln!("device lost over {size:?}");
            return;
        }
        match next {
            Ok(next) => assert_eq!(next, new.wide, "{size:?}"),
            Err(panic) => resume_unwind(panic),
        }
    }
}

#[test]
fn hold_without_seconds_keeps_then_copies() {
    let mut rig = rig();
    let old = rig.flat(10);
    let new = rig.flat(200);
    let held = CalmParams {
        seconds: 0.0,
        hold: true,
    };
    rig.run(&old, held, 0.0);
    for dt in [0.0, 0.5, f32::INFINITY] {
        assert_eq!(rig.step(&new, held, dt), old.wide);
    }
    assert_eq!(rig.step(&new, calm(0.0), 0.0), new.wide);
    assert!(!rig.pass.is_settling());
}
