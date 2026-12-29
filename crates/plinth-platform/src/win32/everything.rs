//! Read-only folder size queries over Everything 1.5's local SDK3 pipe.
//! Protocol and instance names: https://github.com/voidtools/everything_sdk3/blob/main/src/Everything3.c

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{ERROR_NO_DATA, HANDLE};
use windows::Win32::Storage::FileSystem::SECURITY_ANONYMOUS;
use windows::Win32::System::Pipes::{
    GetNamedPipeServerSessionId, PIPE_NOWAIT, SetNamedPipeHandleState,
};

use super::system::session_of;

// A single worker watches every lens. A stalled index must not hold up
// other watches or shutdown, even when this folder has thousands of children.
const LISTING_BUDGET: Duration = Duration::from_millis(50);
const GET_FOLDER_SIZE: u32 = 18;
const OK: u32 = 200;

pub(super) struct FolderSizes {
    pipe: File,
    deadline: Instant,
}

impl FolderSizes {
    pub(super) fn connect() -> Option<Self> {
        let session = session_of(std::process::id())?;
        let pipe = [
            format!(r"\\.\pipe\Everything IPC Session {session}"),
            r"\\.\pipe\Everything IPC".into(),
            r"\\.\pipe\Everything IPC (1.5a)".into(),
        ]
        .iter()
        .find_map(|name| open_pipe(name, session))?;
        Some(Self {
            pipe,
            deadline: Instant::now() + LISTING_BUDGET,
        })
    }

    /// On an error the caller drops the connection. A partial reply could
    /// otherwise be mistaken for the next folder's size.
    pub(super) fn size(&mut self, path: &Path) -> io::Result<Option<u64>> {
        let Some(path) = path.to_str() else {
            return Ok(None);
        };
        let bytes = request(path);
        transfer(bytes.len(), self.deadline, |offset| {
            self.pipe.write(&bytes[offset..])
        })?;
        read_size(&mut self.pipe, self.deadline)
    }
}

fn open_pipe(name: &str, session: u32) -> Option<File> {
    let pipe = OpenOptions::new()
        .read(true)
        .write(true)
        .security_qos_flags(SECURITY_ANONYMOUS.0)
        .open(name)
        .ok()?;
    let handle = HANDLE(pipe.as_raw_handle());
    let mut server_session = 0;
    // SAFETY: the file owns the live pipe handle through both calls. The
    // out-pointer and the mode are valid for the duration of each call.
    unsafe {
        GetNamedPipeServerSessionId(handle, &mut server_session).ok()?;
        SetNamedPipeHandleState(handle, Some(&PIPE_NOWAIT), None, None).ok()?;
    }
    (server_session == session).then_some(pipe)
}

fn request(path: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(8 + path.len());
    bytes.extend(GET_FOLDER_SIZE.to_le_bytes());
    bytes.extend((path.len() as u32).to_le_bytes());
    bytes.extend(path.as_bytes());
    bytes
}

// On a PIPE_NOWAIT handle either direction can transfer zero bytes while
// Everything prepares its next operation. Back off if the server stalls.
fn transfer(
    len: usize,
    deadline: Instant,
    mut step: impl FnMut(usize) -> io::Result<usize>,
) -> io::Result<()> {
    let mut offset = 0;
    let mut idle_since = None;
    while offset < len {
        if Instant::now() >= deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        match step(offset) {
            Ok(0) => {}
            Ok(n) => {
                offset += n;
                idle_since = None;
                continue;
            }
            Err(error) if error.raw_os_error() == Some(ERROR_NO_DATA.0 as i32) => {}
            Err(error) => return Err(error),
        }
        if idle_since.get_or_insert_with(Instant::now).elapsed() < Duration::from_millis(1) {
            std::thread::yield_now();
        } else {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    Ok(())
}

fn read_size(pipe: &mut impl Read, deadline: Instant) -> io::Result<Option<u64>> {
    let mut header = [0_u8; 8];
    transfer(header.len(), deadline, |offset| {
        pipe.read(&mut header[offset..])
    })?;
    let mut bytes = [0_u8; 8];
    if header[..4] != OK.to_le_bytes() || header[4..] != (bytes.len() as u32).to_le_bytes() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    transfer(bytes.len(), deadline, |offset| {
        pipe.read(&mut bytes[offset..])
    })?;
    let size = u64::from_le_bytes(bytes);
    Ok((size != u64::MAX).then_some(size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_use_the_utf8_byte_count_and_no_terminator() {
        let bytes = request(r"C:\é");
        assert_eq!(&bytes[..8], &[18, 0, 0, 0, 5, 0, 0, 0]);
        assert_eq!(&bytes[8..], r"C:\é".as_bytes());
    }

    #[test]
    fn split_replies_distinguish_empty_large_and_unknown_folders() {
        for size in [0, 1_u64 << 40, u64::MAX] {
            let header = [200, 0, 0, 0, 8, 0, 0, 0];
            let mut reply = header.as_slice().chain(io::Cursor::new(size.to_le_bytes()));
            assert_eq!(
                read_size(&mut reply, Instant::now() + Duration::from_secs(5)).unwrap(),
                (size != u64::MAX).then_some(size)
            );
        }
    }

    #[test]
    fn a_partial_transfer_resumes_after_a_zero_byte_write() {
        let mut writes = [(0, 8), (8, 0), (8, 4)].into_iter();
        transfer(12, Instant::now() + Duration::from_secs(5), |offset| {
            let (expected, count) = writes.next().unwrap();
            assert_eq!(offset, expected);
            Ok(count)
        })
        .unwrap();
        assert!(writes.next().is_none());
    }

    #[test]
    fn failed_and_expired_queries_stop_the_batch() {
        let deadline = Instant::now() + Duration::from_secs(5);
        for bytes in [[0; 8], [200, 0, 0, 0, 4, 0, 0, 0]] {
            assert!(read_size(&mut bytes.as_slice(), deadline).is_err());
        }
        assert_eq!(
            read_size(&mut io::empty(), Instant::now())
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );
    }

    #[test]
    #[ignore = "requires Everything 1.5 indexing the checkout"]
    fn reads_the_checkout_from_a_running_index() {
        let mut sizes = FolderSizes::connect().expect("Everything pipe");
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(sizes.size(folder).unwrap().is_some_and(|size| size > 0));
        assert_eq!(
            sizes
                .size(&folder.join("plinth-missing-test-folder"))
                .unwrap(),
            None
        );
        assert!(
            sizes
                .size(&folder.join("src"))
                .unwrap()
                .is_some_and(|size| size > 0)
        );
    }
}
