//! The tray of GNOME end to end, see the GNOME section of `docs/tray.md`: a
//! headless GNOME Shell with the hilen tray extension and its test probe,
//! the tray app of this crate, and clicks of a virtual pointer. It needs
//! GNOME Shell 45 or 46 on the machine, so a normal run skips it,
//! `make gnome-tray-test` runs it.

use std::{
    env::temp_dir,
    fs::{File, copy, create_dir_all, read_to_string, remove_dir_all, write},
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio, id},
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use tokio::time::sleep;
use zbus::{Connection, connection::Builder, fdo::DBusProxy, proxy};

/// The tests of 1 run each get a folder and a display of their own.
static NEXT_SESSION: AtomicUsize = AtomicUsize::new(0);
const PANEL_TITLE: &str = "Tray panel";
/// The `GAP` and `MARGIN` of `place.rs`, the virtual screen has a scale of 1.
const GAP: f64 = 4.0;
const MARGIN: f64 = 8.0;
const SCREEN_WIDTH: f64 = 1920.0;
const WAIT: Duration = Duration::from_secs(10);
/// Long enough that the app has to wait, short against the limit of its wait.
const HOLD: Duration = Duration::from_secs(2);

#[proxy(
    interface = "io.github.hilen.TrayProbe",
    default_service = "io.github.hilen.TrayProbe",
    default_path = "/io/github/hilen/TrayProbe",
    gen_blocking = false
)]
trait Probe {
    fn state(&self) -> zbus::Result<String>;

    fn click(&self, x: f64, y: f64) -> zbus::Result<()>;

    fn hold_tray(&self) -> zbus::Result<()>;

    fn release_tray(&self) -> zbus::Result<()>;
}

#[derive(Debug, Deserialize)]
struct State {
    windows: Vec<ShellWindow>,
    icons:   Vec<Icon>,
}

impl State {
    fn panel(&self) -> Option<&ShellWindow> {
        self.windows.iter().find(|window| window.title == PANEL_TITLE)
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ShellWindow {
    title:        String,
    skip_taskbar: bool,
    above:        bool,
    focused:      bool,
    x:            f64,
    y:            f64,
    width:        f64,
    height:       f64,
}

#[derive(Debug, Deserialize)]
struct Icon {
    x:      f64,
    y:      f64,
    width:  f64,
    height: f64,
}

/// A D-Bus session that starts only the settings service, and the shell on
/// it. Every other service of the desktop, like a portal, stays out, so
/// nothing of it can crash and show an alert in the session of the user.
struct Session {
    dir:     PathBuf,
    display: String,
    bus:     Child,
    shell:   Option<Child>,
    apps:    Vec<Child>,
    passed:  bool,
}

/// A folder of an extension in `ts/` of the engine.
fn engine_extension(folder: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../test-engine/src/tray/gnome/ts")
        .join(folder)
}

impl Session {
    fn start() -> Result<(Self, String)> {
        Self::start_with(&engine_extension("extension"))
    }

    /// `tray` is the folder of the tray extension the shell loads.
    fn start_with(tray: &Path) -> Result<(Self, String)> {
        let name = format!(
            "hilen-tray-test-{}-{}",
            id(),
            NEXT_SESSION.fetch_add(1, Ordering::Relaxed)
        );
        let dir = temp_dir().join(&name);
        for folder in [
            "services",
            "config",
            "state",
            "app",
            "data/gnome-shell/extensions",
        ] {
            create_dir_all(dir.join(folder))?;
        }
        copy(
            "/usr/share/dbus-1/services/ca.desrt.dconf.service",
            dir.join("services/ca.desrt.dconf.service"),
        )
        .context("no dconf service, is this a GNOME machine")?;
        write(
            dir.join("bus.conf"),
            format!(
                r#"<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:tmpdir={dir}</listen>
  <servicedir>{dir}/services</servicedir>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
"#,
                dir = dir.display()
            ),
        )?;
        // A dash in the name of the store breaks the D-Bus path of its writer.
        write(dir.join("dconf-profile"), "user-db:hilentraytest\n")?;
        for (uuid, source) in [
            ("hilen-tray@hilen.github.io", tray.to_path_buf()),
            ("hilen-tray-probe@hilen.github.io", engine_extension("probe")),
        ] {
            let target = dir.join("data/gnome-shell/extensions").join(uuid);
            create_dir_all(&target)?;
            for file in ["metadata.json", "extension.js"] {
                copy(source.join(file), target.join(file))?;
            }
        }

        let mut bus = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", dir.join("bus.conf").display()))
            .args(["--nofork", "--print-address=1"])
            .envs(Self::env_of(&dir))
            .stdout(Stdio::piped())
            .spawn()
            .context("dbus-daemon")?;
        let mut address = String::new();
        BufReader::new(bus.stdout.take().context("no stdout of dbus-daemon")?).read_line(&mut address)?;
        let address = address.trim().to_string();
        let session = Self {
            dir,
            display: name,
            bus,
            shell: None,
            apps: Vec::new(),
            passed: false,
        };
        Ok((session, address))
    }

    /// The folders of the session, so the settings, the data and the logs
    /// of the user stay untouched.
    fn env_of(dir: &Path) -> Vec<(&'static str, PathBuf)> {
        vec![
            ("XDG_DATA_HOME", dir.join("data")),
            ("XDG_CONFIG_HOME", dir.join("config")),
            ("XDG_STATE_HOME", dir.join("state")),
            ("DCONF_PROFILE", dir.join("dconf-profile")),
        ]
    }

    fn command(&self, program: &str, address: &str) -> Command {
        let mut command = Command::new(program);
        command
            .envs(Self::env_of(&self.dir))
            .env("DBUS_SESSION_BUS_ADDRESS", address)
            .env("XDG_CURRENT_DESKTOP", "GNOME")
            .env_remove("HILEN_TRAY_HOST");
        command
    }

    fn start_shell(&mut self, address: &str) -> Result<()> {
        let status = self
            .command("gsettings", address)
            .args([
                "set",
                "org.gnome.shell",
                // The probe goes first, a hold of the tray extension turns
                // off and on again every extension after it.
                "enabled-extensions",
                "['hilen-tray-probe@hilen.github.io', 'hilen-tray@hilen.github.io']",
            ])
            .status()?;
        ensure!(status.success(), "gsettings failed with {status}");
        let log = File::create(self.dir.join("shell.log"))?;
        self.shell = Some(
            self.command("gnome-shell", address)
                // Plain GNOME, not the mode of the session of the user, like
                // the one of Ubuntu with its desktop icons.
                .args(["--headless", "--wayland", "--no-x11", "--mode=user"])
                .args(["--virtual-monitor", "1920x1080"])
                .args(["--wayland-display", &self.display])
                .stdout(log.try_clone()?)
                .stderr(log)
                .spawn()
                .context("gnome-shell")?,
        );
        Ok(())
    }

    /// The first copy of the app hands off to the extension and ends.
    fn run_app(&mut self, address: &str) -> Result<()> {
        self.spawn_app(address, None)?;
        self.wait_hand_off()
    }

    /// `host` is the `HILEN_TRAY_HOST` of the app.
    fn spawn_app(&mut self, address: &str, host: Option<&str>) -> Result<()> {
        let mut command = self.command(env!("CARGO_BIN_EXE_tray-test"), address);
        command
            .env("WAYLAND_DISPLAY", &self.display)
            .env("HILEN_DATA_DIR", self.dir.join("app"))
            .current_dir(env!("CARGO_MANIFEST_DIR"));
        if let Some(host) = host {
            command.env("HILEN_TRAY_HOST", host);
        }
        self.apps.push(command.spawn()?);
        Ok(())
    }

    fn wait_hand_off(&mut self) -> Result<()> {
        let app = self.apps.last_mut().context("no app runs")?;
        let deadline = Instant::now() + WAIT;
        loop {
            if let Some(status) = app.try_wait()? {
                ensure!(status.success(), "the app ended with {status}");
                return Ok(());
            }
            if Instant::now() > deadline {
                bail!(
                    "the app did not hand off to the extension, its log is in {}",
                    self.dir.display()
                );
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// The process id of the copy of the app that runs, once it is up.
    async fn app_pid(&self) -> Result<u32> {
        let path = self.dir.join("app/tray-test.pid");
        let deadline = Instant::now() + WAIT;
        loop {
            if let Ok(pid) = read_to_string(&path) {
                return pid.trim().parse().with_context(|| format!("the process id {pid}"));
            }
            ensure!(Instant::now() < deadline, "the app did not start");
            sleep(Duration::from_millis(100)).await;
        }
    }

    fn stop_app(&self) -> Result<()> {
        let pid = read_to_string(self.dir.join("app/tray-test.pid"))?;
        let status = Command::new("kill").arg(pid.trim()).status()?;
        ensure!(status.success(), "kill {pid} failed with {status}");
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Err(err) = self.stop_app() {
            eprintln!("The app was not stopped: {err:#}");
        }
        for app in &mut self.apps {
            match app.try_wait() {
                Ok(Some(_)) => {}
                Ok(None) => {
                    if let Err(err) = app.kill().and_then(|()| app.wait()) {
                        eprintln!("The app was not stopped: {err}");
                    }
                }
                Err(err) => eprintln!("The app was not checked: {err}"),
            }
        }
        if let Some(shell) = self.shell.as_mut()
            && let Err(err) = shell.kill()
        {
            eprintln!("gnome-shell was not stopped: {err}");
        }
        if let Err(err) = self.bus.kill() {
            eprintln!("dbus-daemon was not stopped: {err}");
        }
        if self.passed {
            if let Err(err) = remove_dir_all(&self.dir) {
                eprintln!("{} stays: {err}", self.dir.display());
            }
        } else {
            eprintln!("The shell log and the app log are in {}", self.dir.display());
        }
    }
}

async fn wait_for_name(connection: &Connection, name: &'static str) -> Result<()> {
    wait_for_owner(connection, name, true).await
}

async fn wait_for_owner(connection: &Connection, name: &'static str, owned: bool) -> Result<()> {
    let dbus = DBusProxy::new(connection).await?;
    let deadline = Instant::now() + Duration::from_secs(60);
    while dbus.name_has_owner(name.try_into()?).await? != owned {
        ensure!(
            Instant::now() < deadline,
            "{name} did not change on the test bus, owned {owned}"
        );
        sleep(Duration::from_millis(100)).await;
    }
    Ok(())
}

/// The shell with the tray extension and the probe up, and the probe.
async fn shell_up(session: &mut Session, address: &str) -> Result<(Connection, ProbeProxy<'static>)> {
    session.start_shell(address)?;
    let connection = Builder::address(address)?.build().await?;
    wait_for_name(&connection, "io.github.hilen.Tray").await?;
    wait_for_name(&connection, "io.github.hilen.TrayProbe").await?;
    let probe = ProbeProxy::new(&connection).await?;
    Ok((connection, probe))
}

/// The panel is under the icon, whole on the screen, above the other
/// windows, focused and out of the window list.
fn check_panel(state: &State, icon: &Icon) -> Result<()> {
    let panel = state.panel().context("no panel")?;
    ensure!(panel.skip_taskbar, "the panel is in the window list");
    ensure!(panel.above, "the panel is not above the other windows");
    ensure!(panel.focused, "the panel has no focus");
    ensure!(
        (panel.y - (icon.y + icon.height + GAP)).abs() < 0.5,
        "the panel is not under the icon, {panel:?} {icon:?}"
    );
    ensure!(
        panel.x >= MARGIN && panel.x + panel.width <= SCREEN_WIDTH - MARGIN,
        "the panel is not whole on the screen, {panel:?}"
    );
    ensure!(
        panel.x <= icon.x + icon.width && icon.x <= panel.x + panel.width,
        "the panel is not at the icon, {panel:?} {icon:?}"
    );
    Ok(())
}

async fn wait_state(probe: &ProbeProxy<'_>, what: &str, check: impl Fn(&State) -> bool) -> Result<State> {
    let deadline = Instant::now() + WAIT;
    loop {
        let state: State = serde_json::from_str(&probe.state().await?)?;
        if check(&state) {
            return Ok(state);
        }
        if Instant::now() > deadline {
            bail!("{what} did not happen, the shell shows {state:?}");
        }
        sleep(Duration::from_millis(100)).await;
    }
}

async fn click_icon(probe: &ProbeProxy<'_>, icon: &Icon) -> Result<()> {
    probe.click(icon.x + icon.width / 2.0, icon.y + icon.height / 2.0).await?;
    Ok(())
}

/// A single click on the icon opens the panel under it, a click on the
/// desktop and a second click on the icon close it, and no window of the
/// app is in the window list.
#[tokio::test]
#[ignore = "starts a headless GNOME Shell, run by make gnome-tray-test"]
async fn a_click_on_the_icon_opens_the_panel_under_it() -> Result<()> {
    let (mut session, address) = Session::start()?;
    let (_connection, probe) = shell_up(&mut session, &address).await?;

    session.run_app(&address)?;
    let state = wait_state(&probe, "the icon", |state| state.icons.len() == 1).await?;
    let icon = &state.icons[0];
    for window in &state.windows {
        ensure!(window.skip_taskbar, "{} is in the window list", window.title);
        ensure!(
            window.width == 0.0 && window.height == 0.0,
            "{} got a picture, {window:?}",
            window.title
        );
    }

    click_icon(&probe, icon).await?;
    // The shell lists a window before it shows it, a user sees the panel
    // once it has the focus.
    let state = wait_state(&probe, "the panel", |state| {
        state.panel().is_some_and(|panel| panel.focused)
    })
    .await?;
    check_panel(&state, icon)?;

    probe.click(400.0, 600.0).await?;
    wait_state(&probe, "the close on a click on the desktop", |state| {
        state.panel().is_none()
    })
    .await?;

    click_icon(&probe, icon).await?;
    wait_state(&probe, "the second opening", |state| {
        state.panel().is_some_and(|panel| panel.focused)
    })
    .await?;
    click_icon(&probe, icon).await?;
    wait_state(&probe, "the close on a click on the icon", |state| {
        state.panel().is_none()
    })
    .await?;

    session.passed = true;
    Ok(())
}

/// An app that starts while the extension is turned on but not up yet, the
/// way GNOME Shell holds it at a login, still keeps its windows out of the
/// window list.
#[tokio::test]
#[ignore = "starts a headless GNOME Shell, run by make gnome-tray-test"]
async fn an_app_that_starts_before_the_extension_keeps_its_windows_out_of_the_window_list() -> Result<()> {
    let (mut session, address) = Session::start()?;
    let (connection, probe) = shell_up(&mut session, &address).await?;
    probe.hold_tray().await?;
    wait_for_owner(&connection, "io.github.hilen.Tray", false).await?;

    session.spawn_app(&address, None)?;
    sleep(HOLD).await;
    probe.release_tray().await?;
    session.wait_hand_off()?;

    let state = wait_state(&probe, "the icon", |state| state.icons.len() == 1).await?;
    let icon = &state.icons[0];
    click_icon(&probe, icon).await?;
    let state = wait_state(&probe, "the panel", |state| {
        state.panel().is_some_and(|panel| panel.focused)
    })
    .await?;
    check_panel(&state, icon)?;

    session.passed = true;
    Ok(())
}

/// A tray app on its own, with no hand-off, has no window in the shell
/// before its panel opens, its hidden main window has no toplevel.
#[tokio::test]
#[ignore = "starts a headless GNOME Shell, run by make gnome-tray-test"]
async fn a_tray_app_on_its_own_has_no_window_before_its_panel_opens() -> Result<()> {
    let (mut session, address) = Session::start()?;
    let (_connection, probe) = shell_up(&mut session, &address).await?;

    session.spawn_app(&address, Some("off"))?;
    let pid = session.app_pid().await?;
    let state: State = serde_json::from_str(&probe.state().await?)?;
    ensure!(
        state.windows.is_empty(),
        "the app, process {pid}, has windows in the shell, {:?}",
        state.windows
    );

    session.passed = true;
    Ok(())
}

/// The shell runs version 1 of the extension, the one an older engine wrote,
/// until the next login. The app writes its own version and still hands off
/// to the running one, and a new picture of the icon, which version 1 cannot
/// take, does not take the icon out of the bar.
#[tokio::test]
#[ignore = "starts a headless GNOME Shell, run by make gnome-tray-test"]
async fn an_app_uses_the_extension_an_older_engine_wrote() -> Result<()> {
    let old = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/extension-v1");
    let (mut session, address) = Session::start_with(&old)?;
    let (_connection, probe) = shell_up(&mut session, &address).await?;

    session.run_app(&address)?;
    let state = wait_state(&probe, "the icon", |state| state.icons.len() == 1).await?;
    let icon = &state.icons[0];
    click_icon(&probe, icon).await?;
    let state = wait_state(&probe, "the panel", |state| {
        state.panel().is_some_and(|panel| panel.focused)
    })
    .await?;
    check_panel(&state, icon)?;

    probe.click(400.0, 600.0).await?;
    wait_state(&probe, "the close on a click on the desktop", |state| {
        state.panel().is_none()
    })
    .await?;
    click_icon(&probe, icon).await?;
    let state = wait_state(&probe, "the opening after a new picture", |state| {
        state.panel().is_some_and(|panel| panel.focused)
    })
    .await?;
    check_panel(&state, icon)?;

    session.passed = true;
    Ok(())
}
