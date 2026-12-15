use std::collections::HashSet;

use anyhow::{Result, ensure};

use crate::{
    self as hilen,
    deps::{
        hreads::from_main,
        refs::{Weak, weak_from_ref},
    },
    gm::color::Color,
    ui::{CellRegistry, Label, Setup, TreeData, TreeTable, View, ViewData, ViewTest, view},
    ui_test::{check_colors, checkpoint, inject_touches},
};

const ROW: f32 = 40.0;

/// A level, a key and a name per row, in the order of the tree.
const TREE: [(usize, u64, &str); 5] = [
    (0, 1, "folder A, loads 2 rows"),
    (0, 2, "folder B"),
    (1, 3, "row B1"),
    (0, 4, "folder C, loads no rows"),
    (0, 5, "row D"),
];

/// A `TreeTable` whose rows load on the first open. A row with rows to load
/// shows a folded arrow, a tap on it asks for the rows, the rows come and the
/// arrow points down, and a row that loads no rows loses its arrow.
#[view]
struct TreeTableLoads {
    rows:    Vec<(usize, u64, String)>,
    to_load: HashSet<u64>,
    folds:   Vec<(u64, bool)>,

    #[init]
    tree:   TreeTable,
    status: Label,
}

impl Setup for TreeTableLoads {
    fn setup(mut self: Weak<Self>) {
        self.set_color(Color::rgb(0.2, 0.2, 0.25));
        self.rows = TREE
            .iter()
            .map(|(level, key, name)| (*level, *key, (*name).to_string()))
            .collect();
        self.to_load = HashSet::from([1, 4]);
        self.tree.place().tl(0).size(400, 520);
        self.tree.set_data_source(self).register_cell::<Label>();
        self.tree.folded.val(move |(key, fold)| {
            self.folds.push((key, fold));
            let name = self.rows.iter().find(|row| row.1 == key).map(|row| row.2.clone());
            let verb = if fold { "folded" } else { "asked to open" };
            self.status.set_text(format!("{verb} {}", name.unwrap_or_default()));
        });
        self.tree.reload_data();
        self.status.set_text_size(16).set_color(Color::rgb(0.95, 0.9, 0.7));
        self.status.place().lrb(0).h(70);
        self.status.set_text("no row tapped");
    }
}

impl TreeData for TreeTableLoads {
    fn number_of_rows(&self) -> usize {
        self.rows.len()
    }

    fn level(&self, row: usize) -> usize {
        self.rows[row].0
    }

    fn row_key(&self, row: usize) -> u64 {
        self.rows[row].1
    }

    fn row_height(&self, _: usize) -> f32 {
        ROW
    }

    fn has_rows_to_load(&self, row: usize) -> bool {
        self.to_load.contains(&self.rows[row].1)
    }

    fn setup_row(&mut self, row: usize, registry: &mut CellRegistry) -> Weak<dyn View> {
        let (level, _, name) = &self.rows[row];
        let cell = registry.cell::<Label>();
        cell.set_text(name);
        cell.set_text_inset(weak_from_ref(self).tree.content_left(*level));
        let shade = [0.95, 0.8][*level];
        cell.set_color(Color::rgb(shade, shade, 1.0));
        cell
    }

    fn row_selected(&mut self, _: usize) {}
}

/// The names of the rows in sight, top to bottom.
fn shown(view: Weak<TreeTableLoads>) -> Vec<String> {
    from_main(move || {
        (0..view.tree.shown_count())
            .filter_map(|index| view.tree.shown_row(index))
            .map(|row| view.rows[row].2.clone())
            .collect()
    })
}

/// A tap on the arrow of line `line` of a row of `level`.
fn tap_arrow(line: u32, level: u32) {
    let (x, y) = (level * 20 + 14, line * 40 + 20);
    inject_touches(format!("{x} {y} b\n{x} {y} e"));
}

/// The rows of `key` come, as an app adds them when they loaded.
fn rows_loaded(view: Weak<TreeTableLoads>, key: u64, rows: &'static [(u64, &'static str)]) {
    from_main(move || {
        let mut this = view;
        this.to_load.remove(&key);
        let at = this.rows.iter().position(|row| row.1 == key).expect("the row is in the tree");
        let level = this.rows[at].0 + 1;
        for (offset, (row_key, name)) in rows.iter().enumerate() {
            this.rows.insert(at + 1 + offset, (level, *row_key, (*name).to_string()));
        }
        this.tree.reload_data();
    });
}

impl ViewTest for TreeTableLoads {
    fn perform_test(view: Weak<Self>) -> Result<()> {
        ensure!(
            shown(view).len() == 5,
            "every row shows at first, got {:?}",
            shown(view)
        );
        check_colors(FIRST)?;
        checkpoint("folders A and C point right, folder B points down, row D has no arrow")?;

        tap_arrow(0, 0);
        let folds = from_main(move || view.folds.clone());
        ensure!(
            folds == [(1, false)],
            "a tap on folder A asks to open it, got {folds:?}"
        );
        ensure!(
            shown(view).len() == 5,
            "no row comes before the app gives it, got {:?}",
            shown(view)
        );

        rows_loaded(view, 1, &[(6, "row A1"), (7, "row A2")]);
        ensure!(
            shown(view)
                == [
                    "folder A, loads 2 rows",
                    "row A1",
                    "row A2",
                    "folder B",
                    "row B1",
                    "folder C, loads no rows",
                    "row D"
                ],
            "the loaded rows show under folder A, got {:?}",
            shown(view)
        );
        check_colors(LOADED)?;
        checkpoint("folder A got rows A1 and A2, its arrow points down")?;

        tap_arrow(0, 0);
        ensure!(
            shown(view)
                == [
                    "folder A, loads 2 rows",
                    "folder B",
                    "row B1",
                    "folder C, loads no rows",
                    "row D"
                ],
            "folder A folds like any row, got {:?}",
            shown(view)
        );

        tap_arrow(3, 0);
        rows_loaded(view, 4, &[]);
        let folds = from_main(move || view.folds.clone());
        ensure!(
            folds == [(1, false), (1, true), (4, false)],
            "the fold events were {folds:?}"
        );
        check_colors(EMPTY)?;
        checkpoint("folder A folded, folder C loaded no rows and has no arrow")
    }
}

const FIRST: &str = r"
             196    4 - #f2f2ff
             380    4 - #f2f2ff
             592    4 - #333340
              60    8 - #000000
             128   20 - #f2f2ff
             304   20 - #000000
             244   28 - #010101
              32   56 - #000000
             396   80 - #ccccff
             236   84 - #ccccff
             328   84 - #ccccff
             132   88 - #ccccff
             116  104 - #ccccff
              56  108 - #ccccff
              88  108 - #ccccff
               4  116 - #ccccff
             172  144 - #f2f2ff
             220  144 - #f2f2ff
             300  144 - #f2f2ff
              32  180 - #000000
              92  188 - #000000
             236  196 - #f2f2ff
             396  196 - #f2f2ff
             592  260 - #333340
             428  396 - #333340
             592  528 - #333340
             232  532 - #f2e5b2
             416  532 - #f2e5b2
             104  564 - #f2e5b2
              80  568 - #000000
             352  592 - #f2e5b2
             480  592 - #f2e5b2
";

const LOADED: &str = r"
             396    4 - #f2f2ff
             592    8 - #333340
             104   16 - #000000
             284   20 - #f2f2ff
             164   24 - #010101
              36   28 - #f2f2ff
             220   48 - #ccccff
             320   76 - #ccccff
             120   92 - #000000
              56  108 - #ccccff
             224  144 - #f2f2ff
             396  148 - #f2f2ff
             132  168 - #ccccff
               4  176 - #ccccff
              88  188 - #ccccff
             592  208 - #333340
             172  224 - #f2f2ff
             272  224 - #010101
             344  224 - #f2f2ff
              60  228 - #000000
             104  252 - #000000
              32  268 - #000000
             592  492 - #333340
             332  532 - #f2e5b2
             184  560 - #353227
              20  564 - #f2e5b2
             184  564 - #353227
             200  564 - #f2e5b2
             248  564 - #f2e5b2
             184  568 - #353227
             400  592 - #f2e5b2
             524  592 - #f2e5b2
";

const EMPTY: &str = r"
             196    4 - #f2f2ff
             592    4 - #333340
              60    8 - #000000
             128   20 - #f2f2ff
             304   20 - #000000
             244   28 - #010101
              32   56 - #000000
             396   80 - #ccccff
             236   84 - #ccccff
             328   84 - #ccccff
             132   88 - #ccccff
              56  108 - #ccccff
              88  108 - #ccccff
             172  144 - #f2f2ff
             220  144 - #f2f2ff
             300  144 - #f2f2ff
              32  180 - #000000
              92  188 - #000000
             236  196 - #f2f2ff
             396  196 - #f2f2ff
             360  372 - #333340
             592  408 - #333340
             352  532 - #f2e5b2
             592  548 - #f2e5b2
             184  560 - #353227
              20  564 - #f2e5b2
             172  564 - #f2e5b2
             200  564 - #f2e5b2
              56  568 - #000000
             184  568 - #353227
             232  568 - #302e24
             460  592 - #f2e5b2
";
