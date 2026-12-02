//! 真机读色回读基准：只读 `0x2D`，不写设备。
//!
//! 量三件事：一包一发一收的整帧耗时、先发后收（流水线）的整帧耗时，以及
//! 按 GUI 预览线程同样的节拍（33 ms 周期、8 包在途）连续跑一段的帧率。
//!
//! ```text
//! cargo run --release -p nut108-cli --example readback_bench
//! ```

use std::time::{Duration, Instant};

use nut108_runtime::connect::connect;

fn report(label: &str, mut samples: Vec<f64>) {
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = samples.len();
    if n == 0 {
        println!("{label}: 无样本");
        return;
    }
    let median = samples[n / 2];
    println!(
        "{label}: n={n} min={:.1}ms median={median:.1}ms max={:.1}ms → {:.1} fps（整帧）",
        samples[0],
        samples[n - 1],
        1000.0 / median
    );
}

fn main() {
    let connection = connect().expect("连接设备");
    let client = &connection.client;

    for _ in 0..3 {
        let _ = client.read_all_led_colors_pipelined(8);
    }

    let mut sequential = Vec::new();
    for _ in 0..10 {
        let started = Instant::now();
        let colors = client.read_all_led_colors().expect("顺序读色");
        assert_eq!(colors.len(), 130);
        sequential.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    report("一包一发一收", sequential);

    let mut pipelined = Vec::new();
    for _ in 0..10 {
        let started = Instant::now();
        let colors = client.read_all_led_colors_pipelined(8).expect("流水线读色");
        assert_eq!(colors.len(), 130);
        pipelined.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    report("先发后收（窗口 8）", pipelined);

    // 与 led_preview_loop 同款节拍：绝对时间推进、失败翻倍退让、成功回目标帧率
    let period = Duration::from_millis(33);
    let mut interval = period;
    let mut next = Instant::now();
    let deadline = Instant::now() + Duration::from_secs(20);
    let (mut frames, mut failures, mut reads) = (0usize, 0usize, Vec::new());
    let run_started = Instant::now();
    while Instant::now() < deadline {
        let started = Instant::now();
        if client.read_all_led_colors_pipelined(8).is_ok() {
            frames += 1;
            interval = period;
            reads.push(started.elapsed().as_secs_f64() * 1000.0);
        } else {
            failures += 1;
            interval = (interval * 2).min(Duration::from_millis(500));
        }
        next += interval;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else {
            next = now;
        }
    }
    let secs = run_started.elapsed().as_secs_f64();
    report("预览节拍下单帧读色", reads);
    println!(
        "预览节拍：{frames} 帧 / {secs:.1} s = {:.1} fps，失败 {failures}",
        frames as f64 / secs
    );

    connection.close();
}
