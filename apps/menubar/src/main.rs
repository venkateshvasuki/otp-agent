#![forbid(unsafe_code)]

//! Menu-bar status app: shows agent running/stopped and per-source access
//! status.  Never displays OTP values.

use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use clap::Parser;
use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIconBuilder};
use winit::application::ApplicationHandler;
use winit::event::StartCause;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};

mod registry_view;
mod status;

use otp_core::config::Config;

/// Arguments for the menu-bar status app.
#[derive(Debug, Parser)]
#[command(name = "otp-menubar", version, about = "OTP Agent menu-bar status")]
struct MenubarArgs {
    /// Path to the config file. Paths in the file are used literally.
    #[arg(short, long, value_name = "PATH", default_value = "config.toml")]
    config: PathBuf,
}

fn main() {
    let args = match MenubarArgs::try_parse() {
        Ok(args) => args,
        Err(e) => e.exit(),
    };
    #[allow(clippy::expect_used)]
    let event_loop = EventLoop::<()>::with_user_event()
        .build()
        .expect("winit event loop creation");

    event_loop.set_control_flow(ControlFlow::Wait);

    let proxy = event_loop.create_proxy();

    let mut app = MenubarApp::new(&args.config, proxy);
    #[allow(clippy::expect_used)]
    event_loop.run_app(&mut app).expect("event loop");
}

struct MenubarApp {
    tray: Option<tray_icon::TrayIcon>,
    cfg: Config,
    proxy: EventLoopProxy<()>,
    last_refresh: Instant,
}

impl MenubarApp {
    fn new(config_path: &std::path::Path, proxy: EventLoopProxy<()>) -> Self {
        let cfg = Config::load(config_path).unwrap_or_else(|e| {
            eprintln!("menubar: config load error ({e})");
            std::process::exit(2);
        });
        Self {
            tray: None,
            cfg,
            proxy,
            last_refresh: Instant::now(),
        }
    }

    fn start_timer(&self) {
        let proxy = self.proxy.clone();
        let refresh_secs = self.cfg.menubar_refresh_secs;
        thread::spawn(move || loop {
            thread::sleep(Duration::from_secs(refresh_secs));
            let _ = proxy.send_event(());
        });
    }

    fn build_initial_menu() -> Menu {
        let labels = Labels {
            agent: "Agent: starting…".into(),
            chrome: "Chrome: starting…".into(),
            messages: "Messages: …".into(),
            mail: "Mail: …".into(),
            gmail: "Gmail: …".into(),
            domains: Vec::new(),
        };
        add_menu_items(Menu::new(), &labels)
    }
}

impl ApplicationHandler<()> for MenubarApp {
    fn new_events(&mut self, _event_loop: &ActiveEventLoop, cause: StartCause) {
        if matches!(cause, StartCause::Init) {
            let menu = Self::build_initial_menu();
            let icon = make_dot_icon();

            #[allow(clippy::expect_used)]
            let tray = TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_icon(icon)
                .with_tooltip("OTP Agent")
                .build()
                .expect("tray icon creation");

            self.tray = Some(tray);
            self.start_timer();

            self.probe_and_write();
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _event: ()) {
        let elapsed = self.last_refresh.elapsed();
        if elapsed.as_secs() < self.cfg.menubar_refresh_secs {
            return;
        }
        self.last_refresh = Instant::now();
        self.probe_and_write();
        self.refresh_menu();
    }

    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {}
    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {}
    fn window_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _window_id: winit::window::WindowId,
        _event: winit::event::WindowEvent,
    ) {
    }
    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {}
    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {}
}

impl MenubarApp {
    fn probe_and_write(&self) {
        let messages = status::probe_messages(&self.cfg.resolve_path(&self.cfg.default_db_path));
        let mail = status::probe_mail(&self.cfg.resolve_path(&self.cfg.default_mail_path));
        let gmail = derive_gmail_state(&self.cfg.resolve_path(&self.cfg.default_gmail_token_path));
        let now = current_epoch();

        let block = status::AccessBlock {
            messages,
            mail,
            gmail,
            probed_at: now,
        };

        status::write_access(
            &block,
            &self.cfg.resolve_path(&self.cfg.default_status_path),
        );
    }

    fn refresh_menu(&mut self) {
        let labels = compute_labels(&self.cfg);
        let new_menu = add_menu_items(Menu::new(), &labels);

        if let Some(ref tray) = self.tray {
            tray.set_menu(Some(Box::new(new_menu)));
        }
    }
}

#[allow(clippy::expect_used)]
fn add_menu_items(menu: Menu, labels: &Labels) -> Menu {
    menu.append(&MenuItem::new(&labels.agent, false, None))
        .expect("menu append");
    menu.append(&MenuItem::new(&labels.chrome, false, None))
        .expect("menu append");
    menu.append(&PredefinedMenuItem::separator())
        .expect("menu append");
    menu.append(&MenuItem::new(&labels.messages, false, None))
        .expect("menu append");
    menu.append(&MenuItem::new(&labels.mail, false, None))
        .expect("menu append");
    menu.append(&MenuItem::new(&labels.gmail, false, None))
        .expect("menu append");
    // Domain aliases: disabled items, read-only; never edited.
    if !labels.domains.is_empty() {
        menu.append(&PredefinedMenuItem::separator())
            .expect("menu append");
        for label in &labels.domains {
            menu.append(&MenuItem::new(label, false, None))
                .expect("menu append");
        }
    }
    menu.append(&PredefinedMenuItem::separator())
        .expect("menu append");
    menu.append(&PredefinedMenuItem::quit(None))
        .expect("menu append");
    menu
}

fn compute_labels(cfg: &Config) -> Labels {
    let doc = status::read(&cfg.resolve_path(&cfg.default_status_path));
    let now = current_epoch();
    let stale_secs = cfg.status_stale_seconds;

    let (agent, chrome) = host_derived(&doc, now, stale_secs);
    let (messages, mail) = access_derived(&doc, now, stale_secs);
    let gmail = gmail_label(&doc, now, stale_secs);
    let domains = domain_labels(cfg);

    Labels {
        agent: format!("Agent: {agent}"),
        chrome: format!("Chrome: {chrome}"),
        messages: format!("Messages: {messages}"),
        mail: format!("Mail: {mail}"),
        gmail: format!("Gmail: {gmail}"),
        domains,
    }
}

fn domain_labels(cfg: &Config) -> Vec<String> {
    match registry_view::load(&cfg.resolve_path(&cfg.default_registry_path), cfg) {
        registry_view::RegistryView::Loaded(entries) => entries
            .into_iter()
            .map(|e| format!("{} → {}", e.hostname, e.aliases.join(", ")))
            .collect(),
        registry_view::RegistryView::None => vec!["Domain registry: none".to_string()],
        registry_view::RegistryView::Error(msg) => {
            vec![format!("Domain registry: {msg}")]
        }
    }
}

fn host_derived(
    doc: &status::StatusDoc,
    now: i64,
    stale_secs: u64,
) -> (&'static str, &'static str) {
    match doc.host_last_seen_at {
        Some(ts) if (now.saturating_sub(ts) as u64) <= stale_secs => ("running", "connected"),
        _ => ("stopped", "not seen"),
    }
}

fn access_derived(doc: &status::StatusDoc, now: i64, stale_secs: u64) -> (String, String) {
    match &doc.access {
        Some(block) if (now.saturating_sub(block.probed_at) as u64) <= stale_secs => {
            (block.messages.to_string(), block.mail.to_string())
        }
        _ => ("unknown".to_string(), "unknown".to_string()),
    }
}

fn gmail_label(doc: &status::StatusDoc, now: i64, stale_secs: u64) -> String {
    match &doc.access {
        Some(block) if (now.saturating_sub(block.probed_at) as u64) <= stale_secs => {
            block.gmail.to_string()
        }
        Some(_) => "unknown".to_string(),
        None => status::GmailState::NotConfigured.to_string(),
    }
}

fn current_epoch() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

/// Gmail state from the configured token path: no network probe.
fn derive_gmail_state(token_path: &std::path::Path) -> status::GmailState {
    let path = token_path;
    let Ok(meta) = std::fs::metadata(path) else {
        return status::GmailState::NotConfigured;
    };
    if !meta.is_file() {
        return status::GmailState::NotConfigured;
    }
    match std::fs::File::open(path) {
        Ok(_) => status::GmailState::Ok,
        Err(_) => status::GmailState::Unavailable,
    }
}

#[allow(clippy::expect_used)]
fn make_dot_icon() -> Icon {
    let size: u32 = 16;
    let scale: u32 = 2;
    let pixels = size * scale;
    let mut rgba = vec![0u8; (pixels * pixels * 4) as usize];

    let center = (pixels / 2) as i32;
    let radius = (pixels / 3) as i32;

    for y in 0..pixels {
        for x in 0..pixels {
            let dx = x as i32 - center;
            let dy = y as i32 - center;
            if dx * dx + dy * dy <= radius * radius {
                let i = ((y * pixels + x) * 4) as usize;
                rgba[i] = 0;
                rgba[i + 1] = 0;
                rgba[i + 2] = 0;
                rgba[i + 3] = 255;
            }
        }
    }

    Icon::from_rgba(rgba, pixels, pixels).expect("valid icon dimensions")
}

struct Labels {
    agent: String,
    chrome: String,
    messages: String,
    mail: String,
    gmail: String,
    domains: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(host_last_seen_at: Option<i64>, probed_at: Option<i64>) -> status::StatusDoc {
        status::StatusDoc {
            access: probed_at.map(|ts| status::AccessBlock {
                messages: status::AccessState::Ok,
                mail: status::AccessState::Denied,
                gmail: status::GmailState::NotConfigured,
                probed_at: ts,
            }),
            host_last_seen_at,
            last_retrieval: None,
        }
    }

    #[test]
    fn host_state_follows_freshness() {
        let now = 1_000;
        // Exactly at the threshold: still fresh.
        assert_eq!(
            host_derived(&doc(Some(now - 30), None), now, 30),
            ("running", "connected")
        );
        // One second past: stopped.
        assert_eq!(
            host_derived(&doc(Some(now - 31), None), now, 30),
            ("stopped", "not seen")
        );
        // Never seen: stopped.
        assert_eq!(
            host_derived(&doc(None, None), now, 30),
            ("stopped", "not seen")
        );
    }

    #[test]
    fn access_state_follows_freshness() {
        let now = 1_000;
        assert_eq!(
            access_derived(&doc(None, Some(now - 30)), now, 30),
            ("ok".to_string(), "denied".to_string())
        );
        assert_eq!(
            access_derived(&doc(None, Some(now - 31)), now, 30),
            ("unknown".to_string(), "unknown".to_string())
        );
    }

    #[test]
    fn gmail_label_follows_freshness() {
        let now = 1_000;
        assert_eq!(
            gmail_label(&doc(None, Some(now)), now, 30),
            "not configured"
        );
        assert_eq!(gmail_label(&doc(None, Some(now - 31)), now, 30), "unknown");
        assert_eq!(gmail_label(&doc(None, None), now, 30), "not configured");
    }

    #[test]
    fn derive_gmail_state_follows_token_file() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("menubar_gmail_state_{}_{}", std::process::id(), id));
        std::fs::create_dir_all(&dir).unwrap();
        struct Guard(std::path::PathBuf);
        impl Drop for Guard {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _guard = Guard(dir.clone());

        let token = dir.join("gmail.token");
        std::fs::write(&token, b"{}").unwrap();
        // Absolute paths are used as configured.
        assert_eq!(derive_gmail_state(&token), status::GmailState::Ok);

        assert_eq!(
            derive_gmail_state(&dir.join("missing.token")),
            status::GmailState::NotConfigured
        );

        let unreadable = dir.join("unreadable.token");
        std::fs::write(&unreadable, b"{}").unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o000)).unwrap();
        }
        // A root process bypasses the mode check; only assert when the
        // open really fails.
        if std::fs::File::open(&unreadable).is_err() {
            assert_eq!(
                derive_gmail_state(&unreadable),
                status::GmailState::Unavailable
            );
        }
    }

    #[test]
    fn domain_labels_formats_loaded_none_and_error() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let cfg = Config::default();

        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "menubar_domain_labels_{}_{}",
            std::process::id(),
            id
        ));
        std::fs::create_dir_all(&dir).unwrap();
        struct Guard(std::path::PathBuf);
        impl Drop for Guard {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _guard = Guard(dir.clone());
        let content = r#"[domains]
"accounts.example.com" = ["Example Inc", "example.com"]
"#;
        let good = dir.join("domains.toml");
        std::fs::write(&good, content).unwrap();

        assert_eq!(
            domain_labels(&Config {
                default_registry_path: good.to_string_lossy().into_owned(),
                ..cfg
            }),
            vec!["accounts.example.com → Example Inc, example.com".to_string()]
        );

        assert_eq!(
            domain_labels(&Config {
                default_registry_path: dir.join("missing.toml").to_string_lossy().into_owned(),
                ..Config::default()
            }),
            vec!["Domain registry: none".to_string()]
        );

        let bad = dir.join("bad.toml");
        std::fs::write(&bad, "not toml [[[").unwrap();
        let labels = domain_labels(&Config {
            default_registry_path: bad.to_string_lossy().into_owned(),
            ..Config::default()
        });
        assert_eq!(labels.len(), 1);
        assert!(labels[0].starts_with("Domain registry: "));
    }
}
