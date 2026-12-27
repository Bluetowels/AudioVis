//! The phone remote: a small web server on the local network. A phone (or
//! any browser) opens the page it serves and, over a WebSocket, sees every
//! setting, changes them, and watches a live miniature of the picture.
//!
//! The link is plain JSON one way and a small binary frame of levels the
//! other, so a native phone app could later use the same connection.
//!
//! Phone to app, one JSON object per message:
//!   {"patch": {...}}        part of a saved settings object (see SavedParams),
//!                           e.g. {"patch": {"values": {"range": 50}}} or {"patch": {"mirror": "Off"}}
//!   {"action": "PaletteNext"} or {"action": {"Toggle": "FlipX"}}   as a controller button
//!   {"preset": "name"}      load a preset
//!   {"lyrics": true}, {"cycle": true}, {"panel": false}
//!
//! App to phone: {"type": "hello", ...} once, with every setting described;
//! {"type": "state", ...} whenever something changes; and binary level
//! frames about 30 times a second (laid out in `levels_frame`).

use crate::midi::Action;
use crate::params::{
    Backdrop, BassStyle, BassTrigger, BpmRate, DEFS, LyricsPlace, Material, Mirror, P, PALETTES, SURROUND_COLOURS, Shape, def_of,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket};

pub const DEFAULT_PORT: u16 = 8640;
const PAGE: &str = include_str!("remote.html");
/// Version of the binary level frame, its first byte.
const LEVELS_VERSION: u8 = 1;
const STATE_EVERY: Duration = Duration::from_millis(50);
const LEVELS_EVERY: Duration = Duration::from_millis(33);

/// What a phone asked for.
#[derive(Deserialize, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    Patch(Value),
    Action(Action),
    Preset(String),
    Lyrics(bool),
    Cycle(bool),
    Panel(bool),
}

#[derive(Default)]
struct Feed {
    state: (u64, Option<Arc<str>>),
    levels: (u64, Option<Arc<[u8]>>),
}

struct Shared {
    feed: Mutex<Feed>,
    hello: String,
    clients: AtomicUsize,
    stop: AtomicBool,
}

pub struct Remote {
    shared: Arc<Shared>,
    commands: Receiver<Command>,
    pub port: u16,
    last_state: String,
    state_at: Instant,
    levels_at: Instant,
}

impl Remote {
    /// Listen on every network interface on `port`.
    pub fn start(port: u16) -> Result<Self, String> {
        let listener = TcpListener::bind(("0.0.0.0", port)).map_err(|e| format!("could not listen on port {port}: {e}"))?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let shared = Arc::new(Shared { feed: Mutex::default(), hello: hello().to_string(), clients: AtomicUsize::new(0), stop: AtomicBool::new(false) });
        let (tx, rx) = channel();
        let s = shared.clone();
        std::thread::Builder::new()
            .name("remote-listen".into())
            .spawn(move || listen(listener, s, tx))
            .map_err(|e| e.to_string())?;
        let long_ago = Instant::now() - Duration::from_secs(1);
        Ok(Self { shared, commands: rx, port, last_state: String::new(), state_at: long_ago, levels_at: long_ago })
    }

    /// The address to open on a phone, if this computer has one on a network.
    pub fn url(&self) -> Option<String> {
        local_ip().map(|ip| format!("http://{ip}:{}/", self.port))
    }

    pub fn clients(&self) -> usize {
        self.shared.clients.load(Ordering::Relaxed)
    }

    /// Everything phones have asked for since the last frame.
    pub fn commands(&self) -> Vec<Command> {
        self.commands.try_iter().collect()
    }

    /// Whether it is time to hand over the settings again. Nobody watching, no work.
    pub fn wants_state(&self) -> bool {
        self.clients() > 0 && self.state_at.elapsed() >= STATE_EVERY
    }

    pub fn publish_state(&mut self, state: String) {
        self.state_at = Instant::now();
        if state == self.last_state {
            return;
        }
        let mut feed = self.shared.feed.lock().unwrap();
        feed.state = (feed.state.0 + 1, Some(state.as_str().into()));
        self.last_state = state;
    }

    pub fn wants_levels(&self) -> bool {
        self.clients() > 0 && self.levels_at.elapsed() >= LEVELS_EVERY
    }

    pub fn publish_levels(&mut self, frame: Vec<u8>) {
        self.levels_at = Instant::now();
        let mut feed = self.shared.feed.lock().unwrap();
        feed.levels = (feed.levels.0 + 1, Some(frame.into()));
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

/// The address other devices on the network reach this one by. Connecting a
/// UDP socket sends nothing; it only picks the interface a packet would leave by.
fn local_ip() -> Option<std::net::IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
}

fn listen(listener: TcpListener, shared: Arc<Shared>, tx: Sender<Command>) {
    while !shared.stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                let (s, tx) = (shared.clone(), tx.clone());
                let _ = std::thread::Builder::new().name("remote-client".into()).spawn(move || serve(stream, s, tx));
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

/// Look at the request without taking it off the socket, so a WebSocket
/// handshake can still read it whole.
fn peek_head(stream: &TcpStream) -> Option<String> {
    let mut buf = [0u8; 4096];
    let start = Instant::now();
    loop {
        let n = stream.peek(&mut buf).ok()?;
        if n == 0 {
            return None;
        }
        if buf[..n].windows(4).any(|w| w == b"\r\n\r\n") || n == buf.len() {
            return Some(String::from_utf8_lossy(&buf[..n]).into_owned());
        }
        if start.elapsed() > Duration::from_secs(5) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn serve(mut stream: TcpStream, shared: Arc<Shared>, tx: Sender<Command>) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let Some(head) = peek_head(&stream) else { return };
    let path = head.split_whitespace().nth(1).unwrap_or("/").to_string();
    if path.starts_with("/ws") {
        if let Ok(ws) = tungstenite::accept(stream) {
            talk(ws, &shared, &tx);
        }
        return;
    }
    // A plain page request: take the request off the socket, answer, close.
    let end = head.find("\r\n\r\n").map(|i| i + 4).unwrap_or(head.len());
    let mut skip = vec![0u8; end];
    let _ = stream.read_exact(&mut skip);
    let (status, kind, body) = match path.split('?').next().unwrap_or("/") {
        "/" | "/index.html" => ("200 OK", "text/html; charset=utf-8", PAGE),
        "/favicon.ico" => ("204 No Content", "text/plain", ""),
        _ => ("404 Not Found", "text/plain", "not found"),
    };
    let reply = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(reply.as_bytes());
    let _ = stream.flush();
}

/// One phone, for as long as it stays connected.
fn talk(mut ws: WebSocket<TcpStream>, shared: &Shared, tx: &Sender<Command>) {
    struct Count<'a>(&'a AtomicUsize);
    impl Drop for Count<'_> {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::Relaxed);
        }
    }
    shared.clients.fetch_add(1, Ordering::Relaxed);
    let _count = Count(&shared.clients);
    // Short read timeouts double as the wait between sends.
    let _ = ws.get_ref().set_read_timeout(Some(Duration::from_millis(10)));
    if ws.send(Message::text(shared.hello.clone())).is_err() {
        return;
    }
    let (mut state_seen, mut levels_seen) = (0, 0);
    while !shared.stop.load(Ordering::Relaxed) {
        match ws.read() {
            Ok(Message::Text(text)) => match serde_json::from_str::<Command>(text.as_str()) {
                Ok(command) => {
                    let _ = tx.send(command);
                }
                Err(e) => eprintln!("remote: ignored {:?}: {e}", text.as_str()),
            },
            Ok(Message::Close(_)) => break,
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => break,
        }
        let (state, levels) = {
            let feed = shared.feed.lock().unwrap();
            let state = (feed.state.0 != state_seen).then(|| feed.state.clone());
            let levels = (feed.levels.0 != levels_seen).then(|| feed.levels.clone());
            (state, levels)
        };
        if let Some((seen, Some(text))) = state {
            state_seen = seen;
            if ws.send(Message::text(text.to_string())).is_err() {
                break;
            }
        }
        if let Some((seen, Some(frame))) = levels {
            levels_seen = seen;
            if ws.send(Message::binary(frame.to_vec())).is_err() {
                break;
            }
        }
    }
    let _ = ws.close(None);
    let _ = ws.flush();
}

/// A setting's value as it appears in saved settings.
fn variant<T: serde::Serialize>(v: T) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

fn choice<T: serde::Serialize + Copy>(field: &str, label: &str, all: &[T], name: fn(T) -> &'static str) -> Value {
    let options: Vec<Value> = all.iter().map(|v| json!([variant(*v), name(*v)])).collect();
    json!({"kind": "choice", "field": field, "label": label, "options": options})
}

fn slider(id: P) -> Value {
    json!({"kind": "slider", "key": def_of(id).key})
}

fn sliders(ids: &[P]) -> Vec<Value> {
    ids.iter().map(|id| slider(*id)).collect()
}

fn switch(field: &str, label: &str) -> Value {
    json!({"kind": "switch", "field": field, "label": label})
}

/// A switch kept by the app rather than in the settings presets store.
fn app_switch(field: &str, label: &str) -> Value {
    json!({"kind": "app", "field": field, "label": label})
}

fn colour(field: &str, label: &str) -> Value {
    json!({"kind": "colour", "field": field, "label": label})
}

/// Every setting, how to show it, and the sections of the panel, for the
/// page to build itself from. Laid out like the desktop panel.
fn hello() -> Value {
    let defs: Vec<Value> = DEFS
        .iter()
        .map(|d| json!({"key": d.key, "name": d.name, "unit": d.unit, "min": d.min, "max": d.max, "default": d.default, "log": d.log, "help": d.help}))
        .collect();
    let palettes: Vec<Value> = PALETTES
        .iter()
        .zip(SURROUND_COLOURS)
        .map(|(p, surround)| json!({"name": p.name, "stops": p.stops, "accent": p.accent, "surround": surround}))
        .collect();
    let section = |name: &str, items: Vec<Value>| json!({"name": name, "items": items});
    let cat = |parts: Vec<Vec<Value>>| parts.concat();
    let sections = vec![
        section(
            "Level",
            cat(vec![vec![switch("auto_gain", "Auto-gain")], sliders(&[P::Reference, P::AutoGainSpeed, P::Range, P::Slope, P::Contrast, P::Brightness])]),
        ),
        section(
            "Bass boost",
            cat(vec![
                vec![
                    switch("bass_boost", "On"),
                    choice("bass_trigger", "Follows", &BassTrigger::ALL, BassTrigger::label),
                    choice("bpm_rate", "Beat rate", &BpmRate::ALL, BpmRate::label),
                ],
                sliders(&[P::BassAmount, P::BassCutoff, P::BassRelease, P::BassGlow, P::KickSensitivity, P::KickInterval]),
                vec![
                    choice("bass_style", "Style", &BassStyle::ALL, BassStyle::label),
                    switch("bass_flare", "Bass also flares the whole frame"),
                    colour("bass_colour", "Custom bass colour"),
                ],
            ]),
        ),
        section(
            "Picture",
            cat(vec![
                vec![
                    choice("shape", "Shape", &Shape::ALL, Shape::label),
                    choice("mirror", "Mirror", &Mirror::ALL, Mirror::label),
                    switch("flip_x", "Flip x"),
                    switch("flip_y", "Flip y"),
                ],
                sliders(&[P::Angular, P::Combine, P::Decay, P::Smoothing, P::FreqLow, P::FreqHigh]),
            ]),
        ),
        section("Notes and timing", sliders(&[P::BassSharpen, P::BassWindow, P::Sharpen, P::Detail])),
        section(
            "Stereo",
            vec![switch("stereo", "Stereo"), slider(P::StereoEmphasis), slider(P::SurroundAmount), colour("surround_colour", "Custom surround colour")],
        ),
        section(
            "Colour",
            cat(vec![
                sliders(&[P::Palette]),
                vec![switch("reverse_palette", "Reverse palette"), switch("palette_from_cover", "Colours from the album cover")],
                sliders(&[P::PaletteDrift, P::Banding, P::Bloom]),
                vec![choice("backdrop", "Background", &Backdrop::ALL, Backdrop::label)],
                sliders(&[P::BackdropAmount, P::HdrBase, P::HdrPeak]),
            ]),
        ),
        section(
            "3D (experimental)",
            cat(vec![
                sliders(&[P::Tilt, P::ReliefHeight, P::Orbit, P::Flight, P::FlightDepth, P::LookAhead, P::Storm]),
                vec![choice("material", "Surface", &Material::ALL, Material::label), slider(P::SurfaceAmount)],
            ]),
        ),
        section(
            "Starfield",
            cat(vec![
                vec![switch("stars", "Show stars")],
                sliders(&[P::StarBrightness, P::StarDensity, P::StarVariety, P::StarSpeed, P::StarBass, P::StarTurn, P::StarTurnHold]),
            ]),
        ),
        section(
            "Lyrics",
            cat(vec![
                vec![app_switch("lyrics", "Show lyrics"), choice("lyrics_place", "Where", &LyricsPlace::ALL, LyricsPlace::label)],
                vec![
                    switch("lyrics_justify", "Justify the crawl"),
                    switch("lyrics_upright", "Letters stand up in 3D"),
                    switch("lyrics_preview", "Show the next line"),
                ],
                sliders(&[P::LyricsSize, P::LyricsStrength, P::LyricsActive, P::LyricsFadeOut, P::LyricsFadeIn, P::LyricsOffset]),
            ]),
        ),
    ];
    let actions: Vec<Value> = Action::ALL.iter().map(|a| json!([variant(*a), a.label(), a.help()])).collect();
    json!({
        "type": "hello",
        "app": "AudioVis",
        "version": env!("CARGO_PKG_VERSION"),
        "levels_version": LEVELS_VERSION,
        "defs": defs,
        "palettes": palettes,
        "sections": sections,
        "actions": actions,
    })
}

/// What the picture is showing, small enough to send many times a second.
///
/// Bytes 0..4: version (1), number of palette colours, number of bins (u16).
/// Then little-endian f32s at 4: gain, 8: dark-area glow, 12: bass pulse
/// strength, 16: bass pulse radius, 20: picture width / height, 24: frames per second.
/// 28..52: up to eight palette colours as RGB bytes; 52..55: bass colour;
/// 55..58: surround colour; 58..60 unused. From 60: each bin's level (0..255)
/// for the across axis, then the same for the up axis.
pub struct Levels<'a> {
    pub across: &'a [f32],
    pub up: &'a [f32],
    pub gain: f32,
    pub glow: f32,
    pub pulse: (f32, f32),
    pub aspect: f32,
    pub fps: f32,
    pub stops: &'a [[f32; 3]],
    pub accent: [f32; 3],
    pub surround: [f32; 3],
}

pub fn levels_frame(l: &Levels) -> Vec<u8> {
    let n = l.across.len().min(l.up.len()).min(u16::MAX as usize);
    let stops = l.stops.len().min(8);
    let mut out = Vec::with_capacity(60 + 2 * n);
    out.push(LEVELS_VERSION);
    out.push(stops as u8);
    out.extend_from_slice(&(n as u16).to_le_bytes());
    for v in [l.gain, l.glow, l.pulse.0, l.pulse.1, l.aspect, l.fps] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    for i in 0..8 {
        let c = l.stops.get(i).filter(|_| i < stops).copied().unwrap_or([0.0; 3]);
        out.extend(c.iter().map(|v| byte(*v)));
    }
    out.extend(l.accent.iter().map(|v| byte(*v)));
    out.extend(l.surround.iter().map(|v| byte(*v)));
    out.extend([0, 0]);
    out.extend(l.across[..n].iter().map(|v| byte(*v)));
    out.extend(l.up[..n].iter().map(|v| byte(*v)));
    out
}

/// A QR code of `text`, as rows of dark (true) and light modules.
pub fn qr(text: &str) -> Option<Vec<Vec<bool>>> {
    let code = qrcode::QrCode::new(text.as_bytes()).ok()?;
    let width = code.width();
    let colours = code.to_colors();
    Some(colours.chunks(width).map(|row| row.iter().map(|c| *c == qrcode::Color::Dark).collect()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_parse() {
        let c: Command = serde_json::from_str(r#"{"action": {"Toggle": "FlipX"}}"#).unwrap();
        assert!(matches!(c, Command::Action(Action::Toggle(crate::params::Toggle::FlipX))));
        let c: Command = serde_json::from_str(r#"{"action": "PaletteNext"}"#).unwrap();
        assert!(matches!(c, Command::Action(Action::PaletteNext)));
        let c: Command = serde_json::from_str(r#"{"patch": {"values": {"range": 50}}}"#).unwrap();
        assert!(matches!(c, Command::Patch(_)));
        let c: Command = serde_json::from_str(r#"{"lyrics": true}"#).unwrap();
        assert!(matches!(c, Command::Lyrics(true)));
    }

    #[test]
    fn hello_names_every_slider() {
        let h = hello();
        let text = h["sections"].to_string();
        for d in &DEFS {
            assert!(text.contains(&format!("\"{}\"", d.key)), "{} has no place on the phone", d.key);
        }
    }

    /// A stand-in for the app, for trying the page in a browser without
    /// sound or a GPU: `AUDIOVIS_REMOTE_DEMO=30 cargo test --lib demo -- --ignored --nocapture`
    /// serves on the usual port for that many seconds, with a made-up spectrum.
    #[test]
    #[ignore]
    fn demo() {
        let seconds: f32 = std::env::var("AUDIOVIS_REMOTE_DEMO").ok().and_then(|s| s.parse().ok()).unwrap_or(30.0);
        let mut remote = Remote::start(DEFAULT_PORT).unwrap();
        println!("demo remote at {:?} and http://127.0.0.1:{DEFAULT_PORT}/", remote.url());
        let mut params = crate::params::Params::default();
        let (mut lyrics, mut panel, mut surface, mut fly, mut cycle) = (false, true, false, false, false);
        let start = Instant::now();
        let n = crate::analysis::N_BINS;
        while start.elapsed().as_secs_f32() < seconds {
            for c in remote.commands() {
                println!("command: {c:?}");
                match c {
                    Command::Patch(p) => {
                        params.apply_patch(&p).unwrap();
                    }
                    Command::Action(a) => a.perform(&mut params, &mut panel, &mut surface, &mut lyrics, &mut fly),
                    Command::Lyrics(on) => lyrics = on,
                    Command::Cycle(on) => cycle = on,
                    Command::Panel(on) => panel = on,
                    Command::Preset(_) => {}
                }
            }
            params.glide(0.008);
            let t = start.elapsed().as_secs_f32();
            let spectrum: Vec<f32> = (0..n)
                .map(|b| {
                    let x = b as f32 / n as f32;
                    let peak = |at: f32, w: f32, h: f32| h * (-((x - at) / w).powi(2)).exp();
                    peak(0.12, 0.02, 0.9 * (0.5 + 0.5 * (t * 7.0).sin()).powi(4))
                        + peak(0.35 + 0.05 * (t * 0.7).sin(), 0.01, 0.8)
                        + peak(0.5, 0.004, 0.7)
                        + peak(0.62 + 0.04 * (t * 1.3).cos(), 0.006, 0.6)
                        + 0.15 * (1.0 - x)
                })
                .collect();
            if remote.wants_state() {
                let state = json!({"type": "state", "params": params.to_saved(), "lyrics": lyrics, "cycle": cycle, "panel": panel,
                    "preset": "Night", "presets": ["Calm", "Night", "Party"], "reference_db": -20, "playing": "Test tone - Nobody"});
                remote.publish_state(state.to_string());
            }
            if remote.wants_levels() {
                let palette = &PALETTES[params.palette()];
                let kick = (0.5 + 0.5 * (t * 7.0).sin()).powi(8);
                remote.publish_levels(levels_frame(&Levels {
                    across: &spectrum,
                    up: &spectrum,
                    gain: 1.2,
                    glow: 0.05,
                    pulse: (0.5 * kick, 0.05 + 0.2 * kick),
                    aspect: 16.0 / 9.0,
                    fps: 120.0,
                    stops: palette.stops,
                    accent: palette.accent,
                    surround: [1.0, 0.0, 0.0],
                }));
            }
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    #[test]
    fn page_and_websocket() {
        let port = 18640;
        let remote = Remote::start(port).unwrap();
        // The page.
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        let mut page = String::new();
        s.read_to_string(&mut page).unwrap();
        assert!(page.starts_with("HTTP/1.1 200 OK") && page.contains("<html"));
        // The live link.
        let (mut ws, _) = tungstenite::connect(format!("ws://127.0.0.1:{port}/ws")).unwrap();
        let first = ws.read().unwrap();
        assert!(first.to_text().unwrap().contains("\"hello\""));
        ws.send(Message::text(r#"{"preset": "Night"}"#)).unwrap();
        let start = Instant::now();
        let mut got = Vec::new();
        while got.is_empty() && start.elapsed() < Duration::from_secs(2) {
            got = remote.commands();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(matches!(got.first(), Some(Command::Preset(name)) if name == "Night"));
        assert_eq!(remote.clients(), 1);
    }
}
