//! VT mode only for the foreground standalone terminal. Restore the parent on exit.
use std::io;
use windows_sys::Win32::{
    Foundation::HANDLE,
    Storage::FileSystem::{FILE_TYPE_DISK, FILE_TYPE_PIPE, GetFileType},
    System::Console::{
        AllocConsole, CONSOLE_SCREEN_BUFFER_INFO, ENABLE_ECHO_INPUT, ENABLE_LINE_INPUT,
        ENABLE_PROCESSED_INPUT, ENABLE_PROCESSED_OUTPUT, ENABLE_VIRTUAL_TERMINAL_INPUT,
        ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleCP, GetConsoleMode,
        GetConsoleScreenBufferInfo, GetConsoleWindow, GetStdHandle, STD_ERROR_HANDLE,
        STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetConsoleMode,
    },
};

/// `AttachConsole` can silently replace inherited pipes with fresh console handles.
/// GUI processes normally start with null handles in an interactive console.
#[allow(unsafe_code)]
pub(crate) fn has_redirection() -> bool {
    [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE]
        .into_iter()
        .any(|id| {
            // SAFETY: query process-owned handles without changing or closing them.
            unsafe {
                let handle = GetStdHandle(id);
                !handle.is_null() && matches!(GetFileType(handle), FILE_TYPE_PIPE | FILE_TYPE_DISK)
            }
        })
}

#[allow(unsafe_code)]
pub(crate) fn has_window() -> bool {
    // SAFETY: only test the console window handle, including ConPTY's message window.
    unsafe { !GetConsoleWindow().is_null() }
}

pub(crate) struct Console {
    input: HANDLE,
    output: HANDLE,
    read_mode: u32,
    write_mode: u32,
}

impl Console {
    #[allow(unsafe_code)]
    pub(crate) fn open() -> io::Result<Self> {
        // SAFETY: the current process owns the console handles. All out parameters
        // are initialized locally, and partial setup is unwound by Drop.
        unsafe {
            if GetConsoleCP() == 0 && AllocConsole() == 0 {
                return Err(io::Error::last_os_error());
            }
            let input = GetStdHandle(STD_INPUT_HANDLE);
            let output = GetStdHandle(STD_OUTPUT_HANDLE);
            let (mut read_mode, mut write_mode) = (0, 0);
            if GetConsoleMode(input, &raw mut read_mode) == 0
                || GetConsoleMode(output, &raw mut write_mode) == 0
            {
                return Err(io::Error::last_os_error());
            }
            let mode = Self {
                input,
                output,
                read_mode,
                write_mode,
            };
            if SetConsoleMode(
                input,
                (read_mode | ENABLE_VIRTUAL_TERMINAL_INPUT)
                    & !(ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT | ENABLE_PROCESSED_INPUT),
            ) == 0
                || SetConsoleMode(
                    output,
                    write_mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING | ENABLE_PROCESSED_OUTPUT,
                ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(mode)
        }
    }

    #[allow(unsafe_code)]
    pub(crate) fn size(&self) -> Option<portable_pty::PtySize> {
        let mut info = CONSOLE_SCREEN_BUFFER_INFO::default();
        // SAFETY: info is a writable buffer, output is valid for the lifetime of self.
        if unsafe { GetConsoleScreenBufferInfo(self.output, &raw mut info) } == 0 {
            return None;
        }
        let rect = info.srWindow;
        Some(portable_pty::PtySize {
            cols: (rect.Right - rect.Left + 1).max(2) as u16,
            rows: (rect.Bottom - rect.Top + 1).max(2) as u16,
            ..Default::default()
        })
    }
}

impl Drop for Console {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: restore only the two standard handles obtained above.
        unsafe {
            SetConsoleMode(self.input, self.read_mode);
            SetConsoleMode(self.output, self.write_mode);
        }
    }
}
