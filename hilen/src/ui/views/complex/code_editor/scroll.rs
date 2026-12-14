//! How far a `CodeEditor` is scrolled: the scroll top the app sets, the
//! one `scrolled` tells, and the scroll that brings the cursor on screen.

use super::{
    text::CodePos,
    view::{BAR_ROOM, CodeEditor},
};
use crate::{deps::refs::weak_from_ref, ui::ViewFrame};

#[ui_proc::design_calls]
impl CodeEditor {
    /// Scrolls `line` to the top, or as near as the end allows.
    pub fn scroll_to_line(&mut self, line: usize) {
        self.table.scroll_to_row(line);
        self.scroll_moved();
    }

    /// How far the code is scrolled down, in points from its top.
    pub fn scroll_top(&self) -> f32 {
        -self.table.content_offset()
    }

    /// Scrolls the code so `top` points of it are above the editor, as
    /// far as its end allows. Fires no `scrolled`. An editor with no
    /// height yet, like one made in the same frame, scrolls there when it
    /// gets its height, unless a new text comes first.
    pub fn set_scroll_top(&self, top: f32) {
        let mut this = weak_from_ref(self);
        this.asked_top = (this.table.height() <= 0.0).then_some(top);
        this.table.set_content_offset(-top);
        this.told_top = this.scroll_top();
    }
}

impl CodeEditor {
    /// Scrolls to the top the app set while the editor had no height,
    /// once its rows are laid out.
    pub(super) fn take_asked_top(&mut self) {
        if self.table.height() <= 0.0 {
            return;
        }
        let Some(top) = self.asked_top.take() else {
            return;
        };
        self.table.set_content_offset(-top);
        self.told_top = self.scroll_top();
    }

    /// Tells `scrolled` when the scroll top is another one than it told
    /// last.
    pub(super) fn scroll_moved(&mut self) {
        let top = self.scroll_top();
        if top.to_bits() != self.told_top.to_bits() {
            self.told_top = top;
            self.scrolled.trigger(top);
        }
    }

    /// Scrolls so the line and the column of the cursor are on screen.
    pub(super) fn scroll_to_cursor(&mut self) {
        let cursor = self.text.cursor();
        self.reveal(cursor, cursor);
    }

    /// Scrolls so the line of `from` and the text from `from` to `to` on
    /// it are on screen, `from` first when both do not fit.
    pub(super) fn reveal(&mut self, from: CodePos, to: CodePos) {
        let height = self.table.height() - BAR_ROOM;
        let width = self.table.width() - BAR_ROOM;
        if height <= 0.0 || width <= 0.0 {
            return;
        }
        let row = self.columns.row_height;
        let top = self.line_top(from.line);
        let shown_top = -self.table.content_offset();
        if top < shown_top {
            self.table.set_content_offset(-top);
        } else if top + row > shown_top + height {
            self.table.set_content_offset(height - top - row);
        }
        self.scroll_moved();

        let x = self.x_of(from);
        let end = if to.line == from.line { self.x_of(to) } else { x };
        let room = (width - self.columns.text_x - self.columns.char_width).max(0.0);
        let shown_left = -self.table.content_offset_x();
        let left = if x < shown_left {
            x
        } else if end > shown_left + room {
            (end - room).min(x)
        } else {
            return;
        };
        self.table.set_content_offset_x(-left);
    }
}
