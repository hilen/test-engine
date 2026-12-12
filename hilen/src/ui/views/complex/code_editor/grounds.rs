//! The colors behind whole lines of a `CodeEditor`: the highlight, and the
//! grounds of ranges of lines that an app sets, like the lines a comparison
//! of 2 texts joins.

use std::ops::Range;

use super::view::CodeEditor;
use crate::{deps::refs::weak_from_ref, ui::UIColor};

/// The lines of `set_line_grounds`, and whether they fill the gutter too.
#[derive(Debug, Default)]
pub(super) struct LineGrounds {
    ranges:    Vec<(Range<usize>, UIColor)>,
    in_gutter: bool,
}

#[ui_proc::design_calls]
impl CodeEditor {
    /// Lights the lines of `lines` with the highlight color, like the
    /// lines of a part picked in a 3D view. `None` lights none.
    pub fn set_highlight(&self, lines: Option<Range<usize>>) {
        let mut this = weak_from_ref(self);
        this.highlight = lines;
        this.refresh();
    }

    pub fn highlight(&self) -> Option<Range<usize>> {
        self.highlight.clone()
    }

    /// Paints whole lines on colors of their own, each range of lines with
    /// its color, like the lines a comparison of 2 texts joins. A line in
    /// 2 ranges takes the first. A mark paints over them, they paint over
    /// the highlight. An empty list takes them all off.
    pub fn set_line_grounds(&self, grounds: impl IntoIterator<Item = (Range<usize>, UIColor)>) {
        let mut this = weak_from_ref(self);
        this.grounds.ranges = grounds.into_iter().collect();
        this.refresh();
    }

    pub fn line_grounds(&self) -> &[(Range<usize>, UIColor)] {
        &self.grounds.ranges
    }

    /// With `true` the grounds of `set_line_grounds` also fill the gutter of
    /// their lines, so a band that comes in from beside the editor runs on
    /// to the code. Off by default, the gutter keeps its own color.
    pub fn set_grounds_in_gutter(&self, in_gutter: bool) -> &Self {
        let mut this = weak_from_ref(self);
        this.grounds.in_gutter = in_gutter;
        this.refresh();
        self
    }

    pub fn grounds_in_gutter(&self) -> bool {
        self.grounds.in_gutter
    }

    /// The color behind the line at `index`: of its range of
    /// `set_line_grounds`, else of the highlight.
    pub(super) fn ground_of(&self, index: usize) -> Option<UIColor> {
        self.line_ground(index).or_else(|| {
            self.highlight
                .as_ref()
                .is_some_and(|lines| lines.contains(&index))
                .then_some(self.style().highlight)
        })
    }

    /// The color of the gutter of the line at `index`, when its ground
    /// fills the gutter too.
    pub(super) fn gutter_ground_of(&self, index: usize) -> Option<UIColor> {
        self.line_ground(index).filter(|_| self.grounds.in_gutter)
    }

    fn line_ground(&self, index: usize) -> Option<UIColor> {
        self.grounds
            .ranges
            .iter()
            .find(|(lines, _)| lines.contains(&index))
            .map(|(_, color)| *color)
    }
}
