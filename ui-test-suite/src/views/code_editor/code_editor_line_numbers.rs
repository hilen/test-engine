use anyhow::{Result, ensure};
use hilen::{
    dispatch::{from_main, wait_for_next_frame},
    refs::Weak,
    ui::{
        BLACK, CodeEditor, Color, DynamicColor, Label, Setup, Theme, ThemeMode, UIColor, ViewData, ViewTest,
        WHITE, view,
    },
    ui_test::{check_colors, set_record_probe_count},
};

use super::common::{SCAD, color_all, status_style};

const BLUE: UIColor = UIColor::Dynamic(DynamicColor::new(Color::hex("#bfdbfe"), Color::hex("#1e3a5f")));

/// The numbers of the lines of another text these 13 lines came from, the
/// way an app shows code it made from a file: lines 4 to 10 came from line
/// 101 together, so only the first of them has a number.
const NUMBERS: [Option<usize>; 13] = [
    Some(98),
    Some(99),
    Some(100),
    Some(101),
    None,
    None,
    None,
    None,
    None,
    None,
    Some(102),
    Some(103),
    Some(104),
];

/// A code editor that shows the numbers of another text, with 3 digits, and
/// lines 4 to 10 on a blue ground that fills their gutter too. Then the same
/// in the dark theme, then with its own numbers and a gutter of its own
/// color again.
#[view]
struct CodeEditorLineNumbers {
    #[init]
    editor: CodeEditor,
    status: Label,
}

impl Setup for CodeEditorLineNumbers {
    fn setup(self: Weak<Self>) {
        self.set_color(WHITE);
        self.editor.place().t(10).lr(10).h(380);
        self.editor.set_text(SCAD);
        color_all(self.editor);
        self.editor.set_line_numbers(NUMBERS);
        self.editor.set_line_grounds([(3..10, BLUE)]);
        self.editor.set_grounds_in_gutter(true);

        status_style(self.status);
        self.status.place().t(400).lr(10).b(10);
    }
}

impl ViewTest for CodeEditorLineNumbers {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        set_record_probe_count(96);
        let (numbers, in_gutter) = from_main(move || {
            view.status.set_text(
                "light theme: numbers 98 to 104, lines 5 to 10 with no number, lines 4 to 10 on blue \
                 from the left edge, the gutter too",
            );
            (
                view.editor.line_numbers().to_vec(),
                view.editor.grounds_in_gutter(),
            )
        });
        ensure!(numbers == NUMBERS, "the numbers are {numbers:?}");
        ensure!(in_gutter, "the grounds are not in the gutter");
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

        let numbers = from_main(move || {
            view.editor.set_line_numbers([]);
            view.editor.set_grounds_in_gutter(false);
            view.status
                .set_text("own numbers 1 to 13 again, lines 4 to 10 on blue right of the gutter only");
            view.editor.line_numbers().len()
        });
        ensure!(numbers == 0, "{numbers} numbers after they were taken off");
        wait_for_next_frame();
        check_colors(OWN)?;

        from_main(|| Theme::set_mode(ThemeMode::System));
        Ok(())
    }
}

/// Recorded with `--record-colors`.
const LIGHT: &str = r"
             336    4 - #ffffff
              32   20 - #8d96a0
              88   24 - #6f7881
             120   24 - #6f7881
             176   24 - #747c86
             192   24 - #6f7881
             208   24 - #747c86
              84   44 - #282d33
              44   64 - #8c959f
             272   76 - #bfdbfe
             440   76 - #bfdbfe
             588   76 - #bfdbfe
              80   84 - #cf222e
              92   84 - #bfdbfe
             132   84 - #bfdbfe
             148   84 - #bfdbfe
             164   84 - #bfdbfe
              80   88 - #cf222e
              88   88 - #cf222e
             100   88 - #cf2632
             136   88 - #8251df
             356   88 - #bfdbfe
              96  112 - #8250df
             132  112 - #9173e7
             152  112 - #8352df
             180  112 - #bfdbfe
             136  132 - #8250df
             188  132 - #272c33
             512  136 - #bfdbfe
             392  144 - #bfdbfe
             212  152 - #bfdbfe
             300  152 - #bfdbfe
             132  156 - #9173e7
             144  156 - #8251df
             176  156 - #8251df
             216  156 - #bfdbfe
             328  172 - #bfdbfe
              12  176 - #bfdbfe
             160  176 - #bfdbfe
             180  176 - #bfdbfe
             200  176 - #8250df
             212  176 - #9173e7
             292  176 - #4b5663
             324  176 - #bfdbfe
             440  192 - #bfdbfe
             588  192 - #bfdbfe
             512  208 - #bfdbfe
             376  228 - #bfdbfe
              44  240 - #f6f8fa
              92  264 - #8453e0
             108  268 - #ffffff
             516  280 - #ffffff
              48  284 - #8c959f
             128  284 - #24292f
              48  288 - #8c959f
              64  288 - #24292f
              80  288 - #24292f
             112  288 - #272c32
             156  288 - #5b5f63
             180  288 - #ffffff
             356  332 - #ffffff
             252  372 - #ffffff
             592  372 - #ffffff
             460  376 - #ffffff
               4  388 - #ffffff
             164  484 - #000000
             244  484 - #343434
             256  484 - #000000
             336  484 - #ffffff
             416  484 - #131313
             544  484 - #ffffff
              40  488 - #000000
             120  488 - #010101
             172  488 - #ffffff
             212  488 - #ffffff
             264  488 - #000000
             276  488 - #ffffff
             296  488 - #ffffff
             368  488 - #282828
             380  488 - #1a1a1a
             392  488 - #ffffff
             448  488 - #fefefe
             476  488 - #000000
             568  488 - #0d0d0d
             200  500 - #343434
              40  504 - #000000
              76  504 - #ffffff
             100  504 - #000000
             144  504 - #1e1e1e
             236  504 - #000000
             268  504 - #1e1e1e
             176  508 - #000000
               4  592 - #ffffff
             268  592 - #ffffff
             412  592 - #ffffff
             520  592 - #ffffff
";

/// Recorded with `--record-colors`.
const DARK: &str = r"
             324    4 - #000000
              32   20 - #6d7580
             168   20 - #0d1117
              88   24 - #8b949e
             120   24 - #8b949e
             176   24 - #868f99
             192   24 - #8b949e
             208   24 - #868f99
              84   44 - #e2e9ef
              12   48 - #161b22
              44   64 - #6e7681
             272   76 - #1e3a5f
             420   76 - #1e3a5f
             588   76 - #1e3a5f
              80   84 - #ff7b72
             136   84 - #1e3a5f
             152   84 - #1e3a5f
              80   88 - #ff7b72
              88   88 - #ff7b72
             100   88 - #fb7a72
             164   88 - #1e3a5f
             504  104 - #1e3a5f
             180  108 - #1e3a5f
              96  112 - #d2a8ff
             132  112 - #a58cd7
             152  112 - #cfa6fc
             128  132 - #1e3a5f
             148  132 - #cea6fc
             188  132 - #e2e9f0
              12  152 - #1e3a5f
             212  152 - #1e3a5f
             300  152 - #1e3a5f
             568  152 - #1e3a5f
             132  156 - #a58cd7
             144  156 - #d2a8ff
             152  156 - #cfa6fc
             176  156 - #d2a8ff
             200  172 - #d2a8ff
             328  172 - #1e3a5f
             160  176 - #1e3a5f
             180  176 - #1e3a5f
             192  176 - #cfa6fc
             212  176 - #a58cd7
             292  176 - #b4c0ce
             480  192 - #1e3a5f
             396  228 - #1e3a5f
             588  228 - #1e3a5f
              12  232 - #161b22
              44  240 - #161b22
              12  264 - #161b22
              80  264 - #d1a7fe
              92  264 - #cea5fa
             108  264 - #0d1117
             108  268 - #0d1117
              48  284 - #6e7681
             128  284 - #e6edf3
             180  284 - #0d1117
              48  288 - #6e7681
              64  288 - #e6edf3
              72  288 - #e3eaf0
              80  288 - #e6edf3
             112  288 - #e3eaf0
             152  288 - #e6edf3
             156  288 - #b0b6bc
             168  288 - #0d1117
             180  288 - #0d1117
              20  304 - #161b22
              12  336 - #161b22
             536  336 - #0d1117
              48  340 - #161b22
             340  344 - #0d1117
              40  364 - #161b22
              12  372 - #161b22
             236  384 - #0d1117
              48  388 - #161b22
             440  388 - #0d1117
             592  456 - #000000
              28  492 - #ffffff
             164  492 - #d9d9d9
              28  496 - #ffffff
              44  496 - #adadad
              76  496 - #ffffff
              88  496 - #adadad
             116  496 - #000000
             124  496 - #cccccc
             128  496 - #ffffff
             132  496 - #adadad
             144  496 - #000000
             176  496 - #fafafa
             192  496 - #adadad
             212  496 - #ffffff
             216  496 - #adadad
             416  496 - #000000
             316  592 - #000000
             476  592 - #000000
             592  592 - #000000
";

/// Recorded with `--record-colors`.
const OWN: &str = r"
             532    4 - #000000
              12   12 - #161b22
              80   24 - #8b949e
             112   24 - #8b949e
             168   24 - #868f99
             184   24 - #8b949e
             200   24 - #868f99
              36   44 - #161b22
              76   44 - #e2e9ef
              12   76 - #161b22
             288   76 - #1e3a5f
             440   76 - #1e3a5f
              72   84 - #ff7b72
              76   84 - #1e3a5f
             144   84 - #1e3a5f
              72   88 - #ff7b72
              80   88 - #ff7b72
              92   88 - #fb7a72
             128   88 - #d1a8fe
             364  104 - #1e3a5f
             512  104 - #1e3a5f
             592  104 - #000000
              36  108 - #161b22
             172  108 - #1e3a5f
              88  112 - #d2a8ff
             124  112 - #a58cd7
             144  112 - #cfa6fc
             140  132 - #cea6fc
             180  132 - #e2e9f0
              28  148 - #474d57
             204  152 - #1e3a5f
             292  152 - #1e3a5f
             124  156 - #a58cd7
             144  156 - #cfa6fc
             168  156 - #d2a8ff
             456  160 - #1e3a5f
             192  172 - #d2a8ff
             320  172 - #1e3a5f
             588  172 - #1e3a5f
             152  176 - #1e3a5f
             172  176 - #1e3a5f
             204  176 - #a58cd7
             284  176 - #b4c0ce
              32  196 - #6d7580
             528  208 - #1e3a5f
              12  220 - #161b22
              52  220 - #1e3a5f
             244  228 - #1e3a5f
             408  228 - #1e3a5f
              12  252 - #161b22
              72  264 - #d1a7fe
              84  264 - #cea5fa
             100  268 - #0d1117
              72  284 - #e6edf3
              56  288 - #e6edf3
              64  288 - #e3eaf0
             104  288 - #e3eaf0
             120  288 - #e6edf3
             144  288 - #e6edf3
             148  288 - #b0b6bc
             160  288 - #0d1117
             172  288 - #0d1117
              12  304 - #161b22
             592  308 - #000000
              40  344 - #161b22
             312  344 - #0d1117
             460  356 - #0d1117
              12  388 - #161b22
             208  388 - #0d1117
             592  416 - #000000
             228  492 - #c4c4c4
             308  492 - #000000
             392  492 - #fefefe
             420  492 - #ffffff
             520  492 - #c4c4c4
              84  496 - #fefefe
              96  496 - #000000
             104  496 - #adadad
             152  496 - #ffffff
             168  496 - #000000
             192  496 - #000000
             208  496 - #dedede
             228  496 - #c4c4c4
             240  496 - #cccccc
             248  496 - #adadad
             280  496 - #000000
             332  496 - #ffffff
             340  496 - #ffffff
             364  496 - #adadad
             416  496 - #ffffff
             432  496 - #000000
             476  496 - #000000
             492  496 - #fefefe
             516  496 - #ffffff
               4  592 - #000000
             592  592 - #000000
";
