//! The search for running apps on the local network, for `hilen-inspect`.

use std::{collections::HashMap, net::SocketAddr, time::Duration};

use anyhow::Result;
use tokio::time::{Instant, timeout_at};

use super::{
    SERVICE_TYPE,
    announce_text::{APP_ID, MACHINE, NAME, PID},
};
use crate::discovery::{NetService, ServiceBrowser, ServiceEvent};

/// The longest a search takes.
const DEADLINE: Duration = Duration::from_secs(3);
/// After a hit the search waits this long for the next one, then ends.
const QUIET: Duration = Duration::from_millis(700);

/// A running app with an inspect server, as its announce tells it.
#[derive(Clone, Debug)]
pub struct FoundApp {
    pub addr:    SocketAddr,
    /// The name of its exe.
    pub name:    Option<String>,
    pub pid:     Option<u32>,
    pub machine: Option<String>,
}

impl FoundApp {
    /// An app known only by its address, like one given to a tool.
    pub fn at(addr: SocketAddr) -> Self {
        Self {
            addr,
            name: None,
            pid: None,
            machine: None,
        }
    }

    fn of(service: &NetService) -> Self {
        let text = |key| service.text.get(key).filter(|value| !value.is_empty()).cloned();
        Self {
            addr:    service.socket_address(),
            name:    text(NAME),
            pid:     text(PID).and_then(|pid| pid.parse().ok()),
            machine: text(MACHINE),
        }
    }
}

/// Every running app with an inspect server, by its id. Cuts
/// the wait short when something is found: waits a little longer after each
/// hit to catch the others, then returns. A phone on a cable answers with
/// the address of the cable too, the address of the real network comes
/// first in a found service and wins.
pub async fn discover() -> Result<HashMap<String, FoundApp>> {
    let mut browser = ServiceBrowser::start(SERVICE_TYPE)?;
    let mut apps = HashMap::new();

    let deadline = Instant::now() + DEADLINE;
    let mut cutoff = deadline;

    while let Ok(event) = timeout_at(deadline.min(cutoff), browser.next_event()).await {
        let ServiceEvent::Found(service) = event? else {
            continue;
        };
        let Some(app_id) = service.text.get(APP_ID) else {
            continue;
        };
        apps.insert(app_id.clone(), FoundApp::of(&service));
        cutoff = Instant::now() + QUIET;
    }

    Ok(apps)
}

#[cfg(all(test, apple))]
mod test {
    use std::process;

    use super::discover;
    use crate::inspect::bonjour::announce;

    /// The announce of an app through the system and the search of a tool
    /// meet, and the tool learns the process of the app.
    #[tokio::test]
    async fn an_app_announced_through_bonjour_is_discovered() {
        let app_id = format!("T{}", fastrand::u32(100_000..1_000_000));
        announce(&app_id, "discovery-test", 45_123).unwrap();
        let apps = discover().await.unwrap();
        let app = &apps[&app_id];
        assert_eq!(app.addr.port(), 45_123);
        assert_eq!(app.name.as_deref(), Some("discovery-test"));
        assert_eq!(app.pid, Some(process::id()));
        assert!(app.machine.is_some());
    }
}
