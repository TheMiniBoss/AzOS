//! A stand-in for AzOS, to try the rescue program: `azos-secours patient.exe plante`.

#[cfg(windows)]
fn main() {
    use std::thread::sleep;
    use std::time::Duration;

    let how = std::env::args().nth(1).unwrap_or_default();
    let patient = azos_windows::rescue::Patient::from_env().expect("started by azos-secours");
    if how == "muet" {
        sleep(Duration::from_secs(3600));
    }
    patient.ready().expect("the rescue program listens");
    println!("patient : prêt");
    for _ in 0..10 {
        sleep(Duration::from_millis(50));
        patient.beat().expect("the rescue program listens");
    }
    match how.as_str() {
        "plante" => std::process::exit(3),
        "bloque" => sleep(Duration::from_secs(3600)),
        _ => {}
    }
}

#[cfg(not(windows))]
fn main() {}
