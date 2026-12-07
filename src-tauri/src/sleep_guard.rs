//! Prevention of user-idle display sleep that can start and stop any number of times.
//!
//! Each start acquires a fresh native request and each successful stop releases
//! it completely, so no handle or cookie of an earlier activation is used again.

pub(crate) struct SleepGuard {
    request: Option<platform::Request>,
}

impl SleepGuard {
    pub(crate) fn new() -> Self {
        Self { request: None }
    }

    /// Starts sleep prevention. Does nothing when it is already started.
    pub(crate) fn start(&mut self) -> Result<(), String> {
        if self.request.is_none() {
            self.request = Some(platform::Request::acquire()?);
        }
        Ok(())
    }

    /// Stops sleep prevention. Does nothing when it is already stopped.
    /// When the release fails, the guard keeps the request and stays started.
    pub(crate) fn stop(&mut self) -> Result<(), String> {
        if let Some(request) = self.request.take() {
            if let Err((request, error)) = request.release() {
                self.request = Some(request);
                return Err(error);
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
mod platform {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Power::{
        PowerClearRequest, PowerCreateRequest, PowerRequestDisplayRequired,
        PowerRequestSystemRequired, PowerSetRequest, POWER_REQUEST_TYPE,
    };
    use windows::Win32::System::Threading::{
        POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
    };

    const POWER_REQUEST_CONTEXT_VERSION: u32 = 0;
    const REASON: &str = "Awake keeps the system and display awake";
    const REQUEST_TYPES: [POWER_REQUEST_TYPE; 2] =
        [PowerRequestSystemRequired, PowerRequestDisplayRequired];

    /// One power request object with the first `set` entries of `REQUEST_TYPES` set.
    pub(super) struct Request {
        handle: HANDLE,
        set: usize,
    }

    // SAFETY: a power request handle is a process-wide kernel handle; the
    // power request functions accept it from any thread.
    unsafe impl Send for Request {}

    impl Request {
        pub(super) fn acquire() -> Result<Self, String> {
            let mut reason: Vec<u16> = REASON.encode_utf16().chain([0]).collect();
            let context = REASON_CONTEXT {
                Version: POWER_REQUEST_CONTEXT_VERSION,
                Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
                Reason: REASON_CONTEXT_0 {
                    SimpleReasonString: PWSTR(reason.as_mut_ptr()),
                },
            };
            // SAFETY: `context` and the reason string it points to live until
            // the call returns; Windows copies the reason.
            let handle = unsafe { PowerCreateRequest(&context) }
                .map_err(|error| format!("PowerCreateRequest failed: {error}"))?;
            let mut request = Self { handle, set: 0 };
            for request_type in REQUEST_TYPES {
                // SAFETY: `handle` is the open power request of `request`.
                unsafe { PowerSetRequest(handle, request_type) }.map_err(|error| {
                    format!("PowerSetRequest({}) failed: {error}", request_type.0)
                })?;
                request.set += 1;
            }
            Ok(request)
        }

        pub(super) fn release(mut self) -> Result<(), (Self, String)> {
            match self.release_all() {
                Ok(()) => Ok(()),
                Err(error) => Err((self, error)),
            }
        }

        /// Clears the set request types, then closes the handle. A later call
        /// continues from the first step that failed.
        fn release_all(&mut self) -> Result<(), String> {
            while self.set > 0 {
                let request_type = REQUEST_TYPES[self.set - 1];
                // SAFETY: `self.handle` is open while request types are set.
                unsafe { PowerClearRequest(self.handle, request_type) }.map_err(|error| {
                    format!("PowerClearRequest({}) failed: {error}", request_type.0)
                })?;
                self.set -= 1;
            }
            if !self.handle.is_invalid() {
                let handle = std::mem::take(&mut self.handle);
                // SAFETY: `handle` is open and is not used after this call.
                unsafe { CloseHandle(handle) }
                    .map_err(|error| format!("CloseHandle failed: {error}"))?;
            }
            Ok(())
        }
    }

    impl Drop for Request {
        fn drop(&mut self) {
            // Drop cannot report the error; the process exit releases what is left.
            let _ = self.release_all();
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use nosleep::{NoSleep, NoSleepType};

    /// A `NoSleep` that is started once. nosleep keeps the stopped handle and
    /// releases it again on the next start, so an instance is never restarted.
    pub(super) struct Request(NoSleep);

    impl Request {
        pub(super) fn acquire() -> Result<Self, String> {
            let mut no_sleep = NoSleep::new().map_err(|error| error.to_string())?;
            no_sleep
                .start(NoSleepType::PreventUserIdleDisplaySleep)
                .map_err(|error| error.to_string())?;
            Ok(Self(no_sleep))
        }

        pub(super) fn release(self) -> Result<(), (Self, String)> {
            match self.0.stop() {
                Ok(()) => Ok(()),
                Err(error) => {
                    let error = error.to_string();
                    Err((self, error))
                }
            }
        }
    }
}
