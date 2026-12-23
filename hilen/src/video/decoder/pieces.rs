//! The decode thread of a list of pieces. `walk.rs` goes through the list
//! picture by picture, this hands the pictures to the player. The step from
//! a piece to the next loses no frame, and it also costs no time: the next
//! piece is opened and decoded up to its first picture while the queue is
//! full and the thread would only wait.

mod walk;

use std::{
    mem::take,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{Receiver, RecvError, SyncSender, TryRecvError, TrySendError},
    },
};

use ffmpeg_next::Error;
use log::debug;
pub(crate) use walk::{ListPicture, Pieces, Side};

use crate::video::{
    decoder::{Command, MediaInfo, Message, Tracks},
    source::{Interrupt, PieceList},
};

/// What came for the decode thread while it works.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum News {
    None,
    /// A newer seek waits.
    Seek,
    /// A stop came or the player is gone.
    Stop,
}

/// The commands that wait for the decode thread of a list. Of the seeks
/// only the newest is kept. A seek of a list decodes up to its frame, so
/// a seek that waits behind a newer one would only hold the newer one back.
struct Waiting<'a> {
    commands: &'a Receiver<Command>,
    /// The generation and the seconds of the newest seek not run yet.
    seek:     Option<(u32, f64)>,
    /// A stop came or the player is gone.
    stop:     bool,
    /// Seeks that made way for a newer one since the last seek that ran.
    dropped:  u32,
}

impl<'a> Waiting<'a> {
    fn new(commands: &'a Receiver<Command>) -> Self {
        Self {
            commands,
            seek: None,
            stop: false,
            dropped: 0,
        }
    }

    fn keep(&mut self, command: Command) {
        match command {
            Command::Seek { generation, seconds } => {
                if self.seek.replace((generation, seconds)).is_some() {
                    self.dropped += 1;
                }
            }
            Command::Stop => self.stop = true,
            // A list has no subtitle tracks.
            Command::Subtitle(_) => {}
        }
    }

    /// Takes every command that is there and waits for none.
    fn drain(&mut self) {
        loop {
            match self.commands.try_recv() {
                Ok(command) => self.keep(command),
                Err(TryRecvError::Disconnected) => {
                    self.stop = true;
                    return;
                }
                Err(TryRecvError::Empty) => return,
            }
        }
    }

    fn news_now(&mut self) -> News {
        self.drain();
        if self.stop {
            News::Stop
        } else if self.seek.is_some() {
            News::Seek
        } else {
            News::None
        }
    }

    /// A seek or a stop is there, so the work in hand is of no use.
    fn news(&mut self) -> bool {
        self.drain();
        self.stop || self.seek.is_some()
    }

    /// Blocks until a seek or a stop is there.
    fn wait(&mut self) {
        while !self.news() {
            match self.commands.recv() {
                Ok(command) => self.keep(command),
                Err(RecvError) => self.stop = true,
            }
        }
    }
}

/// Runs the newest seek that waits, and only that one. When a newer seek
/// comes while it decodes, it ends at the first frame it has on the way,
/// and that frame goes out before the newer seek starts. The player shows
/// it while it waits for the newer one. So a drag that seeks on every move
/// shows a picture near the pointer all along, and the last seek of the
/// drag lands on its exact frame. A seek given up for each newer one with
/// no frame showed nothing until the drag ended. True when the list was
/// moved to another place.
fn seek_newest(pieces: &mut Pieces, waiting: &mut Waiting, generation: &mut u32) -> Result<bool, Error> {
    if waiting.stop {
        return Ok(false);
    }
    let Some((new, seconds)) = waiting.seek.take() else {
        return Ok(false);
    };
    let dropped = take(&mut waiting.dropped);
    if dropped > 0 {
        debug!("video: seek {new} of the list is the newest, {dropped} older ones were dropped");
    }
    *generation = new;
    pieces.scrub(seconds, &mut || waiting.news_now())?;
    Ok(true)
}

/// The decode thread of a list, the twin of `run` of a file.
pub(super) fn run(
    list: &PieceList,
    commands: &Receiver<Command>,
    messages: &SyncSender<Message>,
    counter: &AtomicU64,
    reads: &Interrupt,
) -> Result<(), Error> {
    let mut pieces = Pieces::new(list, reads);
    let Some(file) = pieces.start()? else {
        return Err(Error::StreamNotFound);
    };
    let info = MediaInfo {
        duration:   list.duration(),
        width:      file.width,
        height:     file.height,
        frame_rate: file.frame_rate,
        decoder:    file.decoder,
        // The sound of a list is made by the player, see `player/pieces.rs`.
        audio:      None,
        tracks:     Tracks::default(),
    };
    if messages.send(Message::Info(Box::new(info))).is_err() {
        return Ok(());
    }

    // The newest seek and whether the list was read to its end since.
    let mut generation = 0;
    let mut eof = false;
    let mut waiting = Waiting::new(commands);
    loop {
        if eof {
            // Nothing to decode until a seek, so block instead of spinning.
            waiting.wait();
        } else {
            waiting.drain();
        }
        eof &= !seek_newest(&mut pieces, &mut waiting, &mut generation)?;
        if waiting.stop {
            return Ok(());
        }
        if eof {
            continue;
        }

        let Some(picture) = pieces.next_picture()? else {
            eof = true;
            if messages.send(Message::Eof { generation }).is_err() {
                return Ok(());
            }
            continue;
        };
        let frame = pieces.video_frame(&picture, generation)?;
        counter.fetch_add(1, Ordering::Relaxed);
        let mut message = Message::Frame(frame);
        loop {
            message = match messages.try_send(message) {
                Ok(()) => break,
                Err(TrySendError::Disconnected(_)) => return Ok(()),
                Err(TrySendError::Full(message)) => message,
            };
            // The player has frames enough. This is the time to get the next
            // piece ready, 1 step at a time: the frame in hand goes out as
            // soon as there is room, so the work never holds the picture up.
            if waiting.news() || !pieces.prepare_step() {
                if messages.send(message).is_err() {
                    return Ok(());
                }
                break;
            }
        }
    }
}

#[cfg(test)]
mod test {
    use std::{
        env::var,
        sync::{
            Arc,
            atomic::{AtomicBool, AtomicU64, Ordering},
            mpsc::{Receiver, Sender, channel, sync_channel},
        },
        time::{Duration, Instant},
    };

    use crate::video::{
        VideoPiece, VideoSource,
        decoder::{
            self, Command, Message, VideoFrame,
            pieces::{Pieces, Waiting, seek_newest},
        },
        source::Interrupt,
        test_fixture,
    };

    struct Thread {
        commands: Sender<Command>,
        messages: Receiver<Message>,
        stop:     Arc<AtomicBool>,
    }

    impl Drop for Thread {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
        }
    }

    /// The decode thread of a player over these pieces.
    fn thread(pieces: impl IntoIterator<Item = VideoPiece>) -> Thread {
        let (commands, command_receiver) = channel();
        let (message_sender, messages) = sync_channel(decoder::QUEUE);
        let stop = Arc::new(AtomicBool::new(false));
        decoder::spawn(
            VideoSource::from_pieces(pieces),
            command_receiver,
            message_sender,
            Arc::new(AtomicU64::new(0)),
            Interrupt::new(&stop),
            true,
        );
        Thread {
            commands,
            messages,
            stop,
        }
    }

    fn ramp(first: u32, end: u32) -> VideoPiece {
        VideoPiece::new(
            test_fixture("ramp.mp4"),
            f64::from(first) / 30.0,
            f64::from(end) / 30.0,
        )
    }

    /// Which frame of the ramp fixture this is, from its luma, see
    /// `reader.rs`.
    fn ramp_index(frame: &VideoFrame) -> i32 {
        let planes = &frame.planes;
        let middle = planes.y[usize::try_from(planes.y_stride).expect("a stride fits usize") * 36 + 64];
        (i32::from(middle) - 16 + 1) / 3
    }

    impl Thread {
        fn next(&self) -> Message {
            self.messages
                .recv_timeout(Duration::from_secs(10))
                .expect("the decode thread answers")
        }

        /// The length the thread reports for the list.
        fn duration(&self) -> f64 {
            match self.next() {
                Message::Info(info) => info.duration,
                Message::Error(err) => panic!("the list does not open: {err}"),
                _ => panic!("the first message is the info"),
            }
        }

        /// The frames of a generation up to the end of the list.
        fn frames(&self, generation: u32) -> Vec<VideoFrame> {
            let mut frames = Vec::new();
            loop {
                match self.next() {
                    Message::Frame(frame) if frame.generation == generation => frames.push(frame),
                    Message::Eof { generation: ended } if ended == generation => return frames,
                    Message::Error(err) => panic!("the list fails: {err}"),
                    _ => {}
                }
            }
        }
    }

    /// Checks that the frames follow one another a thirtieth of a second
    /// apart from `first` on, with none missing and none twice.
    fn assert_no_frame_missing(frames: &[VideoFrame], first: f64) {
        for (count, frame) in frames.iter().enumerate() {
            let expected = first + f64::from(u32::try_from(count).expect("a small count")) / 30.0;
            assert!(
                (frame.pts - expected).abs() < 0.001,
                "frame {count} of the list is at {}, not at {expected}",
                frame.pts
            );
        }
    }

    /// 2 pieces of 1 file with a jump between them, both starting and
    /// ending between 2 keyframes. The frame before the cut is the last
    /// one of the first piece, the frame after it the first one of the
    /// second, and the times run on with no hole.
    #[test]
    fn a_cut_inside_one_file_loses_no_frame() {
        let thread = thread([ramp(10, 20), ramp(41, 50)]);
        let duration = thread.duration();
        assert!((duration - 19.0 / 30.0).abs() < 1e-6, "{duration}");

        let frames = thread.frames(0);
        let seen: Vec<i32> = frames.iter().map(ramp_index).collect();
        let expected: Vec<i32> = (10..20).chain(41..50).collect();
        assert_eq!(seen, expected);
        assert_no_frame_missing(&frames, 0.0);
    }

    /// A piece that goes on where the one before it ended, the cut of a
    /// split with no trim, and one a few frames further on. Both are read
    /// on in the open file.
    #[test]
    fn a_piece_that_goes_on_in_the_same_file_is_read_on() {
        let thread = thread([ramp(6, 15), ramp(15, 24), ramp(27, 30)]);
        thread.duration();
        let frames = thread.frames(0);
        let seen: Vec<i32> = frames.iter().map(ramp_index).collect();
        let expected: Vec<i32> = (6..24).chain(27..30).collect();
        assert_eq!(seen, expected);
        assert_no_frame_missing(&frames, 0.0);
    }

    /// A piece of another file, with another size and frame rate, between 2
    /// pieces of the first file, and a piece that goes back in the file.
    #[test]
    fn pieces_of_two_files_follow_each_other() {
        // The color fixture has 1 frame a second. The piece is half of the
        // time its frame is on screen, and still shows that frame. By the
        // rule for the end of a piece alone it had no frame at all.
        let colors = VideoPiece::new(test_fixture("colors.mp4"), 2.0, 2.5);
        let thread = thread([ramp(50, 53), colors, ramp(3, 6)]);
        let duration = thread.duration();
        assert!((duration - 0.7).abs() < 1e-6, "{duration}");

        let frames = thread.frames(0);
        let sizes: Vec<(u32, u32)> =
            frames.iter().map(|frame| (frame.planes.width, frame.planes.height)).collect();
        let ramp_size = (128, 72);
        assert_eq!(
            sizes,
            [
                ramp_size,
                ramp_size,
                ramp_size,
                (128, 128),
                ramp_size,
                ramp_size,
                ramp_size
            ]
        );
        let indexes: Vec<i32> = frames
            .iter()
            .filter(|frame| frame.planes.height == 72)
            .map(ramp_index)
            .collect();
        assert_eq!(indexes, [50, 51, 52, 3, 4, 5]);
        assert_no_frame_missing(&frames[..3], 0.0);
        assert!((frames[3].pts - 0.1).abs() < 0.001, "{}", frames[3].pts);
        assert_no_frame_missing(&frames[4..], 0.6);
    }

    /// A seek goes to a place of the whole list: the piece that plays then,
    /// at the right frame of its file. A seek to the place of a cut gives
    /// the first frame after the cut.
    #[test]
    fn a_seek_goes_to_a_place_in_the_whole_list() {
        let thread = thread([ramp(10, 20), ramp(41, 50)]);
        thread.duration();
        let seek = |generation: u32, frame: u32| {
            thread
                .commands
                .send(Command::Seek {
                    generation,
                    seconds: f64::from(frame) / 30.0,
                })
                .expect("the decode thread takes commands");
            thread.frames(generation)
        };

        // 12 frames into the list is 2 frames into the second piece.
        let frames = seek(1, 12);
        let ramps: Vec<i32> = frames.iter().map(ramp_index).collect();
        assert_eq!(ramps, (43..50).collect::<Vec<_>>());
        assert_no_frame_missing(&frames, 12.0 / 30.0);

        // Back into the first piece, the second one follows again.
        let frames = seek(2, 7);
        let ramps: Vec<i32> = frames.iter().map(ramp_index).collect();
        assert_eq!(ramps, (17..20).chain(41..50).collect::<Vec<_>>());
        assert_no_frame_missing(&frames, 7.0 / 30.0);

        let frames = seek(3, 10);
        assert_eq!(ramp_index(&frames[0]), 41);
        assert_no_frame_missing(&frames, 10.0 / 30.0);
    }

    fn seek_to_frame(generation: u32, frame: u32) -> Command {
        Command::Seek {
            generation,
            seconds: f64::from(frame) / 30.0,
        }
    }

    /// Runs a test on the whole ramp fixture as a list of 1 piece, opened
    /// with no thread. The number is the frames decoded by then.
    fn with_ramp_list(test: impl FnOnce(&mut Pieces, u64)) {
        let source = VideoSource::from_pieces([ramp(0, 60)]);
        let list = source.piece_list().expect("a list of pieces");
        let stop = Arc::new(AtomicBool::new(false));
        let reads = Interrupt::new(&stop);
        let mut pieces = Pieces::new(list, &reads);
        pieces.start().expect("the list opens");
        let before = pieces.decoded();
        test(&mut pieces, before);
    }

    /// Which frame of the ramp fixture the next picture of the list is.
    fn next_ramp_index(pieces: &mut Pieces) -> i32 {
        let picture = pieces.next_picture().expect("the list decodes").expect("a picture");
        ramp_index(&pieces.video_frame(&picture, 0).expect("the frame converts"))
    }

    /// 20 seeks wait at once, the drag of a slider while a slow seek ran.
    /// Each is 22 frames or more after its keyframe. Only the newest one is
    /// decoded, every seek used to be, 20 times the work for 1 picture.
    #[test]
    fn of_the_seeks_that_wait_only_the_newest_is_decoded() {
        with_ramp_list(|pieces, before| {
            let (commands, receiver) = channel();
            for generation in 1..20 {
                let frame = if generation % 2 == 0 { 55 } else { 25 };
                commands
                    .send(seek_to_frame(generation, frame))
                    .expect("the queue takes commands");
            }
            commands.send(seek_to_frame(20, 52)).expect("the queue takes commands");

            let mut waiting = Waiting::new(&receiver);
            waiting.drain();
            let mut generation = 0;
            assert!(seek_newest(pieces, &mut waiting, &mut generation).expect("the list seeks"));
            assert_eq!(generation, 20);

            // The fixture has a keyframe a second, so 1 seek is 30 frames
            // at most. The 20 of them were 517.
            let decoded = pieces.decoded() - before;
            assert!(decoded <= 30, "{decoded} frames were decoded for 1 picture");
            assert_eq!(next_ramp_index(pieces), 52);
            assert_eq!(next_ramp_index(pieces), 53);
        });
    }

    /// The drag of a slider: a newer seek comes while a seek decodes. The
    /// running seek ends at the first frame it has on the way, from its
    /// keyframe up to its place, and that picture goes out before the
    /// newer seek runs. A seek given up for every newer one showed no
    /// picture until the drag ended. The last seek, with none after it,
    /// lands on its exact frame.
    #[test]
    fn a_running_seek_shows_a_frame_on_the_way_before_a_newer_one() {
        with_ramp_list(|pieces, _| {
            let (commands, receiver) = channel();
            commands.send(seek_to_frame(1, 55)).expect("the queue takes commands");
            let mut waiting = Waiting::new(&receiver);
            waiting.drain();
            // It waits in the queue while seek 1 decodes.
            commands.send(seek_to_frame(2, 25)).expect("the queue takes commands");

            let mut generation = 0;
            assert!(seek_newest(pieces, &mut waiting, &mut generation).expect("the list seeks"));
            assert_eq!(generation, 1);
            // The fixture has a keyframe a second, frame 30 is the one
            // before frame 55.
            let on_the_way = next_ramp_index(pieces);
            assert!(
                (30..55).contains(&on_the_way),
                "frame {on_the_way} is not on the way"
            );
            assert!(waiting.seek.is_some(), "the newer seek still waits");

            waiting.drain();
            assert!(seek_newest(pieces, &mut waiting, &mut generation).expect("the list seeks"));
            assert_eq!(generation, 2);
            assert_eq!(next_ramp_index(pieces), 25);
        });
    }

    /// A stop that waits behind seeks ends the thread with no decode.
    #[test]
    fn a_stop_that_waits_runs_no_seek() {
        with_ramp_list(|pieces, before| {
            let (commands, receiver) = channel();
            commands.send(seek_to_frame(1, 55)).expect("the queue takes commands");
            commands.send(Command::Stop).expect("the queue takes commands");

            let mut waiting = Waiting::new(&receiver);
            waiting.drain();
            let mut generation = 0;
            assert!(!seek_newest(pieces, &mut waiting, &mut generation).expect("nothing runs"));
            assert!(waiting.stop);
            assert_eq!(pieces.decoded(), before);
        });
    }

    /// A seek that runs ends when a newer one comes, long before its frame.
    /// The newer seek then lands on its exact frame. A seek that was given
    /// up with no seek after it still leads to its own frame.
    #[test]
    fn a_seek_gives_up_for_a_newer_one() {
        with_ramp_list(|pieces, before| {
            // Frame 55 is 25 frames after its keyframe. The newer seek
            // comes after 4 steps of the decode.
            let mut asked = 0;
            let mut newer_came = || {
                asked += 1;
                asked == 4
            };
            assert!(!pieces.seek(55.0 / 30.0, &mut newer_came).expect("the list seeks"));
            let decoded = pieces.decoded() - before;
            assert!(
                decoded <= 4,
                "{decoded} frames were decoded before the seek gave up"
            );

            assert!(pieces.seek(40.0 / 30.0, &mut || false).expect("the list seeks"));
            assert_eq!(next_ramp_index(pieces), 40);
            assert_eq!(next_ramp_index(pieces), 41);

            assert!(!pieces.seek(17.0 / 30.0, &mut || true).expect("the list seeks"));
            assert_eq!(next_ramp_index(pieces), 17);
        });
    }

    /// Many seeks sent to a running thread one right after another, the
    /// drag of a slider. The frames of the last seek are the ones of its
    /// place, and every frame after the first of them belongs to it.
    #[test]
    fn the_frames_after_many_seeks_are_those_of_the_last_one() {
        let thread = thread([ramp(10, 20), ramp(41, 50)]);
        thread.duration();
        for generation in 1..40 {
            let frame = if generation % 2 == 0 { 3 } else { 17 };
            thread
                .commands
                .send(seek_to_frame(generation, frame))
                .expect("the decode thread takes commands");
        }
        // 12 frames into the list is 2 frames into the second piece.
        thread
            .commands
            .send(seek_to_frame(40, 12))
            .expect("the decode thread takes commands");

        let mut frames = Vec::new();
        loop {
            match thread.next() {
                Message::Frame(frame) if frame.generation == 40 => frames.push(frame),
                Message::Frame(_) => assert!(frames.is_empty(), "an old frame came after a newer one"),
                Message::Eof { generation: 40 } => break,
                Message::Error(err) => panic!("the list fails: {err}"),
                _ => {}
            }
        }
        let ramps: Vec<i32> = frames.iter().map(ramp_index).collect();
        assert_eq!(ramps, (43..50).collect::<Vec<_>>());
        assert_no_frame_missing(&frames, 12.0 / 30.0);
    }

    /// How many pictures of a blend of 2 real films a second the decode
    /// thread makes when nothing holds it back, each a pair of both films.
    /// It has to be well above the 60 a second a film plays at.
    #[test]
    #[ignore = "needs 2 films of 10 seconds or more in HILEN_TEST_FILMS"]
    fn the_speed_of_a_blend_of_two_films() {
        let films = var("HILEN_TEST_FILMS").expect("HILEN_TEST_FILMS names 2 films");
        let (first, second) = films.split_once(':').expect("2 films with a colon between them");
        let thread = thread([
            VideoPiece::new(first, 2.0, 7.0).with_blend(3.0),
            VideoPiece::new(second, 3.0, 8.0),
        ]);
        thread.duration();
        let (mut single, mut pairs) = ((0_u32, Duration::ZERO), (0_u32, Duration::ZERO));
        let mut slowest = Duration::ZERO;
        let mut last = Instant::now();
        loop {
            match thread.next() {
                Message::Frame(frame) => {
                    let took = last.elapsed();
                    last = Instant::now();
                    let count = if frame.blend.is_some() {
                        slowest = slowest.max(took);
                        &mut pairs
                    } else {
                        &mut single
                    };
                    count.0 += 1;
                    count.1 += took;
                }
                Message::Eof { .. } => break,
                Message::Error(err) => panic!("the films fail: {err}"),
                _ => {}
            }
        }
        let rate = |(count, time): (u32, Duration)| f64::from(count) / time.as_secs_f64();
        println!(
            "{:.0} pictures a second alone, {:.0} pairs a second in the blend, the slowest pair {:.1} ms",
            rate(single),
            rate(pairs),
            slowest.as_secs_f64() * 1000.0
        );
        assert_eq!(pairs.0, 180, "3 seconds of 60 pairs");
        assert!(rate(pairs) > 90.0, "only {:.0} pairs a second", rate(pairs));
    }

    #[test]
    fn a_list_with_a_file_that_is_missing_fails() {
        let missing = VideoPiece::new(test_fixture("no_such_file.mp4"), 0.0, 1.0);
        let thread = thread([ramp(0, 3), missing]);
        thread.duration();
        loop {
            match thread.next() {
                Message::Error(_) => break,
                Message::Eof { .. } => panic!("the list ended with no error"),
                _ => {}
            }
        }
    }
}
