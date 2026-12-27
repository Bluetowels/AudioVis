//! Every adjustable setting, in one table that the GUI, the MIDI controller
//! and presets all share.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum P {
    Slope,
    Range,
    Reference,
    AutoGainSpeed,
    Contrast,
    Brightness,
    BassAmount,
    BassCutoff,
    BassRelease,
    BassGlow,
    Decay,
    Combine,
    FreqLow,
    FreqHigh,
    Smoothing,
    Palette,
    Angular,
    Banding,
    BassWindow,
    BassSharpen,
    Sharpen,
    Detail,
    StereoEmphasis,
    SurroundAmount,
    Tilt,
    ReliefHeight,
    Orbit,
    Flight,
    Storm,
    FlightDepth,
    LookAhead,
    HdrBase,
    HdrPeak,
    LyricsSize,
    LyricsOffset,
    LyricsStrength,
    Bloom,
    BackdropAmount,
    PaletteDrift,
    SurfaceAmount,
    StarSpeed,
    StarBass,
    StarBrightness,
    StarDensity,
    StarVariety,
    StarTurn,
    StarTurnHold,
    LyricsActive,
    KickSensitivity,
    KickInterval,
    LyricsFadeOut,
    LyricsFadeIn,
}

pub struct Def {
    pub id: P,
    pub key: &'static str,
    pub name: &'static str,
    pub unit: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    /// Logarithmic travel, for frequencies and times.
    pub log: bool,
    pub help: &'static str,
}

const fn def(
    id: P,
    key: &'static str,
    name: &'static str,
    unit: &'static str,
    min: f32,
    max: f32,
    default: f32,
    log: bool,
    help: &'static str,
) -> Def {
    Def { id, key, name, unit, min, max, default, log, help }
}

pub const N_PARAMS: usize = 52;
pub const N_PALETTES: usize = 28;

pub const DEFS: [Def; N_PARAMS] = [
    def(P::Slope, "slope", "Slope", "dB/oct", -3.0, 3.0, 0.0, false, "Tilts the balance between bass and treble about the middle of the spectrum. 0 suits most music, because the analysis already treats each note equally. Positive brings out treble and negative brings out bass. The range is kept modest: a steeper tilt pushes most of the spectrum out of the brightness range and the picture goes dark."),
    def(P::Range, "range", "Range", "dB", 20.0, 90.0, 40.0, false, "How far below full brightness a sound can be and still show. Smaller gives more contrast and more black; larger shows quiet detail."),
    def(P::Reference, "reference", "Reference level", "dBFS", -60.0, 12.0, -12.0, false, "The level shown at full brightness. Only used when auto-gain is off."),
    def(P::AutoGainSpeed, "auto_gain_speed", "Auto-gain speed", "dB/s", 0.5, 40.0, 4.0, true, "How quickly auto-gain turns the picture back up after the music gets quieter. Slow keeps loud and quiet passages looking different; fast evens everything out."),
    def(P::Contrast, "contrast", "Contrast curve", "", 0.4, 3.0, 1.2, false, "How colour climbs from quiet to loud. Above 1 keeps quiet sound dark so peaks stand out; below 1 lifts quiet sound into the brighter colours."),
    def(P::Brightness, "brightness", "Master brightness", "x", 0.0, 2.0, 1.0, false, "Overall brightness of the picture, applied after everything else."),
    def(P::BassAmount, "bass_amount", "Bass boost amount", "", 0.0, 2.0, 0.5, false, "Strength of the bass effect. Above 1 is extreme: big hits flood the whole frame with the bass colour."),
    def(P::BassCutoff, "bass_cutoff", "Bass cutoff", "Hz", 40.0, 400.0, 150.0, true, "Sound below this frequency drives the bass effect. Lower it to respond to the kick drum only; raise it to include bass notes."),
    def(P::BassRelease, "bass_release", "Bass release", "ms", 10.0, 500.0, 60.0, true, "How long the bass effect takes to die away after a hit. Short is punchy; long gives a slow throb."),
    def(P::BassGlow, "bass_glow", "Bass glow", "", 0.0, 1.0, 0.3, false, "Pulse: how far it spreads from the middle. Fill dark areas: how dim a part of the picture can be and still be filled. In the cross view, with the whole-picture flare on, it also sets how much dark areas glow on a hit."),
    def(P::Decay, "decay", "Decay / persistence", "ms", 0.0, 600.0, 0.0, false, "How long a sound lingers on screen after it stops. 0 snaps off at once, like a fast analyser; higher leaves trails."),
    def(P::Combine, "combine", "Combine blend", "", 0.0, 1.0, 0.0, false, "At 0 a pixel lights only when both of its frequencies are sounding, which gives a compact, detailed picture. Towards 1, one loud frequency lights its whole row and column, which fills the screen. In the circle view it makes rings brighter and softer."),
    def(P::FreqLow, "freq_low", "Lowest frequency", "oct", 0.0, 8.0, 0.0, false, "The lowest frequency shown. Raise it to zoom in and leave out empty sub-bass."),
    def(P::FreqHigh, "freq_high", "Highest frequency", "oct", 1.0, 9.0, 9.0, false, "The highest frequency shown. Lower it to zoom in on the range where the music is."),
    def(P::Smoothing, "smoothing", "Smoothing between bins", "bins", 0.0, 6.0, 1.5, false, "Blurs neighbouring frequencies together. 0 keeps every stripe or ring sharp; higher gives broad, soft shapes."),
    def(P::Palette, "palette", "Palette", "", 0.0, (N_PALETTES - 1) as f32, 0.0, false, "The colours used from quiet to loud. Most are smooth; Rainbow, Zigzag, Candy, Contour and the six at the end change colour abruptly. Also on the right-click menu of the picture."),
    def(P::Angular, "angular", "Circle: angular pattern", "", 0.0, 1.0, 0.5, false, "Circle view only. 0 is plain rings; higher runs a second frequency round the ring, like the cross view bent into a circle."),
    def(P::Banding, "banding", "Colour banding", "", 0.0, 1.0, 0.0, false, "0 blends smoothly between palette colours; 1 gives hard-edged bands."),
    def(P::BassWindow, "bass_window", "Bass window", "ms", 100.0, 1000.0, 200.0, true, "How much audio the lowest notes are measured over. Longer separates neighbouring bass notes better but they arrive later and linger; shorter is quicker and blurrier. 200 is the usual balance. Changes apply a moment after you stop moving it."),
    def(P::BassSharpen, "bass_sharpen", "Bass note sharpening", "", 0.0, 1.0, 0.3, false, "Low notes are smeared across several bins. This redraws each smear as a thin line at its centre, so a bass line is easy to follow. 0 leaves the smear; 1 is fully sharpened. Works best with one bass note at a time; two notes closer than about three semitones can merge into one."),
    def(P::Sharpen, "sharpen", "Note sharpening (whole spectrum)", "", 0.0, 1.0, 0.2, false, "Thins every note to a single fine line, at all frequencies. Good on clean, pitched music such as piano, voice and synths; on cymbals, snares and distortion it turns the texture into flickering thin lines. 0 is off."),
    def(P::Detail, "detail", "Speed vs pitch detail", "", 0.25, 1.0, 0.25, true, "1 measures each note over as long as its pitch needs: finest detail, slowest in the low mids. Lower values shorten every measurement, so the picture reacts faster but notes spread across more bins; add note sharpening to tidy that up. Changes apply a moment after you stop moving it."),
    def(P::StereoEmphasis, "stereo_emphasis", "Stereo emphasis", "", 0.0, 1.0, 1.0, false, "With Stereo on, how strongly each sound is pushed to the side of the screen it is panned to. 0 ignores panning; 1 leaves a hard-panned sound on its own side only. Centred and nearly centred sounds are always shown evenly."),
    def(P::SurroundAmount, "surround_amount", "Surround colour amount", "", 0.0, 1.0, 1.0, false, "With Stereo on, sound where left and right move against each other (wide, ambient sound, what a surround upmix sends to the rear speakers) is drawn in the surround colour. 0 turns that off."),
    def(P::Tilt, "tilt", "3D tilt", "deg", 0.0, 70.0, 0.0, false, "Experimental. 0 is the flat picture. Raising it tips the camera back so the picture is seen at an angle, with brightness standing up as height: ridges in the cross view, ripples and walls in the circle view."),
    def(P::ReliefHeight, "relief_height", "3D height", "", 0.0, 1.0, 0.6, false, "Experimental. How tall the brightest parts stand when 3D tilt is above 0. 0 keeps the tilted picture flat."),
    def(P::Orbit, "orbit", "3D orbit speed", "deg/s", -30.0, 30.0, 0.0, false, "With 3D tilt above 0, the camera circles the centre at this speed. 0 holds the front view; negative turns the other way."),
    def(P::Flight, "flight", "3D flight speed", "", 0.0, 2.0, 0.0, false, "Above 0, the camera leaves its fixed position and flies a smooth, wandering path around and over the picture, taking over from tilt and orbit. The value is how fast it flies. 0 is off."),
    def(P::Storm, "storm", "3D storm", "", 0.0, 1.0, 0.0, false, "Experimental. Raindrops fall on the 3D view, splash where they land and evaporate; the surface shows water running down slopes and pooling in the lowest areas. Higher values bring more rain. 0 is off."),
    def(P::FlightDepth, "flight_depth", "3D flight depth", "", 0.0, 1.0, 0.0, false, "How far the flight goes into the picture. 0 circles above and around it. Towards 1 the camera drops down among the walls and peaks and passes low across the middle, riding just above the surface as it moves with the music."),
    def(P::LookAhead, "look_ahead", "3D flight look ahead", "", 0.0, 1.0, 0.0, false, "Where the camera points in flight. 0 always looks towards the centre; 1 looks the way it is flying, like travelling through a landscape."),
    def(P::HdrBase, "hdr_base", "HDR base brightness", "nits", 80.0, 500.0, 200.0, true, "HDR output only. How bright ordinary parts of the picture are. 200 is close to a typical desktop; lower suits a dark room."),
    def(P::HdrPeak, "hdr_peak", "HDR peak brightness", "nits", 200.0, 2000.0, 1000.0, true, "HDR output only. How bright the very loudest parts of the picture go. Set it at or below what the display can reach; higher values are simply clipped by the display."),
    def(P::LyricsSize, "lyrics_size", "Lyrics size", "% of height", 2.0, 12.0, 5.0, false, "How tall the line being sung is, as a share of the picture's height. The line before and the line to come are drawn smaller."),
    def(P::LyricsOffset, "lyrics_offset", "Lyrics sync offset", "ms", -1000.0, 1000.0, 0.0, false, "Moves the lyrics earlier (negative) or later (positive) against the music, in steps of 10 ms, for when they run ahead of or behind what you hear. Remembered separately for each music app, and not stored in presets."),
    def(P::LyricsStrength, "lyrics_strength", "Lyrics strength", "", 0.0, 1.0, 0.4, false, "How much the lyrics stand out from the picture. 0 hides them altogether. Low leaves the line faint; high makes every word solid, with a dark edge. Where the lyrics time every word, the word being sung comes forward clearly at any setting above 0.1."),
    def(P::Bloom, "bloom", "Bloom", "", 0.0, 1.0, 0.3, false, "A soft glow that spreads from the bright parts of the picture, as if seen through a slightly misted lens. 0 is off and leaves every edge crisp."),
    def(P::BackdropAmount, "backdrop_amount", "Background brightness", "", 0.0, 1.0, 0.4, false, "How bright the album cover behind the picture is. It only shows where the picture is dark, and is kept well below the picture so the music still stands out."),
    def(P::PaletteDrift, "palette_drift", "Palette drift", "s", 0.0, 120.0, 0.0, false, "Above 0, the colours do not stay still: they blend slowly from the chosen palette to the next of its kind and on through the rest, spending this many seconds on each. Smooth palettes drift through the smooth ones, and the abrupt ones (Rainbow, Zigzag, Candy and the like) through each other. 0 keeps the chosen palette. Colours from the album cover take over while a cover is showing."),
    def(P::SurfaceAmount, "surface_amount", "Surface strength", "", 0.0, 1.0, 1.0, false, "How strongly the 3D surface takes on the chosen look. 0 is plain matte; 1 is fully gloss, metal or glass."),
    def(P::StarSpeed, "star_speed", "Star flight speed", "", 0.0, 6.0, 0.0, false, "Above 0, the view flies forward through the stars, which come up out of the distance and rush past the edges of the picture without end. The value is how fast: gentle up to about 1, and by 6 the stars are streaks. 0 leaves the stars where they are."),
    def(P::StarBass, "star_bass", "Star flight bass", "", -1.0, 1.0, 0.0, false, "Ties the flight through the stars to the bass. Above 0, each bass hit is a surge forward, up to five times the speed at 1. Below 0, each hit holds the flight back, to a standstill at -1. 0 flies at a steady speed. It follows the same bass as the bass pulse, so Bass cutoff and Bass release shape it too."),
    def(P::StarBrightness, "star_brightness", "Star brightness", "", 0.0, 1.0, 0.4, false, "How bright the stars are. They only show where the picture is dark, and are kept below it so the music still stands out."),
    def(P::StarDensity, "star_density", "Star density", "", 0.0, 1.0, 0.5, false, "How many stars there are, from a sparse scatter to a crowded sky."),
    def(P::StarVariety, "star_variety", "Star size variety", "", 0.0, 1.0, 0.5, false, "How much the stars differ in size and brightness. 0 makes them all alike; a half spreads them evenly from small to large; at 1 most are small and a few are much larger and brighter."),
    def(P::StarTurn, "star_turn", "Star flight turn", "", 0.0, 1.0, 0.0, false, "Above 0, each bass hit throws the flight through the stars into a turn: the point the stars stream from swings away from the middle, a different way each hit, and the stars slide across before it straightens up again. Higher values turn harder. It follows the same bass as the bass pulse."),
    def(P::StarTurnHold, "star_turn_hold", "Star flight turn hold", "s", 0.0, 4.0, 0.0, false, "How long a turn is held at its fullest before it straightens up. 0 straightens as soon as the bass hit dies away; longer keeps the flight banked over, so with hits coming steadily it swings from one heading to the next without levelling out between."),
    def(P::LyricsActive, "lyrics_active", "Active line strength", "", 0.0, 1.0, 0.5, false, "How much the line being sung stands out from the other lyrics. 0 draws it like the rest. Higher makes it paler, more solid and gives it a glow that follows the bass, and in the crawl dims the lines around it. Where the lyrics time every word, it is the word being sung that stands out. Balance it against Lyrics strength, which sets how much the lyrics show at all."),
    def(P::KickSensitivity, "kick_sensitivity", "Kick sensitivity", "", 0.0, 1.0, 0.5, false, "With the bass effect following the kick drum: how readily a sound counts as a kick. Lower leaves only the hardest kicks; higher also takes soft kicks, and with them toms, snares with a heavy body and the hardest plucked bass notes. It adjusts itself to how loud the music is, so it should seldom need moving."),
    def(P::KickInterval, "kick_interval", "Kick min interval", "ms", 30.0, 500.0, 100.0, true, "With the bass effect following the kick drum: the shortest time between one hit and the next. Raise it if a single kick fires twice or fast rolls are too busy; lower it to follow double kicks."),
    def(P::LyricsFadeOut, "lyrics_fade_out", "Lyrics fade out", "s", 0.2, 10.0, 2.0, true, "How slowly a line fades away once it has been sung, so the words are not left on screen through a stretch of music with no singing. A line is over when the next one starts, or where the lyrics mark a break; with a long wait after it, it is taken to last about as long as its words take to sing. Lines that follow straight on from one another are not affected."),
    def(P::LyricsFadeIn, "lyrics_fade_in", "Lyrics fade in", "ms", 20.0, 1000.0, 150.0, true, "How quickly a line comes in. It starts this long before the line is sung and is fully shown as the singing starts, so after a break the words are back just in time."),
];

pub fn def_of(id: P) -> &'static Def {
    &DEFS[id as usize]
}

impl Def {
    pub fn to_norm(&self, value: f32) -> f32 {
        let v = value.clamp(self.min, self.max);
        if self.log { (v / self.min).ln() / (self.max / self.min).ln() } else { (v - self.min) / (self.max - self.min) }
    }

    pub fn from_norm(&self, norm: f32) -> f32 {
        let n = norm.clamp(0.0, 1.0);
        let v = if self.log { self.min * (self.max / self.min).powf(n) } else { self.min + n * (self.max - self.min) };
        match self.id {
            P::Palette => v.round(),
            // Whole steps of 10 ms.
            P::LyricsOffset => (v / 10.0).round() * 10.0,
            _ => v,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Mirror {
    Off,
    Quadrants,
    LeftRight,
    TopBottom,
}

impl Mirror {
    pub const ALL: [Mirror; 4] = [Mirror::Off, Mirror::Quadrants, Mirror::LeftRight, Mirror::TopBottom];

    pub fn label(self) -> &'static str {
        match self {
            Mirror::Off => "Off",
            Mirror::Quadrants => "Four quadrants",
            Mirror::LeftRight => "Left / right",
            Mirror::TopBottom => "Top / bottom",
        }
    }

    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }
}

/// Where the lyrics are drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum LyricsPlace {
    Top,
    Centre,
    #[default]
    Bottom,
    /// Round a circle about the middle of the picture, scrolling.
    Circle,
    /// Laid back on a plane and rolling away into the distance, like the
    /// opening titles of a space film.
    Crawl,
}

impl LyricsPlace {
    pub const ALL: [LyricsPlace; 5] = [LyricsPlace::Top, LyricsPlace::Centre, LyricsPlace::Bottom, LyricsPlace::Circle, LyricsPlace::Crawl];

    pub fn label(self) -> &'static str {
        match self {
            LyricsPlace::Top => "Top",
            LyricsPlace::Centre => "Middle",
            LyricsPlace::Bottom => "Bottom",
            LyricsPlace::Circle => "Circle",
            LyricsPlace::Crawl => "Crawl",
        }
    }
}

/// What is shown behind the picture, where it is dark.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Backdrop {
    /// Nothing: silence is black.
    #[default]
    Off,
    /// Only in settings saved before the stars had a switch of their own.
    Stars,
    /// The cover of the track that is playing, blurred and dim.
    Cover,
}

impl Backdrop {
    pub const ALL: [Backdrop; 2] = [Backdrop::Off, Backdrop::Cover];

    pub fn label(self) -> &'static str {
        match self {
            Backdrop::Off => "Black",
            Backdrop::Stars => "Stars",
            Backdrop::Cover => "Album cover",
        }
    }
}

/// What the 3D surface looks as if it is made of.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Material {
    /// Plain light and shade.
    #[default]
    Matte,
    /// Shiny plastic: white highlights on the ridges.
    Gloss,
    /// Polished metal: highlights and reflections in the surface's own colour.
    Metal,
    /// Glass: bright rims and sharp glints.
    Glass,
}

impl Material {
    pub const ALL: [Material; 4] = [Material::Matte, Material::Gloss, Material::Metal, Material::Glass];

    pub fn label(self) -> &'static str {
        match self {
            Material::Matte => "Matte",
            Material::Gloss => "Gloss",
            Material::Metal => "Metal",
            Material::Glass => "Glass",
        }
    }
}

/// How a bass hit is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum BassStyle {
    /// A glowing disc that grows from the middle, over the picture.
    #[default]
    Pulse,
    /// Colour that fills only the black and nearly black parts, underneath the picture.
    Underlay,
}

impl BassStyle {
    pub const ALL: [BassStyle; 2] = [BassStyle::Pulse, BassStyle::Underlay];

    pub fn label(self) -> &'static str {
        match self {
            BassStyle::Pulse => "Pulse from the middle",
            BassStyle::Underlay => "Fill dark areas",
        }
    }
}

/// What sets the bass effect off.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum BassTrigger {
    /// How loud everything below the bass cutoff is: kick drums, bass notes and all.
    #[default]
    Bass,
    /// Kick drums only, picked out from the rest of the bass.
    Kick,
    /// The beat: locks onto the song's tempo and fires on the beat, as often
    /// as `BpmRate` says.
    Bpm,
}

impl BassTrigger {
    pub const ALL: [BassTrigger; 3] = [BassTrigger::Bass, BassTrigger::Kick, BassTrigger::Bpm];

    pub fn label(self) -> &'static str {
        match self {
            BassTrigger::Bass => "Bass",
            BassTrigger::Kick => "Kick",
            BassTrigger::Bpm => "BPM",
        }
    }

    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }
}

/// With the bass effect following the beat: how often it fires.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum BpmRate {
    /// Every other beat.
    Half,
    #[default]
    Normal,
    /// Twice a beat.
    Double,
}

impl BpmRate {
    pub const ALL: [BpmRate; 3] = [BpmRate::Half, BpmRate::Normal, BpmRate::Double];

    pub fn label(self) -> &'static str {
        match self {
            BpmRate::Half => "Half time",
            BpmRate::Normal => "Every beat",
            BpmRate::Double => "Double time",
        }
    }

    pub fn multiplier(self) -> f32 {
        match self {
            BpmRate::Half => 0.5,
            BpmRate::Normal => 1.0,
            BpmRate::Double => 2.0,
        }
    }
}

/// How frequency is laid out on screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Shape {
    /// x and y are both frequency; a pixel shows the pair.
    #[default]
    Cross,
    /// Distance from the centre is frequency: a falling sweep is a shrinking circle.
    Circle,
}

impl Shape {
    pub const ALL: [Shape; 2] = [Shape::Cross, Shape::Circle];

    pub fn label(self) -> &'static str {
        match self {
            Shape::Cross => "Cross",
            Shape::Circle => "Circle",
        }
    }

    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Toggle {
    FlipX,
    FlipY,
    Stereo,
    AutoGain,
    BassBoost,
    ReversePalette,
}

#[derive(Clone)]
pub struct Params {
    /// Where each setting is heading.
    target: [f32; N_PARAMS],
    /// What is in use this frame; glides toward `target` after controller moves.
    current: [f32; N_PARAMS],
    pub shape: Shape,
    pub mirror: Mirror,
    pub flip_x: bool,
    pub flip_y: bool,
    pub stereo: bool,
    pub auto_gain: bool,
    pub bass_boost: bool,
    pub reverse_palette: bool,
    /// Bass hits brighten the whole picture, as well as driving the pulse from the middle.
    pub bass_flare: bool,
    pub bass_style: BassStyle,
    pub bass_trigger: BassTrigger,
    pub bpm_rate: BpmRate,
    /// Colour of the circle view's bass pulse; `None` uses the palette's own contrast colour.
    pub bass_colour: Option<[f32; 3]>,
    /// Colour for out-of-step (surround) sound in stereo; `None` uses the palette's own.
    pub surround_colour: Option<[f32; 3]>,
    /// Lyrics: show the line to come, small, under the one being sung.
    pub lyrics_preview: bool,
    pub lyrics_place: LyricsPlace,
    /// Crawl: make every row the full width of the block.
    pub lyrics_justify: bool,
    /// Circle in 3D: letters stand up facing the camera instead of lying flat on the ground.
    pub lyrics_upright: bool,
    /// Take the colours from the cover of the track that is playing.
    pub palette_from_cover: bool,
    pub backdrop: Backdrop,
    /// A field of stars behind the picture.
    pub stars: bool,
    pub material: Material,
}

impl Default for Params {
    fn default() -> Self {
        let values = std::array::from_fn(|i| DEFS[i].default);
        Self {
            target: values,
            current: values,
            shape: Shape::Cross,
            mirror: Mirror::Quadrants,
            flip_x: false,
            flip_y: false,
            stereo: true,
            auto_gain: true,
            bass_boost: true,
            reverse_palette: false,
            bass_flare: false,
            bass_style: BassStyle::Pulse,
            bass_trigger: BassTrigger::Bass,
            bpm_rate: BpmRate::Normal,
            bass_colour: None,
            surround_colour: Some([1.0, 0.0, 0.0]),
            lyrics_preview: true,
            lyrics_place: LyricsPlace::Bottom,
            lyrics_justify: false,
            lyrics_upright: true,
            palette_from_cover: false,
            backdrop: Backdrop::Off,
            stars: false,
            material: Material::Matte,
        }
    }
}

impl Params {
    pub fn get(&self, id: P) -> f32 {
        self.current[id as usize]
    }

    pub fn target(&self, id: P) -> f32 {
        self.target[id as usize]
    }

    /// Set immediately (GUI, presets).
    pub fn set(&mut self, id: P, value: f32) {
        let d = def_of(id);
        let v = d.from_norm(d.to_norm(value));
        self.target[id as usize] = v;
        self.current[id as usize] = v;
    }

    /// Set from a controller: the value in use glides there over a few frames.
    pub fn set_target_norm(&mut self, id: P, norm: f32) {
        self.target[id as usize] = def_of(id).from_norm(norm);
    }

    pub fn glide(&mut self, dt: f32) {
        let k = 1.0 - (-dt / 0.03).exp();
        for (i, d) in DEFS.iter().enumerate() {
            if d.id == P::Palette {
                self.current[i] = self.target[i];
            } else {
                self.current[i] += (self.target[i] - self.current[i]) * k;
            }
        }
    }

    pub fn toggle(&mut self, t: Toggle) {
        let flag = match t {
            Toggle::FlipX => &mut self.flip_x,
            Toggle::FlipY => &mut self.flip_y,
            Toggle::Stereo => &mut self.stereo,
            Toggle::AutoGain => &mut self.auto_gain,
            Toggle::BassBoost => &mut self.bass_boost,
            Toggle::ReversePalette => &mut self.reverse_palette,
        };
        *flag = !*flag;
    }

    pub fn palette(&self) -> usize {
        (self.get(P::Palette).round() as usize).min(N_PALETTES - 1)
    }

    pub fn step_palette(&mut self, by: i32) {
        let n = N_PALETTES as i32;
        self.set(P::Palette, ((self.palette() as i32 + by).rem_euclid(n)) as f32);
    }

    /// Settings part of the way (`t`, 0..1) from `a` to `b`, for morphing
    /// from one preset to the next. Sliders travel evenly along their own
    /// scale. Switches and choices change half way, except that a feature
    /// with a strength of its own (stars, bass boost, the cover background)
    /// stays on for the whole morph and fades in or out instead. A change of
    /// layout cannot be blended, so the picture dims briefly as it switches.
    /// The palette itself is blended in the colours drawn, not here.
    pub fn blend(a: &Params, b: &Params, t: f32) -> Params {
        if t <= 0.0 {
            return a.clone();
        }
        if t >= 1.0 {
            return b.clone();
        }
        let late = t >= 0.5;
        let mut p = if late { b.clone() } else { a.clone() };
        let fades = [
            (P::StarBrightness, a.stars, b.stars),
            (P::BassAmount, a.bass_boost, b.bass_boost),
            (P::BackdropAmount, a.backdrop == Backdrop::Cover, b.backdrop == Backdrop::Cover),
        ];
        for (i, d) in DEFS.iter().enumerate() {
            let (mut from, mut to) = (a.target[i], b.target[i]);
            if let Some((_, on_a, on_b)) = fades.iter().find(|f| f.0 == d.id) {
                (from, to) = (if *on_a { from } else { d.min }, if *on_b { to } else { d.min });
            }
            let v = match d.id {
                P::Palette if late => to,
                P::Palette => from,
                _ => d.from_norm(d.to_norm(from) + (d.to_norm(to) - d.to_norm(from)) * t),
            };
            (p.target[i], p.current[i]) = (v, v);
        }
        p.stars = a.stars || b.stars;
        p.bass_boost = a.bass_boost || b.bass_boost;
        if a.backdrop == Backdrop::Cover || b.backdrop == Backdrop::Cover {
            p.backdrop = Backdrop::Cover;
        }

        // A colour left to the palette blends with one picked by hand.
        let mix = |x: [f32; 3], y: [f32; 3]| std::array::from_fn(|c| x[c] + (y[c] - x[c]) * t);
        let colour = |x: Option<[f32; 3]>, y: Option<[f32; 3]>, own: &dyn Fn(&Params) -> [f32; 3]| match (x, y) {
            (None, None) => None,
            _ => Some(mix(x.unwrap_or_else(|| own(a)), y.unwrap_or_else(|| own(b)))),
        };
        p.bass_colour = colour(a.bass_colour, b.bass_colour, &|q| PALETTES[q.palette()].accent);
        p.surround_colour = colour(a.surround_colour, b.surround_colour, &|q| SURROUND_COLOURS[q.palette()]);

        let relaid = a.shape != b.shape
            || a.mirror != b.mirror
            || a.flip_x != b.flip_x
            || a.flip_y != b.flip_y
            || a.stereo != b.stereo
            || a.material != b.material
            || a.bass_style != b.bass_style;
        if relaid {
            let dip = (1.0 - (t - 0.5).abs() / 0.2).clamp(0.0, 1.0);
            let k = P::Brightness as usize;
            p.target[k] *= 1.0 - 0.9 * dip * dip * (3.0 - 2.0 * dip);
            p.current[k] = p.target[k];
        }
        p
    }

    /// Change some settings from part of a saved settings object, as the
    /// phone remote sends: any switch or choice, and under "values" any
    /// slider by its key. Sliders glide to their new value, as from a
    /// controller. Returns the sliders that moved.
    pub fn apply_patch(&mut self, patch: &serde_json::Value) -> Result<Vec<P>, String> {
        fn merge(into: &mut serde_json::Value, from: &serde_json::Value) {
            match (into, from) {
                (serde_json::Value::Object(a), serde_json::Value::Object(b)) => {
                    for (k, v) in b {
                        merge(a.entry(k.clone()).or_insert(serde_json::Value::Null), v);
                    }
                }
                (a, b) => *a = b.clone(),
            }
        }
        let mut whole = serde_json::to_value(self.to_saved()).map_err(|e| e.to_string())?;
        merge(&mut whole, patch);
        let saved: SavedParams = serde_json::from_value(whole).map_err(|e| e.to_string())?;
        let mut next = Params::from_saved(&saved);
        // Only the sliders named move, and they glide there.
        (next.target, next.current) = (self.target, self.current);
        let mut moved = Vec::new();
        if let Some(values) = patch.get("values").and_then(|v| v.as_object()) {
            for (key, value) in values {
                if let (Some(d), Some(v)) = (DEFS.iter().find(|d| d.key == key), value.as_f64()) {
                    next.set_target_norm(d.id, d.to_norm(v as f32));
                    moved.push(d.id);
                }
            }
        }
        *self = next;
        Ok(moved)
    }

    pub fn to_saved(&self) -> SavedParams {
        SavedParams {
            values: DEFS.iter().map(|d| (d.key.to_string(), self.target(d.id))).collect(),
            shape: self.shape,
            mirror: self.mirror,
            flip_x: self.flip_x,
            flip_y: self.flip_y,
            stereo: self.stereo,
            auto_gain: self.auto_gain,
            bass_boost: self.bass_boost,
            reverse_palette: self.reverse_palette,
            bass_flare: self.bass_flare,
            bass_style: self.bass_style,
            bass_trigger: self.bass_trigger,
            bpm_rate: self.bpm_rate,
            bass_colour: self.bass_colour,
            surround_colour: self.surround_colour,
            lyrics_preview: self.lyrics_preview,
            lyrics_place: self.lyrics_place,
            lyrics_justify: self.lyrics_justify,
            lyrics_upright: self.lyrics_upright,
            palette_from_cover: self.palette_from_cover,
            backdrop: self.backdrop,
            stars: self.stars,
            material: self.material,
        }
    }

    pub fn from_saved(saved: &SavedParams) -> Self {
        let mut p = Self {
            shape: saved.shape,
            mirror: saved.mirror,
            flip_x: saved.flip_x,
            flip_y: saved.flip_y,
            stereo: saved.stereo,
            auto_gain: saved.auto_gain,
            bass_boost: saved.bass_boost,
            reverse_palette: saved.reverse_palette,
            bass_flare: saved.bass_flare,
            bass_style: saved.bass_style,
            bass_trigger: saved.bass_trigger,
            bpm_rate: saved.bpm_rate,
            bass_colour: saved.bass_colour,
            surround_colour: saved.surround_colour,
            lyrics_preview: saved.lyrics_preview,
            lyrics_place: saved.lyrics_place,
            lyrics_justify: saved.lyrics_justify,
            lyrics_upright: saved.lyrics_upright,
            palette_from_cover: saved.palette_from_cover,
            backdrop: saved.backdrop,
            stars: saved.stars,
            material: saved.material,
            ..Self::default()
        };
        for d in &DEFS {
            if let Some(v) = saved.values.get(d.key) {
                p.set(d.id, *v);
            }
        }
        // Stars used to be one of the backgrounds, sharing its brightness.
        if p.backdrop == Backdrop::Stars {
            (p.backdrop, p.stars) = (Backdrop::Off, true);
            if !saved.values.contains_key(def_of(P::StarBrightness).key) {
                p.set(P::StarBrightness, p.target(P::BackdropAmount));
            }
        }
        p
    }
}

pub fn yes() -> bool {
    true
}

/// A choice this build does not know, such as one from a preset saved by a
/// newer version, falls back to the default instead of failing the preset.
fn or_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// On-disk form. Values are keyed by name so presets survive new settings.
#[derive(Clone, Serialize, Deserialize)]
pub struct SavedParams {
    pub values: BTreeMap<String, f32>,
    #[serde(default, deserialize_with = "or_default")]
    pub shape: Shape,
    pub mirror: Mirror,
    pub flip_x: bool,
    pub flip_y: bool,
    pub stereo: bool,
    pub auto_gain: bool,
    pub bass_boost: bool,
    pub reverse_palette: bool,
    #[serde(default, alias = "circle_flare")]
    pub bass_flare: bool,
    #[serde(default, deserialize_with = "or_default")]
    pub bass_style: BassStyle,
    #[serde(default, deserialize_with = "or_default")]
    pub bass_trigger: BassTrigger,
    #[serde(default, deserialize_with = "or_default")]
    pub bpm_rate: BpmRate,
    #[serde(default)]
    pub bass_colour: Option<[f32; 3]>,
    #[serde(default)]
    pub surround_colour: Option<[f32; 3]>,
    #[serde(default = "yes")]
    pub lyrics_preview: bool,
    #[serde(default, deserialize_with = "or_default")]
    pub lyrics_place: LyricsPlace,
    #[serde(default)]
    pub lyrics_justify: bool,
    #[serde(default = "yes")]
    pub lyrics_upright: bool,
    #[serde(default)]
    pub palette_from_cover: bool,
    #[serde(default, deserialize_with = "or_default")]
    pub backdrop: Backdrop,
    #[serde(default)]
    pub stars: bool,
    #[serde(default, deserialize_with = "or_default")]
    pub material: Material,
}

pub struct Palette {
    pub name: &'static str,
    /// Up to eight colours from quiet to loud; black is always below the first.
    pub stops: &'static [[f32; 3]],
    /// A contrasting colour for the bass pulse in the circle view.
    pub accent: [f32; 3],
}

pub const MAX_STOPS: usize = 8;

/// Per palette, the colour for out-of-step (surround) sound in stereo. Chosen
/// to stand apart from both the palette and its bass colour.
pub const SURROUND_COLOURS: [[f32; 3]; N_PALETTES] = [
    [0.25, 1.00, 0.35], // Ember
    [1.00, 0.25, 0.60], // Ice
    [0.55, 0.35, 1.00], // Aurora
    [1.00, 0.55, 0.10], // Neon
    [0.45, 0.60, 1.00], // Sunset
    [0.15, 0.75, 1.00], // Mono
    [1.00, 0.35, 0.85], // Rainbow
    [1.00, 1.00, 1.00], // Zigzag
    [0.60, 0.60, 0.60], // Candy
    [0.20, 0.85, 0.75], // Contour
    [1.00, 0.45, 0.30], // Ocean
    [0.85, 0.35, 1.00], // Forest
    [0.20, 0.70, 1.00], // Lava
    [1.00, 0.90, 0.30], // Vapour
    [0.30, 0.55, 1.00], // Gold
    [0.30, 0.90, 0.70], // Rose
    [1.00, 0.30, 0.45], // Arctic
    [1.00, 0.25, 0.80], // Acid
    [0.35, 1.00, 0.55], // Twilight
    [0.20, 0.80, 1.00], // Copper
    [1.00, 0.65, 0.15], // Deep sea
    [0.55, 0.45, 1.00], // Peach
    [1.00, 1.00, 1.00], // Harlequin
    [1.00, 0.30, 0.70], // Circuit
    [0.60, 0.40, 1.00], // Tropic
    [1.00, 0.85, 0.20], // Glitch
    [1.00, 1.00, 1.00], // Stained glass
    [0.30, 0.90, 1.00], // Wasp
];

pub const PALETTES: [Palette; N_PALETTES] = [
    Palette { name: "Ember", stops: &[[0.16, 0.03, 0.42], [0.80, 0.10, 0.30], [1.00, 0.55, 0.05], [1.00, 0.98, 0.80]], accent: [0.10, 0.80, 1.00] },
    Palette { name: "Ice", stops: &[[0.02, 0.08, 0.35], [0.05, 0.40, 0.80], [0.30, 0.85, 0.95], [0.95, 1.00, 1.00]], accent: [1.00, 0.50, 0.10] },
    Palette { name: "Aurora", stops: &[[0.05, 0.10, 0.30], [0.00, 0.50, 0.45], [0.40, 0.90, 0.30], [0.95, 1.00, 0.70]], accent: [1.00, 0.20, 0.70] },
    Palette { name: "Neon", stops: &[[0.25, 0.00, 0.45], [0.85, 0.05, 0.65], [0.20, 0.75, 1.00], [0.90, 1.00, 1.00]], accent: [0.85, 1.00, 0.20] },
    Palette { name: "Sunset", stops: &[[0.30, 0.02, 0.20], [0.85, 0.15, 0.15], [1.00, 0.60, 0.25], [1.00, 0.92, 0.65]], accent: [0.10, 0.90, 0.80] },
    Palette { name: "Mono", stops: &[[0.12, 0.12, 0.12], [0.40, 0.40, 0.40], [0.72, 0.72, 0.72], [1.00, 1.00, 1.00]], accent: [1.00, 0.15, 0.10] },
    // The rest are not gradients: each level band is its own colour. Turn up
    // "Colour banding" to make the edges between them hard.
    Palette {
        name: "Rainbow",
        stops: &[[0.45, 0.00, 0.80], [0.10, 0.20, 1.00], [0.00, 0.80, 0.90], [0.10, 0.85, 0.20], [1.00, 0.90, 0.10], [1.00, 0.50, 0.00], [1.00, 0.10, 0.10], [1.00, 1.00, 1.00]],
        accent: [1.00, 1.00, 1.00],
    },
    Palette {
        name: "Zigzag",
        stops: &[[0.10, 0.00, 0.30], [0.00, 0.30, 0.70], [0.50, 0.00, 0.60], [0.00, 0.70, 0.60], [0.90, 0.10, 0.30], [1.00, 0.70, 0.00], [1.00, 0.30, 0.10], [1.00, 1.00, 0.80]],
        accent: [0.30, 1.00, 0.30],
    },
    Palette {
        name: "Candy",
        stops: &[[0.90, 0.10, 0.50], [0.10, 0.70, 0.90], [1.00, 0.80, 0.10], [0.50, 0.20, 0.90], [0.20, 0.90, 0.40], [1.00, 0.40, 0.10], [0.20, 0.40, 1.00], [1.00, 1.00, 1.00]],
        accent: [1.00, 1.00, 1.00],
    },
    Palette {
        name: "Contour",
        stops: &[[0.15, 0.15, 0.20], [0.50, 0.50, 0.60], [0.20, 0.20, 0.30], [0.70, 0.70, 0.80], [0.30, 0.30, 0.40], [0.90, 0.90, 0.95], [0.50, 0.50, 0.60], [1.00, 1.00, 1.00]],
        accent: [1.00, 0.45, 0.00],
    },
    Palette { name: "Ocean", stops: &[[0.00, 0.05, 0.25], [0.00, 0.30, 0.55], [0.00, 0.70, 0.75], [0.75, 1.00, 0.95]], accent: [1.00, 0.35, 0.50] },
    Palette { name: "Forest", stops: &[[0.02, 0.12, 0.08], [0.05, 0.40, 0.15], [0.55, 0.80, 0.15], [1.00, 0.98, 0.70]], accent: [1.00, 0.40, 0.15] },
    Palette { name: "Lava", stops: &[[0.25, 0.00, 0.00], [0.75, 0.05, 0.00], [1.00, 0.45, 0.00], [1.00, 0.95, 0.45]], accent: [0.25, 0.55, 1.00] },
    Palette { name: "Vapour", stops: &[[0.12, 0.05, 0.35], [0.55, 0.15, 0.80], [1.00, 0.35, 0.75], [0.45, 1.00, 0.95]], accent: [1.00, 0.85, 0.20] },
    Palette { name: "Gold", stops: &[[0.15, 0.08, 0.00], [0.55, 0.32, 0.02], [0.95, 0.70, 0.15], [1.00, 0.97, 0.75]], accent: [0.20, 0.75, 1.00] },
    Palette { name: "Rose", stops: &[[0.22, 0.02, 0.12], [0.70, 0.10, 0.35], [1.00, 0.50, 0.60], [1.00, 0.93, 0.90]], accent: [0.25, 0.95, 0.75] },
    Palette { name: "Arctic", stops: &[[0.05, 0.10, 0.18], [0.25, 0.42, 0.58], [0.65, 0.82, 0.92], [1.00, 1.00, 1.00]], accent: [1.00, 0.30, 0.55] },
    Palette { name: "Acid", stops: &[[0.03, 0.15, 0.00], [0.20, 0.60, 0.00], [0.70, 1.00, 0.00], [1.00, 1.00, 0.60]], accent: [1.00, 0.10, 0.75] },
    Palette { name: "Twilight", stops: &[[0.05, 0.03, 0.22], [0.28, 0.15, 0.55], [0.75, 0.40, 0.70], [1.00, 0.80, 0.65]], accent: [0.25, 1.00, 0.70] },
    Palette { name: "Copper", stops: &[[0.12, 0.04, 0.02], [0.50, 0.20, 0.08], [0.90, 0.50, 0.28], [0.70, 0.95, 0.88]], accent: [0.15, 0.70, 1.00] },
    Palette { name: "Deep sea", stops: &[[0.00, 0.02, 0.12], [0.02, 0.12, 0.35], [0.05, 0.50, 0.55], [0.55, 1.00, 0.65]], accent: [1.00, 0.55, 0.10] },
    Palette { name: "Peach", stops: &[[0.25, 0.08, 0.10], [0.80, 0.30, 0.25], [1.00, 0.65, 0.45], [1.00, 0.95, 0.80]], accent: [0.30, 0.65, 1.00] },
    // More that jump from colour to colour instead of blending along a gradient.
    Palette {
        name: "Harlequin",
        stops: &[[0.80, 0.05, 0.10], [0.05, 0.05, 0.08], [0.95, 0.80, 0.10], [0.10, 0.10, 0.14], [0.10, 0.60, 0.25], [0.15, 0.15, 0.20], [0.20, 0.35, 0.95], [1.00, 1.00, 1.00]],
        accent: [1.00, 0.30, 0.80],
    },
    Palette {
        name: "Circuit",
        stops: &[[0.00, 0.20, 0.10], [0.00, 0.55, 0.25], [0.05, 0.15, 0.10], [0.20, 0.95, 0.40], [0.00, 0.30, 0.30], [0.85, 0.75, 0.10], [0.10, 0.45, 0.20], [0.80, 1.00, 0.85]],
        accent: [1.00, 0.35, 0.10],
    },
    Palette {
        name: "Tropic",
        stops: &[[0.00, 0.45, 0.50], [1.00, 0.35, 0.40], [0.10, 0.75, 0.30], [1.00, 0.75, 0.10], [0.00, 0.60, 0.85], [1.00, 0.20, 0.60], [0.55, 0.95, 0.20], [1.00, 0.98, 0.85]],
        accent: [0.45, 0.25, 1.00],
    },
    Palette {
        name: "Glitch",
        stops: &[[0.00, 0.90, 0.90], [0.10, 0.00, 0.20], [1.00, 0.00, 0.60], [0.00, 0.10, 0.25], [0.00, 1.00, 0.45], [0.20, 0.00, 0.35], [1.00, 0.95, 0.00], [1.00, 1.00, 1.00]],
        accent: [1.00, 0.25, 0.10],
    },
    Palette {
        name: "Stained glass",
        stops: &[[0.45, 0.05, 0.10], [0.05, 0.20, 0.55], [0.75, 0.50, 0.05], [0.05, 0.40, 0.25], [0.55, 0.10, 0.50], [0.10, 0.50, 0.70], [0.90, 0.30, 0.10], [1.00, 0.90, 0.60]],
        accent: [0.40, 1.00, 0.60],
    },
    Palette {
        name: "Wasp",
        stops: &[[0.90, 0.70, 0.00], [0.06, 0.05, 0.02], [1.00, 0.80, 0.05], [0.10, 0.08, 0.03], [1.00, 0.88, 0.15], [0.14, 0.11, 0.04], [1.00, 0.94, 0.35], [1.00, 1.00, 0.85]],
        accent: [0.20, 0.50, 1.00],
    },
];
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blend_travels_sliders_and_fades_features() {
        let a = Params::default();
        let mut b = Params::default();
        b.set(P::Combine, 1.0);
        b.set(P::BassCutoff, 400.0);
        b.set(P::Palette, 5.0);
        b.stars = !a.stars;
        let half = Params::blend(&a, &b, 0.25);
        assert!((half.get(P::Combine) - 0.25).abs() < 1e-4);
        // Logarithmic sliders move evenly in octaves, not hertz.
        let log_quarter = 150.0 * (400.0f32 / 150.0).powf(0.25);
        assert!((half.get(P::BassCutoff) - log_quarter).abs() < 0.1);
        assert_eq!(half.palette(), a.palette());
        assert_eq!(Params::blend(&a, &b, 0.75).palette(), 5);
        // Stars come on at once, at no brightness, and brighten.
        assert!(half.stars);
        let star = |p: &Params| p.get(P::StarBrightness);
        assert!(star(&half) < star(&Params::blend(&a, &b, 0.75)));
        assert_eq!(Params::blend(&a, &b, 1.0).stars, b.stars);
    }

    #[test]
    fn blend_dims_through_a_change_of_layout() {
        let a = Params::default();
        let mut b = Params::default();
        b.shape = Shape::Circle;
        assert!(Params::blend(&a, &b, 0.5).get(P::Brightness) < 0.2);
        assert!((Params::blend(&a, &b, 0.2).get(P::Brightness) - 1.0).abs() < 1e-4);
    }
}
