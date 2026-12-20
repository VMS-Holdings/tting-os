//! 기본 마이크에서 소리를 받는다. 채널을 하나로 합쳐 장치의 샘플레이트 그대로 넘긴다.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, Sample, SampleFormat, SizedSample, StreamConfig};
use serde_json::Map;
use tting_task_manager_base::{AppError, AppResult};

pub(crate) struct Mic {
    _stream: cpal::Stream,
    pub(crate) rate: u32,
}

fn failed(e: cpal::Error) -> AppError {
    let key = match e.kind() {
        ErrorKind::PermissionDenied => "voice.error.mic_denied",
        ErrorKind::DeviceNotAvailable => "voice.error.no_mic",
        _ => "voice.error.mic_failed",
    };
    AppError::unavailable(e.to_string()).with_key(key, Map::new())
}

pub(crate) fn open(
    on_samples: impl FnMut(Vec<f32>) + Send + 'static,
    mut on_lost: impl FnMut() + Send + 'static,
) -> AppResult<Mic> {
    let device = cpal::default_host().default_input_device().ok_or_else(|| {
        AppError::not_found("no microphone").with_key("voice.error.no_mic", Map::new())
    })?;
    let supported = device.default_input_config().map_err(failed)?;
    let format = supported.sample_format();
    let config: StreamConfig = supported.into();
    let rate = config.sample_rate;
    let on_error = move |e: cpal::Error| match e.kind() {
        ErrorKind::DeviceChanged | ErrorKind::Xrun | ErrorKind::RealtimeDenied => {
            tracing::debug!(error = %e, "microphone stream notice");
        }
        _ => {
            tracing::warn!(error = %e, "microphone lost");
            on_lost();
        }
    };
    let stream = match format {
        SampleFormat::F32 => build::<f32>(&device, config, on_samples, on_error),
        SampleFormat::I16 => build::<i16>(&device, config, on_samples, on_error),
        SampleFormat::U16 => build::<u16>(&device, config, on_samples, on_error),
        SampleFormat::I32 => build::<i32>(&device, config, on_samples, on_error),
        SampleFormat::I8 => build::<i8>(&device, config, on_samples, on_error),
        SampleFormat::U8 => build::<u8>(&device, config, on_samples, on_error),
        SampleFormat::F64 => build::<f64>(&device, config, on_samples, on_error),
        other => {
            return Err(
                AppError::unavailable(format!("unsupported sample format {other}"))
                    .with_key("voice.error.mic_failed", Map::new()),
            );
        }
    }
    .map_err(failed)?;
    stream.play().map_err(failed)?;
    Ok(Mic {
        _stream: stream,
        rate,
    })
}

fn build<T>(
    device: &cpal::Device,
    config: StreamConfig,
    mut on_samples: impl FnMut(Vec<f32>) + Send + 'static,
    on_error: impl FnMut(cpal::Error) + Send + 'static,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels).max(1);
    device.build_input_stream(
        config,
        move |data: &[T], _: &cpal::InputCallbackInfo| on_samples(mono(data, channels)),
        on_error,
        None,
    )
}

fn mono<T>(data: &[T], channels: usize) -> Vec<f32>
where
    T: Copy,
    f32: FromSample<T>,
{
    data.chunks_exact(channels)
        .map(|frame| frame.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / channels as f32)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_are_mixed_into_one_and_scaled_to_minus_one_to_one() {
        assert_eq!(mono(&[0.5f32, -0.5, 0.25], 1), [0.5, -0.5, 0.25]);
        assert_eq!(mono(&[0.5f32, 0.1, -1.0, 0.0], 2), [0.3, -0.5]);
        let from_i16 = mono(&[i16::MAX, i16::MAX, i16::MIN, i16::MIN], 2);
        assert!((from_i16[0] - 1.0).abs() < 1e-3 && from_i16[1] == -1.0);
        assert_eq!(mono(&[u16::MAX / 2 + 1; 4], 2), [0.0, 0.0]);
    }
}
