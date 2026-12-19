use super::{BAR_INSET, BAR_MIN_LENGTH, BAR_WIDTH, ScrollView};
use crate::ui::{View, ViewData, ViewFrame};

impl ScrollView {
    pub(super) fn update_bar(&mut self) {
        let height = self.height();
        let content = self.content.content_size.height;

        if self.hidden_bars.vertical || content <= height || height <= 0.0 {
            self.bar.set_hidden(true);
            return;
        }

        let (track, length) = Self::bar_track(height, content, 0.0);
        let offset = -self.content.__base_view().__content_offset;
        let y = BAR_INSET + (track - length) * offset / (content - height);

        self.bar.set_hidden(false);
        self.bar.set_frame((self.width() - BAR_WIDTH - BAR_INSET, y, BAR_WIDTH, length));
    }

    fn bar_track(side: f32, content: f32, corner: f32) -> (f32, f32) {
        let track = side - BAR_INSET * 2.0 - corner;
        let length = (track * side / content).max(BAR_MIN_LENGTH).min(track);
        (track, length)
    }

    fn bar_corner(&self) -> f32 {
        if self.bar.is_hidden() {
            0.0
        } else {
            BAR_WIDTH + BAR_INSET
        }
    }

    pub(super) fn drag_bar(&mut self, top: f32) {
        let height = self.height();
        let content = self.content.content_size.height;
        if content <= height {
            return;
        }
        let (track, length) = Self::bar_track(height, content, 0.0);
        let travel = track - length;
        if travel <= 0.0 {
            return;
        }

        let target = -(top - BAR_INSET) / travel * (content - height);
        let current = self.content.__base_view().__content_offset;
        self.inertia = 0.0;
        self.on_scroll(target - current);
    }

    pub(super) fn drag_bar_x(&mut self, left: f32) {
        let width = self.width();
        let range = self.range_x();
        if range <= 0.0 {
            return;
        }
        let (track, length) = Self::bar_track(width, width + range, self.bar_corner());
        let travel = track - length;
        if travel <= 0.0 {
            return;
        }

        let target = -(left - BAR_INSET) / travel * range;
        self.inertia_x = 0.0;
        self.scroll_x(target - self.offset_x);
    }

    pub(super) fn update_bar_x(&mut self) {
        let width = self.width();
        let range = self.range_x();

        if self.hidden_bars.horizontal || range <= 0.0 || width <= 0.0 {
            self.bar_x.set_hidden(true);
            return;
        }

        let (track, length) = Self::bar_track(width, width + range, self.bar_corner());
        let x = BAR_INSET + (track - length) * -self.offset_x / range;

        self.bar_x.set_hidden(false);
        self.bar_x
            .set_frame((x, self.height() - BAR_WIDTH - BAR_INSET, length, BAR_WIDTH));
    }
}
