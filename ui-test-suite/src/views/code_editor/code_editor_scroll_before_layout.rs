use std::fmt::Write;

use anyhow::{Result, ensure};
use hilen::{
    dispatch::{from_main, wait_for_next_frame},
    refs::Weak,
    ui::{CodeEditor, Label, Setup, ViewData, ViewSubviews, ViewTest, WHITE, view},
    ui_test::checkpoint,
};

use super::common::status_style;

/// The lines of each editor.
const LINES: usize = 200;
/// The scroll top the app asks of each new editor, in points.
const ASKED: f32 = 600.0;

/// An app makes a code editor and scrolls it in the same call, before the
/// editor had a frame, the way an editor opened next to another one
/// follows its scroll. The editor has no height then, and it scrolls to
/// the asked place when it gets one. A new text after the ask starts at
/// the top.
#[view]
struct CodeEditorScrollBeforeLayout {
    #[init]
    left_name:  Label,
    right_name: Label,
    status:     Label,
}

impl Setup for CodeEditorScrollBeforeLayout {
    fn setup(self: Weak<Self>) {
        self.set_color(WHITE);
        self.left_name.set_text("scrolled when made").set_text_size(14);
        self.left_name.place().t(10).l(10).w(285).h(24);
        self.right_name.set_text("scrolled, then a new text").set_text_size(14);
        self.right_name.place().t(10).r(10).w(285).h(24);
        status_style(self.status);
        self.status.place().t(400).lr(10).b(10);
    }
}

fn text(first: &str) -> String {
    let mut text = String::new();
    for line in 1..=LINES {
        writeln!(text, "{first} {line}").expect("a string takes the line");
    }
    text
}

impl ViewTest for CodeEditorScrollBeforeLayout {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        let (left, right) = from_main(move || {
            let left = view.add_view::<CodeEditor>();
            left.place().t(40).l(10).w(285).h(340);
            left.set_text(&text("line"));
            left.set_scroll_top(ASKED);
            let right = view.add_view::<CodeEditor>();
            right.place().t(40).r(10).w(285).h(340);
            right.set_text(&text("old"));
            right.set_scroll_top(ASKED);
            right.set_text(&text("new"));
            view.status.set_text(
                "both editors were made and scrolled before their first frame, the right one got a new text after",
            );
            (left, right)
        });
        wait_for_next_frame();
        let (left_top, right_top) = from_main(move || (left.scroll_top(), right.scroll_top()));
        ensure!(
            left_top.to_bits() == ASKED.to_bits(),
            "the editor scrolled before its first frame is at {left_top}, not at {ASKED}"
        );
        ensure!(
            right_top == 0.0,
            "the editor with a new text after the scroll is at {right_top}"
        );
        checkpoint("the left one is scrolled down, the right one with its new text at the top")?;
        Ok(())
    }
}
