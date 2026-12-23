//! The pictures of an export: each one scaled to the size of the file, and
//! around a cut the 2 of a blend mixed. The mix of a moment comes from the
//! same span the preview takes it from. The samples are mixed as they are.
//! 2 pieces of 1 matrix and range so give the colors the preview shows, the
//! step to colors is linear.

use std::sync::{Arc, Weak};

use anyhow::{Result, anyhow};
use ffmpeg_next::frame;
use hilen_pixels::{Plane, mix_plane};

use crate::{
    gm::{LossyConvert, flat::Size},
    video::{
        decoder::pieces::{ListPicture, Side},
        export::{canvas::Canvas, writer::PIXEL},
    },
};

/// The whole of a mix, see `mix_plane`.
const WHOLE: u32 = 256;

/// The picture of 1 side of a cut as a frame of the file, kept while the
/// other side changes.
struct Scaled {
    canvas: Canvas,
    of:     Weak<Side>,
    frame:  Option<frame::Video>,
}

impl Scaled {
    fn new(size: Size<u32>) -> Self {
        Self {
            canvas: Canvas::new(size),
            of:     Weak::new(),
            frame:  None,
        }
    }

    fn take(&mut self, side: &Arc<Side>) -> Result<()> {
        let new = Arc::downgrade(side);
        if self.of.ptr_eq(&new) {
            return Ok(());
        }
        let mut copy = frame::Video::empty();
        self.frame = Some(self.canvas.frame(side.picture.software(&mut copy)?)?);
        self.of = new;
        Ok(())
    }

    fn frame(&mut self) -> Result<&mut frame::Video> {
        self.frame.as_mut().ok_or_else(|| anyhow!("a frame of the file has no picture"))
    }
}

pub(super) struct Pictures {
    size:  Size<u32>,
    /// The picture that plays, in a blend the one that goes out.
    out:   Scaled,
    /// The one that comes in.
    over:  Scaled,
    mixed: Option<frame::Video>,
}

impl Pictures {
    /// `size` has even sides.
    pub(super) fn new(size: Size<u32>) -> Self {
        Self {
            size,
            out: Scaled::new(size),
            over: Scaled::new(size),
            mixed: None,
        }
    }

    /// The frame of the file for this picture of the list at this second of
    /// it. A mix is a fresh frame each time, the encoder may still read the
    /// one it got before.
    pub(super) fn frame(&mut self, picture: &ListPicture, seconds: f64) -> Result<&mut frame::Video> {
        self.mixed = None;
        self.out.take(&picture.picture)?;
        let Some(blend) = &picture.blend else {
            return self.out.frame();
        };
        self.over.take(&blend.over)?;
        let part: u32 = (blend.span.part(seconds) * f64::from(WHOLE)).round().lossy_convert();
        if part == 0 {
            return self.out.frame();
        }
        if part == WHOLE {
            return self.over.frame();
        }
        let (out, over) = (self.out.frame()?, self.over.frame()?);
        let mut mixed = frame::Video::new(PIXEL, self.size.width, self.size.height);
        for plane in 0..mixed.planes() {
            let width = usize::try_from(mixed.plane_width(plane))?;
            let stride = mixed.stride(plane);
            mix_plane(
                mixed.data_mut(plane),
                stride,
                width,
                &Plane {
                    data:   out.data(plane),
                    stride: out.stride(plane),
                },
                &Plane {
                    data:   over.data(plane),
                    stride: over.stride(plane),
                },
                part,
            );
        }
        Ok(self.mixed.insert(mixed))
    }
}

#[cfg(test)]
mod test {
    use crate::video::{
        VideoFrames, VideoPiece,
        export::test::{assert_ramp, count_frames, export, file, pixel, ramp, ramp_index, settings},
        test_fixture,
    };

    /// 1 second of a color of the color fixture. Second 0 is red, 1 green,
    /// 2 blue and 3 yellow, and the file is 4 seconds long.
    fn color(second: u32) -> VideoPiece {
        VideoPiece::new(
            test_fixture("colors.mp4"),
            f64::from(second),
            f64::from(second + 1),
        )
    }

    fn colors(name: &str, frame: u32) -> [u8; 3] {
        let mut frames = VideoFrames::open(file(name).to_string_lossy()).expect("the file opens");
        let picture = frames.picture(f64::from(frame) / 30.0, (0, 0)).expect("the file decodes");
        pixel(&picture, picture.width / 2, picture.height / 2)
    }

    fn near(have: [u8; 3], want: [u8; 3]) -> bool {
        have.iter().zip(want).all(|(have, want)| have.abs_diff(want) <= 4)
    }

    fn halfway(first: [u8; 3], second: [u8; 3]) -> [u8; 3] {
        [0, 1, 2].map(|channel| first[channel].midpoint(second[channel]))
    }

    /// 2 plain colors with a blend of 0.4 seconds, frames 24 to 36 of the
    /// file. Yellow is the last picture of its file and red the first one,
    /// so past the cut yellow stands still, and red before it. The file has
    /// the pictures of a hard cut, not one more or less.
    #[test]
    fn a_blend_melts_one_color_into_the_next() {
        let size = settings(64, 64, 30.0);
        export("blend-cut", [color(3), color(0)], &size);
        let (yellow, red) = (colors("blend-cut", 0), colors("blend-cut", 45));
        assert!(!near(yellow, red), "the 2 colors differ, {yellow:?} and {red:?}");
        assert!(near(colors("blend-cut", 29), yellow));
        assert!(near(colors("blend-cut", 30), red));

        export("blend", [color(3).with_blend(0.4), color(0)], &size);
        assert_eq!(count_frames("blend"), 60);
        assert_eq!(count_frames("blend"), count_frames("blend-cut"));
        for frame in [0, 20, 24] {
            let have = colors("blend", frame);
            assert!(near(have, yellow), "frame {frame} is {have:?}, not {yellow:?}");
        }
        let half = halfway(yellow, red);
        let have = colors("blend", 30);
        assert!(near(have, half), "the cut is {have:?}, not {half:?}");
        // A quarter and three quarters of the way.
        for (frame, want) in [(27, halfway(yellow, half)), (33, halfway(half, red))] {
            let have = colors("blend", frame);
            assert!(near(have, want), "frame {frame} is {have:?}, not {want:?}");
        }
        for frame in [36, 40, 59] {
            let have = colors("blend", frame);
            assert!(near(have, red), "frame {frame} is {have:?}, not {red:?}");
        }
    }

    /// The piece before the cut plays on past its end and the piece after
    /// it starts before its start. A mix of 2 frames of the ramp is as light
    /// as the frame between them. With nothing past the end of the file the
    /// last frame stands still.
    #[test]
    fn a_blend_plays_both_files_on_across_the_cut() {
        let size = settings(128, 72, 30.0);
        // 8 frames of blend, from frame 6 to frame 14.
        let blend = 8.0 / 30.0;
        export("blend-on", [ramp(10, 20).with_blend(blend), ramp(40, 50)], &size);
        assert_eq!(count_frames("blend-on"), 20);
        let mut frames = VideoFrames::open(file("blend-on").to_string_lossy()).expect("the file opens");
        assert_ramp(&mut frames, 3, 30.0, 13);
        // A quarter of the way: 18 and 38. Half way: 20 and 40. Three
        // quarters: 22 and 42.
        assert_ramp(&mut frames, 8, 30.0, 23);
        assert_ramp(&mut frames, 10, 30.0, 30);
        assert_ramp(&mut frames, 12, 30.0, 37);
        assert_ramp(&mut frames, 17, 30.0, 47);

        export("blend-end", [ramp(50, 60).with_blend(blend), ramp(0, 10)], &size);
        assert_eq!(count_frames("blend-end"), 20);
        let mut frames = VideoFrames::open(file("blend-end").to_string_lossy()).expect("the file opens");
        assert_ramp(&mut frames, 3, 30.0, 53);
        // 58 and the first frame, a quarter of the way. Then the last frame
        // and the first one half way, then the last one and frame 2.
        assert_ramp(&mut frames, 8, 30.0, 43);
        assert_ramp(&mut frames, 10, 30.0, 30);
        assert_ramp(&mut frames, 12, 30.0, 16);
        assert_ramp(&mut frames, 17, 30.0, 7);
    }

    /// A square piece melts into a wide one. The sides of the file go from
    /// black to the wide picture along with the middle.
    #[test]
    fn a_blend_of_two_shapes_mixes_the_black_around_them() {
        let list = [color(2).with_blend(0.4), ramp(30, 60)];
        export("blend-shapes", list, &settings(128, 72, 30.0));
        assert_eq!(count_frames("blend-shapes"), 60);
        let mut frames = VideoFrames::open(file("blend-shapes").to_string_lossy()).expect("the file opens");
        let mut side = |frame: u32| {
            let picture = frames.picture(f64::from(frame) / 30.0, (0, 0)).expect("the file decodes");
            pixel(&picture, 8, 36)
        };
        assert!(near(side(20), [0, 0, 0]), "{:?}", side(20));
        // Ramp 30 at the cut, half as light.
        let (half, whole) = (side(30), side(36));
        assert_eq!(ramp_index(whole), 36);
        assert!(half[0].abs_diff(52) <= 4, "the side is {half:?} at the cut");
    }
}
