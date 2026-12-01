//! 诊断工具：打印 WASAPI 回环每秒实际交付的块数与样本数。

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::time::{Duration, Instant};

    use nut108_audio::Capture;
    use nut108_audio::wasapi::WasapiLoopback;

    let mut capture = WasapiLoopback::open(std::env::args().nth(1).as_deref())?;
    println!("{}", capture.description());
    let started = Instant::now();
    let mut blocks = 0u64;
    let mut samples = 0u64;
    let mut last = Instant::now();
    while started.elapsed() < Duration::from_secs(10) {
        let block = capture.read_block()?;
        if !block.is_empty() {
            blocks += 1;
            samples += block.len() as u64;
        }
        if last.elapsed() >= Duration::from_secs(1) {
            println!(
                "t={:>2}s blocks={blocks:>4} samples={samples:>8} rate={:.0}/s",
                started.elapsed().as_secs(),
                samples as f64 / started.elapsed().as_secs_f64()
            );
            last = Instant::now();
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("仅 Windows");
}
