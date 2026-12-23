//! Puts the frame that is due on screen, and keeps a blend moving between 2
//! frames.

use log::info;

use crate::{
    deps::refs::Weak,
    image::Image,
    video::player::{Player, Upload},
};

impl Player {
    /// The image to show, when it changed.
    pub(super) fn present(&mut self) -> Option<Weak<Image>> {
        if self.flow.buffering {
            return None;
        }
        self.present_new().or_else(|| {
            // While a seek waits the picture on screen is of the old place.
            let follows = self.upload == Upload::Gpu && !self.queue.seek_pending;
            let seconds = self.position();
            follows.then(|| self.screen.follow(seconds)).flatten()
        })
    }

    /// The image of the next frame when that one is due.
    fn present_new(&mut self) -> Option<Weak<Image>> {
        if !self.playing && self.queue.seek_pending && self.pending.is_empty() {
            let frame = self.queue.scrub.take()?;
            self.queue.shown_generation = frame.generation;
            self.queue.shown = true;
            let seconds = self.position();
            return (self.upload == Upload::Gpu).then(|| self.screen.show(&frame, seconds));
        }
        let front = self.pending.front()?.pts;
        let now = self.position();
        let interval = self.info.as_ref().map_or(0.0, |info| 1.0 / info.frame_rate);
        let slack = interval / 2.0;
        let show = if self.playing {
            front <= now + slack
        } else {
            !self.queue.shown || self.queue.seek_pending
        };
        if !show {
            return None;
        }

        // Late frames make way for the newest due one, they count as dropped.
        while self.playing && self.pending.len() > 1 && self.pending[1].pts <= now + slack {
            self.pending.pop_front();
            self.counters.dropped += 1;
        }
        let frame = self.pending.pop_front()?;
        let image = (self.upload == Upload::Gpu).then(|| self.screen.show(&frame, now));

        if !self.queue.shown {
            info!(
                "video {}: first frame, {} by {} pixels, decoder {}, {}",
                self.source.location(),
                frame.planes.width,
                frame.planes.height,
                self.info.as_ref().map_or("unknown", |info| info.decoder.as_str()),
                if frame.planes.hardware {
                    "hardware"
                } else {
                    "software"
                }
            );
        }
        self.counters.hardware = frame.planes.hardware;
        self.counters.presented += 1;
        self.queue.shown = true;
        self.queue.seek_pending = false;
        self.queue.shown_generation = frame.generation;
        self.queue.scrub = None;
        self.flow.due = frame.pts + interval;
        image
    }
}
