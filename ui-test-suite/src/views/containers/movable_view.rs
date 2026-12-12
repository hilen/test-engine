use anyhow::Result;
use hilen::{
    dispatch::from_main,
    refs::Weak,
    ui::{
        Color, Container, DynamicColor, GREEN, MovableView, Setup, Theme, ThemeMode, ViewData, ViewFrame,
        ViewTest, view,
    },
    ui_test::{check_colors, inject_touches},
};

#[view]
struct MovableViewTestView {
    #[init]
    movable: MovableView<Container>,
}

impl Setup for MovableViewTestView {
    fn setup(self: Weak<Self>) {
        self.movable.set_title("Movable view");
        self.movable.set_frame((10, 10, 400, 400));
        self.movable.target_view.set_color(GREEN);
    }
}

impl ViewTest for MovableViewTestView {
    fn perform_test(_view: Weak<Self>) -> Result<()> {
        check_dragged_by_title()?;
        check_resized_from_corner()?;
        check_resized_to_min_size()?;

        Ok(())
    }
}

fn check_dragged_by_title() -> Result<()> {
    inject_touches(
        "
            346  36   b
            438  90   m
            438  90   e
        ",
    );

    check_colors(
        r"
             104   64 - #ffffff
             500   64 - #ffffff
             304   72 - #3e3e3e
             228   76 - #000000
             288   80 - #000000
             352   80 - #757575
             208   84 - #000000
             244   84 - #ffffff
             320   84 - #f0f0f0
             352   84 - #757575
             372   84 - #0a0a0a
             352   88 - #757575
             228   92 - #000000
             264   92 - #ffffff
             280   92 - #010101
             300   92 - #ffffff
             352   92 - #757575
             392   92 - #000000
             452  100 - #ffffff
               4  232 - #597c95
             160  232 - #00ff00
             592  252 - #597c95
             384  288 - #00ff00
             208  380 - #00ff00
             500  440 - #444444
             336  448 - #00ff00
             492  452 - #444444
             496  452 - #444444
             492  456 - #444444
             480  460 - #444444
               4  592 - #597c95
             292  592 - #597c95
        ",
    )?;

    Ok(())
}

fn check_resized_from_corner() -> Result<()> {
    inject_touches(
        "
            501  458  b
            323  192  m
            323  192  e
        ",
    );

    check_colors(
        r"
             172   64 - #ffffff
             244   64 - #ffffff
             280   64 - #ffffff
             320   64 - #ffffff
             216   72 - #000000
             140   76 - #000000
             124   80 - #000000
             248   80 - #000000
             192   84 - #8a8a8a
             156   88 - #ffffff
             192   88 - #8a8a8a
             224   88 - #050505
             280   88 - #ffffff
             120   92 - #000000
             136   92 - #ffffff
             252   92 - #000000
             264   92 - #000000
             296   92 - #ffffff
             176  144 - #00ff00
             104  148 - #00ff00
             228  176 - #00ff00
             320  176 - #444444
             312  188 - #444444
             316  188 - #444444
             312  192 - #444444
             144  196 - #00ff00
             300  196 - #444444
             320  196 - #444444
             592  300 - #597c95
             300  504 - #597c95
               4  592 - #597c95
             592  592 - #597c95
        ",
    )?;

    Ok(())
}

fn check_resized_to_min_size() -> Result<()> {
    inject_touches(
        "
            313  190  b
            78   78   m
            78   78   e
        ",
    );

    check_colors(
        r"
             592    4 - #597c95
             116   64 - #ffffff
             152   64 - #ffffff
             176   64 - #ffffff
             200   64 - #ffffff
             136   72 - #060606
             148   72 - #ffffff
             104   80 - #010101
             156   80 - #000000
             140   84 - #ffffff
             148   84 - #010101
             168   84 - #f0f0f0
             188   84 - #000000
             120   88 - #000000
             104   92 - #ffffff
             136   92 - #060606
             156   92 - #000000
             196   92 - #ffffff
             176  116 - #00ff00
             120  124 - #00ff00
             152  136 - #00ff00
             200  140 - #444444
             192  152 - #444444
             196  152 - #444444
             192  156 - #444444
             112  160 - #00ff00
             180  160 - #444444
             188  160 - #444444
             200  160 - #444444
             300  464 - #597c95
               4  592 - #597c95
             592  592 - #597c95
        ",
    )?;

    Ok(())
}

/// The bar, its title and the corner in the dark theme, first with the
/// colors the panel has by itself, then with the colors an app gives it.
#[view]
struct MovableViewThemed {
    #[init]
    movable: MovableView<Container>,
}

impl Setup for MovableViewThemed {
    fn setup(self: Weak<Self>) {
        self.set_color(DynamicColor::new(Color::hex("#E9E9EE"), Color::hex("#1C1C1E")));
        self.movable.set_title("Movable view");
        self.movable.set_frame((10, 10, 400, 300));
        self.movable
            .target_view
            .set_color(DynamicColor::new(Color::hex("#CFE3FF"), Color::hex("#22344F")));
    }
}

impl ViewTest for MovableViewThemed {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        from_main(|| Theme::set_mode(ThemeMode::Dark));
        let checked = check_dark(view);
        from_main(|| Theme::set_mode(ThemeMode::System));
        checked
    }
}

fn check_dark(view: Weak<MovableViewThemed>) -> Result<()> {
    check_colors(
        r"
         592    4 - #1c1c1e
         116   20 - #f2f2f4
         136   20 - #f2f2f4
         148   28 - #2a2d33
         184   28 - #2a2d33
         196   28 - #f2f2f4
         276   28 - #2a2d33
         156   32 - #f2f2f4
         204   32 - #2a2d33
         220   32 - #f2f2f4
         116   36 - #f2f2f4
         136   36 - #f1f1f3
         168   36 - #f1f1f3
         188   36 - #f2f2f4
         228   36 - #2a2d33
         248   36 - #f1f1f3
         288   36 - #f2f2f4
         408  132 - #22344f
          12  144 - #22344f
         292  156 - #22344f
         204  236 - #22344f
         408  288 - #9a9aa0
          12  292 - #22344f
         400  300 - #9a9aa0
         408  300 - #9a9aa0
         388  308 - #9a9aa0
         396  308 - #9a9aa0
         408  308 - #9a9aa0
         156  440 - #1c1c1e
         300  588 - #1c1c1e
           4  592 - #1c1c1e
         592  592 - #1c1c1e
        ",
    )?;

    from_main(move || {
        view.movable
            .set_bar_color(Color::hex("#3B2F63"))
            .set_title_color(Color::hex("#FFD166"))
            .set_corner_color(DynamicColor::new(Color::hex("#E85D04"), Color::hex("#FF8C42")));
    });

    check_colors(
        r"
         592    4 - #1c1c1e
         136   20 - #ffd166
         208   20 - #3b2f63
         120   24 - #ffd166
         188   28 - #ffd166
         228   28 - #3b2f63
         272   28 - #3b2f63
         156   32 - #ffd166
         204   32 - #3b2f63
         116   36 - #ffd166
         136   36 - #fed066
         168   36 - #fed066
         180   36 - #3b2f63
         196   36 - #ffd166
         248   36 - #fed066
         276   36 - #3b2f63
         288   36 - #ffd166
         408  128 - #22344f
          12  140 - #22344f
         320  208 - #22344f
         204  236 - #22344f
         408  288 - #ff8c42
          12  296 - #22344f
         400  300 - #ff8c42
         408  300 - #ff8c42
         388  308 - #ff8c42
         396  308 - #ff8c42
         408  308 - #ff8c42
         164  436 - #1c1c1e
         300  588 - #1c1c1e
           4  592 - #1c1c1e
         592  592 - #1c1c1e
        ",
    )?;

    Ok(())
}
