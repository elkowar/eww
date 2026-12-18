use std::process::Stdio;

use crate::{
    daemon_response::DaemonResponse,
    ipc_server,
    opts::{self, ActionClientOnly},
    paths::EwwPaths,
};
use anyhow::{Context, Result};
use std::{
    io::{Read, Write},
    os::unix::net::UnixStream,
    time::Duration,
};

const PING_READ_TIMEOUT: Duration = Duration::from_millis(100);

pub fn handle_client_only_action(paths: &EwwPaths, action: ActionClientOnly) -> Result<()> {
    match action {
        ActionClientOnly::Logs => {
            std::process::Command::new("tail")
                .args(["-f", paths.get_log_file().to_string_lossy().as_ref()].iter())
                .stdin(Stdio::null())
                .spawn()?
                .wait()?;
        }
    }
    Ok(())
}

/// Connect to the daemon and send the given request.
/// Returns the response from the daemon, or None if the daemon did not provide any useful response. An Ok(None) response does _not_ indicate failure.
pub fn do_server_call(stream: &mut UnixStream, action: &opts::ActionWithServer) -> Result<Option<DaemonResponse>> {
    log::debug!("Forwarding options to server");
    stream.set_nonblocking(false).context("Failed to set stream to non-blocking")?;

    let message_bytes = bincode::serialize(&action)?;

    stream.write(&(message_bytes.len() as u32).to_be_bytes()).context("Failed to send command size header to IPC stream")?;

    stream.write_all(&message_bytes).context("Failed to write command to IPC stream")?;

    let read_timeout = match action {
        opts::ActionWithServer::Ping => PING_READ_TIMEOUT,
        _ => ipc_server::RESPONSE_TIMEOUT + Duration::from_secs(1),
    };

    let mut buf = Vec::new();
    stream.set_read_timeout(Some(read_timeout)).context("Failed to set read timeout")?;
    stream.read_to_end(&mut buf).context("Error reading response from server")?;

    Ok(if buf.is_empty() {
        None
    } else {
        let buf = bincode::deserialize(&buf)?;
        Some(buf)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn read_framed_action(stream: &mut UnixStream) -> opts::ActionWithServer {
        let mut len_buf = [0u8; 4];
        stream.read_exact(&mut len_buf).unwrap();
        let len = u32::from_be_bytes(len_buf) as usize;
        let mut payload = vec![0u8; len];
        stream.read_exact(&mut payload).unwrap();
        bincode::deserialize(&payload).unwrap()
    }

    #[test]
    fn do_server_call_allows_slow_command_reply() {
        let (mut client_stream, mut server_stream) = UnixStream::pair().unwrap();
        let server = std::thread::spawn(move || {
            let action = read_framed_action(&mut server_stream);
            assert_eq!(action, opts::ActionWithServer::ListWindows);
            std::thread::sleep(Duration::from_millis(350));
            let bytes = bincode::serialize(&DaemonResponse::Success("ok".to_owned())).unwrap();
            server_stream.write_all(&bytes).unwrap();
        });

        let response = do_server_call(&mut client_stream, &opts::ActionWithServer::ListWindows).unwrap();
        server.join().unwrap();
        assert_eq!(response, Some(DaemonResponse::Success("ok".to_owned())));
    }

    #[test]
    fn do_server_call_returns_none_when_server_closes_after_delay() {
        let (mut client_stream, mut server_stream) = UnixStream::pair().unwrap();
        let server = std::thread::spawn(move || {
            let _ = read_framed_action(&mut server_stream);
            std::thread::sleep(Duration::from_millis(200));
        });

        let response = do_server_call(&mut client_stream, &opts::ActionWithServer::ListWindows).unwrap();
        server.join().unwrap();
        assert_eq!(response, None);
    }

    #[test]
    fn do_server_call_ping_keeps_short_timeout() {
        let (mut client_stream, _server_stream) = UnixStream::pair().unwrap();
        let start = Instant::now();
        let result = do_server_call(&mut client_stream, &opts::ActionWithServer::Ping);
        let elapsed = start.elapsed();

        assert!(result.is_err());
        assert!(elapsed < Duration::from_secs(1), "ping timeout took too long: {:?}", elapsed);
    }
}
