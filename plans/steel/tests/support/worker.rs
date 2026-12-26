use std::{
    io::{self, Read, Write},
    os::{fd::OwnedFd, unix::net::UnixStream},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Debug, PartialEq)]
pub enum Failure {
    Deadline,
    Memory,
    Disconnected,
    Rejected,
    Approval,
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        eprintln!("worker I/O: {error}");
        Self::Disconnected
    }
}

pub struct Worker {
    pub child: Child,
    socket: UnixStream,
}

impl Worker {
    pub fn boot() -> Result<Self, Failure> {
        let (socket, peer) = UnixStream::pair()?;
        socket.set_read_timeout(Some(Duration::from_millis(10)))?;
        socket.set_write_timeout(Some(Duration::from_millis(100)))?;
        let child = Command::new(env!("CARGO_BIN_EXE_scheme-research"))
            .arg("worker")
            .env_clear()
            .current_dir("/")
            .stdin(Stdio::from(OwnedFd::from(peer)))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let mut worker = Self { child, socket };
        if worker.exchange(&[], Duration::from_secs(12))? != b'R' {
            return Err(Failure::Rejected);
        }
        Ok(worker)
    }

    pub fn exchange(&mut self, request: &[u8], budget: Duration) -> Result<u8, Failure> {
        let deadline = Instant::now() + budget;
        self.socket.write_all(request)?;
        let mut reply = [0];
        loop {
            let received = match self.socket.read_exact(&mut reply) {
                Ok(()) => true,
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                    ) =>
                {
                    false
                }
                Err(e) => return Err(e.into()),
            };
            if Instant::now() >= deadline {
                return Err(Failure::Deadline);
            }
            let bytes = resident(self.child.id())?;
            if bytes > 128 * 1024 * 1024 {
                eprintln!("RSS cutoff at {bytes} bytes");
                return Err(Failure::Memory);
            }
            if received {
                return Ok(reply[0]);
            }
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn resident(pid: u32) -> io::Result<u64> {
    let mut info = std::mem::MaybeUninit::<libc::proc_taskinfo>::uninit();
    let len = size_of::<libc::proc_taskinfo>() as i32;
    // SAFETY: PROC_PIDTASKINFO writes at most len bytes into this matching task buffer.
    let count = unsafe {
        libc::proc_pidinfo(
            pid as i32,
            libc::PROC_PIDTASKINFO,
            0,
            info.as_mut_ptr().cast(),
            len,
        )
    };
    if count != len {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the kernel reported a complete proc_taskinfo.
    Ok(unsafe { info.assume_init() }.pti_resident_size)
}
