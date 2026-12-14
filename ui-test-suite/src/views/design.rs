use anyhow::{Result, ensure};
use hilen::{
    dispatch::from_main,
    refs::Weak,
    ui::{Label, Setup, ViewSubviews, ViewTest, WeakView, build_design, view},
    ui_test::{check_colors, inject_touches},
};

/// A screen built while the test runs from the Rust lines of a design: a
/// title, a card, a button whose closure renames the title and a switch
/// whose event hides the card.
const DESIGN: &str = r##"self.set_color(Color::hex("#FFFFFF"));
let title = self.add_view::<Label>();
title.set_text("Desk lamp").set_text_size(30).set_text_color(Color::hex("#1C1C1E"));
title.place().t(20).lr(16).h(40);
let card = self.add_view::<Container>();
card.set_color(Color::hex("#E8890C")).set_corner_radius(12);
card.place().anchor(Top, title, 16).lr(16).h(80);
let off = self.add_view::<Button>();
off.set_text("Turn off");
off.place().anchor(Top, card, 16).lr(16).h(48);
off.on_tap(move || title.set_text("Off"));
let switch = self.add_view::<Switch>();
switch.place().anchor(Top, off, 16).l(16).size(50, 30);
switch.selected.val(move |on| card.set_hidden(on));
"##;

/// A line of code whose colors and marked name are byte ranges.
const RUNS: &str = r##"let code = self.add_view::<Label>();
code.set_text("Text Text_with_length(int64_t length) {");
code.set_color_runs([(0..4, Color::hex("#56B6C2")), (5..21, Color::hex("#61AFEF"))]);
code.set_background_runs([(5..=20, Color::hex("#34363D"))]);
"##;

#[view]
struct DesignBuild {
    error: Option<String>,
}

impl Setup for DesignBuild {
    fn setup(mut self: Weak<Self>) {
        let root: WeakView = self;
        self.error = build_design(root, DESIGN).err().map(|error| error.to_string());
    }
}

fn title(view: Weak<DesignBuild>) -> String {
    from_main(move || {
        view.subviews()
            .iter()
            .find_map(|sub| sub.downcast_view::<Label>())
            .map_or_else(String::new, |label| label.text().to_string())
    })
}

/// Builds `RUNS` into `view` and counts the color and the background runs
/// its label of code got.
fn code_runs(view: Weak<DesignBuild>) -> Result<(usize, usize), String> {
    from_main(move || {
        let root: WeakView = view;
        build_design(root, RUNS).map_err(|error| error.to_string())?;
        let code = view
            .subviews()
            .iter()
            .filter_map(|sub| sub.downcast_view::<Label>())
            .find(|label| label.text().starts_with("Text "))
            .ok_or("the label of the code is not there")?;
        Ok((code.color_runs_len(), code.background_runs_len()))
    })
}

impl ViewTest for DesignBuild {
    fn canvas() -> (u32, u32) {
        (400, 300)
    }

    fn perform_test(view: Weak<Self>) -> Result<()> {
        let error = from_main(move || view.error.clone());
        ensure!(error.is_none(), "the design did not build: {error:?}");
        ensure!(title(view) == "Desk lamp");
        check_colors(
            r"
             392    4 - #ffffff
              36   32 - #1d1d1f
             108   32 - #1c1c1e
             132   36 - #1d1d1f
              76   40 - #ffffff
             164   40 - #ffffff
             116   44 - #1c1c1e
              40   48 - #1d1d1f
             160   48 - #1c1c1e
             284   64 - #ffffff
              16  108 - #e8890c
             212  112 - #e8890c
             380  140 - #e8890c
             252  184 - #000000
             152  188 - #000000
             164  192 - #000000
             152  196 - #000000
             204  196 - #010101
             224  200 - #ffffff
             152  204 - #000000
              48  236 - #d0d0d1
              44  248 - #a6a6a7
              64  248 - #d0d0d1
              12  252 - #e8e8e8
              44  252 - #a0a0a1
              44  260 - #a9a9aa
              56  260 - #d0d0d1
              28  264 - #8e8e8f
              32  264 - #8d8d8d
              32  268 - #cccccc
              28  272 - #e9e9e9
             392  292 - #ffffff
            ",
        )?;

        inject_touches("200 196 b\n200 196 e");
        ensure!(
            title(view) == "Off",
            "the closure of the button did not rename the title"
        );

        inject_touches("41 251 b\n41 251 e");
        check_colors(
            r"
             228    4 - #ffffff
             392    4 - #ffffff
              60   28 - #1c1c1e
              40   36 - #ffffff
              56   36 - #1c1c1e
              44   40 - #ffffff
              56   40 - #1c1c1e
              68   40 - #1c1c1e
              48   44 - #1d1d1f
              56   48 - #1c1c1e
              68   48 - #1c1c1e
             252  184 - #000000
             152  188 - #000000
             164  192 - #000000
             184  192 - #000000
             152  196 - #000000
             204  196 - #010101
             224  196 - #ffffff
             224  200 - #ffffff
             152  204 - #000000
              44  236 - #088518
              20  244 - #09921a
              64  248 - #077515
              68  248 - #e7e7e7
              64  252 - #077014
              68  252 - #e2e2e2
              64  260 - #cfcfcf
              68  260 - #e9e9e9
              28  264 - #09921a
              48  268 - #cdcdcd
              52  268 - #cccccc
             392  292 - #ffffff
            ",
        )?;

        let (loop_error, type_error) = from_main(move || {
            let root: WeakView = view;
            (
                build_design(root, "let a = 1;\nfor i in 0..2 {}").err(),
                build_design(root, "self.add_view::<Nope>();").err(),
            )
        });
        ensure!(loop_error.is_some_and(|error| error.line == 2));
        ensure!(type_error.is_some_and(|error| error.message.contains("Nope")));

        let runs = code_runs(view);
        ensure!(runs == Ok((2, 1)), "the runs of the code: {runs:?}");
        Ok(())
    }
}
