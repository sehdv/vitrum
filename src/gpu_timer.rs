//! Non-blocking hardware D3D11 GPU timestamp profiler (`D3D11_QUERY_TIMESTAMP`).

use windows::Win32::Foundation::S_OK;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_ASYNC_GETDATA_DONOTFLUSH, D3D11_QUERY_DATA_TIMESTAMP_DISJOINT, D3D11_QUERY_DESC,
    D3D11_QUERY_TIMESTAMP, D3D11_QUERY_TIMESTAMP_DISJOINT, ID3D11Asynchronous, ID3D11Device,
    ID3D11DeviceContext, ID3D11Query,
};
use windows_core::Interface;

use crate::types::CaptureError;

/// Non-stalling D3D11 hardware GPU timer measuring frame pass execution in microseconds.
pub(crate) struct GpuTimer {
    disjoint: ID3D11Query,
    start: ID3D11Query,
    end: ID3D11Query,
    in_flight: bool,
    recording: bool,
    last_gpu_us: Option<f64>,
}

impl GpuTimer {
    /// Allocates timestamp + disjoint queries on `device`.
    pub(crate) fn new(device: &ID3D11Device) -> Result<Self, CaptureError> {
        let create = |query_type| -> Result<ID3D11Query, CaptureError> {
            let desc = D3D11_QUERY_DESC {
                Query: query_type,
                MiscFlags: 0,
            };
            let mut out = None;
            // SAFETY: `desc` describes a valid standard D3D11 timestamp/disjoint query.
            unsafe { device.CreateQuery(&desc, Some(&mut out)) }
                .map_err(|e| CaptureError::win("CreateQuery(GpuTimer)", e))?;
            out.ok_or(CaptureError::Unsupported("CreateQuery returned null"))
        };

        Ok(Self {
            disjoint: create(D3D11_QUERY_TIMESTAMP_DISJOINT)?,
            start: create(D3D11_QUERY_TIMESTAMP)?,
            end: create(D3D11_QUERY_TIMESTAMP)?,
            in_flight: false,
            recording: false,
            last_gpu_us: None,
        })
    }

    /// Harvests previously submitted query results without blocking, then begins a new interval.
    pub(crate) fn begin(&mut self, context: &ID3D11DeviceContext) {
        let _ = self.try_poll(context);
        if self.in_flight {
            return;
        }
        // SAFETY: Valid D3D11 query objects on the device owning `context`.
        unsafe {
            context.Begin(&self.disjoint);
            context.End(&self.start);
        }
        self.in_flight = true;
        self.recording = true;
    }

    /// Marks the end of the GPU timing interval.
    pub(crate) fn end(&mut self, context: &ID3D11DeviceContext) {
        if !self.recording {
            return;
        }
        // SAFETY: Matches `begin()` above for the active frame.
        unsafe {
            context.End(&self.end);
            context.End(&self.disjoint);
        }
        self.recording = false;
    }

    /// Attempts a non-blocking readback of the completed GPU timestamp pair in microseconds.
    pub(crate) fn try_poll(&mut self, context: &ID3D11DeviceContext) -> Option<f64> {
        if !self.in_flight {
            return self.last_gpu_us;
        }
        let Some(dj) = poll_query::<D3D11_QUERY_DATA_TIMESTAMP_DISJOINT>(context, &self.disjoint)
        else {
            return self.last_gpu_us;
        };
        let Some(t0) = poll_query::<u64>(context, &self.start) else {
            return self.last_gpu_us;
        };
        let Some(t1) = poll_query::<u64>(context, &self.end) else {
            return self.last_gpu_us;
        };

        self.in_flight = false;
        if !dj.Disjoint.as_bool() && dj.Frequency > 0 && t1 >= t0 {
            let us = ((t1 - t0) as f64 * 1_000_000.0) / (dj.Frequency as f64);
            self.last_gpu_us = Some(us);
        }
        self.last_gpu_us
    }

    /// Most recently resolved pure GPU execution time in microseconds.
    #[must_use]
    pub(crate) fn last_gpu_us(&self) -> Option<f64> {
        self.last_gpu_us
    }
}

fn poll_query<T: Default>(context: &ID3D11DeviceContext, query: &ID3D11Query) -> Option<T> {
    let mut out = T::default();
    let async_q: &ID3D11Asynchronous = query.into();
    // SAFETY: Invokes `ID3D11DeviceContext::GetData` via its COM vtable to inspect the exact
    // `HRESULT` (`S_OK` vs `S_FALSE`), because `windows`' `.ok()` treats `S_FALSE` as `Ok`.
    let hr = unsafe {
        (Interface::vtable(context).GetData)(
            Interface::as_raw(context),
            Interface::as_raw(async_q),
            (&raw mut out).cast(),
            std::mem::size_of::<T>() as u32,
            D3D11_ASYNC_GETDATA_DONOTFLUSH.0 as u32,
        )
    };
    if hr == S_OK { Some(out) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::d3d::D3dContext;

    #[test]
    fn gpu_timer_executes_begin_end_and_resolves_without_stalling() {
        let ctx = D3dContext::new().expect("D3D11 device");
        let mut timer = GpuTimer::new(&ctx.device).expect("create GpuTimer");
        timer.begin(&ctx.context);
        timer.end(&ctx.context);
        // Flush once and poll briefly so the driver resolves the timestamps.
        // Subsequent begin/end while still in-flight must not overwrite active timestamps.
        timer.end(&ctx.context);
        // SAFETY: Flush pending commands on a live D3D11 immediate context.
        unsafe { ctx.context.Flush() };
        for _ in 0..40 {
            if let Some(us) = timer.try_poll(&ctx.context) {
                assert!(us.is_finite() && us >= 0.0);
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("GpuTimer did not resolve timestamp query; check S_OK/S_FALSE or Disjoint flag");
    }
}
