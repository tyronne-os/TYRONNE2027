//! Asks the desktop to say when nobody has touched the laptop for a while, and shows the screen saver then.
//! Nothing is powered off or suspended: it is only a picture on top.
use std::process::{Child, Command};
use wayland_client::{globals::{registry_queue_init, GlobalListContents}, protocol::{wl_registry, wl_seat::WlSeat}, Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::ext::idle_notify::v1::client::{ext_idle_notification_v1::{Event, ExtIdleNotificationV1}, ext_idle_notifier_v1::ExtIdleNotifierV1};

#[derive(Default)]
struct State { saver: Option<Child> }
impl State { fn stop(&mut self) { if let Some(mut c) = self.saver.take() { let _ = c.kill(); let _ = c.wait(); } } }
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State { fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {} }
delegate_noop!(State: ignore WlSeat);
delegate_noop!(State: ExtIdleNotifierV1);
impl Dispatch<ExtIdleNotificationV1, ()> for State {
    fn event(state: &mut Self, _: &ExtIdleNotificationV1, e: Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            Event::Idled => { state.stop(); state.saver = std::env::current_exe().ok().and_then(|p| Command::new(p).arg("--saver").spawn().ok()); }
            Event::Resumed => state.stop(),
            _ => {}
        }
    }
}
pub fn watch(seconds: u32) {
    let run = || -> Option<()> {
        let conn = Connection::connect_to_env().ok()?; let (globals, mut queue) = registry_queue_init::<State>(&conn).ok()?; let q = queue.handle();
        let seat: WlSeat = globals.bind(&q, 1..=1, ()).ok()?; let notifier: ExtIdleNotifierV1 = globals.bind(&q, 1..=1, ()).ok()?;
        notifier.get_idle_notification(seconds.max(10).saturating_mul(1000), &seat, &q, ());
        let mut state = State::default(); loop { queue.blocking_dispatch(&mut state).ok()?; }
    };
    if run().is_none() { eprintln!("The screen saver is not available."); }
}
