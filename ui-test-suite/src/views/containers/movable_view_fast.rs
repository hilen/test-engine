use anyhow::{Result, ensure};
use hilen::{
    dispatch::{from_main, wait_for_next_frame},
    refs::Weak,
    ui::{
        Color, Container, Label, MovableView, Rect, Setup, TextAlignment, ViewData, ViewFrame, ViewSubviews,
        ViewTest, view,
    },
    ui_test::{checkpoint, inject_touches},
};

/// A fast mouse sends several moves before the next frame. `inject_touches`
/// sends a whole drag in 1 frame, so each drag here is such a mouse. The
/// panel has to end where the pointer does, each move added the whole way
/// again and threw it several times as far.
#[view]
struct MovableViewFast {
    #[init]
    status:  Label,
    movable: MovableView<Container>,
}

impl Setup for MovableViewFast {
    fn setup(self: Weak<Self>) {
        self.status.set_text("the panel at its start").set_text_size(18);
        self.status.set_alignment(TextAlignment::Center);
        self.status.place().lrb(0).h(40);

        self.movable.set_title("bar");
        self.movable.set_frame((100, 60, 300, 300));
        self.movable.target_view.set_color(Color::rgb(0.75, 0.85, 1.0));
        let corner = self.movable.target_view.add_view::<Label>();
        corner.set_text("corner").set_text_size(16);
        corner.place().b(4).r(34).size(90, 20);
    }
}

/// A drag from `from` through 8 moves to `to`, all in 1 frame.
fn drag(from: (f32, f32), to: (f32, f32)) {
    let mut touches = format!("{} {} b\n", from.0, from.1);
    for step in 1..=8_u8 {
        let share = f32::from(step) / 8.0;
        let (x, y) = (from.0 + (to.0 - from.0) * share, from.1 + (to.1 - from.1) * share);
        touches += &format!("{x} {y} m\n");
    }
    touches += &format!("{} {} e", to.0, to.1);
    inject_touches(touches);
    wait_for_next_frame();
}

fn check(view: Weak<MovableViewFast>, what: &str, wanted: Rect) -> Result<()> {
    let frame = from_main(move || *view.movable.frame());
    let off = [
        frame.x() - wanted.x(),
        frame.y() - wanted.y(),
        frame.width() - wanted.width(),
        frame.height() - wanted.height(),
    ];
    ensure!(
        off.iter().all(|off| off.abs() < 0.5),
        "{what}: the panel is at {frame:?}, not at {wanted:?}"
    );
    let text = what.to_string();
    from_main(move || {
        view.status.set_text(text);
    });
    checkpoint(what)
}

impl ViewTest for MovableViewFast {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        drag((200.0, 80.0), (160.0, 120.0));
        check(
            view,
            "the bar moved it left and down by 40",
            Rect::new(60.0, 100.0, 300.0, 300.0),
        )?;

        drag((350.0, 390.0), (450.0, 440.0));
        check(
            view,
            "the corner made it 100 wider and 50 higher",
            Rect::new(60.0, 100.0, 400.0, 350.0),
        )?;

        // Past the smallest size and back in 1 drag, the corner is under the
        // pointer again.
        inject_touches("450 440 b\n100 130 m\n80 110 m\n350 390 m\n350 390 e");
        wait_for_next_frame();
        check(
            view,
            "the corner came back from the smallest size",
            Rect::new(60.0, 100.0, 300.0, 300.0),
        )
    }
}
