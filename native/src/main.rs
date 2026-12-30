mod app;
mod avatar;
mod client;
mod theme;
mod time_util;
mod types;

use std::env;
use std::time::Instant;

use eframe::egui;

struct CliArgs {
    api_base: String,
    fullscreen: bool,
    width: f32,
    height: f32,
    bench_secs: Option<f64>,
}

fn parse_size(raw: &str) -> Result<(f32, f32), String> {
    let (w_str, h_str) = raw
        .split_once('x')
        .or_else(|| raw.split_once('X'))
        .ok_or_else(|| format!("invalid --size '{raw}': expected WxH (e.g. 1280x800)"))?;
    let w: f32 = w_str
        .trim()
        .parse()
        .map_err(|_| format!("invalid width in --size '{raw}'"))?;
    let h: f32 = h_str
        .trim()
        .parse()
        .map_err(|_| format!("invalid height in --size '{raw}'"))?;
    if !w.is_finite() || !h.is_finite() || w < 320.0 || h < 240.0 {
        return Err(format!("--size '{raw}' must be at least 320x240"));
    }
    Ok((w, h))
}

fn parse_args() -> Result<CliArgs, String> {
    let mut api_base = env::var("DECK_API_BASE")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "http://127.0.0.1:8930".to_string());
    let mut fullscreen = false;
    let mut width = 1280.0f32;
    let mut height = 800.0f32;
    let mut bench_secs = None;

    let mut iter = env::args().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--api" => {
                api_base = iter
                    .next()
                    .ok_or_else(|| "--api requires a URL argument".to_string())?;
            }
            s if s.starts_with("--api=") => {
                api_base = s["--api=".len()..].to_string();
            }
            "--fullscreen" | "--kiosk" => {
                fullscreen = true;
            }
            "--size" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "--size requires a WxH argument".to_string())?;
                let (w, h) = parse_size(&raw)?;
                width = w;
                height = h;
            }
            s if s.starts_with("--size=") => {
                let (w, h) = parse_size(&s["--size=".len()..])?;
                width = w;
                height = h;
            }
            "--bench-secs" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "--bench-secs requires a number".to_string())?;
                let secs: f64 = raw
                    .parse()
                    .map_err(|_| format!("invalid --bench-secs value '{raw}'"))?;
                if !secs.is_finite() || secs <= 0.0 {
                    return Err("--bench-secs must be > 0".to_string());
                }
                bench_secs = Some(secs);
            }
            s if s.starts_with("--bench-secs=") => {
                let raw = &s["--bench-secs=".len()..];
                let secs: f64 = raw
                    .parse()
                    .map_err(|_| format!("invalid --bench-secs value '{raw}'"))?;
                if !secs.is_finite() || secs <= 0.0 {
                    return Err("--bench-secs must be > 0".to_string());
                }
                bench_secs = Some(secs);
            }
            "-h" | "--help" => {
                println!(
                    "Usage: deck-assistant-ui-native [OPTIONS]\n\
                     \n\
                     Options:\n\
                       --api <url>        Daemon base URL (env: DECK_API_BASE, default: http://127.0.0.1:8930)\n\
                       --fullscreen       Launch fullscreen\n\
                       --kiosk            Launch borderless fullscreen for smart displays\n\
                       --size WxH         Initial window size (default: 1280x800)\n\
                       --bench-secs N     Run continuously for N seconds, print frame/FPS/TTFF stats, and exit\n\
                       -h, --help         Show this help"
                );
                std::process::exit(0);
            }
            other => {
                return Err(format!("unknown argument '{other}' (try --help)"));
            }
        }
    }

    Ok(CliArgs {
        api_base,
        fullscreen,
        width,
        height,
        bench_secs,
    })
}

fn main() -> eframe::Result<()> {
    let process_start = Instant::now();
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(2);
        }
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Deck Assistant")
        .with_inner_size([args.width, args.height])
        .with_min_inner_size([640.0, 420.0]);

    if args.fullscreen {
        viewport = viewport.with_fullscreen(true).with_decorations(false);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let api_base = args.api_base;
    let bench_secs = args.bench_secs;
    eframe::run_native(
        "Deck Assistant",
        options,
        Box::new(move |cc| Ok(Box::new(app::DeckApp::new(cc, api_base, bench_secs, process_start)))),
    )
}
