fn main() {
    // An explicitly disposable test process, never a real game or launcher.
    let memory=vec![42_u8;8*1024*1024];
    let seconds=std::env::args().nth(1).and_then(|s|s.parse::<u64>().ok()).unwrap_or(12).min(120);
    std::thread::sleep(std::time::Duration::from_secs(seconds));
    std::hint::black_box(memory);
}
