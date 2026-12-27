mod args;
mod auth;
mod error;
mod http_logger;
mod http_utils;
mod logger;
mod metrics;
mod noscript;
mod server;
mod shutdown;
mod tasks;
mod trash;
mod update;
mod utils;

#[macro_use]
extern crate log;

use crate::args::{build_cli, print_completions, Args, ReloadSource};
use crate::server::Server;
use crate::shutdown::{shutdown_signal, ConnectionGuard, ConnectionTracker};
#[cfg(feature = "tls")]
use crate::utils::{load_certs, load_private_key};

use anyhow::{anyhow, bail, Context, Result};
use args::BindAddr;
use clap_complete::Shell;
use futures_util::future::join_all;

use hyper::{body::Incoming, service::service_fn, Request};
use hyper_util::{
    rt::{TokioExecutor, TokioIo},
    server::conn::auto::Builder,
};
use std::net::{IpAddr, SocketAddr, TcpListener as StdTcpListener};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Duration;
use tokio::sync::{watch, OwnedSemaphorePermit, Semaphore};
use tokio::time::timeout;
use tokio::{net::TcpListener, task::JoinHandle};
#[cfg(feature = "tls")]
use tokio_rustls::{
    rustls::{crypto::ring, ServerConfig},
    TlsAcceptor,
};

#[tokio::main]
async fn main() -> Result<()> {
    let cmd = build_cli();
    let matches = cmd.get_matches();
    if let Some(generator) = matches.get_one::<Shell>("completions") {
        let mut cmd = build_cli();
        print_completions(*generator, &mut cmd);
        return Ok(());
    }
    if matches.subcommand_name() == Some("version") {
        println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let update_requested =
        matches.get_flag("update") || matches.subcommand_name() == Some("update");
    if update_requested {
        match update::upgrade_to_latest().await {
            Ok(result) => {
                match result.status.as_str() {
                    "upgraded" => {
                        println!("duck-fs updated to {} (restart required)", result.version)
                    }
                    "up-to-date" => {
                        println!("duck-fs is up to date ({})", result.version)
                    }
                    other => println!("duck-fs update status: {other}"),
                }
                return Ok(());
            }
            Err(err) => return Err(err.context("Failed to update duck-fs")),
        }
    }
    let mut args = Args::parse(&matches)?;
    logger::init(args.log_file.clone()).map_err(|e| anyhow!("Failed to init logger, {e}"))?;
    let (new_addrs, print_addrs) = check_addrs(&args)?;
    args.addrs = new_addrs;
    let running = Arc::new(AtomicBool::new(true));
    let tracker = Arc::new(ConnectionTracker::new());
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let shutdown_timeout = Duration::from_secs(args.shutdown_timeout);
    let listening = print_listening(&args, &print_addrs)?;
    let (handles, server_handle) = serve(
        args,
        ReloadSource::new(matches),
        running.clone(),
        tracker.clone(),
        shutdown_rx,
    )?;
    println!("{listening}");

    tokio::select! {
        ret = join_all(handles) => {
            for r in ret {
                if let Err(e) = r {
                    error!("{e}");
                }
            }
            Ok(())
        },
        _ = shutdown_signal() => {
            info!("Shutdown signal received, draining in-flight work");
            // Stop the zip/search walks and tell the listeners to stop
            // accepting new connections.
            running.store(false, Ordering::SeqCst);
            let _ = shutdown_tx.send(true);
            // Background copy/move tasks would be aborted mid-write when the
            // process exits, so ask them to stop and report as canceled.
            let canceled = server_handle.tasks().cancel_all();
            if canceled > 0 {
                info!("Canceled {canceled} background task(s)");
            }
            match timeout(shutdown_timeout, async {
                tokio::join!(tracker.wait_idle(), server_handle.tasks().wait_idle());
            })
            .await
            {
                Ok(_) => info!("In-flight work finished"),
                Err(_) => warn!(
                    "Shutdown timed out after {}s, exiting with work still in flight",
                    shutdown_timeout.as_secs()
                ),
            }
            Ok(())
        },
    }
}

fn serve(
    args: Args,
    reload_source: ReloadSource,
    running: Arc<AtomicBool>,
    tracker: Arc<ConnectionTracker>,
    shutdown: watch::Receiver<bool>,
) -> Result<(Vec<JoinHandle<()>>, Arc<Server>)> {
    let addrs = args.addrs.clone();
    let port = args.port;
    let tls_config = (args.tls_cert.clone(), args.tls_key.clone());
    let max_connections = args.max_connections;
    let server_handle = Arc::new(Server::init(args, reload_source, running)?);
    // Excess connections wait (in the OS accept backlog, or briefly in a
    // listener until a slot frees up) instead of being rejected, so a burst is
    // served in order rather than failing with 503.
    let semaphore = Arc::new(Semaphore::new(if max_connections == 0 {
        Semaphore::MAX_PERMITS
    } else {
        max_connections
    }));
    let mut handles = vec![];

    #[cfg(unix)]
    {
        let server_handle = server_handle.clone();
        handles.push(tokio::spawn(reload_on_sighup(server_handle)));
    }
    for bind_addr in addrs.iter() {
        let server_handle = server_handle.clone();
        match bind_addr {
            BindAddr::IpAddr(ip) => {
                let listener = create_listener(SocketAddr::new(*ip, port))
                    .with_context(|| format!("Failed to bind `{ip}:{port}`"))?;

                match &tls_config {
                    #[cfg(feature = "tls")]
                    (Some(cert_file), Some(key_file)) => {
                        let certs = load_certs(cert_file)?;
                        let key = load_private_key(key_file)?;
                        // Select the `ring` provider explicitly instead of relying on
                        // rustls' feature-based auto-detection, which panics when more
                        // than one provider is enabled (e.g. via dev-dependencies).
                        let mut config =
                            ServerConfig::builder_with_provider(Arc::new(ring::default_provider()))
                                .with_safe_default_protocol_versions()?
                                .with_no_client_auth()
                                .with_single_cert(certs, key)?;
                        config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
                        let config = Arc::new(config);
                        let tls_accepter = TlsAcceptor::from(config);
                        let handshake_timeout = Duration::from_secs(10);

                        let mut shutdown = shutdown.clone();
                        let semaphore = semaphore.clone();
                        let tracker = tracker.clone();
                        let server_handle = server_handle.clone();
                        let handle = tokio::spawn(async move {
                            loop {
                                let (stream, addr) = tokio::select! {
                                    _ = shutdown.changed() => break,
                                    ret = listener.accept() => match ret {
                                        Ok(v) => v,
                                        Err(_) => continue,
                                    },
                                };
                                let Some(permit) = acquire_permit(&semaphore, &mut shutdown).await
                                else {
                                    break;
                                };
                                let Some(stream) =
                                    timeout(handshake_timeout, tls_accepter.accept(stream))
                                        .await
                                        .ok()
                                        .and_then(|v| v.ok())
                                else {
                                    continue;
                                };
                                let guard = tracker.track();
                                let stream = TokioIo::new(stream);
                                tokio::spawn(handle_stream(
                                    server_handle.clone(),
                                    stream,
                                    Some(addr),
                                    shutdown.clone(),
                                    guard,
                                    permit,
                                ));
                            }
                        });

                        handles.push(handle);
                    }
                    (None, None) => {
                        let mut shutdown = shutdown.clone();
                        let semaphore = semaphore.clone();
                        let tracker = tracker.clone();
                        let server_handle = server_handle.clone();
                        let handle = tokio::spawn(async move {
                            loop {
                                let (stream, addr) = tokio::select! {
                                    _ = shutdown.changed() => break,
                                    ret = listener.accept() => match ret {
                                        Ok(v) => v,
                                        Err(_) => continue,
                                    },
                                };
                                let Some(permit) = acquire_permit(&semaphore, &mut shutdown).await
                                else {
                                    break;
                                };
                                let guard = tracker.track();
                                let stream = TokioIo::new(stream);
                                tokio::spawn(handle_stream(
                                    server_handle.clone(),
                                    stream,
                                    Some(addr),
                                    shutdown.clone(),
                                    guard,
                                    permit,
                                ));
                            }
                        });
                        handles.push(handle);
                    }
                    _ => {
                        bail!("tls-cert and tls-key must be set together")
                    }
                };
            }
            #[cfg(unix)]
            BindAddr::SocketPath(path) => {
                let socket_path = if path.starts_with("@")
                    && cfg!(any(target_os = "linux", target_os = "android"))
                {
                    let mut path_buf = path.as_bytes().to_vec();
                    path_buf[0] = b'\0';
                    // SAFETY: `path_buf` starts as valid `OsStr` bytes and only
                    // the first byte is replaced with NUL, which is valid in
                    // Unix `OsStr` encoding on Linux/Android.
                    unsafe { std::ffi::OsStr::from_encoded_bytes_unchecked(&path_buf) }
                        .to_os_string()
                } else {
                    let _ = std::fs::remove_file(path);
                    path.into()
                };
                let listener = tokio::net::UnixListener::bind(socket_path)
                    .with_context(|| format!("Failed to bind `{path}`"))?;
                let mut shutdown = shutdown.clone();
                let semaphore = semaphore.clone();
                let tracker = tracker.clone();
                let server_handle = server_handle.clone();
                let handle = tokio::spawn(async move {
                    loop {
                        let (stream, _addr) = tokio::select! {
                            _ = shutdown.changed() => break,
                            ret = listener.accept() => match ret {
                                Ok(v) => v,
                                Err(_) => continue,
                            },
                        };
                        let Some(permit) = acquire_permit(&semaphore, &mut shutdown).await else {
                            break;
                        };
                        let guard = tracker.track();
                        let stream = TokioIo::new(stream);
                        tokio::spawn(handle_stream(
                            server_handle.clone(),
                            stream,
                            None,
                            shutdown.clone(),
                            guard,
                            permit,
                        ));
                    }
                });

                handles.push(handle);
            }
        }
    }
    Ok((handles, server_handle))
}

/// Wait for a connection slot, giving up when a shutdown is requested.
async fn acquire_permit(
    semaphore: &Arc<Semaphore>,
    shutdown: &mut watch::Receiver<bool>,
) -> Option<OwnedSemaphorePermit> {
    tokio::select! {
        _ = shutdown.changed() => None,
        permit = semaphore.clone().acquire_owned() => permit.ok(),
    }
}

async fn handle_stream<T>(
    handle: Arc<Server>,
    stream: TokioIo<T>,
    addr: Option<SocketAddr>,
    mut shutdown: watch::Receiver<bool>,
    _connection: ConnectionGuard,
    _permit: OwnedSemaphorePermit,
) where
    T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let metrics = handle.metrics();
    metrics.connection_open();
    let hyper_service =
        service_fn(move |request: Request<Incoming>| handle.clone().call(request, addr));

    let builder = Builder::new(TokioExecutor::new()).title_case_headers(true);
    let connection = builder.serve_connection_with_upgrades(stream, hyper_service);
    tokio::pin!(connection);

    tokio::select! {
        result = connection.as_mut() => {
            if let Err(_err) = result {
                // This error only appears when the client doesn't send a request and terminate the connection.
                //
                // If client sends one request then terminate connection whenever, it doesn't appear.
            }
        }
        _ = shutdown.changed() => {
            // Finish in-flight requests, then close instead of keeping the
            // connection alive for another one.
            connection.as_mut().graceful_shutdown();
            let _ = connection.await;
        }
    }
    metrics.connection_closed();
}

fn create_listener(addr: SocketAddr) -> Result<TcpListener> {
    use socket2::{Domain, Protocol, Socket, Type};
    let socket = Socket::new(Domain::for_address(addr), Type::STREAM, Some(Protocol::TCP))?;
    if addr.is_ipv6() {
        socket.set_only_v6(true)?;
    }
    // On Windows `SO_REUSEADDR` allows binding an address that is already in use,
    // so a second instance would start successfully but never receive connections.
    // Only set it elsewhere, where it just allows rebinding a port in `TIME_WAIT`.
    #[cfg(not(windows))]
    socket.set_reuse_address(true)?;
    socket.bind(&addr.into())?;
    socket.listen(1024 /* Default backlog */)?;
    let std_listener = StdTcpListener::from(socket);
    std_listener.set_nonblocking(true)?;
    let listener = TcpListener::from_std(std_listener)?;
    Ok(listener)
}

fn check_addrs(args: &Args) -> Result<(Vec<BindAddr>, Vec<BindAddr>)> {
    let mut new_addrs = vec![];
    let mut print_addrs = vec![];
    let has_unspecified = args
        .addrs
        .iter()
        .any(|a| matches!(a, BindAddr::IpAddr(ip) if ip.is_unspecified()));
    let (ipv4_addrs, ipv6_addrs) = if has_unspecified {
        interface_addrs()?
    } else {
        (vec![], vec![])
    };
    for bind_addr in args.addrs.iter() {
        new_addrs.push(bind_addr.clone());
        match bind_addr {
            BindAddr::IpAddr(ip) => match &ip {
                IpAddr::V4(_) => {
                    if ip.is_unspecified() {
                        print_addrs.extend(ipv4_addrs.clone());
                    } else {
                        print_addrs.push(bind_addr.clone());
                    }
                }
                IpAddr::V6(_) => {
                    if ip.is_unspecified() {
                        print_addrs.extend(ipv6_addrs.clone());
                    } else {
                        print_addrs.push(bind_addr.clone());
                    }
                }
            },
            #[cfg(unix)]
            _ => print_addrs.push(bind_addr.clone()),
        }
    }
    print_addrs.sort_unstable();
    Ok((new_addrs, print_addrs))
}

fn interface_addrs() -> Result<(Vec<BindAddr>, Vec<BindAddr>)> {
    let (mut ipv4_addrs, mut ipv6_addrs) = (vec![], vec![]);
    let ifaces =
        if_addrs::get_if_addrs().with_context(|| "Failed to get local interface addresses")?;
    for iface in ifaces.into_iter() {
        let ip = iface.ip();
        if ip.is_ipv4() {
            ipv4_addrs.push(BindAddr::IpAddr(ip))
        }
        if ip.is_ipv6() {
            ipv6_addrs.push(BindAddr::IpAddr(ip))
        }
    }
    Ok((ipv4_addrs, ipv6_addrs))
}

fn print_listening(args: &Args, print_addrs: &[BindAddr]) -> Result<String> {
    let mut output = String::new();
    let urls = print_addrs
        .iter()
        .map(|bind_addr| match bind_addr {
            BindAddr::IpAddr(addr) => {
                let addr = match addr {
                    IpAddr::V4(_) => format!("{}:{}", addr, args.port),
                    IpAddr::V6(_) => format!("[{}]:{}", addr, args.port),
                };
                let protocol = if args.tls_cert.is_some() {
                    "https"
                } else {
                    "http"
                };
                format!("{}://{}{}", protocol, addr, args.uri_prefix)
            }
            #[cfg(unix)]
            BindAddr::SocketPath(path) => path.to_string(),
        })
        .collect::<Vec<_>>();

    if urls.len() == 1 {
        output.push_str(&format!("Listening on {}", urls[0]))
    } else {
        let info = urls
            .iter()
            .map(|v| format!("  {v}"))
            .collect::<Vec<String>>()
            .join("\n");
        output.push_str(&format!("Listening on:\n{info}\n"))
    }

    Ok(output)
}

/// Reload the configuration file every time `SIGHUP` is received.
#[cfg(unix)]
async fn reload_on_sighup(server: Arc<Server>) {
    use tokio::signal::unix::{signal, SignalKind};

    let mut stream = match signal(SignalKind::hangup()) {
        Ok(stream) => stream,
        Err(e) => {
            error!("Failed to install SIGHUP handler, {e}");
            return;
        }
    };
    loop {
        stream.recv().await;
        info!("Received SIGHUP");
        server.reload_config();
    }
}
