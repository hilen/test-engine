use std::fmt::Write;

use anyhow::{Result, ensure};
use hilen::{
    dispatch::{from_main, wait_for_next_frame},
    refs::Weak,
    ui::{CodeEditor, CodePos, Label, Setup, UIManager, ViewData, ViewFrame, ViewTest, WHITE, view},
    ui_test::{checkpoint, inject_scroll, inject_touches},
};

use super::common::status_style;

/// The lines of each editor.
const LINES: usize = 200;

/// 2 code editors side by side, the right one follows the scroll of the
/// left one through `scrolled` and `set_scroll_top`, the way an app keeps
/// 2 texts it compares in step. The wheel scrolls the left one, a
/// `set_scroll_top` of the app tells nothing, and a cursor that goes off
/// the screen scrolls and tells it.
#[view]
struct CodeEditorScrollPlace {
    told: usize,

    #[init]
    left_name:  Label,
    right_name: Label,
    left:       CodeEditor,
    right:      CodeEditor,
    status:     Label,
}

impl Setup for CodeEditorScrollPlace {
    fn setup(mut self: Weak<Self>) {
        self.set_color(WHITE);
        let mut text = String::new();
        for line in 1..=LINES {
            writeln!(text, "line {line} of the text").expect("a string takes the line");
        }
        self.left_name.set_text("left, the wheel scrolls it").set_text_size(14);
        self.left_name.place().t(10).l(10).w(285).h(24);
        self.right_name.set_text("right, it follows").set_text_size(14);
        self.right_name.place().t(10).r(10).w(285).h(24);
        self.left.place().t(40).l(10).w(285).h(340);
        self.right.place().t(40).r(10).w(285).h(340);
        self.left.set_text(&text);
        self.right.set_text(&text);
        self.left.scrolled.val(move |top| {
            self.told += 1;
            self.right.set_scroll_top(top);
        });
        status_style(self.status);
        self.status.place().t(400).lr(10).b(10);
    }
}

impl ViewTest for CodeEditorScrollPlace {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        from_main(|| UIManager::set_drag_scrolling(false));
        wait_for_next_frame();
        let (x, y) = from_main(move || {
            view.status.set_text("both editors at the top");
            let frame = view.left.absolute_frame();
            (frame.x() + 100.0, frame.y() + 100.0)
        });
        checkpoint("both editors at the top")?;

        // A tap puts the pointer over the left editor, the wheel goes there.
        inject_touches(format!("{x} {y} b\n{x} {y} e"));
        inject_scroll(-300);
        wait_for_next_frame();
        let (told, left, right, left_y, right_y) = from_main(move || {
            view.status
                .set_text("the wheel scrolled the left one down, the right one is at the same place");
            (
                view.told,
                view.left.scroll_top(),
                view.right.scroll_top(),
                view.left.line_y(20),
                view.right.line_y(20),
            )
        });
        ensure!(left > 0.0, "the wheel left the left editor at {left}");
        ensure!(told > 0, "the wheel told no scroll");
        ensure!(
            right.to_bits() == left.to_bits(),
            "the right editor is at {right}, the left one at {left}"
        );
        ensure!(
            left_y.to_bits() == right_y.to_bits(),
            "line 21 is at {left_y} left and at {right_y} right"
        );
        checkpoint("the wheel scrolled the left one, the right one follows")?;

        let (after, left, right) = from_main(move || {
            view.left.set_scroll_top(0.0);
            view.status
                .set_text("the app put the left one at the top, the right one stays down");
            (view.told, view.left.scroll_top(), view.right.scroll_top())
        });
        wait_for_next_frame();
        ensure!(after == told, "set_scroll_top told {} scrolls", after - told);
        ensure!(
            left == 0.0,
            "the left editor is at {left} after set_scroll_top(0)"
        );
        ensure!(right > 0.0, "the right editor moved to {right} with no event");
        checkpoint("the app put the left one at the top, the right one stays down")?;

        let (last, left, right) = from_main(move || {
            view.left.set_cursor(CodePos::new(150, 0));
            view.status.set_text("the cursor went to line 151, both scrolled there");
            (view.told, view.left.scroll_top(), view.right.scroll_top())
        });
        wait_for_next_frame();
        ensure!(last == after + 1, "the cursor move told {} scrolls", last - after);
        ensure!(left > 0.0, "the cursor on line 151 left the editor at {left}");
        ensure!(
            right.to_bits() == left.to_bits(),
            "the right editor is at {right}, the left one at {left}"
        );
        checkpoint("the cursor went to line 151, both scrolled there")?;
        Ok(())
    }
}
