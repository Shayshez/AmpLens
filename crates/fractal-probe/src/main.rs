//! fractal-probe: a tiny terminal tool to see what a Fractal unit sends and answers.
//!
//!   fractal-probe ports            list MIDI ports
//!   fractal-probe listen           print every SysEx frame the unit sends (sends nothing)
//!   fractal-probe amp [block]      ask once for the amp model (default block 58 = Amp 1)
//!   fractal-probe status           ask for the block status dump (bypass / channel)
//!
//! Optional: --port "<part of port name>" to pick a port by name.

use fractal_sysex as fx;
use midir::{Ignore, MidiInput, MidiOutput};
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut port_filter: Option<String> = None;
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--port" && i + 1 < args.len() {
            port_filter = Some(args[i + 1].to_lowercase());
            i += 2;
        } else {
            rest.push(args[i].clone());
            i += 1;
        }
    }
    let cmd = rest.first().map(String::as_str).unwrap_or("help");
    let result = match cmd {
        "ports" => list_ports(),
        "listen" => listen(port_filter),
        "amp" => {
            let block = rest.get(1).and_then(|s| s.parse().ok()).unwrap_or(fx::AMP_BLOCKS[0]);
            query(port_filter, |d| fx::query_amp_model(d, block))
        }
        "status" => query(port_filter, fx::query_status_dump),
        "diag" => diag(port_filter),
        _ => {
            println!("usage: fractal-probe ports | listen | amp [block] | status | diag  [--port NAME]");
            Ok(())
        }
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

type Res = Result<(), Box<dyn std::error::Error>>;

fn diag(port_filter: Option<String>) -> Res {
    println!("== status dump ==");
    query(port_filter.clone(), fx::query_status_dump)?;
    println!("\n== preset name ==");
    query(port_filter.clone(), fx::query_patch_name)?;
    for b in [58u16, 59] {
        println!("\n== amp model, block {b} ==");
        query(port_filter.clone(), |d| fx::query_amp_model(d, b))?;
    }
    println!("\n== amp block 58, parameters 0-3 (for comparison) ==");
    for prm in 0u16..=3 {
        query(port_filter.clone(), |d| fx::query_param_display(d, 58, prm))?;
    }
    Ok(())
}

fn list_ports() -> Res {
    let input = MidiInput::new("fractal-probe")?;
    let output = MidiOutput::new("fractal-probe")?;
    println!("Inputs:");
    for p in input.ports() {
        println!("  {}", input.port_name(&p)?);
    }
    println!("Outputs:");
    for p in output.ports() {
        println!("  {}", output.port_name(&p)?);
    }
    Ok(())
}

fn matches(name: &str, filter: &Option<String>) -> bool {
    match filter {
        Some(f) => name.to_lowercase().contains(f),
        None => fx::Device::from_port_name(name).is_some(),
    }
}

fn open_input(filter: &Option<String>, tx: mpsc::Sender<Vec<u8>>) -> Result<(midir::MidiInputConnection<()>, String), Box<dyn std::error::Error>> {
    let mut input = MidiInput::new("fractal-probe-in")?;
    input.ignore(Ignore::None);
    let port = input
        .ports()
        .into_iter()
        .find(|p| input.port_name(p).map(|n| matches(&n, filter)).unwrap_or(false))
        .ok_or("no Fractal input port found (try: fractal-probe ports, then --port NAME)")?;
    let name = input.port_name(&port)?;
    let conn = input.connect(&port, "fractal-probe-in", move |_, msg, _| {
        let _ = tx.send(msg.to_vec());
    }, ())?;
    Ok((conn, name))
}

/// Tempo (0x10) and tuner (0x11) frames arrive constantly; hide them.
fn is_realtime_noise(bytes: &[u8]) -> bool {
    fx::is_fractal(bytes) && matches!(bytes[5], 0x10 | 0x11)
}

fn describe(bytes: &[u8]) -> String {
    match fx::parse(bytes) {
        None => String::new(),
        Some(p) => {
            let cs = if p.checksum_ok { "" } else { " [checksum mismatch]" };
            let what = match p.message {
                fx::Message::ParamDisplay(pd) => format!(
                    "param block={} param={} raw={} value={:?} text=\"{}\"",
                    pd.block, pd.param, pd.raw, pd.value, pd.text
                ),
                fx::Message::BlockString { block, param, text } => format!("string block={block} param={param} \"{text}\""),
                fx::Message::StatusDump(v) => v
                    .iter()
                    .map(|b| format!("{}:{}{}", b.block, (b'A' + b.channel) as char, if b.bypassed { "(byp)" } else { "" }))
                    .collect::<Vec<_>>()
                    .join(" "),
                fx::Message::PatchName { number, name } => format!("preset {number} \"{name}\""),
                fx::Message::Scene(s) => format!("scene {}", s + 1),
                fx::Message::Other { func } => format!("function 0x{func:02X}"),
            };
            format!("  -> {} {what}{cs}", p.device.name())
        }
    }
}

fn listen(filter: Option<String>) -> Res {
    let (tx, rx) = mpsc::channel();
    let (_conn, name) = open_input(&filter, tx)?;
    println!("Listening on \"{name}\" (Ctrl+C to stop). Change amps in FM9-Edit or on the unit.");
    let start = Instant::now();
    for msg in rx {
        if msg.first() == Some(&0xF0) && !is_realtime_noise(&msg) {
            println!("{:9.3}  {}{}", start.elapsed().as_secs_f64(), fx::to_hex(&msg), describe(&msg));
        }
    }
    Ok(())
}

fn query(filter: Option<String>, build: impl Fn(fx::Device) -> Vec<u8>) -> Res {
    let (tx, rx) = mpsc::channel();
    let (_conn, in_name) = open_input(&filter, tx)?;
    let output = MidiOutput::new("fractal-probe-out")?;
    let port = output
        .ports()
        .into_iter()
        .find(|p| output.port_name(p).map(|n| matches(&n, &filter)).unwrap_or(false))
        .ok_or("no Fractal output port found")?;
    let out_name = output.port_name(&port)?;
    let device = fx::Device::from_port_name(&out_name)
        .or_else(|| fx::Device::from_port_name(&in_name))
        .unwrap_or(fx::Device::FM9);
    let mut conn = output.connect(&port, "fractal-probe-out")?;
    let q = build(device);
    println!("-> {} ({})", fx::to_hex(&q), device.name());
    conn.send(&q)?;
    let until = Instant::now() + Duration::from_millis(1200);
    while let Some(left) = until.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(msg) if msg.first() == Some(&0xF0) && !is_realtime_noise(&msg) => println!("<- {}{}", fx::to_hex(&msg), describe(&msg)),
            Ok(_) => {}
            Err(_) => break,
        }
    }
    Ok(())
}
