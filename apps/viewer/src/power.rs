//! Runtime-only idle inhibition. Uses the same ScreenSaver API as Phoc 0.38.
use glib::variant::ToVariant;
use hud_protocol::KeepAwakeStatus;
use std::{
    sync::{mpsc, Arc, Mutex},
    thread,
    time::Duration,
};
use webkit2gtk::gio;

#[derive(Clone, Copy)]
struct Endpoint {
    name: &'static str,
    path: &'static str,
    interface: &'static str,
    release: &'static str,
    session: bool,
}
const ENDPOINTS: [Endpoint; 2] = [
    Endpoint {
        name: "org.freedesktop.ScreenSaver",
        path: "/org/freedesktop/ScreenSaver",
        interface: "org.freedesktop.ScreenSaver",
        release: "UnInhibit",
        session: false,
    },
    Endpoint {
        name: "org.gnome.SessionManager",
        path: "/org/gnome/SessionManager",
        interface: "org.gnome.SessionManager",
        release: "Uninhibit",
        session: true,
    },
];
fn connection(address: &str) -> Result<gio::DBusConnection, glib::Error> {
    gio::DBusConnection::for_address_sync(
        address,
        gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
            | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
        None,
        None::<&gio::Cancellable>,
    )
}
fn owner(connection: &gio::DBusConnection, name: &str) -> Option<String> {
    connection
        .call_sync(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "GetNameOwner",
            Some(&(name,).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            1000,
            None::<&gio::Cancellable>,
        )
        .ok()?
        .get::<(String,)>()
        .map(|v| v.0)
}
struct Lease {
    connection: gio::DBusConnection,
    endpoint: Endpoint,
    owner: String,
    cookie: u32,
}
impl Lease {
    fn acquire(address: &str) -> Result<Self, String> {
        let connection = connection(address).map_err(|e| e.to_string())?;
        for endpoint in ENDPOINTS {
            let Some(owner) = owner(&connection, endpoint.name) else {
                continue;
            };
            let parameters = if endpoint.session {
                (
                    "io.performance-hud.viewer",
                    0u32,
                    "Performance HUD display",
                    8u32,
                )
                    .to_variant()
            } else {
                ("Performance HUD", "Live performance display").to_variant()
            };
            if let Ok(reply) = connection.call_sync(
                Some(&owner),
                endpoint.path,
                endpoint.interface,
                "Inhibit",
                Some(&parameters),
                None,
                gio::DBusCallFlags::NONE,
                1500,
                None::<&gio::Cancellable>,
            ) {
                if let Some((cookie,)) = reply.get::<(u32,)>() {
                    return Ok(Self {
                        connection,
                        endpoint,
                        owner,
                        cookie,
                    });
                }
            }
        }
        let _ = connection.close_sync(None::<&gio::Cancellable>);
        Err("当前会话没有可用的屏幕常亮服务".into())
    }
    fn valid(&self) -> bool {
        !self.connection.is_closed()
            && owner(&self.connection, self.endpoint.name).as_deref() == Some(&self.owner)
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        // Use the original unique owner, never a restarted service with coincident cookie IDs.
        let _ = self.connection.call_sync(
            Some(&self.owner),
            self.endpoint.path,
            self.endpoint.interface,
            self.endpoint.release,
            Some(&(self.cookie,).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            1000,
            None::<&gio::Cancellable>,
        );
        let _ = self.connection.close_sync(None::<&gio::Cancellable>);
    }
}
pub struct PowerManager {
    status: Arc<Mutex<KeepAwakeStatus>>,
    worker: Mutex<Option<(mpsc::Sender<()>, thread::JoinHandle<()>)>>,
}
impl PowerManager {
    pub fn start() -> Self {
        let status = Arc::new(Mutex::new(KeepAwakeStatus {
            active: false,
            message: "正在请求屏幕常亮".into(),
        }));
        let state = status.clone();
        let (stop, stopped) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut lease: Option<Lease> = None;
            loop {
                if lease.as_ref().is_some_and(|l| !l.valid()) {
                    lease = None;
                }
                if lease.is_none() {
                    let attempt = gio::dbus_address_get_for_bus_sync(
                        gio::BusType::Session,
                        None::<&gio::Cancellable>,
                    )
                    .map_err(|e| e.to_string())
                    .and_then(|address| Lease::acquire(&address));
                    match attempt {
                        Ok(new) => {
                            lease = Some(new);
                            *state.lock().unwrap() = KeepAwakeStatus {
                                active: true,
                                message: "应用运行期间保持屏幕常亮".into(),
                            };
                        }
                        Err(_) => {
                            *state.lock().unwrap() = KeepAwakeStatus {
                                active: false,
                                message: "常亮未启用：正在重试会话服务".into(),
                            };
                        }
                    }
                }
                match stopped.recv_timeout(Duration::from_secs(5)) {
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    _ => break,
                }
            }
            drop(lease);
        });
        Self {
            status,
            worker: Mutex::new(Some((stop, worker))),
        }
    }
    pub fn status(&self) -> KeepAwakeStatus {
        self.status.lock().unwrap().clone()
    }
    pub fn shutdown(&self) {
        if let Some((stop, worker)) = self.worker.lock().unwrap().take() {
            let _ = stop.send(());
            let _ = worker.join();
        }
    }
}
impl Drop for PowerManager {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn acquires_and_explicitly_releases_private_dbus_cookie() {
        use std::io::{BufRead, BufReader};
        struct PrivateBus(std::process::Child);
        impl Drop for PrivateBus {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let mut bus = PrivateBus(
            std::process::Command::new("dbus-daemon")
                .args(["--session", "--nofork", "--print-address=1"])
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let mut address = String::new();
        BufReader::new(bus.0.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let address = address.trim().to_owned();
        let (ready, started) = mpsc::channel();
        let (tx, events) = mpsc::channel();
        let service_address = address.clone();
        let service = thread::spawn(move || {
            let context = glib::MainContext::new();
            context.with_thread_default(||{
                let connection=connection(&service_address).unwrap();
                connection.call_sync(Some("org.freedesktop.DBus"),"/org/freedesktop/DBus","org.freedesktop.DBus","RequestName",Some(&("org.freedesktop.ScreenSaver",0u32).to_variant()),None,gio::DBusCallFlags::NONE,1000,None::<&gio::Cancellable>).unwrap();
                let info=gio::DBusNodeInfo::for_xml(r#"<node><interface name="org.freedesktop.ScreenSaver"><method name="Inhibit"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="u" direction="out"/></method><method name="UnInhibit"><arg type="u" direction="in"/></method></interface></node>"#).unwrap();
                let main_loop=glib::MainLoop::new(Some(&context),false);let quit=main_loop.clone();
                connection.register_object("/org/freedesktop/ScreenSaver",&info.lookup_interface("org.freedesktop.ScreenSaver").unwrap(),move|_,_,_,_,method,params,invocation|{
                    if method=="Inhibit"{assert_eq!(params.get::<(String,String)>().unwrap().0,"Performance HUD");tx.send("inhibit").unwrap();invocation.return_value(Some(&(77u32,).to_variant()));}
                    else{assert_eq!(params.get::<(u32,)>().unwrap().0,77);tx.send("release").unwrap();invocation.return_value(Some(&().to_variant()));quit.quit();}
                },|_,_,_,_,_|().to_variant(),|_,_,_,_,_,_|false).unwrap();
                ready.send(()).unwrap();main_loop.run();let _=connection.close_sync(None::<&gio::Cancellable>);
            }).unwrap();
        });
        started.recv_timeout(Duration::from_secs(5)).unwrap();
        let lease = Lease::acquire(&address).unwrap();
        assert!(lease.valid());
        assert_eq!(
            events.recv_timeout(Duration::from_secs(2)).unwrap(),
            "inhibit"
        );
        drop(lease);
        assert_eq!(
            events.recv_timeout(Duration::from_secs(2)).unwrap(),
            "release"
        );
        service.join().unwrap();
        drop(bus);
    }
}
