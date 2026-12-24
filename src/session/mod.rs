pub mod serial;
pub mod ssh;
pub mod telnet;

use crate::storage::sessions::{SessionSpec, SessionType};
use anyhow::Result;

#[derive(Debug, Clone)]
pub enum TransportEvent {
    Data(Vec<u8>),
    Closed(String),
}

pub trait Transport: Send + Sync {
    fn write(&self, data: &[u8]) -> Result<()>;
    fn resize(&self, cols: u16, rows: u16) -> Result<()>;
    fn close(&self);
}

pub fn connect(
    spec: &SessionSpec,
    cols: u16,
    rows: u16,
    tx: smol::channel::Sender<TransportEvent>,
) -> Result<Box<dyn Transport>> {
    match spec.session_type {
        SessionType::Ssh => Ok(Box::new(ssh::SshTransport::connect(spec, cols, rows, tx)?)),
        SessionType::Telnet => Ok(Box::new(telnet::TelnetTransport::connect(spec, cols, rows, tx)?)),
        SessionType::Serial => Ok(Box::new(serial::SerialTransport::connect(spec, tx)?)),
    }
}
