//! kcr-server:
//!
//!   kcr-server init --data DIR --origin HOST/log
//!   kcr-server serve --data DIR --key HEX --pages DIR --listen stdin|ADDRESS:PORT
//!   kcr-server export --data DIR OUT
//!   kcr-server install --data DIR --key HEX DIR
//!
//! - --key is the registry's public key, 64 lowercase hex digits. --pages is registry/web's build.
//! - --listen stdin takes the listening Unix socket systemd hands over (registry/deploy/). A TCP address
//!   must be loopback; it is for a test registry on one computer.
//! - SIGHUP serves what was installed since. SIGTERM and SIGINT stop.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::sync::Arc;

use kcr_core::note::Origin;
use kcr_core::public_key_from_hex;
use kcr_server::api::{PER_MINUTE, Registry, router};
use kcr_server::pages::Pages;
use kcr_server::{Error, now, operate};
use tokio::net::{TcpListener, UnixListener};
use tokio::signal::unix::{SignalKind, signal};

fn main() -> Result<(), Error> {
    run(std::env::args().skip(1).collect())
}

/// The options after the command, each once, and what is left.
struct Options {
    named: BTreeMap<String, String>,
    rest: Vec<String>,
}

impl Options {
    fn parse(arguments: &[String], allowed: &[&str], others: usize) -> Result<Self, Error> {
        let (mut named, mut rest) = (BTreeMap::new(), Vec::new());
        let mut all = arguments.iter();
        while let Some(argument) = all.next() {
            if !argument.starts_with("--") {
                rest.push(argument.clone());
                continue;
            }
            let value = all.next().ok_or(Error::Usage)?.clone();
            if !allowed.contains(&argument.as_str())
                || named.insert(argument.clone(), value).is_some()
            {
                return Err(Error::Usage);
            }
        }
        if rest.len() != others {
            return Err(Error::Usage);
        }
        Ok(Self { named, rest })
    }

    fn get(&self, name: &str) -> Result<&str, Error> {
        match self.named.get(name) {
            Some(value) => Ok(value),
            None => Err(Error::Usage),
        }
    }

    fn path(&self, name: &str) -> Result<PathBuf, Error> {
        Ok(PathBuf::from(self.get(name)?))
    }

    fn only(&self) -> Result<PathBuf, Error> {
        match self.rest.first() {
            Some(path) => Ok(PathBuf::from(path)),
            None => Err(Error::Usage),
        }
    }
}

fn run(arguments: Vec<String>) -> Result<(), Error> {
    let (command, rest) = arguments.split_first().ok_or(Error::Usage)?;
    match command.as_str() {
        "init" => {
            let options = Options::parse(rest, &["--data", "--origin"], 0)?;
            operate::init(
                &options.path("--data")?,
                &Origin::new(options.get("--origin")?)?,
            )
        }
        "export" => {
            let options = Options::parse(rest, &["--data"], 1)?;
            operate::export(&options.path("--data")?, &options.only()?, now()?.0)
        }
        "install" => {
            let options = Options::parse(rest, &["--data", "--key"], 1)?;
            let key = public_key_from_hex(options.get("--key")?)?;
            operate::install(&options.path("--data")?, &options.only()?, &key)
        }
        "serve" => {
            let options = Options::parse(rest, &["--data", "--key", "--pages", "--listen"], 0)?;
            let registry = Registry::open(
                options.path("--data")?,
                public_key_from_hex(options.get("--key")?)?,
                Pages::read(&options.path("--pages")?)?,
                PER_MINUTE,
                Box::new(now),
            )?;
            // A panic's message could hold part of a request: say nothing.
            std::panic::set_hook(Box::new(|_| {}));
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|_| Error::Listen)?
                .block_on(serve(Arc::new(registry), options.get("--listen")?))
        }
        _ => Err(Error::Usage),
    }
}

async fn serve(registry: Arc<Registry>, listen: &str) -> Result<(), Error> {
    let mut hangup = signal(SignalKind::hangup()).map_err(|_| Error::Listen)?;
    let mut stop = signal(SignalKind::terminate()).map_err(|_| Error::Listen)?;
    let mut interrupt = signal(SignalKind::interrupt()).map_err(|_| Error::Listen)?;
    let routes = router(Arc::clone(&registry));
    let stopped = async move {
        std::future::poll_fn(|context| {
            if stop.poll_recv(context).is_ready() || interrupt.poll_recv(context).is_ready() {
                return std::task::Poll::Ready(());
            }
            std::task::Poll::Pending
        })
        .await;
    };
    let reloads = tokio::spawn(async move {
        while hangup.recv().await.is_some() {
            let registry = Arc::clone(&registry);
            // A failed reload leaves nothing served; the proofs' 503 says so.
            if !matches!(
                tokio::task::spawn_blocking(move || registry.reload()).await,
                Ok(Ok(()))
            ) {
                continue;
            }
        }
    });
    let served = if listen == "stdin" {
        let owned = std::io::stdin()
            .as_fd()
            .try_clone_to_owned()
            .map_err(|_| Error::Listen)?;
        let listener = std::os::unix::net::UnixListener::from(owned);
        listener.local_addr().map_err(|_| Error::Listen)?;
        listener.set_nonblocking(true).map_err(|_| Error::Listen)?;
        let listener = UnixListener::from_std(listener).map_err(|_| Error::Listen)?;
        axum::serve(listener, routes)
            .with_graceful_shutdown(stopped)
            .await
    } else {
        let address: SocketAddr = listen.parse().map_err(|_| Error::Usage)?;
        if !address.ip().is_loopback() {
            return Err(Error::Usage);
        }
        let listener = TcpListener::bind(address)
            .await
            .map_err(|_| Error::Listen)?;
        axum::serve(listener, routes)
            .with_graceful_shutdown(stopped)
            .await
    };
    reloads.abort();
    served.map_err(|_| Error::Listen)
}
