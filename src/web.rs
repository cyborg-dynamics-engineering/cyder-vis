//! The GUI stays on the host's main thread, just as it does with eframe.
//! Only input events and egui's painted output cross the loopback connection.
mod input;
mod paint;
#[cfg(test)]
mod tests;

use crate::app::App;
use axum::{
    Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::rand::{SecureRandom, SystemRandom};
use std::{
    ffi::OsString,
    net::{Ipv4Addr, TcpListener},
    sync::mpsc::{self, SyncSender},
    time::{Duration, Instant},
};
use tokio::sync::oneshot;

pub const WEB_USAGE: &str = "Usage: cydervis web [--port PORT] [--demo] [--open]

Open the private URL printed in this terminal on the same computer.
  --port PORT   Listen on this loopback port (default 8080, 0 chooses a free port)
  --open        Open the private link in the default browser
  --demo        Start with the simulated IMU dashboard

Use Transmit to enable CAN sends after connecting. Cyclic sends continue
in hidden tabs. Stop All TX, disconnect, reload or close the page to disarm.";

enum Request {
    Draw {
        input: input::Frame,
        reply: oneshot::Sender<Vec<u8>>,
    },
    KeepAlive(oneshot::Sender<()>),
    StopTx,
}

#[derive(Clone)]
struct Server {
    host: String,
    key: String,
    requests: SyncSender<Request>,
}

pub fn serve(args: &[OsString]) -> Result<(), String> {
    let mut port = 8080;
    let mut demo = false;
    let mut open = false;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--port" {
            port = args
                .next()
                .and_then(|s| s.to_str()?.parse::<u16>().ok())
                .ok_or(WEB_USAGE)?;
        } else if arg == "--open" {
            open = true;
        } else if arg == "--demo" {
            demo = true;
        } else {
            return Err(WEB_USAGE.into());
        }
    }

    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .map_err(|e| format!("Cannot listen on 127.0.0.1:{port} ({e}). Try --port 0."))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    let host = if addr.port() == 80 {
        addr.ip().to_string()
    } else {
        addr.to_string()
    };
    let mut random = [0; 24];
    SystemRandom::new()
        .fill(&mut random)
        .map_err(|e| e.to_string())?;
    let key = URL_SAFE_NO_PAD.encode(random);
    let url = format!("http://{host}/#{key}");
    // One draw, one outstanding heartbeat and a stop on tab closure.
    let (requests, frames) = mpsc::sync_channel(3);
    let server = Server {
        host,
        key,
        requests,
    };
    let ctx = egui::Context::default();
    ctx.set_embed_viewports(true);
    let mut app = App::browser(&ctx, demo).map_err(|e| e.to_string())?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let thread = std::thread::spawn(move || {
        runtime.block_on(async {
            let socket = tokio::net::TcpListener::from_std(listener)?;
            tokio::select! {
                result = axum::serve(socket, router(server)) => result,
                result = tokio::signal::ctrl_c() => result,
            }
        })
    });
    println!("Open this private CyderVis link on this computer:\n{url}\nCtrl+C to stop.");
    if open && webbrowser::open(&url).is_err() {
        eprintln!("Could not open the default browser. Use the private link above.");
    }
    let start = Instant::now();
    let mut painter = paint::Painter::default();
    let mut active = false;
    loop {
        match frames.recv_timeout(Duration::from_secs(30)) {
            Ok(Request::StopTx) => app.browser_frame(false),
            Ok(Request::KeepAlive(ack)) => {
                if ack.send(()).is_ok() {
                    app.browser_frame(true);
                }
            }
            Ok(Request::Draw { input, reply }) => {
                if reply.is_closed() {
                    continue;
                }
                active = true;
                let fresh = input.fresh;
                app.browser_frame(!fresh);
                let input = input.into_raw(start.elapsed().as_secs_f64());
                let output = ctx.run(input, |ctx| app.draw(ctx));
                let frame = painter.encode(&ctx, output, fresh);
                let _ = reply.send(frame);
            }
            Err(mpsc::RecvTimeoutError::Timeout) if active => {
                app.disconnect_all();
                active = false;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    app.disconnect_all();
    thread
        .join()
        .map_err(|_| "HTTP server stopped unexpectedly.")?
        .map_err(|e| e.to_string())
}

fn asset(content_type: &'static str, data: &'static [u8]) -> axum::routing::MethodRouter<Server> {
    get(async move || ([(header::CONTENT_TYPE, content_type)], data))
}

fn router(server: Server) -> Router {
    Router::new()
        .route("/", get(async || Html(include_str!("../web/index.html"))))
        .route("/app.js", asset("text/javascript", include_bytes!("../web/app.js")))
        .route("/controls.js", asset("text/javascript", include_bytes!("../web/controls.js")))
        .route("/paint.js", asset("text/javascript", include_bytes!("../web/paint.js")))
        .route("/app.css", asset("text/css", include_bytes!("../web/app.css")))
        .route("/icon.png", asset("image/png", include_bytes!("../assets/icon_flat.png")))
        .route("/frame", post(frame))
        .route("/watch-tx", post(watch_tx))
        .with_state(server)
        .layer(DefaultBodyLimit::max(512 * 1024))
        .layer(axum::middleware::map_response(async |mut response: Response| {
            let headers = response.headers_mut();
            headers.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
            headers.insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
            headers.insert(header::CONTENT_SECURITY_POLICY,
                "default-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'".parse().unwrap());
            response
        }))
}

fn authorize(server: &Server, headers: &HeaderMap) -> Result<(), StatusCode> {
    // The launch key comes from the URL fragment, never a request URL, cookie
    // or referrer. Do not grant access just because a request came from localhost.
    if !headers
        .get(header::HOST)
        .is_some_and(|h| h == server.host.as_str())
        || !headers
            .get(header::ORIGIN)
            .is_some_and(|h| h == format!("http://{}", server.host).as_str())
        || !headers
            .get("x-cydervis")
            .is_some_and(|h| h == server.key.as_str())
    {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(())
}

// A tab can close without running any page-close handlers. Hyper drops the
// outstanding request when its connection closes. Requesting one heartbeat
// at a time from the host keeps TX alive when the browser suspends timers.
struct StopOnDrop(SyncSender<Request>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        let _ = self.0.try_send(Request::StopTx);
    }
}

async fn watch_tx(
    State(server): State<Server>,
    headers: HeaderMap,
) -> Result<StatusCode, StatusCode> {
    authorize(&server, &headers)?;
    let _stop = StopOnDrop(server.requests.clone());
    loop {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let (ack, done) = oneshot::channel();
        server
            .requests
            .try_send(Request::KeepAlive(ack))
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        done.await.map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    }
}

async fn frame(
    State(server): State<Server>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Result<Response, StatusCode> {
    authorize(&server, &headers)?;
    let input = serde_json::from_slice(&bytes).map_err(|_| StatusCode::BAD_REQUEST)?;
    let (reply, result) = oneshot::channel();
    server
        .requests
        .try_send(Request::Draw { input, reply })
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let packet = result
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(([(header::CONTENT_TYPE, "application/octet-stream")], packet).into_response())
}
