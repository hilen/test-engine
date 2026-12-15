use anyhow::Result;
use hilen::{
    dispatch::{from_main, wait_for_next_frame},
    gm::volume::{Quat, Shape3, Vec3},
    refs::Weak,
    scene::{Camera, Light, NodeTemplates, Prop, SceneCreation, SceneSetup, SceneTest, scene},
    ui::Color,
    ui_test::{check_colors, set_record_probe_count},
};

use crate::textures::bump_normal_map;

/// A box with a normal map of round bumps under a lamp on the left, first
/// with the map's z stored, then with only x and y, the way a BC5 map
/// decodes. Both have to shade the same, so 1 block of colors holds both.
#[scene]
#[derive(Default)]
struct TwoChannelNormals {
    bumps: Weak<Prop>,
}

impl SceneSetup for TwoChannelNormals {
    fn setup(&mut self) {
        self.camera = Camera {
            position: Vec3::new(0.0, 2.6, 4.2),
            target: Vec3::new(0.0, 0.8, 0.0),
            ..Camera::default()
        };
        self.lights
            .push(Light::point(Vec3::new(-3.0, 3.0, 3.0)).intensity(4.0).range(12.0));

        self.make_node::<Prop>(Shape3::Plane(10.0), Vec3::ZERO)
            .set_color(Color::hex("#b0b8c0"))
            .set_roughness(0.9);

        self.bumps = self.make_node::<Prop>(Shape3::cube(1.6), Vec3::new(0.0, 0.8, 0.0));
        self.bumps
            .set_color(Color::hex("#e6b45a"))
            .set_rotation(Quat::from_rotation_y(0.5))
            .set_roughness(0.5);
        self.bumps.material.normal_map = Some(bump_normal_map("bumps_normal_map", true));
    }
}

impl SceneTest for TwoChannelNormals {
    fn perform_test(mut scene: Weak<Self>) -> Result<()> {
        set_record_probe_count(64);

        wait_for_next_frame();
        check_colors(BUMPS)?;

        from_main(move || {
            scene.bumps.material.normal_map = Some(bump_normal_map("bumps_normal_map_xy", false));
        });
        wait_for_next_frame();
        check_colors(BUMPS)
    }
}

const BUMPS: &str = r"
     204    4 - #597c95
     592    4 - #597c95
     396    8 - #597c95
       4   44 - #597c95
     484  100 - #597c95
     592  168 - #597c95
     328  188 - #e6b55f
     260  196 - #ebb963
     192  200 - #cea256
     232  200 - #e0b15d
     296  200 - #c99e53
     376  200 - #dcad5b
     412  212 - #d8aa59
     332  224 - #e0b05c
     440  224 - #c69c52
     228  228 - #9e7d43
     280  236 - #e3b25d
     400  240 - #c79c52
       4  248 - #aab1b8
     184  248 - #9e7c41
     360  252 - #7e6335
     244  260 - #ae8948
     320  260 - #836737
     432  268 - #c69c52
     212  272 - #a58144
     268  272 - #7f6436
     384  288 - #e2b25f
     188  304 - #8e703b
     296  304 - #eebe6f
     340  308 - #816536
     424  312 - #7e6335
     240  316 - #a78345
     384  324 - #7e6335
     196  328 - #98773f
     268  328 - #7e6335
     316  328 - #e8b866
     360  344 - #cea255
     416  348 - #d5a858
     236  352 - #c79d53
     268  364 - #f0c480
     316  364 - #7e6335
     200  368 - #8d6f3b
     396  372 - #e4b45f
     592  372 - #aab2b9
     320  384 - #856838
     248  388 - #c59b51
     364  392 - #876a38
     416  396 - #7e6335
     272  400 - #7e6335
     224  404 - #836738
     336  412 - #eab967
     272  424 - #7e6335
     292  428 - #e7b663
     248  440 - #98773f
       4  468 - #bdc5cd
     516  484 - #adb5bc
      68  528 - #bdc5cd
       8  532 - #bfc7d0
      40  564 - #bec7cf
       4  592 - #c0c8d1
      80  592 - #bdc5cd
     236  592 - #b6bec6
     400  592 - #b1b9c1
     592  592 - #aeb5bd
";
