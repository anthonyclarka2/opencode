use super::{
    MANIFEST, digest,
    worker::{Failure, Worker},
};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Trust {
    Personal,
    Installed,
}

pub struct Snapshot {
    pub entry: String,
    pub module: String,
}

impl Snapshot {
    pub fn digest(&self) -> [u8; 32] {
        digest(MANIFEST, &self.entry, &self.module)
    }

    fn launch(&self) -> Result<Worker, Failure> {
        let mut frame = serde_json::to_vec(&(&self.entry, &self.module)).unwrap();
        frame.push(b'\n');
        if frame.len() > 256 * 1024 {
            return Err(Failure::Rejected);
        }
        let mut worker = Worker::boot()?;
        match worker.exchange(&frame, Duration::from_millis(500))? {
            b'A' => Ok(worker),
            _ => Err(Failure::Rejected),
        }
    }
}

// One explicitly enabled source. Grants and the recovery copy stay in the parent.
pub struct Supervisor {
    trust: Option<Trust>,
    write: bool,
    last_good: Option<Snapshot>,
    live: Option<Worker>,
    pub writes: usize,
}

impl Supervisor {
    pub fn enabled(trust: Trust, write: bool) -> Self {
        Self {
            trust: Some(trust),
            write,
            last_good: None,
            live: None,
            writes: 0,
        }
    }

    pub fn reload(
        &mut self,
        candidate: Snapshot,
        approval: Option<[u8; 32]>,
    ) -> Result<(), Failure> {
        if self.trust.is_none()
            || (self.trust == Some(Trust::Installed) && approval != Some(candidate.digest()))
        {
            return Err(Failure::Approval);
        }
        let worker = candidate.launch()?;
        self.live = Some(worker);
        self.last_good = Some(candidate);
        Ok(())
    }

    pub fn pid(&self) -> u32 {
        self.live.as_ref().unwrap().child.id()
    }

    pub fn crash(&mut self) {
        let child = &mut self.live.as_mut().unwrap().child;
        child.kill().unwrap();
        child.wait().unwrap();
    }

    pub fn revoke(&mut self) {
        self.live = None;
        self.last_good = None;
        self.write = false;
        self.trust = None;
    }

    pub fn call(&mut self, command: u8) -> Result<u8, Failure> {
        let worker = self.live.as_mut().ok_or(Failure::Disconnected)?;
        match worker.exchange(&[command], Duration::from_secs(1)) {
            Ok(b'C') if command == b'C' && self.write => {
                self.writes += 1;
                Ok(b'C')
            }
            Ok(b'C') => Err(Failure::Approval),
            Ok(value) => Ok(value),
            Err(reason) => {
                // Never repeat an interrupted command. Recover only the approved code.
                self.live = None;
                if let Some(snapshot) = &self.last_good {
                    self.live = Some(snapshot.launch()?);
                }
                Err(reason)
            }
        }
    }
}
