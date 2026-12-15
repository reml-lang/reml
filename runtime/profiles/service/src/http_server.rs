//! HTTPの接続枠、要求数、停止時の待機を管理する。

use super::{
    handle_request, http_request, Route, Router, Server, ServerOptions, ServiceError,
    ServiceErrorKind,
};
use std::{
    collections::BTreeMap,
    io::{self, Write},
    net::{Shutdown as SocketShutdown, TcpStream},
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, Instant},
};

const CHECK_INTERVAL: Duration = Duration::from_millis(5);

pub(super) struct Shutdown {
    pub(super) max_requests: Option<usize>,
    pub(super) cancelled: Arc<AtomicBool>,
    pub(super) drain_timeout: Duration,
}

#[repr(i32)]
#[derive(Clone, Copy, Debug)]
pub(super) enum ServeReason {
    RequestLimitReached,
    ShutdownRequested,
}

pub(super) struct ServeReport {
    pub(super) accepted: usize,
    pub(super) served: usize,
    pub(super) rejected: usize,
    pub(super) reason: ServeReason,
    pub(super) forced: bool,
}

struct Connection {
    socket: TcpStream,
    // dispatchが残っている接続は、HTTP要求として受理する前の読み取り中。
    dispatch: Option<mpsc::Sender<Option<Route>>>,
}

enum Event {
    Ready {
        id: usize,
        method: i32,
        path: String,
    },
    Finished {
        id: usize,
        served: bool,
        completed_at: Instant,
    },
}

struct Service {
    listener: Option<std::net::TcpListener>,
    options: ServerOptions,
    router: Router,
    shutdown: Shutdown,
    forced: Arc<AtomicBool>,
    connections: BTreeMap<usize, Connection>,
    next_connection_id: usize,
    accepted: usize,
    served: usize,
    rejected: usize,
    stopping: Option<(ServeReason, Instant)>,
}

pub(super) fn serve(
    server: Server,
    router: Router,
    shutdown: Shutdown,
) -> Result<ServeReport, ServiceError> {
    let mut service = Service {
        listener: Some(server.listener),
        options: server.options,
        router,
        shutdown,
        forced: Arc::new(AtomicBool::new(false)),
        connections: BTreeMap::new(),
        next_connection_id: 0,
        accepted: 0,
        served: 0,
        rejected: 0,
        stopping: None,
    };
    let (events, incoming) = mpsc::channel();
    loop {
        if service.shutdown.cancelled.load(Ordering::Acquire) {
            service.stop(ServeReason::ShutdownRequested);
        }
        while let Ok(event) = incoming.try_recv() {
            service.observe(event);
        }
        let wait = if let Some((reason, deadline)) = service.stopping {
            if service.connections.is_empty() {
                return Ok(service.report(reason, false));
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                service.rejected += service.connections.len();
                return Ok(service.report(reason, true));
            }
            CHECK_INTERVAL.min(remaining)
        } else {
            if service.try_accept(&events)? {
                continue;
            }
            CHECK_INTERVAL
        };
        if let Ok(event) = incoming.recv_timeout(wait) {
            service.observe(event);
        }
    }
}

impl Service {
    fn try_accept(&mut self, events: &mpsc::Sender<Event>) -> Result<bool, ServiceError> {
        if self.connections.len() >= self.options.max_connections {
            return Ok(false);
        }
        let listener = self.listener.as_ref().expect("受付中のリスナー");
        match listener.accept() {
            Ok((stream, _)) => {
                let admitted_at = Instant::now();
                let id = self.next_connection_id;
                self.next_connection_id += 1;
                let socket = stream.try_clone().map_err(accept_error)?;
                let (dispatch, route) = mpsc::channel();
                let events = events.clone();
                let forced = Arc::clone(&self.forced);
                let options = self.options;
                thread::Builder::new()
                    .name("reml-http-connection".into())
                    .spawn(move || {
                        process_connection(
                            stream,
                            options,
                            admitted_at,
                            id,
                            &events,
                            route,
                            &forced,
                        );
                    })
                    .map_err(accept_error)?;
                self.connections.insert(
                    id,
                    Connection {
                        socket,
                        dispatch: Some(dispatch),
                    },
                );
                Ok(true)
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                Ok(false)
            }
            Err(error) => Err(accept_error(error)),
        }
    }

    fn stop(&mut self, reason: ServeReason) {
        if self.stopping.is_none() {
            self.stopping = Some((reason, Instant::now() + self.shutdown.drain_timeout));
            drop(self.listener.take());
        }
    }

    fn observe(&mut self, event: Event) {
        match event {
            Event::Ready { id, method, path } => {
                if self
                    .stopping
                    .is_some_and(|(_, deadline)| Instant::now() >= deadline)
                {
                    return;
                }
                let Some(sender) = self
                    .connections
                    .get_mut(&id)
                    .and_then(|connection| connection.dispatch.take())
                else {
                    return;
                };
                self.accepted += 1;
                let _ = sender.send(self.router.routes.get(&(method, path)).cloned());
                if self.shutdown.max_requests == Some(self.accepted) {
                    self.stop(ServeReason::RequestLimitReached);
                    self.connections.retain(|_, connection| {
                        if connection.dispatch.is_some() {
                            let _ = connection.socket.shutdown(SocketShutdown::Both);
                            false
                        } else {
                            true
                        }
                    });
                }
            }
            Event::Finished {
                id,
                served,
                completed_at,
            } => {
                if self
                    .stopping
                    .is_some_and(|(_, deadline)| completed_at >= deadline)
                {
                    return;
                }
                if self.connections.remove(&id).is_some() {
                    if served {
                        self.served += 1;
                    } else {
                        self.rejected += 1;
                    }
                }
            }
        }
    }

    fn report(&self, reason: ServeReason, forced: bool) -> ServeReport {
        ServeReport {
            accepted: self.accepted,
            served: self.served,
            rejected: self.rejected,
            reason,
            forced,
        }
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.forced.store(true, Ordering::Release);
        for connection in self.connections.values() {
            let _ = connection.socket.shutdown(SocketShutdown::Both);
        }
    }
}

fn process_connection(
    mut stream: TcpStream,
    options: ServerOptions,
    admitted_at: Instant,
    id: usize,
    events: &mpsc::Sender<Event>,
    route: mpsc::Receiver<Option<Route>>,
    forced: &AtomicBool,
) {
    let served = catch_unwind(AssertUnwindSafe(|| {
        let request = http_request::configure(&stream, options)
            .and_then(|()| http_request::receive(&mut stream, options, admitted_at));
        let request = match request {
            Ok(request) => request,
            Err(error) => {
                let status = match error.code {
                    "profile.service.headers_too_large" => "431 Request Header Fields Too Large",
                    "profile.service.body_too_large" => "413 Content Too Large",
                    "profile.service.read_timeout" => "408 Request Timeout",
                    _ => "400 Bad Request",
                };
                respond_empty(&mut stream, status);
                return false;
            }
        };
        if events
            .send(Event::Ready {
                id,
                method: request.method,
                path: request.url.path().to_owned(),
            })
            .is_err()
        {
            return false;
        }
        let Ok(route) = route.recv() else {
            return false;
        };
        if forced.load(Ordering::Acquire) {
            return false;
        }
        match handle_request(
            &mut stream,
            request,
            route.as_ref(),
            super::FINAL_RESPONSE_STATUS,
        ) {
            Ok(served) => served,
            Err(error) => {
                if error.code != "profile.service.write_failed" {
                    respond_empty(&mut stream, "500 Internal Server Error");
                }
                false
            }
        }
    }))
    .unwrap_or(false);
    drop(stream);
    let _ = events.send(Event::Finished {
        id,
        served,
        completed_at: Instant::now(),
    });
}

fn respond_empty(stream: &mut TcpStream, status: &str) {
    let response = format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    if stream.write_all(response.as_bytes()).is_ok() {
        let _ = stream.shutdown(SocketShutdown::Write);
    }
}

fn accept_error(error: io::Error) -> ServiceError {
    ServiceError::new(
        ServiceErrorKind::ProviderFailure,
        "profile.service.accept_failed",
        error.to_string(),
    )
}
