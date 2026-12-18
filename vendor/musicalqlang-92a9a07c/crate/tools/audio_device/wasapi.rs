use std::{
    ffi::c_void,
    fmt,
    ptr::{self, NonNull},
    time::{Duration, Instant},
};

type Raw = *mut c_void;
type HResult = i32;

#[derive(PartialEq, Eq)]
#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

impl Guid {
    const fn new(value: u128) -> Self {
        Self(
            (value >> 96) as u32,
            (value >> 80) as u16,
            (value >> 64) as u16,
            (value as u64).to_be_bytes(),
        )
    }
}

const DEVICE_ENUMERATOR_CLASS: Guid = Guid::new(0xbcde0395_e52f_467c_8e3d_c4579291692e);
const DEVICE_ENUMERATOR: Guid = Guid::new(0xa95664d2_9614_4f35_a746_de8db63617e6);
const AUDIO_CLIENT: Guid = Guid::new(0x1cb9ad4c_dbfa_4c32_b178_c2f568a703b2);
const RENDER_CLIENT: Guid = Guid::new(0xf294acfc_3146_4483_a7bf_addca7c260e2);
const IEEE_FLOAT: Guid = Guid::new(0x00000003_0000_0010_8000_00aa00389b71);
const CLSCTX_ALL: u32 = 23;
const COINIT_APARTMENTTHREADED: u32 = 2;
const SHARED_MODE: i32 = 0;
const EVENT_CALLBACK: u32 = 0x00040000;
const AUTO_CONVERT_PCM: u32 = 0x80000000;
const SRC_DEFAULT_QUALITY: u32 = 0x08000000;
const RENDER: i32 = 0;
const MULTIMEDIA: i32 = 1;
const WAIT_OBJECT_0: u32 = 0;
const WAIT_TIMEOUT: u32 = 258;
const DEVICE_INVALIDATED: u32 = 0x88890004;
const RESOURCES_INVALIDATED: u32 = 0x88890026;

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: Raw, mode: u32) -> HResult;
    fn CoUninitialize();
    fn CoCreateInstance(
        class: &Guid,
        outer: Raw,
        context: u32,
        iid: &Guid,
        object: *mut Raw,
    ) -> HResult;
    fn CoTaskMemFree(memory: Raw);
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateEventW(
        attributes: Raw,
        manual_reset: i32,
        initial_state: i32,
        name: *const u16,
    ) -> Raw;
    fn WaitForSingleObject(handle: Raw, milliseconds: u32) -> u32;
    fn CloseHandle(handle: Raw) -> i32;
}

#[repr(C)]
struct Unknown {
    _query_interface: usize,
    _add_ref: usize,
    release: unsafe extern "system" fn(Raw) -> u32,
}

#[repr(C)]
struct Enumerator {
    _unknown: Unknown,
    _enum_audio_endpoints: usize,
    get_default_audio_endpoint: unsafe extern "system" fn(Raw, i32, i32, *mut Raw) -> HResult,
}

#[repr(C)]
struct Endpoint {
    _unknown: Unknown,
    activate: unsafe extern "system" fn(Raw, &Guid, u32, Raw, *mut Raw) -> HResult,
}

type ClientAction = unsafe extern "system" fn(Raw) -> HResult;
type ClientFrameQuery = unsafe extern "system" fn(Raw, *mut u32) -> HResult;

#[repr(C)]
struct AudioClient {
    _unknown: Unknown,
    initialize: unsafe extern "system" fn(Raw, i32, u32, i64, i64, Raw, *const Guid) -> HResult,
    get_buffer_size: ClientFrameQuery,
    _get_stream_latency: usize,
    get_current_padding: ClientFrameQuery,
    _is_format_supported: usize,
    get_mix_format: unsafe extern "system" fn(Raw, *mut Raw) -> HResult,
    _get_device_period: usize,
    start: ClientAction,
    stop: ClientAction,
    _reset: usize,
    set_event_handle: unsafe extern "system" fn(Raw, Raw) -> HResult,
    get_service: unsafe extern "system" fn(Raw, &Guid, *mut Raw) -> HResult,
}

#[repr(C)]
struct RenderClient {
    _unknown: Unknown,
    get_buffer: unsafe extern "system" fn(Raw, u32, *mut *mut u8) -> HResult,
    release_buffer: unsafe extern "system" fn(Raw, u32, u32) -> HResult,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct EndpointError {
    pub(super) operation: &'static str,
    pub(super) code: u32,
}

#[derive(Debug)]
pub(super) enum StreamError {
    Endpoint(EndpointError),
    WaitTimeout,
    Other(String),
}

impl StreamError {
    pub(super) fn invalidation(&self) -> Option<EndpointError> {
        match self {
            Self::Endpoint(error)
                if matches!(error.code, DEVICE_INVALIDATED | RESOURCES_INVALIDATED) =>
            {
                Some(*error)
            }
            _ => None,
        }
    }
}

impl fmt::Display for StreamError {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Endpoint(error) => write!(
                output,
                "{} failed (HRESULT 0x{:08x})",
                error.operation, error.code
            ),
            Self::WaitTimeout => {
                output.write_str("WASAPI preview timed out waiting for a render event")
            }
            Self::Other(message) => output.write_str(message),
        }
    }
}

impl From<String> for StreamError {
    fn from(message: String) -> Self {
        Self::Other(message)
    }
}

impl From<&str> for StreamError {
    fn from(message: &str) -> Self {
        Self::Other(message.into())
    }
}

impl From<StreamError> for String {
    fn from(error: StreamError) -> Self {
        error.to_string()
    }
}

fn check(operation: &'static str, status: HResult) -> Result<(), StreamError> {
    if status < 0 {
        return Err(StreamError::Endpoint(EndpointError {
            operation,
            code: status as u32,
        }));
    }
    Ok(())
}

struct Apartment;

impl Apartment {
    fn enter() -> Result<Self, String> {
        check("CoInitializeEx", unsafe {
            CoInitializeEx(ptr::null_mut(), COINIT_APARTMENTTHREADED)
        })?;
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

struct Com<V>(NonNull<*const V>);

impl<V> Com<V> {
    fn create(
        operation: &'static str,
        acquire: impl FnOnce(*mut Raw) -> HResult,
    ) -> Result<Self, String> {
        let mut object = ptr::null_mut();
        check(operation, acquire(&mut object))?;
        NonNull::new(object.cast())
            .map(Self)
            .ok_or_else(|| format!("{operation} returned a null interface"))
    }

    fn vtable(&self) -> &V {
        unsafe { &**self.0.as_ptr() }
    }

    fn raw(&self) -> Raw {
        self.0.as_ptr().cast()
    }
}

impl<V> Drop for Com<V> {
    fn drop(&mut self) {
        let unknown = (self.vtable() as *const V).cast::<Unknown>();
        unsafe { ((*unknown).release)(self.raw()) };
    }
}

struct MixFormat(NonNull<u8>);

impl MixFormat {
    fn stereo_float_rate(&self) -> Result<u32, String> {
        let bytes = self.0.as_ptr();
        let field16 = |offset| unsafe { bytes.add(offset).cast::<u16>().read_unaligned() };
        let field32 = |offset| unsafe { bytes.add(offset).cast::<u32>().read_unaligned() };
        let tag = field16(0);
        let channels = field16(2);
        let rate = field32(4);
        let bits = field16(14);
        let float = tag == 3
            || (tag == 0xfffe
                && field16(16) >= 22
                && field16(18) == 32
                && field32(20) == 3
                && unsafe { bytes.add(24).cast::<Guid>().read_unaligned() } == IEEE_FLOAT);
        if !float
            || channels != 2
            || bits != 32
            || field16(12) != 8
            || !(8000..=192000).contains(&rate)
            || field32(8) != 8 * rate
        {
            return Err(format!("default WASAPI mix must be native-v1 stereo float32 (tag {tag:#06x}, {channels} channels, {rate} Hz, {bits} bits)"));
        }
        Ok(rate)
    }

    fn set_stereo_float_rate(&mut self, rate: u32) {
        let bytes = self.0.as_ptr();
        unsafe {
            bytes.add(4).cast::<u32>().write_unaligned(rate);
            bytes.add(8).cast::<u32>().write_unaligned(rate * 8);
        }
    }
}

impl Drop for MixFormat {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(self.0.as_ptr().cast()) };
    }
}

struct Event(NonNull<c_void>);

impl Event {
    fn new() -> Result<Self, String> {
        NonNull::new(unsafe { CreateEventW(ptr::null_mut(), 0, 0, ptr::null()) })
            .map(Self)
            .ok_or_else(|| format!("CreateEventW failed: {}", std::io::Error::last_os_error()))
    }

    fn wait(&self, deadline: Instant, _frontier: usize) -> Result<(), StreamError> {
        #[cfg(test)]
        tests::fault(tests::Call::Wait, _frontier, _frontier)?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("WASAPI preview exceeded its stream deadline".into());
        }
        match unsafe {
            WaitForSingleObject(self.0.as_ptr(), remaining.as_millis().clamp(1, 2000) as u32)
        } {
            WAIT_OBJECT_0 => Ok(()),
            WAIT_TIMEOUT => Err(StreamError::WaitTimeout),
            status => Err(format!(
                "WASAPI event wait failed ({status:#010x}): {}",
                std::io::Error::last_os_error()
            )
            .into()),
        }
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0.as_ptr()) };
    }
}

pub(super) struct Device {
    render: Com<RenderClient>,
    client: Com<AudioClient>,
    event: Event,
    _apartment: Apartment,
    pub(super) rate: u32,
    #[allow(dead_code)]
    pub(super) mix_rate: u32,
    pub(super) capacity: u32,
}

struct Started<'a>(&'a Com<AudioClient>, bool);

impl Started<'_> {
    fn stop(&mut self) -> Result<(), StreamError> {
        check("IAudioClient::Stop", unsafe {
            (self.0.vtable().stop)(self.0.raw())
        })?;
        self.1 = false;
        Ok(())
    }
}

impl Drop for Started<'_> {
    fn drop(&mut self) {
        if self.1 {
            let _ = self.stop();
        }
    }
}

#[derive(Default)]
pub(super) struct StreamReport {
    pub(super) primed_frames: usize,
    pub(super) render_events: usize,
    pub(super) event_writes: usize,
    pub(super) submitted_frames: usize,
    drain_observed: bool,
}

pub(super) struct RecoveryReport {
    pub(super) failure: EndpointError,
    pub(super) resume_frame: usize,
    pub(super) previous_capacity: u32,
    #[allow(dead_code)]
    pub(super) reopened_rate: Option<u32>,
    pub(super) reopened_capacity: Option<u32>,
    pub(super) resumed_prime_frames: Option<usize>,
    pub(super) status: &'static str,
}

pub(super) enum RecoveryPolicy {
    #[allow(dead_code)]
    Lookahead(usize),
    #[allow(dead_code)]
    StatefulCut(usize),
}

pub(super) enum StreamProgress {
    Started(usize),
    Submitted(usize),
}

fn packet_end(first: usize, writable_end: usize, cut: Option<usize>) -> usize {
    cut.filter(|&cut| first < cut)
        .map_or(writable_end, |cut| cut.min(writable_end))
}

impl Device {
    pub(super) fn open() -> Result<Self, String> {
        Self::open_format(None)
    }

    #[allow(dead_code)]
    pub(super) fn open_at_rate(rate: u32) -> Result<Self, String> {
        if !(8000..=192000).contains(&rate) {
            return Err("WASAPI client rate is outside the native-v1 range".into());
        }
        Self::open_format(Some(rate))
    }

    fn open_format(requested_rate: Option<u32>) -> Result<Self, String> {
        let apartment = Apartment::enter()?;
        let enumerator =
            Com::<Enumerator>::create("CoCreateInstance(MMDeviceEnumerator)", |object| unsafe {
                CoCreateInstance(
                    &DEVICE_ENUMERATOR_CLASS,
                    ptr::null_mut(),
                    CLSCTX_ALL,
                    &DEVICE_ENUMERATOR,
                    object,
                )
            })?;
        let endpoint = Com::<Endpoint>::create(
            "IMMDeviceEnumerator::GetDefaultAudioEndpoint",
            |object| unsafe {
                (enumerator.vtable().get_default_audio_endpoint)(
                    enumerator.raw(),
                    RENDER,
                    MULTIMEDIA,
                    object,
                )
            },
        )?;
        let event = Event::new()?;
        let client =
            Com::<AudioClient>::create("IMMDevice::Activate(IAudioClient)", |object| unsafe {
                (endpoint.vtable().activate)(
                    endpoint.raw(),
                    &AUDIO_CLIENT,
                    CLSCTX_ALL,
                    ptr::null_mut(),
                    object,
                )
            })?;
        let mut format = ptr::null_mut();
        check("IAudioClient::GetMixFormat", unsafe {
            (client.vtable().get_mix_format)(client.raw(), &mut format)
        })?;
        let mut format =
            MixFormat(NonNull::new(format.cast()).ok_or("WASAPI returned a null mix format")?);
        let mix_rate = format.stereo_float_rate()?;
        let rate = requested_rate.unwrap_or(mix_rate);
        let flags = if rate == mix_rate {
            EVENT_CALLBACK
        } else {
            format.set_stereo_float_rate(rate);
            EVENT_CALLBACK | AUTO_CONVERT_PCM | SRC_DEFAULT_QUALITY
        };
        check("IAudioClient::Initialize", unsafe {
            (client.vtable().initialize)(
                client.raw(),
                SHARED_MODE,
                flags,
                0,
                0,
                format.0.as_ptr().cast(),
                ptr::null(),
            )
        })?;
        let mut capacity = 0;
        check("IAudioClient::GetBufferSize", unsafe {
            (client.vtable().get_buffer_size)(client.raw(), &mut capacity)
        })?;
        if capacity == 0 {
            return Err("WASAPI returned a zero-frame render buffer".into());
        }
        check("IAudioClient::SetEventHandle", unsafe {
            (client.vtable().set_event_handle)(client.raw(), event.0.as_ptr())
        })?;
        let render = Com::<RenderClient>::create(
            "IAudioClient::GetService(IAudioRenderClient)",
            |object| unsafe { (client.vtable().get_service)(client.raw(), &RENDER_CLIENT, object) },
        )?;
        Ok(Self {
            render,
            client,
            event,
            _apartment: apartment,
            rate,
            mix_rate,
            capacity,
        })
    }

    fn padding(&self, _frontier: usize) -> Result<u32, StreamError> {
        #[cfg(test)]
        tests::fault(tests::Call::Padding, _frontier, _frontier)?;
        let mut padding = 0;
        check("IAudioClient::GetCurrentPadding", unsafe {
            (self.client.vtable().get_current_padding)(self.client.raw(), &mut padding)
        })?;
        if padding > self.capacity {
            return Err("WASAPI reported padding beyond render buffer capacity".into());
        }
        Ok(padding)
    }

    fn submit(&self, _first: usize, samples: &[f32]) -> Result<(), StreamError> {
        let frames = (samples.len() / 2) as u32;
        let mut buffer = ptr::null_mut();
        check("IAudioRenderClient::GetBuffer", unsafe {
            (self.render.vtable().get_buffer)(self.render.raw(), frames, &mut buffer)
        })?;
        if buffer.is_null() {
            unsafe { (self.render.vtable().release_buffer)(self.render.raw(), 0, 0) };
            return Err("WASAPI returned a null buffer for a nonempty packet".into());
        }
        unsafe {
            ptr::copy_nonoverlapping(
                samples.as_ptr().cast::<u8>(),
                buffer,
                std::mem::size_of_val(samples),
            )
        };
        #[cfg(test)]
        if let Err(error) = tests::fault(tests::Call::Release, _first, _first + frames as usize) {
            check("IAudioRenderClient::ReleaseBuffer(test discard)", unsafe {
                (self.render.vtable().release_buffer)(self.render.raw(), 0, 0)
            })?;
            return Err(error);
        }
        check("IAudioRenderClient::ReleaseBuffer", unsafe {
            (self.render.vtable().release_buffer)(self.render.raw(), frames, 0)
        })
    }

    pub(super) fn play(
        &self,
        samples: &mut [f32],
        progress: impl FnMut(StreamProgress),
        fill: impl FnMut(usize, usize, &mut [f32]) -> Result<(), String>,
    ) -> Result<StreamReport, String> {
        let (report, result) = self.play_reported(samples, false, progress, fill);
        result?;
        Ok(report)
    }

    pub(super) fn play_reported(
        &self,
        samples: &mut [f32],
        probe_on_timeout: bool,
        mut progress: impl FnMut(StreamProgress),
        mut fill: impl FnMut(usize, usize, &mut [f32]) -> Result<(), String>,
    ) -> (StreamReport, Result<(), StreamError>) {
        let mut report = StreamReport::default();
        let result = self.play_segment(
            samples,
            &mut report,
            probe_on_timeout,
            None,
            &mut progress,
            &mut fill,
        );
        (report, result)
    }

    #[allow(dead_code)]
    pub(super) fn play_at_cut(
        &self,
        samples: &mut [f32],
        cut: usize,
        mut progress: impl FnMut(StreamProgress),
        mut fill: impl FnMut(usize, usize, &mut [f32]) -> Result<(), String>,
    ) -> Result<StreamReport, String> {
        if cut < self.capacity as usize || cut >= samples.len() / 2 {
            return Err("the cut must be at or after priming and before the final frame".into());
        }
        let mut report = StreamReport::default();
        self.play_segment(
            samples,
            &mut report,
            false,
            Some(cut),
            &mut progress,
            &mut fill,
        )?;
        Ok(report)
    }

    pub(super) fn play_recovering(
        self,
        samples: &mut [f32],
        policy: RecoveryPolicy,
        recovery: &mut Option<RecoveryReport>,
        prepare_resume: impl FnOnce(usize, usize) -> Result<(), String>,
        mut progress: impl FnMut(StreamProgress),
        mut fill: impl FnMut(usize, usize, &mut [f32]) -> Result<(), String>,
    ) -> Result<StreamReport, String> {
        let (cut, max_reopened_capacity) = match policy {
            RecoveryPolicy::Lookahead(capacity) => (None, Some(capacity)),
            RecoveryPolicy::StatefulCut(cut) => (Some(cut), None),
        };
        if cut.is_some_and(|cut| cut < self.capacity as usize || cut >= samples.len() / 2) {
            return Err("the cut must be at or after priming and before the final frame".into());
        }
        let mut report = StreamReport::default();
        let error =
            match self.play_segment(samples, &mut report, true, cut, &mut progress, &mut fill) {
                Ok(()) => return Ok(report),
                Err(error) => error,
            };
        let Some(failure) = error.invalidation() else {
            return Err(error.into());
        };
        if report.submitted_frames == 0 {
            return Err(error.into());
        }
        let rate = self.rate;
        let resume_frame = report.submitted_frames;
        let frames = samples.len() / 2;
        let record = recovery.insert(RecoveryReport {
            failure,
            resume_frame,
            previous_capacity: self.capacity,
            reopened_rate: None,
            reopened_capacity: None,
            resumed_prime_frames: None,
            status: "reopen-failed",
        });
        drop(self);
        if resume_frame == frames {
            if report.drain_observed {
                record.status = "stop-failed-after-drain";
                return Err(format!(
                    "{error}; endpoint stop failed after confirmed drain"
                ));
            }
            record.status = "final-drain-unconfirmed";
            return Err(format!(
                "{error}; no unsent frames remain and the old endpoint drain is unconfirmed"
            ));
        }
        let reopened = Self::open()
            .map_err(|reason| format!("{error}; cannot reopen the default endpoint: {reason}"))?;
        record.reopened_rate = Some(reopened.rate);
        record.reopened_capacity = Some(reopened.capacity);
        if let Some(maximum) = max_reopened_capacity {
            if reopened.rate != rate || reopened.capacity as usize > maximum {
                record.status = "incompatible-endpoint";
                return Err(format!("{error}; reopened endpoint requires {rate} Hz and capacity at most {maximum}, found {} Hz and {} frames", reopened.rate, reopened.capacity));
            }
        } else if reopened.rate != rate {
            record.status = "incompatible-endpoint";
            return Err(format!(
                "{error}; reopened endpoint requires {rate} Hz, found {} Hz",
                reopened.rate
            ));
        }
        record.status = "resume-failed";
        prepare_resume(
            resume_frame,
            packet_end(
                resume_frame,
                frames.min(resume_frame + reopened.capacity as usize),
                cut,
            ),
        )
        .map_err(|reason| format!("{error}; cannot prime the reopened stream: {reason}"))?;
        reopened
            .play_segment(
                samples,
                &mut report,
                true,
                cut,
                &mut |event| {
                    if let StreamProgress::Started(frame) = event {
                        record.resumed_prime_frames = Some(frame - resume_frame);
                    }
                    progress(event);
                },
                &mut fill,
            )
            .map_err(|reason| format!("{error}; resumed stream failed: {reason}"))?;
        record.status = "resumed";
        Ok(report)
    }

    fn play_segment(
        &self,
        samples: &mut [f32],
        report: &mut StreamReport,
        probe_on_timeout: bool,
        cut: Option<usize>,
        progress: &mut impl FnMut(StreamProgress),
        fill: &mut impl FnMut(usize, usize, &mut [f32]) -> Result<(), String>,
    ) -> Result<(), StreamError> {
        let frames = samples.len() / 2;
        let first = report.submitted_frames;
        let end = packet_end(first, frames.min(first + self.capacity as usize), cut);
        let prime = &mut samples[2 * first..2 * end];
        fill(first, end, prime)?;
        self.submit(first, prime)?;
        check("IAudioClient::Start", unsafe {
            (self.client.vtable().start)(self.client.raw())
        })?;
        let mut started = Started(&self.client, true);
        if first == 0 {
            report.primed_frames = end;
        }
        report.submitted_frames = end;
        progress(StreamProgress::Started(end));
        let deadline = Instant::now()
            + Duration::from_secs_f64((frames - first) as f64 / f64::from(self.rate))
            + Duration::from_secs(4);
        loop {
            if let Err(error) = self.event.wait(deadline, report.submitted_frames) {
                if probe_on_timeout && matches!(error, StreamError::WaitTimeout) {
                    if let Err(probe) = self.padding(report.submitted_frames) {
                        if probe.invalidation().is_some() {
                            return Err(probe);
                        }
                    }
                }
                return Err(error);
            }
            report.render_events += 1;
            let padding = self.padding(report.submitted_frames)?;
            if report.submitted_frames == frames && padding == 0 {
                report.drain_observed = true;
                break;
            }
            let writable_end =
                frames.min(report.submitted_frames + (self.capacity - padding) as usize);
            while report.submitted_frames < writable_end {
                let first = report.submitted_frames;
                let end = packet_end(first, writable_end, cut);
                let packet = &mut samples[2 * first..2 * end];
                fill(first, end, packet)?;
                self.submit(first, packet)?;
                report.submitted_frames = end;
                report.event_writes += 1;
                progress(StreamProgress::Submitted(end));
            }
        }
        #[cfg(test)]
        tests::fault(
            tests::Call::Stop,
            report.submitted_frames,
            report.submitted_frames,
        )?;
        started.stop()?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "wasapi/tests.rs"]
pub(super) mod tests;
