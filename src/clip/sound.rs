//! A video's sound: decoded a little ahead (`symphonia`), brought to the device's rate, and played on the computer's
//! sound device (`cpal`).

use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample};
use pixelago_protocol::mp4::{self, SoundTrack};
use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoder, well_known::CODEC_ID_AAC};
use symphonia::core::packet::Packet;
use symphonia::core::units::{Duration, Timestamp};

use super::{Shared, Sound};

/// How many seconds are decoded ahead.
const AHEAD: f64 = 0.6;

/// A file's sound, read from any place on.
pub(super) struct Reader {
    file: BufReader<File>,
    track: SoundTrack,
    decoder: Box<dyn AudioDecoder>,
    rate: u32,
    /// the packet read next
    k: usize,
    /// samples before this time in the track are left out
    from: f64,
    part: Vec<Vec<f32>>,
}

impl Reader {
    /// None: the file has no sound. An error says why it is not played here.
    pub fn open(path: &Path) -> Result<Option<Reader>, String> {
        let mut file = BufReader::new(File::open(path).map_err(|e| e.to_string())?);
        let Some(track) = mp4::sound_track(&mut file)?.filter(|t| !t.is_empty()) else {
            return Ok(None);
        };
        let mut kind = AudioCodecParameters::new();
        kind.for_codec(CODEC_ID_AAC).with_extra_data(track.setup.clone().into());
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(&kind, &Default::default())
            .map_err(|_| "its sound is AAC of a kind not decoded here")?;
        let mut r = Reader {
            file,
            track,
            decoder,
            rate: 0,
            k: 0,
            from: 0.0,
            part: vec![],
        };
        // (the first packets tell the rate; a damaged one does not)
        while r.rate == 0 {
            if r.k >= r.track.len().min(50) {
                return Err("its sound cannot be decoded".into());
            }
            r.decode();
        }
        r.seek(0.0);
        Ok(Some(r))
    }

    /// Goes to a time of the video.
    fn seek(&mut self, t: f64) {
        self.from = self.track.span.0 + t;
        // (a packet's sound is whole only after the one before)
        self.k = self.track.at(self.from).saturating_sub(2);
        self.decoder.reset();
    }

    /// Decodes the next packet into `part`, and passes on. A damaged one leaves it empty.
    fn decode(&mut self) {
        self.part.clear();
        let data = self
            .track
            .read(&mut self.file, self.k)
            .ok()
            .flatten()
            .unwrap_or_default();
        let time = Timestamp::new(self.k as i64);
        self.k += 1;
        if let Ok(sound) = self.decoder.decode(&Packet::new(0, time, Duration::from(1u32), data)) {
            if sound.frames() > 0 && self.rate == 0 {
                self.rate = sound.spec().rate();
            }
            sound.copy_to_vecs_planar::<f32>(&mut self.part);
        }
    }

    /// The next samples, left and right, at the file's rate (none in one that lies before the place gone to). None: it
    /// is over.
    fn next(&mut self) -> Option<Vec<[f32; 2]>> {
        let end = self.track.span.1.map_or(f64::INFINITY, |l| self.track.span.0 + l);
        if self.k >= self.track.len() || self.track.time(self.k) >= end {
            return None;
        }
        let at = self.track.time(self.k);
        self.decode();
        let Some(left) = self.part.first() else {
            // (silence as long as a damaged packet, so that what follows stays with the picture)
            let next = if self.k < self.track.len() {
                self.track.time(self.k)
            } else {
                at
            };
            let n = (next.min(end) - at.max(self.from)).max(0.0) * self.rate as f64;
            return Some(vec![[0.0; 2]; n.round() as usize]);
        };
        let right = self.part.get(1).unwrap_or(left);
        let place = |t: f64| ((t - at) * self.rate as f64).round().clamp(0.0, left.len() as f64) as usize;
        let (a, b) = (place(self.from), place(end));
        let clean = |v: f32| if v.is_finite() { v } else { 0.0 };
        let all = left[..b].iter().zip(&right[..b]).skip(a);
        Some(all.map(|(l, r)| [clean(*l), clean(*r)]).collect())
    }
}

/// How many samples either side of a place its value is made from, at another rate.
const REACH: usize = 12;

/// Samples at one rate as samples at another, piece by piece: each the sum of those around it under a sinc with a Hann
/// window.
struct Resampler {
    /// input samples for one of output
    step: f64,
    /// the inputs still needed, and the next output's place among them
    held: Vec<[f32; 2]>,
    at: f64,
}

impl Resampler {
    fn new(from: u32, to: u32) -> Resampler {
        Resampler {
            step: from as f64 / to as f64,
            // (nothing sounds before the first sample)
            held: vec![[0.0; 2]; REACH],
            at: REACH as f64,
        }
    }

    fn push(&mut self, x: Vec<[f32; 2]>) -> Vec<[f32; 2]> {
        if self.step == 1.0 {
            return x;
        }
        self.held.extend(x);
        let cut = (1.0 / self.step).min(1.0) * 0.97;
        let mut out = Vec::new();
        while self.at as usize + REACH < self.held.len() {
            let mid = self.at as usize;
            let mut sum = [0f64; 2];
            for (k, s) in self.held[mid + 1 - REACH..=mid + REACH].iter().enumerate() {
                let t = (mid + 1 + k) as f64 - REACH as f64 - self.at;
                let a = t * std::f64::consts::PI;
                let sinc = if a == 0.0 { cut } else { (a * cut).sin() / a };
                let w = sinc * (a / REACH as f64 / 2.0).cos().powi(2);
                sum[0] += w * s[0] as f64;
                sum[1] += w * s[1] as f64;
            }
            out.push(sum.map(|v| v as f32));
            self.at += self.step;
        }
        let gone = (self.at as usize).saturating_sub(REACH).min(self.held.len());
        self.held.drain(..gone);
        self.at -= gone as f64;
        out
    }
}

/// Plays a sound until the video is closed. An error says why it cannot be heard.
pub(super) fn run(mut reader: Reader, shared: &Arc<Shared>) -> Result<(), String> {
    let (stream, rate) = open(shared, reader.rate)?;
    stream
        .play()
        .map_err(|e| format!("the sound device does not start: {e}"))?;
    let mut turn = None;
    let mut to = Resampler::new(reader.rate, rate);
    let most = (AHEAD * rate as f64) as usize;
    loop {
        {
            let mut s = shared.lock();
            if s.sound == Sound::Opening {
                s.sound = Sound::On;
            }
            while !s.closed && turn == Some(s.turn) && s.sound == Sound::On && (s.silent || s.samples.len() >= most) {
                s = shared.wake.wait(s).unwrap_or_else(|e| e.into_inner());
            }
            if s.closed {
                return Ok(());
            }
            if let Sound::Off(why) = &s.sound {
                // (the device went away)
                return Err(why.clone().unwrap_or_default());
            }
            if turn != Some(s.turn) {
                turn = Some(s.turn);
                let t = s.clock.next;
                drop(s);
                reader.seek(t);
                to = Resampler::new(reader.rate, rate);
            }
        }
        let new = reader.next().map(|x| to.push(x));
        let mut s = shared.lock();
        if turn == Some(s.turn) {
            match new {
                Some(x) => s.samples.extend(x),
                None => s.silent = true,
            }
        }
    }
}

/// The computer's sound device, taking its samples from `shared`: its stream, and its rate, the file's where it can.
fn open(shared: &Arc<Shared>, rate: u32) -> Result<(cpal::Stream, u32), String> {
    let device = cpal::default_host().default_output_device();
    let device = device.ok_or("this computer has no sound device")?;
    // (32-bit floats before whole numbers, two channels before more)
    let good = |c: &cpal::SupportedStreamConfig| {
        let format = [SampleFormat::F32, SampleFormat::I32, SampleFormat::I16];
        let format = format.iter().position(|f| *f == c.sample_format())?;
        (c.channels() >= 1).then_some((c.channels() != 2, format, c.channels()))
    };
    let own = (device.supported_output_configs().into_iter().flatten())
        .filter_map(|c| c.try_with_sample_rate(rate))
        .filter(|c| good(c).is_some())
        .min_by_key(|c| good(c));
    let config = match own {
        Some(c) => c,
        None => device
            .default_output_config()
            .map_err(|e| format!("the sound device cannot be used: {e}"))?,
    };
    let to = config.sample_rate();
    let s = shared.clone();
    let stream = match config.sample_format() {
        SampleFormat::F32 => stream::<f32>(&device, config.into(), s),
        SampleFormat::F64 => stream::<f64>(&device, config.into(), s),
        SampleFormat::I16 => stream::<i16>(&device, config.into(), s),
        SampleFormat::U16 => stream::<u16>(&device, config.into(), s),
        SampleFormat::I24 => stream::<cpal::I24>(&device, config.into(), s),
        SampleFormat::I32 => stream::<i32>(&device, config.into(), s),
        SampleFormat::U8 => stream::<u8>(&device, config.into(), s),
        f => return Err(format!("the sound device takes only {f} samples")),
    };
    Ok((stream.map_err(|e| format!("the sound device cannot be used: {e}"))?, to))
}

fn stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    shared: Arc<Shared>,
) -> Result<cpal::Stream, cpal::Error> {
    let (channels, rate) = (config.channels as usize, config.sample_rate);
    let lost = shared.clone();
    let mut two = Vec::new();
    device.build_output_stream(
        config,
        move |out: &mut [T], info: &cpal::OutputCallbackInfo| {
            let time = info.timestamp();
            two.resize(out.len() / channels, [0f32; 2]);
            let mut s = shared.lock();
            s.take(
                &mut two,
                rate,
                Instant::now(),
                time.playback.duration_since(time.callback),
            );
            drop(s);
            shared.wake.notify_all();
            for (o, v) in out.chunks_exact_mut(channels).zip(&two) {
                o.fill(T::from_sample(0.0));
                if channels == 1 {
                    o[0] = T::from_sample((v[0] + v[1]) / 2.0);
                } else {
                    o[0] = T::from_sample(v[0]);
                    o[1] = T::from_sample(v[1]);
                }
            }
        },
        move |e| {
            // (a moment missed is only that)
            if matches!(
                e.kind(),
                ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged
            ) {
                return;
            }
            lost.lock().sound = Sound::Off(Some(format!("the sound device stopped: {e}")));
            lost.wake.notify_all();
        },
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEPS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/video/steps.mp4");

    /// The sound from any place on is the sound from the start with what is before that place left out.
    #[test]
    fn it_begins_where_it_is_told() {
        let mut r = Reader::open(Path::new(STEPS)).unwrap().unwrap();
        assert_eq!(r.rate, 48_000);
        let mut from = |t: f64| {
            r.seek(t);
            std::iter::from_fn(|| r.next()).flatten().collect::<Vec<_>>()
        };
        let all = from(0.0);
        assert!((all.len() as i64 - 96_000).abs() <= 1024, "{}", all.len());
        // (a tone from half a second on)
        let begins = all.iter().position(|s| s[0].abs() > 0.1).unwrap();
        assert!((begins as i64 - 24_000).abs() < 100, "{begins}");
        for t in [0.0, 0.25, 0.7, 1.5] {
            let part = from(t);
            let rest = &all[(t * 48_000.0) as usize..];
            assert_eq!(part.len(), rest.len(), "from {t}");
            let off = part
                .iter()
                .zip(rest)
                .map(|(a, b)| (a[0] - b[0]).abs())
                .fold(0.0, f32::max);
            assert!(off < 1e-3, "from {t}: {off}");
        }
    }

    /// A tone is itself at another rate, whatever pieces it comes in.
    #[test]
    fn a_tone_is_itself_at_another_rate() {
        for (from, to) in [(48_000, 44_100), (32_000, 48_000), (44_100, 44_100)] {
            let tone = |rate: u32, n: usize| {
                let t = n as f64 / rate as f64;
                (t * 1000.0 * std::f64::consts::TAU).sin() as f32 * 0.5
            };
            let x: Vec<_> = (0..from as usize / 4)
                .map(|n| [tone(from, n), -tone(from, n)])
                .collect();
            let mut r = Resampler::new(from, to);
            let y: Vec<_> = x.chunks(700).flat_map(|c| r.push(c.to_vec())).collect();
            assert!((y.len() as i64 - to as i64 / 4).abs() < 40, "{}", y.len());
            for (n, s) in y.iter().enumerate().skip(100) {
                let want = tone(to, n);
                assert!(
                    (s[0] - want).abs() < 0.005 && (s[1] + want).abs() < 0.005,
                    "{from} {to} {n}: {s:?} {want}"
                );
            }
        }
    }
}
