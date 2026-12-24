use crate::session::{Transport, TransportEvent};
use crate::storage::sessions::SessionSpec;
use anyhow::{Context, Result};
use parking_lot::Mutex;
use serialport::{DataBits, FlowControl, Parity, SerialPort, StopBits};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

pub fn list_serial_ports() -> Vec<String> {
    serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.port_name)
        .collect()
}

pub struct SerialTransport {
    port: Mutex<Box<dyn SerialPort>>,
    closed: Arc<AtomicBool>,
    local_echo: bool,
    tx: smol::channel::Sender<TransportEvent>,
}

impl SerialTransport {
    pub fn connect(
        spec: &SessionSpec,
        tx: smol::channel::Sender<TransportEvent>,
    ) -> Result<Self> {
        let data_bits = match spec.data_bits {
            5 => DataBits::Five,
            6 => DataBits::Six,
            7 => DataBits::Seven,
            _ => DataBits::Eight,
        };
        let stop_bits = match spec.stop_bits {
            2 => StopBits::Two,
            _ => StopBits::One,
        };
        let parity = match spec.parity.to_ascii_lowercase().as_str() {
            "odd" => Parity::Odd,
            "even" => Parity::Even,
            _ => Parity::None,
        };
        let flow_control = match spec.flow_control.to_ascii_lowercase().as_str() {
            "software" | "xonxoff" => FlowControl::Software,
            "hardware" | "rtscts" => FlowControl::Hardware,
            _ => FlowControl::None,
        };

        let port_name = spec.serial_port.trim();
        let port = serialport::new(port_name, spec.baud_rate)
            .data_bits(data_bits)
            .stop_bits(stop_bits)
            .parity(parity)
            .flow_control(flow_control)
            .timeout(Duration::from_millis(120))
            .open()
            .with_context(|| format!("打开串口 {port_name} @ {} 失败", spec.baud_rate))?;

        let mut reader = port.try_clone().context("克隆串口句柄失败")?;
        let closed = Arc::new(AtomicBool::new(false));
        let closed_bg = Arc::clone(&closed);
        let tx_bg = tx.clone();

        thread::Builder::new()
            .name("vx-serial-reader".into())
            .spawn(move || {
                let mut buf = [0u8; 2048];
                while !closed_bg.load(Ordering::Relaxed) {
                    match reader.read(&mut buf) {
                        Ok(0) => continue,
                        Ok(n) => {
                            if tx_bg.send_blocking(TransportEvent::Data(buf[..n].to_vec())).is_err()
                            {
                                break;
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::TimedOut => continue,
                        Err(e) => {
                            let _ = tx_bg.send_blocking(TransportEvent::Closed(format!(
                                "串口断开 ({e})"
                            )));
                            return;
                        }
                    }
                }
                let _ = tx_bg.send_blocking(TransportEvent::Closed("串口已关闭".into()));
            })
            .context("创建串口读取线程失败")?;

        Ok(Self {
            port: Mutex::new(port),
            closed,
            local_echo: spec.local_echo,
            tx,
        })
    }
}

impl Transport for SerialTransport {
    fn write(&self, data: &[u8]) -> Result<()> {
        let mut p = self.port.lock();
        p.write_all(data)?;
        p.flush()?;
        if self.local_echo {
            let _ = self.tx.try_send(TransportEvent::Data(data.to_vec()));
        }
        Ok(())
    }

    fn resize(&self, _cols: u16, _rows: u16) -> Result<()> {
        Ok(())
    }

    fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
    }
}
