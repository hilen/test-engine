use anyhow::Result;
use hilen::{
    dispatch::from_main,
    refs::Weak,
    ui::{BLUE, Color, GRAY, Label, Setup, SplitHandle, ViewData, ViewTest, view},
    ui_test::{check_colors, inject_touches},
};

const TOP: f32 = 40.0;
const START: f32 = 200.0;
const MIN: f32 = 100.0;
const TEXT: f32 = 16.0;

/// A handle an app puts on a line of its own, here the line between 2
/// columns, and moves itself on `dragged`.
#[view]
struct SplitHandleTest {
    line_x:     f32,
    drag_start: f32,
    drags:      u32,

    #[init]
    status: Label,
    left:   Label,
    right:  Label,
    handle: SplitHandle,
}

impl Setup for SplitHandleTest {
    fn setup(mut self: Weak<Self>) {
        self.line_x = START;
        self.status.set_text_size(TEXT).place().lrt(0).h(TOP);
        self.left
            .set_text("column 1")
            .set_text_size(TEXT)
            .set_color(Color::hex("#F2C4C4"));
        self.right
            .set_text("column 2")
            .set_text_size(TEXT)
            .set_color(Color::hex("#C4D7F2"));
        self.handle.set_colors(GRAY, BLUE);

        self.handle.drag_began.sub(move || {
            self.drag_start = self.line_x;
            self.show("dragging");
        });
        self.handle.dragged.val(move |dx| {
            self.line_x = (self.drag_start + dx).max(MIN);
            self.lay_out();
            self.show("dragging");
        });
        self.handle.drag_ended.sub(move || {
            self.drags += 1;
            self.show("released");
        });

        self.lay_out();
        self.show("not dragged");
    }
}

impl SplitHandleTest {
    fn lay_out(self: Weak<Self>) {
        let x = self.line_x;
        let grab = SplitHandle::grab_width();
        self.left.place().clear().l(0).t(TOP).b(0).w(x);
        self.right.place().clear().l(x).t(TOP).b(0).r(0);
        self.handle.place().clear().l(x - grab / 2.0).w(grab).t(TOP).b(0);
    }

    fn show(self: Weak<Self>, state: &str) {
        self.status.set_text(format!("line at {}, {state}", self.line_x));
    }
}

impl ViewTest for SplitHandleTest {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        let state = move || from_main(move || (view.line_x, view.drags, view.status.text().to_owned()));

        assert_eq!(state(), (200.0, 0, "line at 200, not dragged".to_owned()));
        check_colors(COLORS_START)?;

        // The line follows the drag and lights up while it is held.
        inject_touches(
            "
            200 300 b
            260 300 m
        ",
        );
        assert_eq!(state(), (260.0, 0, "line at 260, dragging".to_owned()));
        check_colors(COLORS_DRAGGING)?;

        // The owner clamps it, and the release lands off the handle.
        inject_touches(
            "
             20 300 m
             20 300 e
        ",
        );
        assert_eq!(state(), (100.0, 1, "line at 100, released".to_owned()));
        check_colors(COLORS_RELEASED)?;

        // A press away from the line drags nothing.
        inject_touches(
            "
            400 300 b
            300 300 m
            300 300 e
        ",
        );
        assert_eq!(state(), (100.0, 1, "line at 100, released".to_owned()));

        Ok(())
    }
}

const COLORS_START: &str = r"
 388    4 - #597c95
  76   16 - #597c95
 180   16 - #000000
  56   20 - #0d1215
  84   20 - #597c95
 128   20 - #597c95
 152   20 - #597c95
 160   20 - #597c95
 180   20 - #000000
  68   24 - #1c272f
 284   36 - #597c95
 488   36 - #597c95
 592   36 - #597c95
   4  164 - #f2c4c4
 200  168 - #bcbcbc
 380  192 - #c4d7f2
 200  244 - #bcbcbc
 516  312 - #c4d7f2
  20  320 - #f2c4c4
  28  320 - #f2c4c4
  44  320 - #000000
 220  320 - #c4d7f2
 228  320 - #c4d7f2
 244  320 - #000000
  96  420 - #f2c4c4
 384  420 - #c4d7f2
 200  464 - #bcbcbc
   4  488 - #f2c4c4
 200  544 - #bcbcbc
 136  592 - #f2c4c4
 376  592 - #c4d7f2
 592  592 - #c4d7f2
";

const COLORS_DRAGGING: &str = r"
 368    4 - #597c95
 484    4 - #597c95
 104   16 - #020203
  56   20 - #0d1215
  84   20 - #597c95
 100   20 - #597c95
 104   20 - #000000
 124   20 - #597c95
 156   20 - #597c95
  68   24 - #1c272f
 144   28 - #597c95
 260   36 - #597c95
 424   36 - #597c95
 592   40 - #c4d7f2
 260  152 - #0000e7
 100  176 - #f2c4c4
 444  212 - #c4d7f2
 260  236 - #0000e7
 584  316 - #c4d7f2
  20  320 - #f2c4c4
  28  320 - #f2c4c4
  44  320 - #000000
 280  320 - #c4d7f2
 288  320 - #c4d7f2
 304  320 - #000000
 128  432 - #f2c4c4
 452  456 - #c4d7f2
 260  476 - #0000e7
   4  496 - #f2c4c4
 260  588 - #0000e7
 152  592 - #f2c4c4
 592  592 - #c4d7f2
";

const COLORS_RELEASED: &str = r"
 372    4 - #597c95
 536    4 - #597c95
  76   16 - #597c95
 112   16 - #020203
  56   20 - #0d1215
  76   20 - #597c95
  84   20 - #597c95
 116   20 - #000000
 152   20 - #597c95
 264   36 - #597c95
 480   36 - #597c95
 592   36 - #597c95
   4  116 - #f2c4c4
 100  168 - #bcbcbc
 296  216 - #c4d7f2
   4  220 - #f2c4c4
 100  244 - #bcbcbc
 452  312 - #c4d7f2
  20  320 - #f2c4c4
  28  320 - #f2c4c4
  44  320 - #000000
 120  320 - #c4d7f2
 128  320 - #c4d7f2
 144  320 - #000000
 592  416 - #c4d7f2
 100  424 - #bcbcbc
   4  464 - #f2c4c4
 100  512 - #bcbcbc
   4  548 - #f2c4c4
 332  548 - #c4d7f2
  72  592 - #f2c4c4
 592  592 - #c4d7f2
";
