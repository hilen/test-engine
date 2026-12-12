//! The icons in the gutter of a `CodeEditor`, right of the line numbers:
//! a button on a line that the app can press, like the run button of a
//! `main` or of a test.

use super::view::CodeEditor;
use crate::{
    deps::refs::weak_from_ref,
    gm::{ToF32, flat::Point},
    ui::{ToLabel, UIColor, ViewFrame},
};

/// The side of an icon for each point of the text size, so the triangle
/// in the box of a Lucide `play` is about as high as a capital letter.
const SIDE_PER_TEXT_SIZE: f32 = 8.0 / 7.0;
/// Room on each side of an icon inside its button. With the 16 points of
/// an icon at the text size 14 the button is 24 wide, what a pointer needs.
const ICON_PADDING: f32 = 4.0;

/// An icon in the gutter of a line, see `CodeEditor::set_gutter_icon`.
#[derive(Debug, Clone, PartialEq)]
pub struct GutterIcon {
    /// The name of a black SVG of `assets/images`, like a Lucide icon.
    pub image:   String,
    /// The color the icon is drawn in.
    pub color:   UIColor,
    /// What the icon does, like `Run`. It shows when the pointer rests on
    /// the icon, and a screen reader reads it.
    pub tooltip: String,
}

impl GutterIcon {
    pub fn new(image: impl ToLabel, color: impl Into<UIColor>, tooltip: impl ToLabel) -> Self {
        Self {
            image:   image.to_label(),
            color:   color.into(),
            tooltip: tooltip.to_label(),
        }
    }
}

/// When the gutter has the room for icons.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum KeepRoom {
    /// Only while a line has an icon.
    #[default]
    WithIcons,
    /// Also while no line has one, see `set_gutter_icon_room`.
    Always,
}

/// The room the gutter has for icons, between the numbers and the code.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct IconRoom {
    /// The width of the button of an icon, 0 with no room.
    pub width: f32,
    /// The side of an icon.
    pub side:  f32,
}

impl IconRoom {
    /// The room of `editor`, whose longest number ends at `number_end`.
    /// The button starts right there, so the gap from the digits to the
    /// icon is the padding of the button.
    pub(super) fn of(editor: &CodeEditor, number_end: f32) -> Self {
        let has_room =
            editor.icon_room == KeepRoom::Always || editor.decor.iter().any(|decor| decor.icon.is_some());
        if !has_room {
            return Self::default();
        }
        let side = (editor.style().text_size * SIDE_PER_TEXT_SIZE).round();
        // The button ends on a whole point, so the edge of the gutter does.
        let width = (number_end + side + ICON_PADDING * 2.0).ceil() - number_end;
        Self { width, side }
    }
}

#[ui_proc::design_calls]
impl CodeEditor {
    /// Shows an icon in the gutter of `line`, right of its number, as a
    /// button: it has a ground under the pointer and `gutter_icon_pressed`
    /// fires on a press. The gutter gets wider by the room for it on every
    /// line. An icon moves with its line when lines are added or taken
    /// out above it, and stays on a line the user changes.
    pub fn set_gutter_icon(&self, line: usize, icon: GutterIcon) {
        let mut this = weak_from_ref(self);
        if let Some(decor) = this.decor.get_mut(line) {
            decor.icon = Some(icon);
            this.refresh_columns();
        }
    }

    /// The icon in the gutter of `line`.
    pub fn gutter_icon(&self, line: usize) -> Option<&GutterIcon> {
        self.decor.get(line)?.icon.as_ref()
    }

    pub fn clear_gutter_icon(&mut self, line: usize) {
        if let Some(decor) = self.decor.get_mut(line) {
            decor.icon = None;
            self.refresh_columns();
        }
    }

    /// Takes the icons off every line.
    pub fn clear_gutter_icons(&mut self) {
        for decor in &mut self.decor {
            decor.icon = None;
        }
        self.refresh_columns();
    }

    /// With `true` the gutter keeps the room for icons also while no line
    /// has one, so the code does not move sideways when an icon comes or
    /// goes. For a file of a language whose lines can get one. Off by
    /// default, the room is there only while a line has an icon.
    pub fn set_gutter_icon_room(&self, room: bool) -> &Self {
        let mut this = weak_from_ref(self);
        this.icon_room = if room {
            KeepRoom::Always
        } else {
            KeepRoom::WithIcons
        };
        this.refresh_columns();
        self
    }

    /// Shows other numbers in the gutter, like the lines of another text
    /// that these lines came from: the number of each line from the first,
    /// `None` for a line with no number. A line past the list has none.
    /// The numbers stay on their lines, a change of the text does not move
    /// them. An empty list brings the own numbers back.
    pub fn set_line_numbers(&self, numbers: impl IntoIterator<Item = Option<usize>>) {
        let mut this = weak_from_ref(self);
        this.numbers = numbers.into_iter().collect();
        this.refresh_columns();
    }

    pub fn line_numbers(&self) -> &[Option<usize>] {
        &self.numbers
    }

    /// The number the gutter shows for the line at `index`.
    pub(super) fn number_of(&self, index: usize) -> Option<usize> {
        if self.numbers.is_empty() {
            return Some(index + 1);
        }
        self.numbers.get(index).copied().flatten()
    }

    /// The biggest number the gutter shows, which sets its width.
    pub(super) fn widest_number(&self) -> usize {
        if self.numbers.is_empty() {
            return self.text.line_count();
        }
        self.numbers.iter().flatten().copied().max().unwrap_or(0)
    }

    /// The middle of the icon in the gutter of `line`, in the points of
    /// the editor. `None` for a line with no icon. For a test that
    /// presses it.
    pub fn gutter_icon_point(&self, line: usize) -> Option<Point> {
        self.gutter_icon(line)?;
        let row = self.line_height();
        let top = line.to_f32() * row + self.table.content_offset() + self.table.y();
        let x = self.columns.icon_x + self.columns.icon_width / 2.0;
        Some(Point::new(x, top + row / 2.0))
    }
}
