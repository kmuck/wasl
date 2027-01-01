//! `weasel serve`: serves a world, or with `--all` every world, as an HTTP service,
//! through its export of `wasi:http/handler` of WASI 0.3 (specification § 14.2). Each request gets an
//! instance of its own, which runs until the task of `handle` has ended: one that an
//! earlier request left, one request after the other, or with `--fresh` a new one.

use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use futures::channel::oneshot;
use http_body_util::{BodyExt, Empty};
use hyper::server::conn::http1;
use hyper::{Response, StatusCode};
use wasmtime::{AsContextMut, Engine, Store};
use wasmtime_wasi_http::handler::{Prepared, Proxy, ProxyPre};
use wasmtime_wasi_http::io::TokioIo;
use wasmtime_wasi_http::p3::bindings::ServicePre;
use wasmtime_wasi_http::p3::bindings::http::types::ErrorCode;
use wasmtime_wasi_http::{WasiBody, WasiHttpView};

use crate::error::{Error, Result};
use crate::host::{self, Host};
use crate::project::Project;
use crate::run::foreign_export;

/// What every request needs: the engine and the component, ready to be instantiated,
/// and unless `--fresh` is given, the instances that have served a request and wait for another.
struct Server {
    engine: Engine,
    pre: ProxyPre<Host>,
    reuse: bool,
    /// The instances kept waiting by every world served, at most `MAX_IDLE`.
    kept: Arc<AtomicUsize>,
    idle: Mutex<Vec<(Store<Host>, Proxy)>>,
}

/// Serves the world `world`, or without one every world that exports `wasi:http/handler`,
/// until `weasel` is interrupted: the first on `addr` and each next one on the next port,
/// all in this process, sharing one engine (§ 14.2). With
/// `reuse`, an instance whose request has ended serves the next one, with its globals as
/// that request left them; an instance that trapped is dropped.
pub fn serve(project: &Project, world: Option<&str>, addr: SocketAddr, reuse: bool) -> Result<()> {
    let analysis = project.analyze()?;
    let worlds: Vec<String> = match world {
        Some(world) => vec![world.to_string()],
        None => analysis
            .worlds()
            .iter()
            .filter(|w| foreign_export(w, "wasi:http/handler").is_ok())
            .map(|w| w.name.clone())
            .collect(),
    };
    if worlds.is_empty() {
        return Err(Error::new(format!(
            "no world of `{}` exports `wasi:http/handler`",
            project.package.name
        )));
    }
    let engine = host::serving_engine()?;
    let linker = host::linker(&engine)?;
    let kept = Arc::new(AtomicUsize::new(0));
    let mut servers = Vec::new();
    for (i, world) in worlds.iter().enumerate() {
        let def = analysis
            .world(world)
            .map_err(|d| Error::diagnostic(&d, &project.sources))?;
        foreign_export(def, "wasi:http/handler")?;
        let component = host::component(&engine, project, &analysis, world)?;
        let pre = linker
            .instantiate_pre(&component)
            .and_then(ServicePre::new)
            .map_err(|e| Error::new(format!("cannot instantiate world `{world}`: {e:#}")))?;
        let mut world_addr = addr;
        // Port 0 lets the system choose a port for each world.
        if addr.port() != 0 {
            let port = u16::try_from(usize::from(addr.port()) + i)
                .map_err(|_| Error::new(format!("no port left for world `{world}`")))?;
            world_addr.set_port(port);
        }
        let server = Arc::new(Server {
            engine: engine.clone(),
            pre: ProxyPre::P3(pre),
            reuse,
            kept: kept.clone(),
            idle: Mutex::new(Vec::new()),
        });
        servers.push((world.clone(), world_addr, server));
    }

    host::block_on(async move {
        let mut listeners = Vec::new();
        for (world, addr, server) in servers {
            let listener =
                listen(addr).map_err(|e| Error::new(format!("cannot listen on {addr}: {e}")))?;
            let local = listener.local_addr().unwrap_or(addr);
            eprintln!("Serving `{world}` on http://{local}");
            listeners.push((listener, server));
        }
        let interrupted = interrupted()?;
        let accepting: Vec<_> = listeners
            .into_iter()
            .map(|(listener, server)| tokio::spawn(accept(listener, server)))
            .collect();
        interrupted.await;
        for task in accepting {
            task.abort();
        }
        Ok(())
    })?
}

/// Accepts the connections of one world, and serves each in a task of its own.
async fn accept(listener: tokio::net::TcpListener, server: Arc<Server>) {
    loop {
        let stream = match listener.accept().await {
            Ok((stream, _)) => {
                _ = stream.set_nodelay(true);
                stream
            }
            Err(e) => {
                eprintln!("error: cannot accept a connection: {e}");
                continue;
            }
        };
        let server = server.clone();
        tokio::spawn(async move {
            let service = hyper::service::service_fn(move |request| {
                let server = server.clone();
                async move { Ok::<_, Infallible>(server.handle(request).await) }
            });
            // A connection that fails, such as a client that leaves, ends quietly:
            // errors of the component are printed by `handle`.
            _ = http1::Builder::new()
                .keep_alive(true)
                .serve_connection(TokioIo::new(stream), service)
                .await;
        });
    }
}

/// A future that resolves when `weasel` is interrupted (Ctrl-C, `SIGINT`) or asked to
/// terminate (`SIGTERM`). The signals are caught from the call on.
fn interrupted() -> Result<impl Future<Output = ()>> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let catch =
            |kind| signal(kind).map_err(|e| Error::new(format!("cannot catch the signals: {e}")));
        let mut interrupt = catch(SignalKind::interrupt())?;
        let mut terminate = catch(SignalKind::terminate())?;
        Ok(async move {
            tokio::select! {
                _ = interrupt.recv() => {}
                _ = terminate.recv() => {}
            }
        })
    }
    #[cfg(not(unix))]
    {
        Ok(async {
            _ = tokio::signal::ctrl_c().await;
        })
    }
}

/// A listening socket on `addr`, which can be bound again at once after `weasel` stops.
fn listen(addr: SocketAddr) -> std::io::Result<tokio::net::TcpListener> {
    let socket = match addr {
        SocketAddr::V4(_) => tokio::net::TcpSocket::new_v4()?,
        SocketAddr::V6(_) => tokio::net::TcpSocket::new_v6()?,
    };
    socket.set_reuseaddr(!cfg!(windows))?;
    socket.bind(addr)?;
    socket.listen(1024)
}

impl Server {
    /// Answers one request with a new instance; a trap or an error of `handle` before
    /// the response gives the status 500 (§ 14.2).
    async fn handle(
        self: Arc<Self>,
        request: hyper::Request<hyper::body::Incoming>,
    ) -> Response<WasiBody> {
        let label = format!("{} {}", request.method(), request.uri());
        let request = request.map(|body| body.map_err(Into::into).boxed_unsync());
        let (tx, rx) = oneshot::channel();
        let server = self.clone();
        let instance = tokio::spawn(async move { server.instance(request, tx).await });
        match rx.await {
            Ok(Ok(response)) => {
                // The instance goes on while the body is sent: a trap after the response
                // is printed, and ends the body.
                tokio::spawn(async move {
                    if let Ok(Err(e)) = instance.await {
                        report(&label, &e);
                    }
                });
                response
            }
            Ok(Err(e)) => {
                report(&label, &e);
                internal_error()
            }
            // The instance ended before `handle` was called or returned.
            Err(oneshot::Canceled) => {
                match instance.await {
                    Ok(Err(e)) => report(&label, &e),
                    Ok(Ok(())) => eprintln!("error: request `{label}` received no response"),
                    Err(e) => eprintln!("error: request `{label}` failed: {e}"),
                }
                internal_error()
            }
        }
    }

    /// Runs one instance: calls `handle` with `request`, sends its response on `tx`, then
    /// runs until the task of `handle` has ended, such as when it has written the body.
    async fn instance(
        &self,
        request: hyper::Request<WasiBody>,
        tx: oneshot::Sender<wasmtime::Result<Response<WasiBody>>>,
    ) -> wasmtime::Result<()> {
        let idle = if self.reuse {
            self.idle.lock().unwrap().pop()
        } else {
            None
        };
        if idle.is_some() {
            self.kept.fetch_sub(1, Ordering::Relaxed);
        }
        let (mut store, proxy) = match idle {
            Some(instance) => instance,
            None => {
                let mut store = Store::new(&self.engine, Host::quiet());
                let proxy = self.pre.instantiate_async(&mut store).await?;
                (store, proxy)
            }
        };
        let prepared = Prepared::new(
            store.as_context_mut(),
            &proxy,
            request,
            <Host as WasiHttpView>::http,
            tx,
        )?;
        store
            .run_concurrent(async |accessor| {
                prepared.run(accessor, std::future::pending()).await?;
                std::future::poll_fn(|cx| accessor.poll_no_interesting_tasks(cx)).await;
                wasmtime::Result::<()>::Ok(())
            })
            .await??;
        if self.reuse {
            // The instances kept take slots of the pooling allocator (§ 14.6).
            if self.kept.fetch_add(1, Ordering::Relaxed) < MAX_IDLE {
                self.idle.lock().unwrap().push((store, proxy));
            } else {
                self.kept.fetch_sub(1, Ordering::Relaxed);
            }
        }
        Ok(())
    }
}

/// The most instances kept waiting for a request, for all the worlds served.
const MAX_IDLE: usize = (host::MAX_INSTANCES / 4) as usize;

/// Prints the error of a request on standard error.
fn report(label: &str, error: &wasmtime::Error) {
    match error.downcast_ref::<ErrorCode>() {
        // `handle` returned `result.err(e)`.
        Some(code) => eprintln!(
            "error: request `{label}` failed: {}",
            wasmtime_wasi_http::Error::from(code.clone())
        ),
        None => eprintln!(
            "error: request `{label}` trapped: {}",
            host::trap_reason(error)
        ),
    }
}

/// The response to a request that failed before its response: 500, without a body.
fn internal_error() -> Response<WasiBody> {
    let mut response = Response::new(Empty::new().map_err(|e| match e {}).boxed_unsync());
    *response.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
    response
}
