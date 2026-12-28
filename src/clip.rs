//! A video playing in the native app, with its sound: an MP4 or MOV file of H.264 pictures (`oxideav-h264`) and, where
//! it has any, AAC sound (`sound`).
//!
//! Two threads work ahead of what is shown: one decodes pictures into a short queue, the other sound into a second or
//! so of samples, which the sound device takes from its own thread. The device's clock is the video's: a picture is
//! shown when the samples of its time are heard, so the two stay together however long it lasts. A video with no
//! sound, or a computer with no device, goes by the computer's clock.
//!
//! Going to another place starts a new `turn`: what a thread still makes for an earlier one is dropped, and the clock
//! waits for the first picture and the first samples of the new one.

use std::collections::VecDeque;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use egui::{Color32, ColorImage};
use oxideav_core::{CodecId, Decoder, ExecutionContext, Frame, Packet, PixelFormat, TimeBase, VideoFrame};
use pixelago_protocol::mp4::{self, Codec, Plan, Track};

mod sound;

/// How many pictures are decoded ahead of the one shown.
const AHEAD: usize = 6;

/// What the threads, the sound device and the app share.
struct Shared {
    state: Mutex<State>,
    /// wakes the threads: there is room for more, or another place to go to
    wake: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Where the sound is.
#[derive(Clone, Debug, PartialEq)]
enum Sound {
    /// being opened: the video waits for it
    Opening,
    /// heard: the device's clock is the video's
    On,
    /// none, or none that can be heard: why, where there is something to say
    Off(Option<String>),
}

struct State {
    closed: bool,
    turn: u64,
    /// the picture this turn starts from
    from: usize,
    playing: bool,
    clock: Clock,
    /// the pictures ahead, each with its place in the plan
    pictures: VecDeque<(usize, ColorImage)>,
    /// no more pictures come in this turn
    last: bool,
    /// the first picture of this turn is still awaited
    waits: bool,
    /// why no picture can be shown
    failed: Option<String>,
    sound: Sound,
    /// the samples ahead, left and right, at the device's rate: the first is the one at the clock's `next`
    samples: VecDeque<[f32; 2]>,
    /// no more samples come in this turn
    silent: bool,
    volume: f32,
}

impl State {
    /// Whether time passes.
    fn runs(&self) -> bool {
        self.playing && !self.waits && self.sound != Sound::Opening
    }

    /// Goes to picture `i`: a new turn.
    fn go(&mut self, i: usize, at: f64) {
        self.turn += 1;
        self.from = i;
        self.clock = Clock::at(at);
        self.pictures.clear();
        self.samples.clear();
        (self.last, self.waits, self.silent) = (false, true, false);
    }

    /// The samples the device takes: `out` of them from `rate` a second, heard first after `delay`.
    fn take(&mut self, out: &mut [[f32; 2]], rate: u32, now: Instant, delay: Duration) {
        out.fill([0.0; 2]);
        if !self.runs() {
            self.clock.stop();
            return;
        }
        // (short of samples it stands still, unless the sound is over before the picture)
        let n = if self.silent {
            out.len()
        } else {
            self.samples.len().min(out.len())
        };
        for (o, s) in out.iter_mut().zip(self.samples.drain(..n.min(self.samples.len()))) {
            *o = s.map(|v| v * self.volume);
        }
        if n == 0 {
            self.clock.stop();
        } else {
            self.clock.heard(n as f64 / rate as f64, now + delay);
        }
    }
}

/// The video's time: seconds from its first picture.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Clock {
    /// the time that goes on next
    next: f64,
    /// a time, and when it is or was heard; none while it stands
    heard: Option<(f64, Instant)>,
}

impl Clock {
    fn at(t: f64) -> Clock {
        Clock { next: t, heard: None }
    }

    fn stop(&mut self) {
        self.heard = None;
    }

    /// The next `seconds` are heard from `when`.
    fn heard(&mut self, seconds: f64, when: Instant) {
        self.heard = Some((self.next, when));
        self.next += seconds;
    }

    fn now(&self, now: Instant) -> f64 {
        match self.heard {
            None => self.next,
            Some((t, when)) if now >= when => (t + (now - when).as_secs_f64()).min(self.next),
            Some((t, when)) => (t - (when - now).as_secs_f64()).max(0.0),
        }
    }
}

/// A video open in the viewer.
pub struct Player {
    shared: Arc<Shared>,
    /// its pictures a second, and how many
    fps: f64,
    count: usize,
    shown: Option<(usize, egui::TextureHandle)>,
    path: PathBuf,
    /// where the slider is held, in seconds, and whether the video played before
    pub held: Option<(f64, bool)>,
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shared.lock().closed = true;
        self.shared.wake.notify_all();
    }
}

impl Player {
    /// Opens the video at `path` and plays it. An error says why this app does not play it.
    pub fn open(path: &Path, ctx: &egui::Context, volume: f32) -> Result<Player, String> {
        Player::with(path, ctx, volume, true)
    }

    fn with(path: &Path, ctx: &egui::Context, volume: f32, heard: bool) -> Result<Player, String> {
        let mut file = BufReader::new(File::open(path).map_err(|e| e.to_string())?);
        let track = mp4::track(&mut file)?;
        if track.codec != Codec::H264 {
            return Err(format!("its pictures are {}", track.codec.name()));
        }
        let colours = Colours::of(&track)?;
        let plan = track.plan(0.0, None)?;
        let sound = sound::Reader::open(path)?;
        let (fps, count) = (plan.fps.0 as f64 / plan.fps.1 as f64, plan.show.len());
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                closed: false,
                turn: 0,
                from: 0,
                playing: true,
                clock: Clock::at(0.0),
                pictures: VecDeque::new(),
                last: false,
                waits: true,
                failed: None,
                sound: Sound::Opening,
                samples: VecDeque::new(),
                silent: false,
                volume,
            }),
            wake: Condvar::new(),
        });
        let (s, c) = (shared.clone(), ctx.clone());
        let pictures = Pictures {
            file,
            track,
            plan,
            colours,
        };
        spawn("video pictures", move || pictures.run(&s, &c))?;
        let (s, c) = (shared.clone(), ctx.clone());
        spawn("video sound", move || {
            let why = sound.filter(|_| heard).and_then(|r| sound::run(r, &s).err());
            let mut state = s.lock();
            // (from here on by the computer's clock)
            (state.sound, state.silent) = (Sound::Off(why), true);
            state.clock = Clock::at(state.clock.now(Instant::now()));
            c.request_repaint();
        })?;
        Ok(Player {
            shared,
            fps,
            count,
            shown: None,
            path: path.into(),
            held: None,
        })
    }

    /// Its length in seconds.
    pub fn length(&self) -> f64 {
        self.count as f64 / self.fps
    }

    /// Whether it plays, or would once what it waits for is there.
    pub fn plays(&self) -> bool {
        self.shared.lock().playing
    }

    pub fn play(&self, on: bool) {
        let mut s = self.shared.lock();
        if s.playing != on {
            s.clock = Clock::at(s.clock.now(Instant::now()).max(0.0));
            s.playing = on;
            // (the samples the device took and did not play yet are gone: the sound is got again from here)
            let at = s.clock.next;
            s.go(self.place(at), at);
        }
    }

    pub fn toggle(&self) {
        self.play(!self.plays());
    }

    pub fn set_volume(&self, v: f32) {
        self.shared.lock().volume = v;
    }

    /// Goes to a time.
    pub fn seek(&self, t: f64) {
        let t = t.clamp(0.0, (self.count - 1) as f64 / self.fps);
        self.shared.lock().go(self.place(t), t);
        self.shared.wake.notify_all();
    }

    /// The picture shown at a time.
    fn place(&self, t: f64) -> usize {
        // (a time just short of a picture's by rounding is the picture's)
        ((t * self.fps + 1e-6) as usize).min(self.count - 1)
    }

    /// The time now.
    pub fn now(&self) -> f64 {
        self.shared.lock().clock.now(Instant::now()).min(self.length())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether there is sound to hear, or may be.
    pub fn has_sound(&self) -> bool {
        !matches!(self.shared.lock().sound, Sound::Off(_))
    }

    /// Why there is no sound, where there is something to say of it.
    pub fn no_sound(&self) -> Option<String> {
        match &self.shared.lock().sound {
            Sound::Off(why) => why.clone(),
            _ => None,
        }
    }

    /// The time now, with the picture for it ready to paint. An error: it cannot be shown after all.
    pub fn frame(&mut self, ctx: &egui::Context) -> Result<f64, String> {
        let now = Instant::now();
        let mut s = self.shared.lock();
        if let Some(why) = &s.failed {
            return Err(why.clone());
        }
        // (nothing heard: the computer's clock, a stretch at a time)
        if matches!(s.sound, Sound::Off(_)) && s.runs() {
            let t = s.clock.now(now);
            s.clock = Clock { next: t, heard: None };
            s.clock.heard(1e9, now);
        }
        let mut t = s.clock.now(now);
        if t >= self.length() {
            // (over: from the start again, as in the browser)
            s.go(0, 0.0);
            t = 0.0;
        }
        let place = self.place(t);
        let mut new = None;
        while s.pictures.front().is_some_and(|p| p.0 <= place || s.waits) {
            new = s.pictures.pop_front();
            s.waits = false;
        }
        if s.last {
            // (a turn whose last pictures are damaged has nothing to wait for)
            s.waits = false;
        }
        let runs = s.runs();
        drop(s);
        self.shared.wake.notify_all();
        if let Some((k, image)) = new {
            match &mut self.shown {
                Some((at, tex)) if tex.size() == image.size => {
                    *at = k;
                    tex.set(image, egui::TextureOptions::LINEAR);
                }
                shown => *shown = Some((k, ctx.load_texture("video", image, egui::TextureOptions::LINEAR))),
            }
        }
        if runs {
            let next = (place + 1) as f64 / self.fps - t;
            ctx.request_repaint_after(Duration::from_secs_f64(next.clamp(0.002, 0.1)));
        }
        Ok(t)
    }

    /// The picture last made ready.
    pub fn picture(&self) -> Option<&egui::TextureHandle> {
        self.shown.as_ref().map(|s| &s.1)
    }
}

fn spawn(name: &str, f: impl FnOnce() + Send + 'static) -> Result<(), String> {
    let t = std::thread::Builder::new().name(name.into()).spawn(f);
    t.map(|_| ()).map_err(|e| e.to_string())
}

/// The thread that decodes pictures.
struct Pictures {
    file: BufReader<File>,
    track: Track,
    plan: Plan,
    colours: Colours,
}

impl Pictures {
    fn run(mut self, shared: &Shared, ctx: &egui::Context) {
        let threads = std::thread::available_parallelism()
            .map_or(2, |n| n.get() / 2)
            .clamp(1, 4);
        let mut turn = None;
        let mut decoder = None;
        let (mut k, mut from, mut any, mut skipped) = (0, 0, false, 0);
        loop {
            {
                let mut s = shared.lock();
                while !s.closed && turn == Some(s.turn) && (s.last || s.pictures.len() >= AHEAD) {
                    s = shared.wake.wait(s).unwrap_or_else(|e| e.into_inner());
                }
                if s.closed {
                    return;
                }
                if turn != Some(s.turn) {
                    (turn, from) = (Some(s.turn), s.from);
                    decoder = None;
                }
            }
            let d = decoder.get_or_insert_with(|| {
                k = self.track.decode_from(&self.plan, from);
                let mut d = oxideav_h264::h264_decoder::H264CodecDecoder::new(CodecId::new("h264"));
                d.set_execution_context(&ExecutionContext::with_threads(threads));
                let _ = d.send_packet(&packet(self.track.setup.clone(), None));
                d
            });
            let read = if k < self.plan.decode.1 {
                self.track.read(&mut self.file, k).unwrap_or(None)
            } else {
                None
            };
            k += 1;
            let over = read.is_none();
            // (a damaged picture: the next ones may be whole)
            let _ = match read {
                Some((data, time)) => d.send_packet(&packet(data, Some(time))),
                None => d.flush(),
            };
            while let Ok(f) = d.receive_frame() {
                let Frame::Video(f) = f else { continue };
                let Some(place) = f.pts.and_then(|t| self.place(t)) else {
                    continue;
                };
                // (shown before this turn's first: decoded only for the ones after it)
                let last = place.end - 1;
                let (gone, late) = {
                    let s = shared.lock();
                    let now = s.clock.now(Instant::now()) * self.plan.fps.0 as f64 / self.plan.fps.1 as f64;
                    (s.closed || turn != Some(s.turn), s.runs() && (last + 1) < now as usize)
                };
                // (one already past is left out too, but not every one: a computer that is too slow shows some)
                if gone || last < from || (late && skipped < 4) {
                    skipped += late as u32;
                    continue;
                }
                skipped = 0;
                let format = d.output_pixel_format();
                match self.colours.image(&f, format, self.track.turn) {
                    Ok(image) => {
                        any = true;
                        let mut s = shared.lock();
                        if turn == Some(s.turn) {
                            s.pictures.push_back((place.start.max(from), image));
                            if s.waits {
                                ctx.request_repaint();
                            }
                        }
                    }
                    Err(why) => {
                        shared.lock().failed = Some(why);
                        ctx.request_repaint();
                        return;
                    }
                }
            }
            if over {
                let mut s = shared.lock();
                if turn == Some(s.turn) {
                    s.last = true;
                    if !any {
                        s.failed = Some("none of its pictures can be decoded".into());
                    }
                    ctx.request_repaint();
                }
            }
        }
    }

    /// The places in the plan that show the picture of time `t`.
    fn place(&self, t: i64) -> Option<std::ops::Range<usize>> {
        let show = &self.plan.show;
        let r = show.partition_point(|s| *s < t)..show.partition_point(|s| *s <= t);
        (!r.is_empty()).then_some(r)
    }
}

fn packet(data: Vec<u8>, time: Option<i64>) -> Packet {
    let p = Packet::new(0, TimeBase::new(1, 1000), data);
    match time {
        Some(t) => p.with_pts(t),
        None => p,
    }
}

/// How a video's values become red, green and blue: what its matrix weighs red and blue by, and whether the values use
/// their full range.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Colours {
    red: f32,
    blue: f32,
    full: bool,
}

impl Colours {
    /// As the stream says, else the file, else what is usual for its size.
    fn of(track: &Track) -> Result<Colours, String> {
        let mut d = oxideav_h264::decoder::Decoder::new();
        d.process_annex_b(&track.setup).for_each(drop);
        let sps = (0..32)
            .find_map(|id| d.sps(id))
            .ok_or("its pictures are not described")?;
        let own = sps.vui.as_ref().and_then(|v| v.video_signal_type.as_ref());
        let told = own.and_then(|v| v.colour_description.as_ref());
        let by = track.colour;
        // (2: not told)
        let pick = |a: Option<u8>, b: Option<u8>| a.filter(|v| *v != 2).or(b.filter(|v| *v != 2));
        let transfer = pick(told.map(|c| c.transfer_characteristics), by.map(|b| b.transfer));
        if matches!(transfer, Some(16 | 18)) {
            return Err("its colours are HDR".into());
        }
        let (w, h) = (
            16 * (sps.pic_width_in_mbs_minus1 + 1),
            16 * (sps.pic_height_in_map_units_minus1 + 1),
        );
        let (red, blue) = match pick(told.map(|c| c.matrix_coefficients), by.map(|b| b.matrix)) {
            Some(1) => (0.2126, 0.0722),
            Some(4) => (0.30, 0.11),
            Some(5 | 6) => (0.299, 0.114),
            Some(7) => (0.212, 0.087),
            Some(9 | 10) => (0.2627, 0.0593),
            // (HD video is BT.709, smaller video BT.601)
            _ if w.max(h) >= 1280 || w.min(h) >= 720 => (0.2126, 0.0722),
            _ => (0.299, 0.114),
        };
        let full = own.map_or(by.is_some_and(|b| b.full), |v| v.video_full_range_flag);
        Ok(Colours { red, blue, full })
    }

    /// A picture upright, after `turn` quarter turns clockwise.
    fn image(&self, f: &VideoFrame, format: Option<PixelFormat>, turn: u8) -> Result<ColorImage, String> {
        // (how many values across and down share one of chroma)
        let (sx, sy) = match format {
            Some(PixelFormat::Yuv420P | PixelFormat::YuvJ420P) => (2, 2),
            Some(PixelFormat::Yuv422P | PixelFormat::YuvJ422P) => (2, 1),
            Some(PixelFormat::Yuv444P | PixelFormat::YuvJ444P) => (1, 1),
            _ => return Err("its pictures have more than 8 bits, or no colour".into()),
        };
        let [y, u, v] = f.planes.get(..3).ok_or("a picture is not whole")? else {
            unreachable!()
        };
        let (w, h) = (y.stride, y.data.len() / y.stride.max(1));
        let c = u.stride;
        if w == 0 || h == 0 || c < w.div_ceil(sx) || u.data.len() < c * h.div_ceil(sy) || v.data.len() < u.data.len() {
            return Err("a picture is not whole".into());
        }
        // in 65536ths
        let (base, scale, chroma) = match self.full {
            true => (0.0, 1.0, 1.0),
            false => (16.0, 255.0 / 219.0, 255.0 / 224.0),
        };
        let fixed = |v: f32| (v * 65536.0).round() as i32;
        let green = 1.0 - self.red - self.blue;
        let (rv, bu) = (2.0 * (1.0 - self.red) * chroma, 2.0 * (1.0 - self.blue) * chroma);
        let (gu, gv) = (fixed(-bu * self.blue / green), fixed(-rv * self.red / green));
        let (rv, bu, ys, base) = (fixed(rv), fixed(bu), fixed(scale), base as i32);
        let mut rgb = vec![Color32::BLACK; w * h];
        for (row, out) in rgb.chunks_exact_mut(w).enumerate() {
            let y = &y.data[row * w..][..w];
            let (u, v) = (&u.data[row / sy * c..][..c], &v.data[row / sy * c..][..c]);
            for ((out, y), (u, v)) in (out.chunks_mut(sx).zip(y.chunks(sx))).zip(u.iter().zip(v)) {
                let (u, v) = (*u as i32 - 128, *v as i32 - 128);
                let (r, g, b) = (rv * v + 32768, gu * u + gv * v + 32768, bu * u + 32768);
                for (o, y) in out.iter_mut().zip(y) {
                    let y = (*y as i32 - base) * ys;
                    let to = |c: i32| ((y + c) >> 16).clamp(0, 255) as u8;
                    *o = Color32::from_rgb(to(r), to(g), to(b));
                }
            }
        }
        Ok(turned(w, h, rgb, turn))
    }
}

fn turned(w: usize, h: usize, p: Vec<Color32>, turn: u8) -> ColorImage {
    let (tw, th) = if turn % 2 == 1 { (h, w) } else { (w, h) };
    let from = |x: usize, y: usize| match turn {
        1 => (y, h - 1 - x),
        2 => (w - 1 - x, h - 1 - y),
        3 => (w - 1 - y, x),
        _ => (x, y),
    };
    if turn == 0 {
        return ColorImage::new([w, h], p);
    }
    let out = (0..tw * th).map(|i| {
        let (x, y) = from(i % tw, i / tw);
        p[y * w + x]
    });
    ColorImage::new([tw, th], out.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 48 pictures at 24 a second, the `n`th of brightness 20 + 4 n, some shown in another order than they are kept in;
    /// and a tone from half a second on.
    const STEPS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/video/steps.mp4");

    /// Which picture of `STEPS` an image is.
    fn which(i: &ColorImage) -> usize {
        // (limited range: 16 is black, 235 white)
        let y = i.pixels[i.pixels.len() / 2].g() as f32 * 219.0 / 255.0 + 16.0;
        ((y - 20.0) / 4.0).round() as usize
    }

    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let t0 = Instant::now();
        while !done() {
            assert!(t0.elapsed() < Duration::from_secs(10), "{what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// The player with no sound device, stopped at its start.
    fn stopped() -> Player {
        let p = Player::with(Path::new(STEPS), &egui::Context::default(), 1.0, false).unwrap();
        p.play(false);
        p
    }

    #[test]
    fn every_picture_comes_in_its_place() {
        let p = stopped();
        assert_eq!((p.count, p.fps, p.length()), (48, 24.0, 2.0));
        for from in [0, 1, 11, 12, 13, 30, 47] {
            p.seek(from as f64 / p.fps);
            let mut want = from;
            until("all pictures", || {
                let mut s = p.shared.lock();
                while let Some((k, image)) = s.pictures.pop_front() {
                    assert_eq!(image.size, [64, 48]);
                    assert_eq!((k, which(&image)), (want, want), "from {from}");
                    want += 1;
                }
                let over = s.last;
                drop(s);
                p.shared.wake.notify_all();
                over
            });
            assert_eq!(want, 48, "from {from}");
        }
    }

    #[test]
    fn it_plays_in_real_time_and_begins_again() {
        let (ctx, mut p) = (egui::Context::default(), stopped());
        until("opened", || !p.has_sound());
        p.seek(1.5);
        until("the picture there", || p.frame(&ctx).is_ok() && p.picture().is_some());
        assert_eq!(p.frame(&ctx), Ok(1.5), "it stands");
        p.play(true);
        until("playing", || p.frame(&ctx).unwrap() > 1.5);
        let (t0, at) = (Instant::now(), p.now());
        until("a while", || p.frame(&ctx).unwrap() > 1.8);
        let off = t0.elapsed().as_secs_f64() - (p.now() - at);
        assert!(off.abs() < 0.02, "{off}");
        until("the start again", || p.frame(&ctx).unwrap() < 0.5);
        p.toggle();
        assert!(!p.plays());
    }

    /// The device's side of it: samples move the clock, a lack of them holds it, and the end of them does not.
    #[test]
    fn the_sound_is_the_clock() {
        let p = stopped();
        until("opened", || !p.has_sound());
        let (now, ms) = (Instant::now(), Duration::from_millis);
        let mut s = p.shared.lock();
        s.go(24, 1.0);
        (s.sound, s.playing, s.waits, s.volume) = (Sound::On, true, false, 0.5);
        s.samples.extend([[0.5, -0.5]; 150]);
        let mut out = [[9.0; 2]; 100];
        s.take(&mut out, 1000, now, ms(30));
        assert_eq!(out, [[0.25, -0.25]; 100]);
        // (heard 30 ms from now: until then it is the time before)
        assert!((s.clock.now(now) - 0.97).abs() < 1e-9);
        assert!((s.clock.now(now + ms(80)) - 1.05).abs() < 1e-9);
        s.take(&mut out, 1000, now + ms(100), ms(30));
        assert_eq!((out[49], out[50]), ([0.25, -0.25], [0.0; 2]));
        assert!((s.clock.next - 1.15).abs() < 1e-9);
        s.take(&mut out, 1000, now + ms(200), ms(30));
        assert_eq!(
            (s.clock.next, s.clock.heard),
            (s.clock.now(now + ms(900)), None),
            "it waits"
        );
        s.silent = true;
        s.take(&mut out, 1000, now + ms(300), ms(30));
        assert!((s.clock.next - 1.25).abs() < 1e-9, "over before the picture");
        s.playing = false;
        s.take(&mut out, 1000, now + ms(400), ms(30));
        assert!((s.clock.next - 1.25).abs() < 1e-9);
    }

    #[test]
    fn colours_are_the_streams() {
        let bt709 = Colours {
            red: 0.2126,
            blue: 0.0722,
            full: false,
        };
        let plane = |v: u8, n: usize, stride: usize| oxideav_core::VideoPlane {
            stride,
            data: vec![v; n],
        };
        let of = |y, u, v| {
            let f = VideoFrame {
                pts: None,
                planes: vec![plane(y, 15, 5), plane(u, 6, 3), plane(v, 6, 3)],
            };
            let i = bt709.image(&f, Some(PixelFormat::Yuv420P), 1).unwrap();
            assert_eq!(i.size, [3, 5], "an odd size, turned");
            assert!(i.pixels.iter().all(|p| *p == i.pixels[0]));
            i.pixels[0]
        };
        assert_eq!(of(16, 128, 128), Color32::from_rgb(0, 0, 0));
        assert_eq!(of(235, 128, 128), Color32::from_rgb(255, 255, 255));
        // (pure red, green and blue in BT.709, whole numbers: within one)
        for (yuv, rgb) in [
            ((63, 102, 240), [255, 0, 0]),
            ((173, 42, 26), [0, 255, 0]),
            ((32, 240, 118), [0, 0, 255]),
        ] {
            let c = of(yuv.0, yuv.1, yuv.2);
            let off = [c.r(), c.g(), c.b()]
                .iter()
                .zip(rgb)
                .map(|(a, b)| (*a as i32 - b).abs())
                .max();
            assert!(off.unwrap() <= 2, "{c:?} for {rgb:?}");
        }
        let few = VideoFrame {
            pts: None,
            planes: vec![plane(0, 15, 5), plane(0, 2, 3), plane(0, 6, 3)],
        };
        assert!(bt709.image(&few, Some(PixelFormat::Yuv420P), 0).is_err());
        let p = [1, 2, 3, 4, 5, 6].map(Color32::from_gray).to_vec();
        let gray = |i: ColorImage| i.pixels.iter().map(|c| c.r()).collect::<Vec<_>>();
        assert_eq!(gray(turned(3, 2, p.clone(), 1)), [4, 1, 5, 2, 6, 3]);
        assert_eq!(gray(turned(3, 2, p.clone(), 2)), [6, 5, 4, 3, 2, 1]);
        assert_eq!(gray(turned(3, 2, p, 3)), [3, 6, 2, 5, 1, 4]);
    }

    #[test]
    fn what_is_no_video_is_refused() {
        let ctx = egui::Context::default();
        for f in [concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"), "/nowhere.mp4"] {
            assert!(Player::with(Path::new(f), &ctx, 1.0, false).is_err());
        }
    }
}
