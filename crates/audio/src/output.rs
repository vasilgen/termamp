//! The speakers: one rodio output for the whole session.

use anyhow::{Context, Result};
use rodio::cpal::{BufferSize, Error, ErrorKind};
use rodio::{DeviceSinkBuilder, MixerDeviceSink};

/// Opens the default output device. `on_error` hears about later problems, such as the
/// device going away; rodio would otherwise print them over the terminal UI.
///
/// rodio asks for a 50 ms buffer (2048 frames at 48 kHz). Some devices don't allow that:
/// Bluetooth headphones on macOS cap it at 1024. So let the OS pick the size first, and
/// only then try rodio's own choice.
pub fn open<F>(on_error: F) -> Result<MixerDeviceSink>
where
    F: Fn(String) + Clone + Send + 'static,
{
    let attempt = |os_buffer: bool| {
        let on_error = on_error.clone();
        let builder = DeviceSinkBuilder::from_default_device()?;
        let builder = if os_buffer { builder.with_buffer_size(BufferSize::Default) } else { builder };
        let report = move |error: Error| {
            // After these the sound carries on: it moved to other speakers by itself (you
            // plugged headphones in), or skipped for a moment.
            let carries_on = [ErrorKind::DeviceChanged, ErrorKind::Xrun, ErrorKind::RealtimeDenied];
            if !carries_on.contains(&error.kind()) {
                on_error(error.to_string());
            }
        };
        builder.with_error_callback(report).open_stream()
    };
    let mut sink = attempt(true).or_else(|_| attempt(false)).context("could not open the audio output")?;
    sink.log_on_drop(false);
    Ok(sink)
}
