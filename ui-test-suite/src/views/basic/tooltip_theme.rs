use anyhow::Result;
use hilen::{
    dispatch::{from_main, wait_for_next_frame},
    refs::Weak,
    ui::{BLUE, Container, Hover, Setup, Theme, ThemeMode, Tooltip, ViewData, ViewTest, ViewTooltip, view},
    ui_test::{check_colors, inject_touches, wait_for_tooltip},
};

/// A tooltip follows the theme: a light ground with dark text in the
/// light theme, a dark ground with light text in the dark theme.
#[view]
struct TooltipTheme {
    #[init]
    target: Container,
}

impl Setup for TooltipTheme {
    fn setup(self: Weak<Self>) {
        self.target.set_color(BLUE);
        self.target.place().tl(20).size(120, 60);
        self.target.set_tooltip("Theme tooltip");
    }
}

fn set_theme(mode: ThemeMode) {
    from_main(move || Theme::set_mode(mode));
    wait_for_next_frame();
}

impl ViewTest for TooltipTheme {
    fn perform_test(_view: Weak<Self>) -> Result<()> {
        from_main(Hover::clear);

        inject_touches("60 50 m");
        wait_for_tooltip();
        from_main(|| assert!(Tooltip::shown().is_ok()));
        check_colors(LIGHT)?;

        inject_touches("400 400 m");
        from_main(|| assert!(Tooltip::shown().is_null()));

        set_theme(ThemeMode::Dark);
        inject_touches("60 50 m");
        wait_for_tooltip();
        from_main(|| assert!(Tooltip::shown().is_ok()));
        check_colors(DARK)?;

        inject_touches("400 400 m");
        from_main(|| assert!(Tooltip::shown().is_null()));

        set_theme(ThemeMode::System);
        Ok(())
    }
}

const LIGHT: &str = r"
             592    4 - #597c95
              80   20 - #0000e7
             136   20 - #0000e7
              20   24 - #0000e7
             108   36 - #0000e7
              60   52 - #0000e7
             100   68 - #d9d9de
             120   68 - #d9d9de
             164   68 - #d7d7dd
              28   76 - #0000e7
              72   76 - #d9d9de
             136   76 - #d9d9de
             144   76 - #1c1c1d
              84   80 - #191919
             132   80 - #d9d9de
             144   80 - #1c1c1d
             156   80 - #d9d9de
              80   84 - #d9d9de
              92   84 - #d9d9de
             124   84 - #d9d9de
             168   84 - #d9d9de
             108   88 - #d9d9de
              72   96 - #4a677b
              96   96 - #476377
             128   96 - #476377
             148   96 - #476377
             168   96 - #4a677b
             572  300 - #597c95
               8  340 - #597c95
             300  412 - #597c95
               4  592 - #597c95
             592  592 - #597c95
";

const DARK: &str = r"
             592    4 - #597c95
              80   20 - #0000e7
             136   20 - #0000e7
              20   24 - #0000e7
             108   36 - #0000e7
              60   52 - #0000e7
             100   68 - #333338
             120   68 - #333338
             164   68 - #34343a
              28   76 - #0000e7
              72   76 - #333338
             136   76 - #333338
             144   76 - #e5e5e5
              84   80 - #e8e8e8
             132   80 - #333338
             144   80 - #e5e5e5
             156   80 - #333338
              80   84 - #333338
              92   84 - #333338
             124   84 - #333338
             168   84 - #333338
             108   88 - #333338
              72   96 - #4a677b
              96   96 - #476377
             128   96 - #476377
             148   96 - #476377
             168   96 - #4a677b
             572  300 - #597c95
               8  340 - #597c95
             300  412 - #597c95
               4  592 - #597c95
             592  592 - #597c95
";
