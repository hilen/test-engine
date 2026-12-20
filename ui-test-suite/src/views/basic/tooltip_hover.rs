use anyhow::Result;
use hilen::{
    dispatch::from_main,
    refs::Weak,
    ui::{
        BLUE, Container, GREEN, Hover, Label, ORANGE, Setup, TextAlignment, Tooltip, ViewData, ViewFrame,
        ViewTest, ViewTooltip, WHITE, view,
    },
    ui_test::{check_colors, inject_touches, set_record_probe_count, wait_for_tooltip},
};

const TEXT_TOOLTIP: &str = r"
            484    4 - #597c95
             48   20 - #0000e7
             80   20 - #0000e7
            136   20 - #0000e7
            180   20 - #00ff00
            208   20 - #00ff00
            232   20 - #00ff00
            252   20 - #00ff00
            276   20 - #00ff00
             20   24 - #0000e7
            100   24 - #0000e7
            160   24 - #00ff00
             64   28 - #0000e7
            120   28 - #0000e7
            192   28 - #00ff00
            172   32 - #00ff00
            204   36 - #00ff00
            264   36 - #00ff00
            184   40 - #00ff00
            220   40 - #00ff00
            244   40 - #00ff00
             52   44 - #0000e7
             96   44 - #0000e7
            136   44 - #0000e7
             28   48 - #0000e7
             76   48 - #0000e7
            116   48 - #0000e7
            164   48 - #00ff00
            196   52 - #00ff00
            232   56 - #00ff00
            256   56 - #00ff00
            276   56 - #00ff00
            212   60 - #00ff00
            592   60 - #597c95
             48   68 - #0000e7
             84   68 - #d9d9de
             92   68 - #d9d9de
            100   68 - #d9d9de
            108   68 - #d9d9de
            120   68 - #d9d9de
            132   68 - #d9d9de
            152   68 - #d9d9de
            160   68 - #d9d9de
            168   68 - #d9d9de
            176   68 - #d9d9de
             24   72 - #0000e7
            144   72 - #d9d9de
            184   72 - #d9d9de
            192   72 - #d9d9de
            388   72 - #597c95
             72   76 - #d9d9de
             80   76 - #d9d9de
             88   76 - #d9d9de
             92   76 - #d9d9de
             96   76 - #474749
            104   76 - #d9d9de
            108   76 - #d9d9de
            112   76 - #1d1d1e
            120   76 - #d9d9de
            156   76 - #d9d9de
            164   76 - #d9d9de
            176   76 - #d9d9de
            212   76 - #00ff00
            228   76 - #00ff00
            248   76 - #00ff00
            272   76 - #00ff00
             88   80 - #3b3b3c
             96   80 - #474749
            116   80 - #000000
            160   80 - #d9d9de
            176   80 - #d9d9de
            180   80 - #d9d9de
             72   84 - #d9d9de
             84   84 - #d9d9de
            104   84 - #d9d9de
            128   84 - #d7d7dc
            148   84 - #d9d9de
            152   84 - #d9d9de
            156   84 - #d9d9de
            164   84 - #d9d9de
            180   84 - #d9d9de
            184   84 - #d9d9de
            196   84 - #476377
             80   88 - #d9d9de
             92   88 - #d9d9de
            140   88 - #d9d9de
            172   88 - #d9d9de
            192   88 - #d9d9de
            116   92 - #3c5364
            132   92 - #3c5364
            152   92 - #3c5364
            164   92 - #3c5364
            180   92 - #3c5364
            188   92 - #3c5364
            196   92 - #476478
             72   96 - #4a677b
             80   96 - #476377
             88   96 - #476377
             96   96 - #476377
            104   96 - #476377
            112   96 - #476377
            124   96 - #476377
            136   96 - #476377
            144   96 - #476377
            160   96 - #476377
            168   96 - #476377
            176   96 - #476377
            184   96 - #476377
            192   96 - #476478
            496  116 - #597c95
             24  120 - #ffcb00
            120  120 - #ffcb00
             56  124 - #ffcb00
            136  124 - #ffcb00
             76  128 - #ffcb00
             96  132 - #ffcb00
             20  136 - #ffcb00
            116  136 - #ffcb00
             48  140 - #ffcb00
            136  140 - #ffcb00
             32  148 - #ffcb00
             64  152 - #ffcb00
            112  152 - #ffcb00
             88  156 - #ffcb00
            132  156 - #ffcb00
             20  160 - #ffcb00
             44  160 - #ffcb00
             64  172 - #ffcb00
            136  172 - #ffcb00
             20  176 - #ffcb00
             48  176 - #ffcb00
             80  176 - #ffcb00
            108  176 - #ffcb00
            408  184 - #597c95
            592  184 - #597c95
            268  236 - #597c95
              4  284 - #597c95
            440  292 - #597c95
            112  312 - #597c95
            240  340 - #597c95
            344  360 - #597c95
            532  360 - #597c95
              4  396 - #597c95
            180  428 - #597c95
            292  460 - #597c95
            420  476 - #597c95
              4  524 - #597c95
            208  540 - #597c95
            564  540 - #0000e7
            592  540 - #0000e7
            540  544 - #0000e7
            568  564 - #0000e7
            544  568 - #0000e7
            592  568 - #0000e7
            320  572 - #597c95
            428  584 - #597c95
            560  588 - #0000e7
            108  592 - #597c95
            536  592 - #597c95
            588  592 - #0000e7
";

const CARD_TOOLTIP: &str = r"
            476    4 - #597c95
             28   20 - #0000e7
             72   20 - #0000e7
            116   20 - #0000e7
            136   20 - #0000e7
            172   20 - #00ff00
            208   20 - #00ff00
            232   20 - #00ff00
            256   20 - #00ff00
             48   24 - #0000e7
            276   24 - #00ff00
            184   28 - #00ff00
             84   32 - #0000e7
            104   32 - #0000e7
            160   32 - #00ff00
            224   36 - #00ff00
            268   36 - #00ff00
             32   40 - #0000e7
            196   40 - #00ff00
            240   40 - #00ff00
            592   40 - #597c95
             52   44 - #0000e7
            172   44 - #00ff00
            212   44 - #00ff00
            128   48 - #0000e7
            260   48 - #00ff00
             80   52 - #0000e7
            108   52 - #0000e7
            188   52 - #00ff00
            276   52 - #00ff00
            224   56 - #00ff00
            248   56 - #00ff00
             20   60 - #0000e7
             44   60 - #0000e7
            160   60 - #00ff00
            176   60 - #00ff00
            204   60 - #00ff00
            384   60 - #597c95
            120   64 - #0000e7
            192   64 - #00ff00
            236   64 - #00ff00
            264   64 - #00ff00
            104   68 - #0000e7
            216   72 - #00ff00
            276   72 - #00ff00
             36   76 - #0000e7
             60   76 - #0000e7
             84   76 - #0000e7
            132   76 - #0000e7
            160   76 - #00ff00
            176   76 - #00ff00
            196   76 - #00ff00
            240   76 - #00ff00
            256   76 - #00ff00
            508  100 - #597c95
             28  120 - #ffcb00
             44  120 - #ffcb00
             72  120 - #ffcb00
             92  120 - #ffcb00
            108  120 - #ffcb00
            128  120 - #ffcb00
             60  128 - #ffcb00
             20  132 - #ffcb00
             84  132 - #ffcb00
            136  132 - #ffcb00
             40  136 - #ffcb00
            100  136 - #ffcb00
            344  136 - #597c95
             68  140 - #ffcb00
            120  140 - #ffcb00
             20  148 - #ffcb00
             52  148 - #ffcb00
             96  148 - #ffcb00
            136  148 - #ffcb00
             80  152 - #ffcb00
            108  152 - #ffcb00
            124  152 - #ffcb00
             32  156 - #ffcb00
             44  160 - #ffcb00
             64  160 - #ffcb00
            428  160 - #597c95
             20  164 - #ffcb00
             76  164 - #ffcb00
             96  164 - #ffcb00
            116  164 - #ffcb00
            132  164 - #ffcb00
            592  164 - #597c95
            164  168 - #ffffff
            200  168 - #ffffff
            220  168 - #ffffff
            240  168 - #ffffff
            264  168 - #ffffff
             48  172 - #ffcb00
            148  172 - #ffffff
             24  176 - #ffcb00
             72  176 - #ffffff
            124  180 - #ffffff
            176  180 - #3a3a3a
            252  180 - #ffffff
            176  184 - #000000
            196  184 - #ffffff
            212  188 - #ffffff
            232  188 - #ffffff
            268  188 - #ffffff
             80  192 - #ffffff
            100  192 - #ffffff
            156  192 - #ffffff
            132  196 - #ffffff
            192  200 - #ffffff
            224  204 - #ffffff
            244  204 - #ffffff
             92  208 - #ffffff
            264  208 - #ffffff
             72  212 - #ffffff
            120  212 - #ffffff
            164  212 - #191919
            168  212 - #333333
            172  212 - #4b4b4b
            220  220 - #ffffff
             84  224 - #ffffff
            104  224 - #ffffff
            136  224 - #ffffff
            196  224 - #ffffff
            240  224 - #ffffff
            268  224 - #ffffff
            496  248 - #597c95
            376  268 - #597c95
              4  292 - #597c95
            592  308 - #597c95
            244  316 - #597c95
             96  320 - #597c95
            456  352 - #597c95
            316  372 - #597c95
            172  376 - #597c95
              8  396 - #597c95
             92  400 - #597c95
            552  420 - #597c95
            192  464 - #597c95
            408  468 - #597c95
            100  480 - #597c95
              4  492 - #597c95
            272  508 - #597c95
            460  536 - #597c95
            592  536 - #597c95
            544  540 - #0000e7
            568  540 - #0000e7
            556  552 - #0000e7
             76  556 - #597c95
            592  560 - #0000e7
            540  564 - #0000e7
            568  564 - #0000e7
            552  576 - #0000e7
            580  576 - #0000e7
            564  588 - #0000e7
            592  588 - #0000e7
              4  592 - #597c95
            152  592 - #597c95
            300  592 - #597c95
            392  592 - #597c95
            540  592 - #0000e7
";

const EDGE_TOOLTIP: &str = r"
               4    4 - #597c95
             372    4 - #597c95
             472    4 - #597c95
              92   20 - #0000e7
             116   20 - #0000e7
             176   20 - #00ff00
             204   20 - #00ff00
             276   20 - #00ff00
              20   24 - #0000e7
              68   24 - #0000e7
             160   24 - #00ff00
              44   28 - #0000e7
             228   28 - #00ff00
             136   32 - #0000e7
             252   32 - #00ff00
             268   36 - #00ff00
             592   36 - #597c95
              28   40 - #0000e7
              88   40 - #0000e7
             180   40 - #00ff00
             108   44 - #0000e7
             160   44 - #00ff00
             200   44 - #00ff00
             240   44 - #00ff00
              68   48 - #0000e7
             260   48 - #00ff00
             276   48 - #00ff00
              44   52 - #0000e7
             224   52 - #00ff00
              20   56 - #0000e7
             128   56 - #0000e7
             192   56 - #00ff00
             248   56 - #00ff00
             160   60 - #00ff00
             208   60 - #00ff00
              60   64 - #0000e7
             176   64 - #00ff00
              92   68 - #0000e7
             228   68 - #00ff00
             260   68 - #00ff00
             196   72 - #00ff00
              24   76 - #0000e7
              48   76 - #0000e7
              72   76 - #0000e7
             112   76 - #0000e7
             136   76 - #0000e7
             160   76 - #00ff00
             216   76 - #00ff00
             240   76 - #00ff00
             276   76 - #00ff00
             504  104 - #597c95
             396  108 - #597c95
              48  120 - #ffcb00
              76  120 - #ffcb00
              96  120 - #ffcb00
              20  124 - #ffcb00
             116  124 - #ffcb00
             136  128 - #ffcb00
              36  132 - #ffcb00
              72  136 - #ffcb00
              92  136 - #ffcb00
              52  140 - #ffcb00
             120  140 - #ffcb00
             104  148 - #ffcb00
              24  152 - #ffcb00
              64  152 - #ffcb00
             132  152 - #ffcb00
              84  156 - #ffcb00
              48  160 - #ffcb00
             116  160 - #ffcb00
             592  160 - #597c95
              72  164 - #ffcb00
             320  164 - #597c95
             136  168 - #ffcb00
             104  172 - #ffcb00
              20  176 - #ffcb00
              40  176 - #ffcb00
              60  176 - #ffcb00
              80  176 - #ffcb00
             124  176 - #ffcb00
             404  232 - #597c95
             512  232 - #597c95
             256  236 - #597c95
              36  288 - #597c95
             460  312 - #597c95
             144  328 - #597c95
             364  328 - #597c95
             552  332 - #597c95
             284  392 - #597c95
               4  396 - #597c95
             428  408 - #597c95
             168  468 - #597c95
             304  492 - #597c95
             532  508 - #d9d9de
             540  508 - #d9d9de
             552  508 - #d9d9de
             568  508 - #d9d9de
             584  508 - #d9d9de
             528  512 - #d9d9de
             536  512 - #d9d9de
             544  512 - #d9d9de
             560  512 - #d9d9de
             576  512 - #d9d9de
             592  512 - #d9d9de
             524  516 - #d9d9de
             532  516 - #d9d9de
             540  516 - #d9d9de
             548  516 - #d9d9de
             556  516 - #d9d9de
             564  516 - #d9d9de
             572  516 - #d9d9de
             580  516 - #d9d9de
               4  520 - #597c95
             412  520 - #597c95
             528  520 - #d9d9de
             552  520 - #000000
             568  520 - #d9d9de
             588  520 - #4a4a4c
             524  524 - #d9d9de
             532  524 - #d9d9de
             564  524 - #d9d9de
             584  524 - #d9d9de
             544  528 - #d9d9de
             560  528 - #d9d9de
             572  528 - #d9d9de
             592  528 - #d9d9de
             524  532 - #425c6f
             528  532 - #3c5364
             532  532 - #3c5364
             536  532 - #3c5364
             540  532 - #3c5364
             544  532 - #3c5364
             548  532 - #3c5364
             552  532 - #3c5364
             556  532 - #3c5364
             560  532 - #3c5364
             568  532 - #3c5364
             584  532 - #3c5364
             524  536 - #4a677b
             528  536 - #476377
             532  536 - #476377
             536  536 - #476377
             540  536 - #476377
             544  536 - #476377
             548  536 - #476377
             552  536 - #476377
             556  536 - #476377
             560  536 - #476377
             564  536 - #476377
             576  536 - #476377
             592  536 - #476377
             540  560 - #0000e7
             592  564 - #0000e7
             216  568 - #597c95
             568  568 - #0000e7
             540  588 - #0000e7
             104  592 - #597c95
             324  592 - #597c95
             564  592 - #0000e7
             592  592 - #0000e7
";

#[view]
struct AuthorCard {
    #[init]
    name: Label,
    mail: Label,
}

impl Setup for AuthorCard {
    fn setup(self: Weak<Self>) {
        self.name.set_alignment(TextAlignment::Center);
        self.mail.set_alignment(TextAlignment::Center);
        self.set_color(WHITE).set_corner_radius(6);
        self.name.set_text("Vladas").set_text_size(14).place().t(4).lr(8).h(24);
        self.mail.set_text("v@example.com").set_text_size(12).place().t(30).lr(8).h(24);
    }
}

#[view]
struct TooltipHover {
    #[init]
    first:  Container,
    plain:  Container,
    rich:   Container,
    corner: Container,
}

impl Setup for TooltipHover {
    fn setup(self: Weak<Self>) {
        self.first.set_color(BLUE);
        self.first.place().tl(20).size(120, 60);
        self.first.set_tooltip("Full sha 2894b7b7");

        self.plain.set_color(GREEN);
        self.plain.place().t(20).l(160).size(120, 60);

        self.rich.set_color(ORANGE);
        self.rich.place().t(120).l(20).size(120, 60);
        self.rich.set_tooltip_view(|| {
            let card = AuthorCard::new();
            card.set_size(200, 60);
            card
        });

        // At the bottom right edge, so the tooltip has to slide back in.
        self.corner.set_color(BLUE);
        self.corner.place().br(0).size(60, 60);
        self.corner.set_tooltip("Edge case");
    }
}

impl ViewTest for TooltipHover {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        set_record_probe_count(160);
        from_main(Hover::clear);

        assert_eq!(
            from_main(move || view.first.tooltip_text().to_string()),
            "Full sha 2894b7b7"
        );

        // Resting on the view shows the text after the delay, not before.
        inject_touches("60 50 m");
        from_main(|| assert!(Tooltip::shown().is_null()));
        wait_for_tooltip();
        from_main(|| {
            let shown = Tooltip::shown();
            assert!(shown.is_ok());
            assert_eq!(shown.frame().origin, (72, 68).into());
        });

        check_colors(TEXT_TOOLTIP)?;

        // Leaving the view hides it, a view without a tooltip shows none.
        inject_touches("220 50 m");
        from_main(|| assert!(Tooltip::shown().is_null()));
        wait_for_tooltip();
        from_main(|| assert!(Tooltip::shown().is_null()));

        // A press hides it too.
        inject_touches("60 50 m");
        wait_for_tooltip();
        from_main(|| assert!(Tooltip::shown().is_ok()));
        inject_touches("60 50 b\n60 50 e");
        from_main(|| assert!(Tooltip::shown().is_null()));

        // Moving away before the delay never shows it.
        inject_touches("60 50 m");
        inject_touches("220 50 m");
        wait_for_tooltip();
        from_main(|| assert!(Tooltip::shown().is_null()));

        // A view tooltip is built on every show and keeps its own size.
        inject_touches("60 150 m");
        wait_for_tooltip();
        from_main(|| {
            let shown = Tooltip::shown();
            assert!(shown.is_ok());
            assert_eq!(shown.size(), (200, 60).into());
        });

        check_colors(CARD_TOOLTIP)?;

        // The corner tooltip stays inside the screen.
        inject_touches("580 580 m");
        wait_for_tooltip();
        from_main(|| {
            let shown = Tooltip::shown();
            assert!(shown.is_ok());
            assert!(shown.max_x() <= 600.0);
            assert!(shown.max_y() <= 600.0);
        });

        check_colors(EDGE_TOOLTIP)?;

        inject_touches("400 400 m");
        from_main(|| assert!(Tooltip::shown().is_null()));

        Ok(())
    }
}
