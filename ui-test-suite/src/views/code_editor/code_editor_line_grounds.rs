use anyhow::{Result, ensure};
use hilen::{
    dispatch::{from_main, wait_for_next_frame},
    refs::Weak,
    ui::{
        BLACK, CodeEditor, Color, DynamicColor, Label, MarkKind, Setup, Theme, ThemeMode, UIColor, ViewData,
        ViewTest, WHITE, view,
    },
    ui_test::{check_colors, set_record_probe_count},
};

use super::common::{SCAD, color_all, status_style};

const BLUE: UIColor = UIColor::Dynamic(DynamicColor::new(Color::hex("#bfdbfe"), Color::hex("#1e3a5f")));
const GREEN: UIColor = UIColor::Dynamic(DynamicColor::new(Color::hex("#dcfce7"), Color::hex("#14532d")));

/// A code editor with whole lines on colors of their own, the way an app
/// shows the lines a comparison of 2 texts joins: lines 2 to 4 on blue,
/// lines 8 and 9 on green, line 9 with an error mark that paints over the
/// green, and a highlight on lines 6 to 12 that the 2 ranges paint over.
/// Then the same in the dark theme, then with the ranges taken off, where
/// the highlight shows again.
#[view]
struct CodeEditorLineGrounds {
    #[init]
    editor: CodeEditor,
    status: Label,
}

impl Setup for CodeEditorLineGrounds {
    fn setup(self: Weak<Self>) {
        self.set_color(WHITE);
        self.editor.place().t(10).lr(10).h(380);
        self.editor.set_text(SCAD);
        color_all(self.editor);
        self.editor.set_highlight(Some(5..12));
        self.editor.set_line_grounds([(1..4, BLUE), (7..9, GREEN)]);
        self.editor.set_mark_kind(8, MarkKind::Error, "an error over the green");

        status_style(self.status);
        self.status.place().t(400).lr(10).b(10);
    }
}

impl ViewTest for CodeEditorLineGrounds {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        set_record_probe_count(96);
        let grounds = from_main(move || {
            view.status.set_text(
                "light theme: lines 2 to 4 on blue, line 8 on green, line 9 red with an error, \
                 lines 6, 7 and 10 to 12 on the yellow highlight",
            );
            view.editor.line_grounds().to_vec()
        });
        ensure!(
            grounds == vec![(1..4, BLUE), (7..9, GREEN)],
            "the grounds are {grounds:?}"
        );
        wait_for_next_frame();
        check_colors(LIGHT)?;

        from_main(move || {
            Theme::set_mode(ThemeMode::Dark);
            view.set_color(BLACK);
            view.status.set_text_color(WHITE);
            view.status.set_text("the same in the dark theme");
        });
        wait_for_next_frame();
        check_colors(DARK)?;

        let left = from_main(move || {
            view.editor.set_line_grounds([]);
            view.status
                .set_text("the blue and the green are gone, lines 6 to 12 on the highlight, line 9 red");
            view.editor.line_grounds().len()
        });
        ensure!(left == 0, "{left} grounds after they were taken off");
        wait_for_next_frame();
        check_colors(CLEARED)?;

        from_main(|| Theme::set_mode(ThemeMode::System));
        Ok(())
    }
}

/// Recorded with `--record-colors`.
const LIGHT: &str = r"
             592    4 - #ffffff
              80   24 - #6f7881
             112   24 - #6f7881
             168   24 - #747c86
             184   24 - #6f7881
             200   24 - #747c86
             424   32 - #bfdbfe
             196   40 - #bfdbfe
              32   44 - #f6f8fa
              76   44 - #272c33
             312   56 - #bfdbfe
             512   60 - #bfdbfe
              72   84 - #cf222e
              52   88 - #bfdbfe
              80   88 - #cf222e
              84   88 - #bfdbfe
              92   88 - #cf2632
             128   88 - #8251df
             156   88 - #bfdbfe
              52   92 - #bfdbfe
             132   92 - #bfdbfe
             156   92 - #bfdbfe
             244   96 - #bfdbfe
             380   96 - #bfdbfe
             452   96 - #bfdbfe
              88  112 - #8250df
             124  112 - #a17ce7
             144  112 - #8453e0
             580  124 - #fff8c5
             144  128 - #fff8c5
             120  132 - #fff8c5
             180  132 - #282d32
              28  148 - #bbc1c8
             204  152 - #fff8c5
             292  152 - #fff8c5
             124  156 - #a17ad8
             144  156 - #8453df
             168  156 - #8251df
             284  156 - #fff8c5
             364  164 - #dcfce7
             468  168 - #dcfce7
              76  172 - #dcfce7
             204  172 - #dcfce7
             320  172 - #dcfce7
             324  172 - #dcfce7
             152  176 - #dcfce7
             172  176 - #dcfce7
             192  176 - #8251df
             204  176 - #997be1
             284  176 - #525e5d
             316  176 - #dcfce7
             588  176 - #dcfce7
             396  184 - #dcfce7
             540  184 - #dcfce7
              32  196 - #cf2530
             232  196 - #ffebe9
             128  200 - #d02531
             148  200 - #db545d
             156  200 - #db545d
             172  200 - #db545d
             212  200 - #db545d
             240  200 - #d12a35
             268  200 - #db545d
             296  200 - #d02531
              52  220 - #fff8c5
             588  248 - #fff8c5
             420  252 - #fff8c5
              72  264 - #8251df
             100  264 - #fff8c5
             492  264 - #fff8c5
             240  272 - #fff8c5
             352  272 - #fff8c5
             120  284 - #24292f
              56  288 - #24292f
             104  288 - #272c32
             148  288 - #5b5f63
             424  332 - #ffffff
             280  344 - #ffffff
             592  372 - #ffffff
               4  396 - #ffffff
              44  484 - #000000
             236  484 - #2d2d2d
             428  484 - #000000
             136  488 - #ffffff
             188  488 - #000000
             260  488 - #212121
             300  488 - #ffffff
             356  488 - #000000
             388  488 - #ffffff
             452  488 - #000000
             500  488 - #414141
             544  488 - #000000
              60  504 - #ffffff
             100  504 - #ffffff
             160  504 - #000000
             592  592 - #ffffff
";

/// Recorded with `--record-colors`.
const DARK: &str = r"
              56   24 - #0d1117
              80   24 - #8b939d
             112   24 - #8b939d
             168   24 - #868f99
             184   24 - #8b939d
             200   24 - #868f99
             368   32 - #1e3a5f
             512   32 - #1e3a5f
             196   40 - #1e3a5f
              32   44 - #161b22
              76   44 - #e2e9f0
             284   60 - #1e3a5f
             588   80 - #1e3a5f
              72   84 - #ff7b72
              52   88 - #1e3a5f
              84   88 - #1e3a5f
             140   88 - #cea6fc
             156   88 - #1e3a5f
             440   88 - #1e3a5f
             132   92 - #1e3a5f
             156   92 - #1e3a5f
             344   96 - #1e3a5f
              88  108 - #d2a8ff
             184  108 - #0d1117
             124  112 - #a182c5
             144  112 - #cfa6fb
             120  132 - #3b2e00
             140  132 - #cfa6fa
             180  132 - #e3e9ee
              28  148 - #474d57
             292  152 - #3b2e00
             124  156 - #ac89bf
             144  156 - #d0a6fb
             168  156 - #d1a8fe
             208  156 - #3b2e00
             248  164 - #14532d
             388  164 - #14532d
             556  164 - #14532d
             500  168 - #14532d
              76  172 - #14532d
             152  176 - #14532d
             172  176 - #14532d
             204  176 - #a293ca
             284  176 - #b1c6c1
             316  176 - #14532d
             160  180 - #14532d
             208  180 - #14532d
             324  180 - #14532d
             448  192 - #3d1d1f
              32  196 - #fc7a71
             120  200 - #fe7b72
             128  200 - #fc7a71
             148  200 - #ce635d
             156  200 - #ce635d
             172  200 - #ce635d
             212  200 - #ce635d
             240  200 - #f7776f
             268  200 - #ce635d
             296  200 - #fc7a71
             364  204 - #3d1d1f
             588  204 - #3d1d1f
              52  220 - #3b2e00
             536  224 - #3b2e00
              12  256 - #161b22
             436  256 - #3b2e00
             100  264 - #3b2e00
              76  268 - #3b2e00
             284  272 - #3b2e00
             376  272 - #3b2e00
             496  272 - #3b2e00
             588  272 - #3b2e00
              76  280 - #0d1117
              96  284 - #0d1117
              56  288 - #e6edf3
             120  288 - #e6edf3
             144  288 - #e5ecf2
             148  288 - #b0b6bc
             172  288 - #0d1117
              12  308 - #161b22
              12  380 - #161b22
             304  400 - #000000
             432  432 - #000000
             592  432 - #000000
              28  492 - #ffffff
              28  496 - #ffffff
              44  496 - #adadad
              76  496 - #ffffff
              88  496 - #adadad
             128  496 - #ffffff
             176  496 - #fafafa
             192  496 - #adadad
             212  496 - #ffffff
             216  496 - #adadad
             480  544 - #000000
             364  592 - #000000
             592  592 - #000000
";

/// Recorded with `--record-colors`.
const CLEARED: &str = r"
             404    4 - #000000
             592    4 - #000000
              16   12 - #161b22
              80   24 - #8b939d
             112   24 - #8b939d
             168   24 - #868f99
             184   24 - #8b939d
             200   24 - #868f99
              76   44 - #e2e9ef
             304   44 - #0d1117
              12   76 - #161b22
              72   84 - #ff7b72
              80   88 - #ff7b72
              92   88 - #fa7970
             128   88 - #d1a7fe
             140   88 - #cea5fa
             156   88 - #0d1117
             104  108 - #0d1117
             172  108 - #0d1117
              88  112 - #d2a8ff
             124  112 - #a182c5
             144  112 - #cfa6fb
             392  120 - #3b2e00
             544  120 - #3b2e00
             120  132 - #3b2e00
             140  132 - #cfa6fa
             180  132 - #e3e9ee
             484  140 - #3b2e00
              28  148 - #474d57
             204  152 - #3b2e00
             292  152 - #3b2e00
             124  156 - #ac89bf
             144  156 - #d0a6fb
             168  156 - #d1a8fe
             588  164 - #3b2e00
             192  172 - #d2a8ff
             320  172 - #3b2e00
             152  176 - #3b2e00
             172  176 - #3b2e00
             184  176 - #d0a6fb
             204  176 - #ac89bf
             284  176 - #bbbdb6
              32  196 - #fc7a71
             264  196 - #ff7b72
             468  196 - #3d1d1f
             120  200 - #fe7b72
             148  200 - #ce635d
             156  200 - #ce635d
             172  200 - #ce635d
             212  200 - #ce635d
             240  200 - #f7776f
             268  200 - #ce635d
             296  200 - #fc7a71
             360  204 - #3d1d1f
             412  204 - #3d1d1f
             524  204 - #3d1d1f
              52  220 - #3b2e00
              12  256 - #161b22
             352  260 - #3b2e00
             100  264 - #3b2e00
              76  268 - #3b2e00
             280  272 - #3b2e00
             468  272 - #3b2e00
             572  272 - #3b2e00
              72  284 - #e6edf3
              96  284 - #0d1117
              56  288 - #e6edf3
             104  288 - #e3eaf0
             120  288 - #e6edf3
             144  288 - #e5ecf2
             148  288 - #b0b6bc
             172  288 - #0d1117
             332  340 - #0d1117
              12  348 - #161b22
             468  360 - #0d1117
             228  384 - #0d1117
             592  396 - #000000
              28  492 - #ffffff
             444  492 - #ffffff
              28  496 - #ffffff
              44  496 - #adadad
              72  496 - #ffffff
              80  496 - #adadad
             108  496 - #000000
             136  496 - #adadad
             176  496 - #fefefe
             228  496 - #000000
             316  496 - #000000
             352  496 - #000000
             388  496 - #adadad
             424  496 - #f2f2f2
             440  496 - #ffffff
             444  496 - #fefefe
             484  496 - #adadad
             516  496 - #adadad
             592  592 - #000000
";
