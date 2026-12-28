//! C ABI from Bungee Basic 2.4.43 (include/bungee/Bungee.h).
use super::{FRAME_BYTES, INPUT_RATE, stereo};
use anyhow::{Context, Result, ensure};
use libloading::Library;
use std::{
    env,
    ffi::{c_char, c_void},
    ptr,
};

#[repr(C)]
struct SampleRates {
    input: i32,
    output: i32,
}

#[derive(Default)]
#[repr(C)]
struct Request {
    position: f64,
    speed: f64,
    pitch: f64,
    reset: bool,
    resample_mode: i32,
}

#[repr(C)]
struct Input {
    begin: i32,
    end: i32,
}

#[derive(Default)]
#[repr(C)]
struct Output {
    data: *const f32,
    frames: i32,
    stride: isize,
    requests: [*const Request; 2],
}

type State = *mut c_void;

#[derive(Clone, Copy)]
#[repr(C)]
struct Functions {
    edition: unsafe extern "C" fn() -> *const c_char,
    version: unsafe extern "C" fn() -> *const c_char,
    create: unsafe extern "C" fn(SampleRates, i32, i32) -> State,
    destroy: unsafe extern "C" fn(State),
    instrument: unsafe extern "C" fn(State, i32),
    max_frames: unsafe extern "C" fn(State) -> i32,
    preroll: unsafe extern "C" fn(State, *mut Request),
    next: unsafe extern "C" fn(State, *mut Request),
    specify: unsafe extern "C" fn(State, *const Request, f64) -> Input,
    analyse: unsafe extern "C" fn(State, *const f32, isize, i32, i32),
    synthesise: unsafe extern "C" fn(State, *mut Output),
    flushed: unsafe extern "C" fn(State) -> bool,
}

pub(super) struct Bungee {
    _library: Library,
    api: Functions,
    state: State,
    input: Vec<f32>,
    request: Request,
    output: Output,
    cursor: i32,
    start: f64,
}

// SAFETY: the stretcher and its output are exclusively owned. CPAL moves
// the instance to its audio thread and never accesses it concurrently.
unsafe impl Send for Bungee {}

impl Bungee {
    pub(super) fn new(output_rate: u32) -> Result<Self> {
        #[cfg(target_os = "macos")]
        let default = "bungee.framework/bungee";
        #[cfg(not(target_os = "macos"))]
        let default = "libbungee.so";
        let path = env::var_os("BUNGEE_LIBRARY").unwrap_or_else(|| default.into());

        // SAFETY: this library implements the C table above. Keep it loaded
        // through destroy(), including when a stream is replaced.
        let library = unsafe { Library::new(&path) }.with_context(|| {
            format!(
                "Cannot load Bungee Basic at {}. Set BUNGEE_LIBRARY.",
                path.to_string_lossy()
            )
        })?;
        type GetFunctions = unsafe extern "C" fn() -> *const Functions;
        let api = unsafe {
            let get = library.get::<GetFunctions>(b"getFunctionsBungeeBasic")?;
            *get().as_ref().context("Missing Bungee API")?
        };
        let rates = SampleRates {
            input: INPUT_RATE as i32,
            output: output_rate as i32,
        };
        let state = unsafe { (api.create)(rates, 2, 0) };
        ensure!(!state.is_null(), "Bungee could not initialize");
        let capacity = unsafe { (api.max_frames)(state) } as usize;
        Ok(Self {
            _library: library,
            api,
            state,
            input: vec![0.0; capacity * 2],
            request: Request::default(),
            output: Output::default(),
            cursor: 0,
            start: 0.0,
        })
    }

    pub(super) fn restart(&mut self, position: f64, speed: f64, pitch: f64) {
        self.start = position * f64::from(INPUT_RATE);
        self.request = Request {
            position: self.start,
            speed,
            pitch,
            reset: true,
            resample_mode: 0,
        };
        self.output = Output::default();
        self.cursor = 0;
        // SAFETY: state is live and this call owns the request exclusively.
        unsafe { (self.api.preroll)(self.state, &mut self.request) };
    }

    fn grain(&mut self, pcm: &[u8]) {
        // SAFETY: state and request are valid throughout this grain.
        let range = unsafe { (self.api.specify)(self.state, &self.request, 0.0) };
        let frames = (range.end - range.begin) as usize;
        let (left, right) = self.input[..2 * frames].split_at_mut(frames);
        left.fill(0.0);
        right.fill(0.0);
        let length = (pcm.len() / FRAME_BYTES) as i32;
        let begin = range.begin.clamp(0, length);
        let end = range.end.clamp(0, length);
        let first = (begin - range.begin) as usize;
        let samples = &pcm[begin as usize * FRAME_BYTES..end as usize * FRAME_BYTES];
        let (frames_to_copy, _) = samples.as_chunks::<FRAME_BYTES>();
        for (offset, frame) in frames_to_copy.iter().enumerate() {
            [left[first + offset], right[first + offset]] = stereo(frame);
        }
        // SAFETY: the input is planar stereo, zero-padded outside the track
        // and valid until synthesis completes. Bungee owns the returned chunk.
        unsafe {
            (self.api.analyse)(self.state, self.input.as_ptr(), frames as isize, 0, 0);
            (self.api.synthesise)(self.state, &mut self.output);
            (self.api.next)(self.state, &mut self.request);
        }
        let [output_begin, output_end] = self
            .output
            .requests
            .map(|request| unsafe { (*request).position });
        self.cursor = self.output.frames;
        if !output_begin.is_finite() || output_end <= self.start || output_end <= output_begin {
            return;
        }
        let skip = (self.start - output_begin).max(0.0) / (output_end - output_begin);
        self.cursor = (skip * f64::from(self.output.frames)).round() as i32;
    }

    pub(super) fn next_frame(&mut self, pcm: &[u8]) -> [f32; 2] {
        while self.cursor >= self.output.frames {
            self.grain(pcm);
        }
        // SAFETY: cursor indexes the current chunk. Both channels remain
        // valid until the next grain, which cannot start during this copy.
        let left = unsafe { self.output.data.add(self.cursor as usize) };
        let right = unsafe { left.offset(self.output.stride) };
        self.cursor += 1;
        unsafe { [ptr::read_unaligned(left), ptr::read_unaligned(right)] }
    }
}

impl Drop for Bungee {
    fn drop(&mut self) {
        // SAFETY: only this instance owns the state created in new().
        unsafe { (self.api.destroy)(self.state) };
    }
}
