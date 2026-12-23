//! The walk through a list of pieces, picture by picture. The decode thread
//! of a list and the export both read through it, so they show the same
//! pictures at the same times.
//!
//! Around a cut with a blend 2 files are read at once. The piece after the
//! cut starts before its start, the piece before the cut reads on past its
//! end, and every picture of the list then carries both.

use std::{
    mem::take,
    panic::resume_unwind,
    sync::{Arc, OnceLock},
    thread::scope,
};

use ffmpeg_next::{Error, media};
use log::{debug, warn};

use crate::video::{
    decoder::{
        FrameBlend, Planes, VideoFrame,
        pieces::News,
        reader::{FileInfo, Picture, Reader, Step},
    },
    source::{BlendSpan, Interrupt, PieceList},
};

/// Seconds a piece may start after the place its file is read at and still
/// be reached by decoding on. A place further ahead, or behind, is a seek.
const READ_ON: f64 = 1.0;

/// Seconds that are the same moment. Times of a list are sums, and a picture
/// right at the end of a blend can come out a hair before it.
const SAME: f64 = 1e-6;

pub(crate) struct Side {
    pub picture: Picture,
    /// Made once, a picture can stay while the other side of the cut
    /// changes.
    planes:      OnceLock<Arc<Planes>>,
}

pub(crate) struct ListPicture {
    /// Seconds from the start of the list.
    pub seconds: f64,
    /// The picture of the piece that plays, in a blend the one of the piece
    /// before the cut.
    pub picture: Arc<Side>,
    pub blend:   Option<PictureBlend>,
}

pub(crate) struct PictureBlend {
    /// The picture of the piece after the cut.
    pub over: Arc<Side>,
    pub span: BlendSpan,
}

struct Playing {
    index:   usize,
    reader:  Reader,
    /// Read ahead, the next one to show.
    first:   Option<Picture>,
    /// The read up to the first picture after a seek is over.
    reached: bool,
    now:     Option<Arc<Side>>,
    /// It stands where its turn begins and nothing of it has shown.
    fresh:   bool,
}

impl Playing {
    /// The decode up to these seconds comes with the next `peek`, `reach` or
    /// step.
    fn seek(&mut self, seconds: f64) -> Result<(), Error> {
        self.reader.seek(seconds)?;
        self.first = None;
        self.reached = false;
        self.now = None;
        self.fresh = false;
        Ok(())
    }

    /// One step of the decode up to the picture the reader was sent to,
    /// false when it is there.
    fn step(&mut self) -> Result<bool, Error> {
        if self.reached {
            return Ok(false);
        }
        if let Step::Done(picture) = self.reader.step()? {
            self.first = picture;
            self.reached = true;
        }
        Ok(!self.reached)
    }

    /// Decodes up to the picture the reader was sent to. `give_up` is asked
    /// after every step on the way, true ends the work there. False when it
    /// ended that way. The piece is whole then too, its next read goes on to
    /// the same picture.
    #[cfg(test)]
    fn reach(&mut self, give_up: &mut dyn FnMut() -> bool) -> Result<bool, Error> {
        while self.step()? {
            if give_up() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// `reach` for a scrub. When a newer seek waits and a picture on the way
    /// is there, it stops and that picture is the first one, the nearest
    /// place it got to. A stop ends it at once. False when it did not reach
    /// its own picture.
    fn reach_near(&mut self, news: &mut dyn FnMut() -> News) -> Result<bool, Error> {
        while self.step()? {
            match news() {
                News::Stop => return Ok(false),
                News::Seek if self.reader.has_skipped() => {
                    self.first = self.reader.take_skipped();
                    self.reached = true;
                    return Ok(false);
                }
                News::Seek | News::None => {}
            }
        }
        Ok(true)
    }

    /// None past the last picture of the file.
    fn peek(&mut self) -> Result<Option<&Picture>, Error> {
        if self.first.is_none() {
            self.first = self.reader.next()?;
            self.reached = true;
        }
        Ok(self.first.as_ref())
    }

    /// Seconds of the list the next picture is at, also outside the piece.
    fn peek_time(&mut self, list: &PieceList) -> Result<Option<f64>, Error> {
        let index = self.index;
        let start = list.start_of(index) - list.pieces()[index].start;
        Ok(self.peek()?.map(|picture| start + picture.seconds))
    }

    fn take(&mut self) {
        if let Some(picture) = self.first.take() {
            self.fresh = false;
            self.now = Some(Arc::new(Side {
                picture,
                planes: OnceLock::new(),
            }));
        }
    }

    /// Shows the newest picture due at `until`, for the piece on the other
    /// side of a cut. Before the first picture of the file that one stands
    /// still, after the last picture the last one does.
    fn follow(&mut self, list: &PieceList, until: f64) -> Result<(), Error> {
        while let Some(at) = self.peek_time(list)? {
            if self.now.is_some() && at > until {
                break;
            }
            self.take();
            // The next one is not due yet, `read_ahead` reads it.
            if at + 2.0 * self.reader.half_frame() > until {
                break;
            }
        }
        Ok(())
    }

    fn planes(&mut self, side: &Side) -> Result<Arc<Planes>, Error> {
        if let Some(planes) = side.planes.get() {
            return Ok(Arc::clone(planes));
        }
        let planes = Arc::new(self.reader.planes(&side.picture)?);
        Ok(Arc::clone(side.planes.get_or_init(|| planes)))
    }

    fn read_ahead(&mut self, side: &Side) -> Result<Arc<Planes>, Error> {
        let planes = self.planes(side)?;
        self.peek()?;
        Ok(planes)
    }
}

pub(crate) struct Pieces<'a> {
    list:    &'a PieceList,
    reads:   &'a Interrupt,
    /// The piece before the current one while it plays on past the cut, in
    /// the second half of a blend.
    past:    Option<Playing>,
    /// None at the end of the list.
    current: Option<Playing>,
    /// The piece after it, at its first picture before its turn.
    next:    Option<Playing>,
    /// `next` shows already, the first half of the blend at its cut runs.
    joined:  bool,
    /// Seconds of the list the last picture was at, none after a seek.
    at:      Option<f64>,
}

impl<'a> Pieces<'a> {
    pub(crate) fn new(list: &'a PieceList, reads: &'a Interrupt) -> Self {
        Self {
            list,
            reads,
            past: None,
            current: None,
            next: None,
            joined: false,
            at: None,
        }
    }

    /// Opens the first piece, at the start of the list, and looks at every
    /// file once for a sound track. Gives what the first file is, none for a
    /// list with no pieces.
    pub(crate) fn start(&mut self) -> Result<Option<FileInfo>, Error> {
        let Some(first) = self.list.pieces().first() else {
            return Ok(None);
        };
        let mut playing = self.open(0, first.start)?;
        playing.peek()?;
        let file = playing.reader.info().clone();
        self.current = Some(playing);

        let mut has_sound = file.has_sound;
        let mut seen = vec![&first.source];
        for piece in &self.list.pieces()[1..] {
            if has_sound {
                break;
            }
            if seen.iter().any(|source| source.same_as(&piece.source)) {
                continue;
            }
            seen.push(&piece.source);
            // A file that does not open fails the list at its turn.
            match piece.source.open(self.reads) {
                Ok(input) => has_sound = input.streams().best(media::Type::Audio).is_some(),
                Err(err) => warn!("video {}: does not open, {err}", piece.source.location()),
            }
        }
        self.list.set_has_sound(has_sound);
        Ok(Some(file))
    }

    /// `seconds` are of the file, see `Playing::seek`.
    fn open(&self, index: usize, seconds: f64) -> Result<Playing, Error> {
        let piece = &self.list.pieces()[index];
        let mut playing = Playing {
            index,
            reader: Reader::open(&piece.source, self.reads)?,
            first: None,
            reached: false,
            now: None,
            fresh: false,
        };
        playing.seek(seconds)?;
        Ok(playing)
    }

    /// A piece where its turn begins: at its start, or before it when a
    /// blend brings it in.
    fn enter(&self, open: Option<Playing>, index: usize) -> Result<Playing, Error> {
        let from = self
            .list
            .blend_before(index)
            .map_or_else(|| self.list.start_of(index), |span| span.from);
        let place = self.list.place_in(index, from).max(0.0);
        let mut playing = match open {
            Some(playing) if playing.fresh => return Ok(playing),
            Some(mut playing) => {
                playing.seek(place)?;
                playing
            }
            None => self.open(index, place)?,
        };
        playing.fresh = true;
        Ok(playing)
    }

    /// The next picture is the one at these seconds of the list. `give_up`
    /// is asked after every step of the decode up to that frame, true ends
    /// the seek there. False when it ended that way, the caller then has a
    /// newer seek to run. The decode thread scrubs, the tests seek exact.
    #[cfg(test)]
    pub(crate) fn seek(&mut self, seconds: f64, give_up: &mut dyn FnMut() -> bool) -> Result<bool, Error> {
        let reached = self.seek_by(seconds, &mut |playing| playing.reach(give_up))?;
        if !reached {
            debug!("video: seek to {seconds:.2} s of the list given up, a newer one waits");
        }
        Ok(reached)
    }

    /// A seek of a drag. With no newer seek it lands on its frame like
    /// `seek`. When a newer one comes on the way, the next picture is the
    /// frame it got to, so the drag shows a picture near the place in the
    /// time the decoder needs for its first frame, not for the exact one.
    /// False when it ended that way or on a stop.
    pub(crate) fn scrub(&mut self, seconds: f64, news: &mut dyn FnMut() -> News) -> Result<bool, Error> {
        let reached = self.seek_by(seconds, &mut |playing| playing.reach_near(news))?;
        if !reached {
            debug!("video: seek to {seconds:.2} s of the list shows a frame on the way, a newer one waits");
        }
        Ok(reached)
    }

    fn seek_by(
        &mut self,
        seconds: f64,
        reach: &mut dyn FnMut(&mut Playing) -> Result<bool, Error>,
    ) -> Result<bool, Error> {
        let Some((index, place)) = self.list.locate(seconds) else {
            return Ok(true);
        };
        let mut open: Vec<Playing> = [self.past.take(), self.current.take(), self.next.take()]
            .into_iter()
            .flatten()
            .collect();
        self.joined = false;
        self.at = None;

        let mut playing = self.send(&mut open, index, place)?;
        let mut reached = reach(&mut playing)?;
        self.current = Some(playing);

        let inside = |span: &BlendSpan| (span.from..span.to).contains(&seconds);
        if self.list.blend_before(index).as_ref().is_some_and(inside) {
            let place = self.list.place_in(index - 1, seconds);
            let mut past = self.send(&mut open, index - 1, place)?;
            reached &= reach(&mut past)?;
            self.past = Some(past);
        }
        if self.list.blend_after(index).as_ref().is_some_and(inside) {
            let place = self.list.place_in(index + 1, seconds);
            let mut next = self.send(&mut open, index + 1, place)?;
            reached &= reach(&mut next)?;
            self.next = Some(next);
            self.joined = true;
        } else if let Some(at) = open.iter().position(|playing| playing.index == index + 1) {
            let next = open.swap_remove(at);
            self.next = Some(self.enter(Some(next), index + 1)?);
        }
        if reached {
            debug!("video: seek to {seconds:.2} s of the list, piece {index} at {place:.2} s");
        }
        Ok(reached)
    }

    fn send(&self, open: &mut Vec<Playing>, index: usize, seconds: f64) -> Result<Playing, Error> {
        let seconds = seconds.max(0.0);
        match open.iter().position(|playing| playing.index == index) {
            Some(at) => {
                let mut playing = open.swap_remove(at);
                playing.seek(seconds)?;
                Ok(playing)
            }
            None => self.open(index, seconds),
        }
    }

    /// Frames that came out of the decoders of the open pieces so far.
    #[cfg(test)]
    pub(crate) fn decoded(&self) -> u64 {
        [&self.past, &self.current, &self.next]
            .into_iter()
            .flatten()
            .map(|playing| playing.reader.decoded())
            .sum()
    }

    /// The next picture of the list, none at its end.
    ///
    /// Outside a blend that is every picture of the piece that plays, one by
    /// one. Inside a blend it is a new picture of either side. 2 that are
    /// less than half a frame apart come together, so 2 files of 60 pictures
    /// a second give 60 pairs a second and not 120.
    pub(crate) fn next_picture(&mut self) -> Result<Option<ListPicture>, Error> {
        let list = self.list;
        loop {
            let Some(playing) = &mut self.current else {
                return Ok(None);
            };
            let index = playing.index;
            let (start, piece) = (list.start_of(index), &list.pieces()[index]);
            let half = playing.reader.half_frame();
            // The frame at the end of a piece belongs to what follows it.
            // The first frame of a piece always shows, a piece can be
            // shorter than the time 1 frame of its file is on screen.
            let shown = playing.now.is_some();
            let mine = playing
                .peek()?
                .filter(|picture| !shown || picture.seconds + half < piece.end)
                .map(|picture| start + (picture.seconds - piece.start).max(0.0));
            if !shown && mine.is_none() {
                // A broken file can have no picture for a piece.
                self.advance()?;
                continue;
            }

            // A blend begins with the pictures that show then, also when
            // neither side has a new one at that moment.
            let mut begins = None;
            if !self.joined
                && let Some(span) = list.blend_after(index)
                && mine.is_none_or(|at| at + half >= span.from)
            {
                self.join(index + 1)?;
                begins = Some(span.from);
            }

            let other = if self.joined {
                &mut self.next
            } else {
                &mut self.past
            };
            let mut together = half;
            let mut theirs = None;
            if let Some(other) = other {
                let other_half = other.reader.half_frame();
                together = half.min(other_half);
                // At the cut the 2 sides change places. The first picture
                // of the next piece itself waits for that, by the rule for
                // the end of a piece.
                theirs = other
                    .peek_time(list)?
                    .filter(|at| !self.joined || at + other_half < list.start_of(index + 1));
            }

            // The piece that plays comes first after a seek. The other side
            // can stand on a picture of long before, the last of its file.
            let due = if shown {
                [mine, theirs, begins].into_iter().flatten().reduce(f64::min)
            } else {
                mine
            };
            let Some(mut at) = due else {
                self.advance()?;
                continue;
            };
            at = self.at.map_or(at, |last| at.max(last));
            if let Some(mine) = mine
                && mine <= at + together
            {
                at = at.max(mine);
                self.current.iter_mut().for_each(Playing::take);
            }
            if !self.joined && list.blend_before(index).is_none_or(|span| at + SAME >= span.to) {
                self.past = None;
            }
            self.at = Some(at);
            return self.picture(at, at + together).map(Some);
        }
    }

    /// The first half of the blend before piece `index` begins.
    fn join(&mut self, index: usize) -> Result<(), Error> {
        let ready = self.next.take().filter(|next| next.index == index);
        self.next = Some(self.enter(ready, index)?);
        self.past = None;
        self.joined = true;
        Ok(())
    }

    /// What shows at `at`. The piece on the other side of a cut goes on to
    /// its newest picture due at `until`.
    fn picture(&mut self, at: f64, until: f64) -> Result<ListPicture, Error> {
        let list = self.list;
        let current = self.current.as_ref().ok_or(Error::Bug)?;
        let mine = current.now.clone().ok_or(Error::Bug)?;
        let index = current.index;
        let (other, span) = if self.joined {
            (&mut self.next, list.blend_after(index))
        } else {
            (&mut self.past, list.blend_before(index))
        };
        let mut picture = ListPicture {
            seconds: at,
            picture: mine,
            blend:   None,
        };
        if let (Some(other), Some(span)) = (other, span) {
            other.follow(list, until)?;
            if let Some(theirs) = other.now.clone() {
                let mine = Arc::clone(&picture.picture);
                let (out, over) = if self.joined {
                    (mine, theirs)
                } else {
                    (theirs, mine)
                };
                picture.picture = out;
                picture.blend = Some(PictureBlend { over, span });
            }
        }
        Ok(picture)
    }

    /// The picture `next_picture` gave last as what the player shows.
    ///
    /// In a blend both sides work at once, each on a thread, and also read
    /// their next picture. A hardware decoder makes its caller wait for every
    /// picture, one side after the other would wait twice.
    pub(crate) fn video_frame(
        &mut self,
        picture: &ListPicture,
        generation: u32,
    ) -> Result<VideoFrame, Error> {
        let current = self.current.as_mut().ok_or(Error::Bug)?;
        let (planes, blend) = match &picture.blend {
            None => (current.planes(&picture.picture)?, None),
            Some(blend) => {
                let (out, over) = (&*picture.picture, &*blend.over);
                let (before, after) = if self.joined {
                    (current, self.next.as_mut().ok_or(Error::Bug)?)
                } else {
                    (self.past.as_mut().ok_or(Error::Bug)?, current)
                };
                let (out, over) = scope(|scope| {
                    let over = scope.spawn(|| after.read_ahead(over));
                    let out = before.read_ahead(out);
                    (out, over.join().unwrap_or_else(|panic| resume_unwind(panic)))
                });
                let blend = FrameBlend {
                    over: over?,
                    span: blend.span,
                };
                (out?, Some(blend))
            }
        };
        Ok(VideoFrame {
            generation,
            pts: picture.seconds,
            planes,
            blend,
        })
    }

    /// A piece that goes on in the file of the piece before it, a little
    /// ahead of its end. It is reached by decoding on, with no seek. In a
    /// blend both pieces show at once, so each reads the file for itself.
    fn reads_on(&self, index: usize) -> bool {
        let pieces = self.list.pieces();
        let (Some(before), Some(piece)) = (
            index.checked_sub(1).and_then(|at| pieces.get(at)),
            pieces.get(index),
        ) else {
            return false;
        };
        self.list.blend_before(index).is_none()
            && before.source.same_as(&piece.source)
            && (0.0..=READ_ON).contains(&(piece.start - before.end))
    }

    /// The current piece is over. In a blend it plays on beside the next one.
    fn advance(&mut self) -> Result<(), Error> {
        self.past = None;
        let Some(mut playing) = self.current.take() else {
            return Ok(());
        };
        let index = playing.index + 1;
        let Some(piece) = self.list.pieces().get(index) else {
            return Ok(());
        };
        let next = self.next.take().filter(|next| next.index == index);
        if take(&mut self.joined) {
            self.past = Some(playing);
            self.current = next;
            return Ok(());
        }
        if next.is_none() && self.reads_on(index) {
            // The frame in hand came after the end of the piece before. It
            // is the first one of this piece when it starts right there.
            let half = playing.reader.half_frame();
            playing.index = index;
            playing.now = None;
            playing.fresh = false;
            playing.first = playing.first.filter(|picture| picture.seconds + half >= piece.start);
            if playing.first.is_none() {
                playing.reader.skip_to(piece.start);
            }
            self.current = Some(playing);
            return Ok(());
        }
        self.current = Some(self.enter(next, index)?);
        Ok(())
    }

    /// One step towards the piece after the current one before its turn: its
    /// file is opened, then every call decodes a bit more, up to its first
    /// picture. False when there is nothing left to do. A caller with a
    /// queue to keep full looks at it between 2 steps. A file that fails to
    /// open fails again at its turn, and the list fails then.
    pub(crate) fn prepare_step(&mut self) -> bool {
        let Some(playing) = &self.current else {
            return false;
        };
        let index = playing.index + 1;
        let Some(piece) = self.list.pieces().get(index) else {
            return false;
        };
        if self.reads_on(index) {
            return false;
        }
        let step = match &mut self.next {
            Some(next) if next.index == index => next.step(),
            _ => self.enter(None, index).map(|next| {
                self.next = Some(next);
                true
            }),
        };
        step.unwrap_or_else(|err| {
            warn!(
                "video: piece {index}, {}, does not open ahead of its turn, {err}",
                piece.source.location()
            );
            self.next = None;
            false
        })
    }
}

#[cfg(test)]
mod test {
    use std::sync::{Arc, atomic::AtomicBool};

    use crate::{
        gm::LossyConvert,
        video::{
            VideoPiece, VideoSource,
            decoder::{
                Planes, VideoFrame,
                pieces::walk::{ListPicture, Pieces},
            },
            source::Interrupt,
            test_fixture,
        },
    };

    /// Frames `first` up to `end` of the ramp fixture, 60 grays at 30 a
    /// second, see `reader.rs`.
    fn ramp(first: u32, end: u32) -> VideoPiece {
        VideoPiece::new(
            test_fixture("ramp.mp4"),
            f64::from(first) / 30.0,
            f64::from(end) / 30.0,
        )
    }

    fn ramp_index(planes: &Planes) -> i32 {
        let middle = planes.y[usize::try_from(planes.y_stride).expect("a stride fits usize") * 36 + 64];
        (i32::from(middle) - 16 + 1) / 3
    }

    /// What a picture of a list of ramps is: its frame of the list, the
    /// ramp that shows, and in a blend the one that comes in.
    type Shown = (i32, i32, Option<i32>);

    fn shown(frame: &VideoFrame) -> Shown {
        let at = (frame.pts * 30.0).round();
        assert!(
            (frame.pts * 30.0 - at).abs() < 0.01,
            "a picture at {} is on no frame",
            frame.pts
        );
        (
            at.lossy_convert(),
            ramp_index(&frame.planes),
            frame.blend.as_ref().map(|blend| ramp_index(&blend.over)),
        )
    }

    /// Runs a test on a list opened with no thread.
    fn with_list(list: impl IntoIterator<Item = VideoPiece>, test: impl FnOnce(&mut Pieces)) {
        let source = VideoSource::from_pieces(list);
        let list = source.piece_list().expect("a list of pieces");
        let stop = Arc::new(AtomicBool::new(false));
        let reads = Interrupt::new(&stop);
        let mut pieces = Pieces::new(list, &reads);
        pieces.start().expect("the list opens");
        test(&mut pieces);
    }

    fn next(pieces: &mut Pieces) -> Option<ListPicture> {
        pieces.next_picture().expect("the list decodes")
    }

    /// Every picture up to the end of the list. With `prepare` the next
    /// piece is made ready between the pictures, as the decode thread does.
    fn rest(pieces: &mut Pieces, prepare: bool) -> Vec<Shown> {
        let mut all = Vec::new();
        while let Some(picture) = next(pieces) {
            all.push(shown(
                &pieces.video_frame(&picture, 0).expect("the frame converts"),
            ));
            while prepare && pieces.prepare_step() {}
        }
        all
    }

    /// Frames 10 to 19, then 40 to 49, with 6 frames of blend at the cut.
    fn blended() -> [VideoPiece; 2] {
        [ramp(10, 20).with_blend(0.2), ramp(40, 50)]
    }

    /// The pictures of `blended`: 3 frames on each side of the cut carry
    /// both pieces. The first one reads on past its end, the second one
    /// starts before its start, and the list keeps its 20 pictures.
    fn blended_pictures() -> Vec<Shown> {
        (0..20)
            .map(|at| {
                let (out, over) = (10 + at, 30 + at);
                match at {
                    0..7 => (at, out, None),
                    7..13 => (at, out, Some(over)),
                    _ => (at, over, None),
                }
            })
            .collect()
    }

    #[test]
    fn a_blend_carries_both_pieces_around_the_cut() {
        for prepare in [false, true] {
            with_list(blended(), |pieces| {
                assert_eq!(rest(pieces, prepare), blended_pictures());
            });
        }
    }

    /// A seek into either half of a blend, next to it and back out of it
    /// gives the pictures a walk from the start gives there.
    #[test]
    fn a_seek_into_a_blend_shows_both_pieces() {
        with_list(blended(), |pieces| {
            for frame in [8, 12, 10, 3, 9, 15, 7, 0, 13] {
                let reached = pieces.seek(f64::from(frame) / 30.0, &mut || false).expect("the list seeks");
                assert!(reached);
                let from = usize::try_from(frame).expect("a small frame");
                assert_eq!(
                    rest(pieces, frame % 2 == 0),
                    blended_pictures()[from..],
                    "after a seek to frame {frame}"
                );
            }
        });
    }

    /// The first piece ends with its file and the second one starts with
    /// its file. The last and the first picture stand still. At the cut,
    /// frame 10, neither side has a new picture, so none comes there.
    #[test]
    fn a_file_with_nothing_beyond_the_cut_stands_still() {
        let list = [ramp(50, 60).with_blend(0.2), ramp(0, 10)];
        let expected = |from: i32| -> Vec<Shown> {
            (from..20)
                .filter(|at| *at != 10)
                .map(|at| {
                    let (out, over) = ((50 + at).min(59), (at - 10).max(0));
                    match at {
                        0..7 => (at, out, None),
                        7..13 => (at, out, Some(over)),
                        _ => (at, over, None),
                    }
                })
                .collect()
        };
        with_list(list, |pieces| {
            assert_eq!(rest(pieces, true), expected(0));
            for frame in [8, 11] {
                pieces.seek(f64::from(frame) / 30.0, &mut || false).expect("the list seeks");
                assert_eq!(rest(pieces, false), expected(frame), "from frame {frame}");
            }
        });
    }

    /// 2 blends that meet in the middle of a short piece. Each gets half of
    /// the piece and no picture is lost between them.
    #[test]
    fn blends_on_both_sides_of_a_short_piece_meet() {
        let list = [
            ramp(0, 10).with_blend(3.0),
            ramp(20, 24).with_blend(3.0),
            ramp(40, 50),
        ];
        with_list(list, |pieces| {
            let all = rest(pieces, true);
            let times: Vec<i32> = all.iter().map(|(at, ..)| *at).collect();
            assert_eq!(times, (0..24).collect::<Vec<_>>());
            assert_eq!(all[7], (7, 7, None));
            assert_eq!(all[8], (8, 8, Some(18)));
            assert_eq!(all[11], (11, 11, Some(21)));
            assert_eq!(all[12], (12, 22, Some(38)));
            assert_eq!(all[15], (15, 25, Some(41)));
            assert_eq!(all[16], (16, 42, None));
        });
    }

    /// The color fixture has 1 picture a second, so no side has a new one
    /// when the blend begins. The blend still begins on time, and the ramp
    /// brings 30 pictures a second into it.
    #[test]
    fn a_blend_begins_on_time_in_a_slow_file() {
        let red = VideoPiece::new(test_fixture("colors.mp4"), 0.0, 0.8).with_blend(0.4);
        with_list([red, ramp(30, 50)], |pieces| {
            let first = next(pieces).expect("a picture");
            assert!(first.blend.is_none() && first.seconds.abs() < 1e-9);
            let begin = next(pieces).expect("a picture");
            assert!((begin.seconds - 0.6).abs() < 1e-9, "{}", begin.seconds);
            assert!(begin.blend.is_some());
            let mut times = vec![begin.seconds];
            while let Some(picture) = next(pieces).filter(|picture| picture.blend.is_some()) {
                times.push(picture.seconds);
            }
            // 0.4 seconds at 30 a second.
            assert_eq!(times.len(), 12, "{times:?}");
            assert!(times.is_sorted());
        });
    }
}
