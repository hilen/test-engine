use anyhow::{Result, ensure};
use hilen::{
    dispatch::{from_main, wait_for_next_frame},
    refs::Weak,
    ui::{Color, Container, Rect, Setup, ViewData, ViewFrame, ViewSubviews, ViewTest, view},
    ui_test::{check_colors, checkpoint},
};

const PAGE: Color = Color::hex("#F2F4F7");
const PILLS: [Color; 4] = [
    Color::hex("#E07A5F"),
    Color::hex("#3D405B"),
    Color::hex("#81B29A"),
    Color::hex("#F2CC8F"),
];
const PILL: f32 = 100.0;
const PILL_HEIGHT: f32 = 30.0;
const GAP: f32 = 8.0;

/// A row of 4 pills 100 wide that hides what does not fit whole: all 4 in
/// a row 440 wide, 3 in 330, 1 in 200. A pill the app hid stays hidden when
/// the row grows again, and the pills after it close the gap.
#[view]
struct RowHidesOverflow {
    pills: Vec<Weak<Container>>,

    #[init]
    holder: Container,
}

impl Setup for RowHidesOverflow {
    fn setup(mut self: Weak<Self>) {
        self.set_color(PAGE);
        self.holder.place().t(40).l(20).w(440).h(PILL_HEIGHT);
        let row = self.holder.add_view::<Container>();
        row.place().t(0).l(0).r(0).stack_hor().all(GAP).hide_overflow();
        for color in PILLS {
            let pill = row.add_view::<Container>();
            pill.set_color(color).set_corner_radius(PILL_HEIGHT / 2.0);
            pill.place().w(PILL).h(PILL_HEIGHT);
            self.pills.push(pill);
        }
    }
}

impl ViewTest for RowHidesOverflow {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        settle();
        check_row(view, &[0, 1, 2, 3])?;
        check_colors(ALL)?;
        checkpoint("440 wide: all 4 pills")?;

        set_width(view, 330.0);
        check_row(view, &[0, 1, 2])?;
        check_colors(THREE)?;
        checkpoint("330 wide: the 4th pill does not fit whole and is hidden")?;

        set_width(view, 200.0);
        check_row(view, &[0])?;
        check_colors(ONE)?;
        checkpoint("200 wide: only the 1st pill")?;

        from_main(move || {
            view.pills[1].set_hidden(true);
        });
        set_width(view, 440.0);
        check_row(view, &[0, 2, 3])?;
        check_colors(APP_HID)?;
        checkpoint("440 wide: the 2nd pill the app hid stays hidden, the 3rd and 4th come back")?;

        from_main(move || {
            view.pills[1].set_hidden(false);
        });
        settle();
        check_row(view, &[0, 1, 2, 3])?;
        check_colors(ALL)?;
        checkpoint("440 wide: all 4 pills again")?;

        Ok(())
    }
}

fn set_width(view: Weak<RowHidesOverflow>, width: f32) {
    from_main(move || {
        view.holder.place().w(width);
    });
    settle();
}

/// The pills of `shown` stand left to right from the start of the row and
/// every other pill is hidden.
fn check_row(view: Weak<RowHidesOverflow>, shown: &'static [usize]) -> Result<()> {
    from_main(move || {
        let mut x = 0.0;
        for (index, pill) in view.pills.iter().enumerate() {
            let number = index + 1;
            let visible = shown.contains(&index);
            ensure!(
                pill.is_hidden() != visible,
                "pill {number} hidden {}, the shown ones are {shown:?}",
                pill.is_hidden()
            );
            if visible {
                let frame = *pill.frame();
                let expected = Rect::from((x, 0.0, PILL, PILL_HEIGHT));
                ensure!(
                    frame == expected,
                    "pill {number} at {frame:?}, not at {expected:?}"
                );
                x += PILL + GAP;
            }
        }
        Ok(())
    })
}

fn settle() {
    for _ in 0..4 {
        wait_for_next_frame();
    }
}

const ALL: &str = r"
              56   40 - #e07a5f
              88   40 - #e07a5f
             144   40 - #3d405b
             172   40 - #3d405b
             204   40 - #3d405b
             256   40 - #81b29a
             300   40 - #81b29a
             364   40 - #f2cc8f
             408   40 - #f2cc8f
              24   48 - #e07a5f
             332   48 - #81b29a
             116   60 - #e07a5f
             224   60 - #3d405b
             440   60 - #f2cc8f
              92   64 - #e07a5f
              40   68 - #e07a5f
              68   68 - #e07a5f
             152   68 - #3d405b
             192   68 - #3d405b
             252   68 - #81b29a
             280   68 - #81b29a
             312   68 - #81b29a
             356   68 - #f2cc8f
             384   68 - #f2cc8f
             412   68 - #f2cc8f
             300  300 - #f2f4f7
             592  304 - #f2f4f7
              20  328 - #f2f4f7
             444  444 - #f2f4f7
               4  592 - #f2f4f7
             300  592 - #f2f4f7
             592  592 - #f2f4f7
";

const THREE: &str = r"
             540    4 - #f2f4f7
              56   40 - #e07a5f
              88   40 - #e07a5f
             144   40 - #3d405b
             172   40 - #3d405b
             204   40 - #3d405b
             256   40 - #81b29a
             300   40 - #81b29a
             108   44 - #e07a5f
              24   48 - #e07a5f
             188   48 - #3d405b
             276   48 - #81b29a
             332   48 - #81b29a
             116   60 - #e07a5f
             224   60 - #3d405b
             296   60 - #81b29a
              92   64 - #e07a5f
             172   64 - #3d405b
              40   68 - #e07a5f
              68   68 - #e07a5f
             152   68 - #3d405b
             192   68 - #3d405b
             252   68 - #81b29a
             280   68 - #81b29a
             312   68 - #81b29a
             592  208 - #f2f4f7
             300  300 - #f2f4f7
              20  328 - #f2f4f7
             492  400 - #f2f4f7
               4  592 - #f2f4f7
             300  592 - #f2f4f7
             592  592 - #f2f4f7
";

const ONE: &str = r"
             592    4 - #f2f4f7
              56   40 - #e07a5f
              88   40 - #e07a5f
              40   44 - #e07a5f
             108   44 - #e07a5f
              24   48 - #e07a5f
              72   48 - #e07a5f
              96   52 - #e07a5f
             356   52 - #f2f4f7
              36   56 - #e07a5f
              52   56 - #e07a5f
              80   60 - #e07a5f
             116   60 - #e07a5f
              92   64 - #e07a5f
              40   68 - #e07a5f
              56   68 - #e07a5f
              68   68 - #e07a5f
             104   68 - #e07a5f
             588  152 - #f2f4f7
             448  200 - #f2f4f7
             144  228 - #f2f4f7
             300  300 - #f2f4f7
             592  300 - #f2f4f7
               4  328 - #f2f4f7
             296  444 - #f2f4f7
             444  444 - #f2f4f7
             588  448 - #f2f4f7
             152  460 - #f2f4f7
             448  588 - #f2f4f7
               4  592 - #f2f4f7
             300  592 - #f2f4f7
             592  592 - #f2f4f7
";

const APP_HID: &str = r"
             540    4 - #f2f4f7
              56   40 - #e07a5f
              88   40 - #e07a5f
             144   40 - #81b29a
             172   40 - #81b29a
             204   40 - #81b29a
             256   40 - #f2cc8f
             300   40 - #f2cc8f
             108   44 - #e07a5f
              24   48 - #e07a5f
             188   48 - #81b29a
             276   48 - #f2cc8f
             332   48 - #f2cc8f
             116   60 - #e07a5f
             224   60 - #81b29a
             296   60 - #f2cc8f
              92   64 - #e07a5f
             172   64 - #81b29a
              40   68 - #e07a5f
              68   68 - #e07a5f
             152   68 - #81b29a
             192   68 - #81b29a
             252   68 - #f2cc8f
             280   68 - #f2cc8f
             312   68 - #f2cc8f
             592  208 - #f2f4f7
             300  300 - #f2f4f7
              20  328 - #f2f4f7
             492  400 - #f2f4f7
               4  592 - #f2f4f7
             300  592 - #f2f4f7
             592  592 - #f2f4f7
";
