use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use wayland_server::protocol as served;
use wayland_server::protocol::wl_pointer::ButtonState;
use wayland_server::protocol::wl_seat::Capability as Capabilities;
use wayland_server::{Client, DataInit, Display, DisplayHandle, GlobalDispatch, New, Resource};

use super::*;

const LEFT_BUTTON: u32 = 0x110;

/// What the compositor's side of the connection knows: the devices its seat has, and what the client asked it for.
struct Compositor {
    capabilities: Capabilities,
    seat: Option<served::wl_seat::WlSeat>,
    pointers: Vec<served::wl_pointer::WlPointer>,
    drags: Vec<u32>,
}

struct Connected;

impl ClientData for Connected {
    fn initialized(&self, _: ClientId) {}
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
}

impl GlobalDispatch<served::wl_seat::WlSeat, ()> for Compositor {
    fn bind(
        compositor: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        seat: New<served::wl_seat::WlSeat>,
        _: &(),
        data: &mut DataInit<'_, Self>,
    ) {
        let seat = data.init(seat, ());
        seat.capabilities(compositor.capabilities);
        compositor.seat = Some(seat);
    }
}

impl wayland_server::Dispatch<served::wl_seat::WlSeat, ()> for Compositor {
    fn request(
        compositor: &mut Self,
        _: &Client,
        seat: &served::wl_seat::WlSeat,
        request: served::wl_seat::Request,
        _: &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        let served::wl_seat::Request::GetPointer { id } = request else {
            return;
        };
        let pointer = data.init(id, ());
        if compositor.capabilities.contains(Capabilities::Pointer) {
            compositor.pointers.push(pointer);
        } else {
            seat.post_error(
                served::wl_seat::Error::MissingCapability,
                "the seat never had a pointer",
            );
        }
    }
}

impl wayland_server::Dispatch<served::wl_pointer::WlPointer, ()> for Compositor {
    fn request(
        compositor: &mut Self,
        _: &Client,
        pointer: &served::wl_pointer::WlPointer,
        request: served::wl_pointer::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let served::wl_pointer::Request::Release = request {
            compositor.pointers.retain(|known| known != pointer);
        }
    }
}

impl wayland_server::Dispatch<served::wl_data_device::WlDataDevice, ()> for Compositor {
    fn request(
        compositor: &mut Self,
        _: &Client,
        _: &served::wl_data_device::WlDataDevice,
        request: served::wl_data_device::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        if let served::wl_data_device::Request::StartDrag { serial, .. } = request {
            compositor.drags.push(serial);
        }
    }
}

macro_rules! serves {
    ($($ty:ty { $($request:pat => $id:ident),+ }),+ $(,)?) => {
        $(impl wayland_server::Dispatch<$ty, ()> for Compositor {
            fn request(
                _: &mut Self,
                _: &Client,
                _: &$ty,
                request: <$ty as Resource>::Request,
                _: &(),
                _: &DisplayHandle,
                data: &mut DataInit<'_, Self>,
            ) {
                match request {
                    $($request => {
                        data.init($id, ());
                    })+
                    _ => {}
                }
            }
        })+
    };
}

serves!(
    served::wl_compositor::WlCompositor {
        served::wl_compositor::Request::CreateSurface { id } => id
    },
    served::wl_data_device_manager::WlDataDeviceManager {
        served::wl_data_device_manager::Request::CreateDataSource { id } => id,
        served::wl_data_device_manager::Request::GetDataDevice { id, .. } => id
    },
);

macro_rules! hears_out {
    ($($ty:ty),+) => {
        $(impl wayland_server::Dispatch<$ty, ()> for Compositor {
            fn request(
                _: &mut Self,
                _: &Client,
                _: &$ty,
                _: <$ty as Resource>::Request,
                _: &(),
                _: &DisplayHandle,
                _: &mut DataInit<'_, Self>,
            ) {
            }
        })+
    };
}

hears_out!(
    served::wl_data_source::WlDataSource,
    served::wl_surface::WlSurface
);

macro_rules! offers {
    ($($ty:ty),+) => {
        $(impl GlobalDispatch<$ty, ()> for Compositor {
            fn bind(
                _: &mut Self,
                _: &DisplayHandle,
                _: &Client,
                global: New<$ty>,
                _: &(),
                data: &mut DataInit<'_, Self>,
            ) {
                data.init(global, ());
            }
        })+
    };
}

offers!(
    served::wl_compositor::WlCompositor,
    served::wl_data_device_manager::WlDataDeviceManager
);

/// A compositor answering one client on a thread of its own, and the seat of that client.
struct Session {
    compositor: Arc<Mutex<Compositor>>,
    connection: Connection,
    device: &'static Device,
    window: WindowId,
    closing: Arc<AtomicBool>,
    serving: Option<JoinHandle<()>>,
}

impl Session {
    fn with(capabilities: Capabilities) -> Self {
        let compositor = Arc::new(Mutex::new(Compositor {
            capabilities,
            seat: None,
            pointers: Vec::new(),
            drags: Vec::new(),
        }));
        let closing = Arc::new(AtomicBool::new(false));
        let (ours, theirs) = UnixStream::pair().unwrap();
        let serving = std::thread::spawn({
            let (compositor, closing) = (compositor.clone(), closing.clone());
            move || {
                let mut display = Display::<Compositor>::new().unwrap();
                let mut handle = display.handle();
                handle.create_global::<Compositor, served::wl_seat::WlSeat, _>(7, ());
                handle.create_global::<Compositor, served::wl_compositor::WlCompositor, _>(4, ());
                handle
                    .create_global::<Compositor, served::wl_data_device_manager::WlDataDeviceManager, _>(3, ());
                handle.insert_client(theirs, Arc::new(Connected)).unwrap();
                while !closing.load(Ordering::Relaxed) {
                    let _ = display.dispatch_clients(&mut lock(&compositor));
                    let _ = display.flush_clients();
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        });
        let connection = Connection::from_socket(ours).unwrap();
        let device = Device::on(connection.clone(), Arc::new(|| {})).unwrap();
        let window = WindowId::from(7);
        {
            let mut guard = lock(&device.queue);
            let surface = guard
                .1
                .compositor
                .as_ref()
                .unwrap()
                .create_surface(&device.handle, ());
            guard.1.surfaces.insert(surface.id(), (window, surface));
        }
        Self {
            compositor,
            connection,
            device,
            window,
            closing,
            serving: Some(serving),
        }
    }

    /// Lets each side hear and answer what the other has said, as turns of the loop do.
    fn turns(&self) -> Vec<Event> {
        let mut events = Vec::new();
        for _ in 0..2 {
            self.connection
                .roundtrip()
                .expect("the compositor keeps the connection open");
            events.extend(self.device.dispatch().into_iter().map(|(_, event)| event));
        }
        events
    }

    fn has(&self, capabilities: Capabilities) -> Vec<Event> {
        {
            let mut compositor = lock(&self.compositor);
            compositor.capabilities = capabilities;
            compositor.seat.as_ref().unwrap().capabilities(capabilities);
        }
        self.turns()
    }

    fn press(&self, serial: u32) {
        for pointer in &lock(&self.compositor).pointers {
            pointer.button(serial, 0, LEFT_BUTTON, ButtonState::Pressed);
        }
        self.turns();
    }

    fn drag(&self) -> bool {
        self.device.start_drag(
            self.window,
            OutgoingDrag::new(DragData::new().with_text("dragged"), DragActions::Copy),
        )
    }

    fn drags(&self) -> Vec<u32> {
        self.turns();
        lock(&self.compositor).drags.clone()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.closing.store(true, Ordering::Relaxed);
        if let Some(serving) = self.serving.take() {
            let _ = serving.join();
        }
    }
}

#[test]
fn a_seat_with_no_pointer_keeps_its_connection_and_starts_no_drag() {
    let session = Session::with(Capabilities::Touch);
    session.turns();
    assert!(!session.drag());
}

#[test]
fn a_mouse_plugged_in_later_starts_a_drag_with_its_press() {
    let session = Session::with(Capabilities::empty());
    session.turns();

    session.has(Capabilities::Pointer);
    session.press(41);

    assert!(session.drag());
    assert_eq!(session.drags(), [41]);
}

#[test]
fn a_mouse_unplugged_mid_press_ends_its_drag_and_the_next_one_starts_another() {
    let session = Session::with(Capabilities::Pointer);
    session.turns();
    session.press(41);
    assert!(session.drag());

    let ended = session.has(Capabilities::Keyboard);
    assert!(
        matches!(
            ended.as_slice(),
            [Event::DragEnded {
                outcome: DragOutcome::Canceled
            }]
        ),
        "{ended:?}"
    );
    assert!(!session.drag(), "the press went with the mouse");
    assert!(lock(&session.compositor).pointers.is_empty());

    session.has(Capabilities::Pointer | Capabilities::Keyboard);
    session.press(42);
    assert!(session.drag());
    assert_eq!(session.drags(), [41, 42]);
}
