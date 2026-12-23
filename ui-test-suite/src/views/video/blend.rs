use std::{
    env::temp_dir,
    fs::write,
    path::PathBuf,
    thread::sleep,
    time::{Duration, Instant},
};

use anyhow::{Result, bail, ensure};
use hilen::{
    AppRunner,
    dispatch::from_main,
    gm::{Clock, LossyConvert, color::BLACK},
    refs::Weak,
    ui::{ImageMode, Label, Setup, TextAlignment, VideoView, ViewData, ViewFrame, ViewTest, view},
    ui_test::{check_colors, step_frames},
    video::{VideoExport, VideoExportEvent, VideoExportSettings, VideoFrames, VideoPiece},
};

/// 60 frames at 30 per second with no sound, so the picture follows the
/// engine clock. Frame `n` is a flat gray, luma `16 + 3 n`, 16 by 9.
const RAMP: &[u8] = include_bytes!("ramp_silent.mp4");
/// Four solid frames at one per second, red, green, blue, yellow, square.
const COLORS: &[u8] = include_bytes!("colors.mp4");

/// The middle of the video on the canvas, and a place at the side of it that
/// a square picture leaves black.
const MIDDLE: (u32, u32) = (180, 210);
const SIDE: (u32, u32) = (40, 210);

/// The same 2 places in a picture of an exported file, as parts of it.
const FILE_MIDDLE: (f64, f64) = (0.5, 0.5);
const FILE_SIDE: (f64, f64) = (0.0625, 0.5);

const TWO_COLORS_CUT: &str = r"
    592    4 - #597c95
     40   64 - #597c95
    172   64 - #0f151a
    240   64 - #000000
    336   64 - #597c95
    148   68 - #000000
    172   68 - #0f151a
    100   96 - #597c95
    212   96 - #000000
    292   96 - #597c95
    356  100 - #000001
    256  120 - #ed8826
    156  136 - #ed8826
    332  140 - #000000
     80  148 - #000000
    276  184 - #000000
    152  204 - #ed8826
    336  216 - #000000
     20  220 - #000000
    244  248 - #ed8826
     92  260 - #ed8826
    172  276 - #ed8826
    592  316 - #597c95
     56  332 - #597c95
    124  336 - #0f151a
    260  336 - #597c95
    296  336 - #030506
    212  340 - #010101
    452  444 - #597c95
      4  592 - #597c95
    332  592 - #597c95
    592  592 - #597c95
";
const SQUARE_ALONE: &str = r"
    592    4 - #597c95
    300   60 - #000000
     40   64 - #597c95
    172   64 - #0f151a
    172   68 - #0f151a
    448   92 - #597c95
    100   96 - #597c95
    380   96 - #597c95
    244  100 - #000000
    184  136 - #3497db
    116  152 - #3497db
    336  156 - #000000
     20  176 - #000000
    208  200 - #3497db
     80  204 - #000000
    280  204 - #000000
    592  240 - #597c95
     20  252 - #000000
    160  252 - #3497db
    336  252 - #000000
     92  268 - #3497db
    228  280 - #3497db
     40  336 - #597c95
    100  336 - #080b0d
    164  336 - #597c95
    288  336 - #000000
    408  336 - #090c0f
    228  340 - #000001
    168  516 - #597c95
      4  592 - #597c95
    332  592 - #597c95
    592  592 - #597c95
";
const QUARTER_WIDE: &str = r"
    592    4 - #597c95
    300   60 - #000000
     40   64 - #597c95
    172   64 - #0f151a
    216   64 - #000000
    172   68 - #0f151a
    100   96 - #597c95
    432   96 - #000001
    244  100 - #000000
    348  100 - #010102
    128  160 - #3e88bc
    336  160 - #171718
    268  168 - #3e88bc
     20  172 - #171718
     76  196 - #171718
    216  212 - #3e88bc
    272  240 - #171718
    160  252 - #3e88bc
     92  256 - #3e88bc
    332  260 - #171718
     20  264 - #171718
    220  288 - #3e88bc
    588  320 - #597c95
     40  336 - #597c95
    100  336 - #597c95
    164  336 - #597c95
    232  336 - #597c95
    272  340 - #000001
    436  416 - #597c95
    348  576 - #597c95
    104  592 - #597c95
    592  592 - #597c95
";
const TWO_SHAPES_CUT: &str = r"
    592    4 - #597c95
     40   64 - #597c95
     92   64 - #000000
    172   64 - #0f151a
    264   64 - #000000
    336   64 - #597c95
    172   68 - #0f151a
    180   96 - #597c95
    380   96 - #597c95
    432   96 - #000001
    124  100 - #010102
    336  124 - #343535
     88  148 - #343535
    272  152 - #343535
    592  192 - #597c95
     20  220 - #343535
    272  224 - #343535
     88  264 - #343535
    336  264 - #343535
     40  332 - #597c95
    172  332 - #000000
    364  332 - #000000
    124  336 - #0f151a
    224  336 - #597c95
    300  336 - #090c0f
    428  336 - #597c95
    472  336 - #000000
    592  436 - #597c95
    400  528 - #597c95
      4  544 - #597c95
    212  592 - #597c95
    592  592 - #597c95
";
const WIDE_ALONE: &str = r"
    592    4 - #597c95
     56   64 - #597c95
     92   64 - #000000
    172   64 - #0f151a
    216   64 - #000000
    264   64 - #000000
    312   64 - #597c95
    172   68 - #0f151a
    448   92 - #597c95
    100   96 - #597c95
    144   96 - #597c95
    244   96 - #597c95
    312   96 - #597c95
    380   96 - #597c95
     40  100 - #010102
    312  148 - #9b9c9d
     84  172 - #9b9c9d
    160  208 - #9b9c9d
     20  228 - #9b9c9d
    336  228 - #9b9c9d
    244  252 - #9b9c9d
     96  256 - #9b9c9d
    592  320 - #597c95
    140  332 - #030506
     84  336 - #000001
    176  336 - #000000
    212  340 - #000001
    412  416 - #597c95
    160  508 - #597c95
      4  592 - #597c95
    316  592 - #597c95
    592  592 - #597c95
";

type Rgb = [u8; 3];

fn temp(name: &str) -> PathBuf {
    temp_dir().join(format!("hilen-video-blend-{name}.mp4"))
}

/// 1 second of the color fixture, from this second on.
fn color(second: u32) -> VideoPiece {
    let start = f64::from(second);
    VideoPiece::new(temp("colors").to_string_lossy(), start, start + 1.0)
}

/// Yellow into red. Both files have nothing beyond the cut on that side, so
/// yellow stands still past it and red before it.
fn two_colors() -> [VideoPiece; 2] {
    [color(3).with_blend(0.4), color(0)]
}

/// A square picture into a wide one, blue into a gray that gets lighter. A
/// seek takes the nearest picture and a file the newest one, so the blue
/// piece plays only seconds where both are the same picture.
fn two_shapes() -> [VideoPiece; 2] {
    let blue = VideoPiece::new(temp("colors").to_string_lossy(), 1.6, 2.2);
    let ramp = VideoPiece::new(temp("ramp").to_string_lossy(), 1.0, 2.0);
    [blue.with_blend(0.4), ramp]
}

fn wait_until(what: &str, done: impl Fn() -> bool + Send + Copy + 'static) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !from_main(done) {
        if Instant::now() > deadline {
            bail!("timed out waiting for {what}");
        }
        sleep(Duration::from_millis(10));
    }
    Ok(())
}

fn on_screen(place: (u32, u32)) -> Result<Rgb> {
    let pixel = AppRunner::take_screenshot()?.get_pixel(place);
    Ok([pixel.r, pixel.g, pixel.b])
}

/// The pixel of an exported file at a second of it.
fn in_file(name: &str, seconds: f64, place: (f64, f64)) -> Result<Rgb> {
    let mut frames = VideoFrames::open(temp(name).to_string_lossy())?;
    let picture = frames.picture(seconds, (0, 0))?;
    let x: usize = (f64::from(picture.width) * place.0).floor().lossy_convert();
    let y: usize = (f64::from(picture.height) * place.1).floor().lossy_convert();
    let at = (y * usize::try_from(picture.width)? + x) * 4;
    Ok([picture.rgba[at], picture.rgba[at + 1], picture.rgba[at + 2]])
}

/// `part` of the second color in the first one.
fn mix(first: Rgb, second: Rgb, part: f64) -> Rgb {
    [0, 1, 2].map(|channel| {
        let (first, second) = (f64::from(first[channel]), f64::from(second[channel]));
        (first + (second - first) * part).round().lossy_convert()
    })
}

/// An encoder and the 8 bit samples of a file lose a little.
fn near(have: Rgb, want: Rgb) -> bool {
    have.iter().zip(want).all(|(have, want)| have.abs_diff(want) <= 5)
}

/// Around a cut with a blend the picture of a piece melts into the next one.
/// The view and an exported file of the same list show the same mix at the
/// same seconds. The view goes on mixing between 2 pictures of a slow file,
/// and 2 pictures of other shapes each stay where they lie alone.
#[view]
struct VideoBlend {
    exported: Vec<VideoExportEvent>,

    #[init]
    title:  Label,
    list:   Label,
    video:  VideoView,
    status: Label,
}

impl VideoBlend {
    fn note(label: Weak<Label>, y: u32, text: &str) {
        label.set_frame((20, y, 560, 30));
        label.set_text_size(18).set_alignment(TextAlignment::Left).set_text(text);
    }

    fn export(mut self: Weak<Self>, name: &str, list: [VideoPiece; 2]) {
        let mut settings = VideoExportSettings::new(128, 72, 30.0);
        settings.video_bit_rate = 3_000_000;
        VideoExport::start(list, temp(name), settings, move |event| {
            if !matches!(event, VideoExportEvent::Progress(_)) {
                self.exported.push(event);
            }
        });
    }
}

impl Setup for VideoBlend {
    fn setup(self: Weak<Self>) {
        write(temp("ramp"), RAMP).expect("the fixture video is writable to the temp dir");
        write(temp("colors"), COLORS).expect("the fixture video is writable to the temp dir");

        Self::note(self.title, 50, "the picture of a piece melts into the next one");
        Self::note(self.list, 80, "yellow for 1 s, red for 1 s, a blend of 0.4 s");
        self.video.set_frame((20, 120, 320, 180));
        self.video.set_color(BLACK);
        self.video.set_mode(ImageMode::AspectFit).set_pieces(two_colors());
        Self::note(self.status, 320, "the first picture, yellow");

        self.export("two-colors", two_colors());
        self.export("two-shapes", two_shapes());
    }
}

impl ViewTest for VideoBlend {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        wait_until("both exports", move || view.exported.len() == 2)?;
        let exported = from_main(move || view.exported.clone());
        ensure!(
            exported.iter().all(|event| *event == VideoExportEvent::Finished),
            "the exports ended with {exported:?}"
        );

        from_main(Clock::enter_stepped);
        let yellow = Self::shows(view, 0.5, "0.5 s, only yellow")?;
        let red = Self::shows(view, 1.5, "1.5 s, only red")?;
        ensure!(!near(yellow, red), "yellow is {yellow:?} and red is {red:?}");

        for (seconds, part) in [(0.8, 0.0), (0.9, 0.25), (1.0, 0.5), (1.1, 0.75), (1.2, 1.0)] {
            let have = Self::shows(view, seconds, "the same mix as the file")?;
            let want = mix(yellow, red, part);
            ensure!(
                near(have, want),
                "the view shows {have:?} at {seconds} s, not {want:?}"
            );
            let file = in_file("two-colors", seconds, FILE_MIDDLE)?;
            ensure!(
                near(have, file),
                "the view shows {have:?} at {seconds} s, the file {file:?}"
            );
        }
        Self::shows(view, 1.0, "1.0 s, the cut, half yellow and half red")?;
        check_colors(TWO_COLORS_CUT)?;

        Self::plays_through(view, yellow, red)?;
        Self::two_shapes_stay_in_place(view)?;
        from_main(Clock::exit_stepped);
        Ok(())
    }
}

impl VideoBlend {
    /// Seeks and gives the middle of the picture there.
    fn shows(view: Weak<Self>, seconds: f64, what: &'static str) -> Result<Rgb> {
        from_main(move || {
            view.status.set_text(what);
            view.video.seek_to(seconds);
        });
        step_frames(1);
        on_screen(MIDDLE)
    }

    /// Both files have 1 picture a second, so no new picture comes during
    /// the blend. The mix still goes on with every step of the clock.
    fn plays_through(view: Weak<Self>, yellow: Rgb, red: Rgb) -> Result<()> {
        from_main(move || {
            view.status.set_text("playing from 0.8 s, the mix goes on with every step");
            view.video.seek_to(0.8).play();
        });
        for step in 1..=24_u32 {
            step_frames(1);
            let have = on_screen(MIDDLE)?;
            let want = mix(yellow, red, f64::from(step) / 24.0);
            ensure!(
                near(have, want),
                "step {step} of the blend shows {have:?}, not {want:?}"
            );
        }
        from_main(move || {
            view.video.pause();
        });
        Ok(())
    }

    /// A square picture and a wide one. The sides of the view go from black
    /// to the wide picture, the middle from blue, and the file has the same.
    fn two_shapes_stay_in_place(view: Weak<Self>) -> Result<()> {
        from_main(move || {
            view.list
                .set_text("square blue for 0.6 s, a wide gray for 1 s, a blend of 0.4 s");
            view.video.set_pieces(two_shapes());
        });
        for (seconds, what, colors) in [
            (
                0.3,
                "0.3 s, only the square blue with black at its sides",
                SQUARE_ALONE,
            ),
            (0.5, "0.5 s, a quarter of the wide gray", QUARTER_WIDE),
            (
                0.6,
                "0.6 s, the cut, half the square blue and half the wide gray",
                TWO_SHAPES_CUT,
            ),
            (1.1, "1.1 s, only the wide gray", WIDE_ALONE),
        ] {
            let middle = Self::shows(view, seconds, what)?;
            let side = on_screen(SIDE)?;
            for (name, have, place) in [("middle", middle, FILE_MIDDLE), ("side", side, FILE_SIDE)] {
                let file = in_file("two-shapes", seconds, place)?;
                ensure!(
                    near(have, file),
                    "the {name} of the view is {have:?} at {seconds} s, the file has {file:?}"
                );
            }
            check_colors(colors)?;
        }
        Ok(())
    }
}
